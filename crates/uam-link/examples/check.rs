// SPDX-License-Identifier: MIT

//! Links the shaders of the original and compares the state behind each step.

use std::fmt::Write;
use std::process::ExitCode;

use uam_check::Dump;
use uam_ir::{read, write};
use uam_link::{Program, Slots, link};

/// Steps that end with passes of another part. The next step starts from the original's text.
const OTHER_PASSES: &[&str] = &[
    "link-discard_flow",
    "link-clip_cull_distance",
    "link-optimised",
    "link-ubo_reference",
    "link-shared_reference",
    "link-vector_derefs",
    "linked",
    "link-add_neg_to_sub",
];

/// The uniforms and blocks as in the original's text.
fn describe(program: &Program) -> String {
    let mut text = format!(
        "images={} textures={}\nsampler_units{}\nimage_units{}\nclip={} cull={}\n",
        program.num_images,
        program.num_textures,
        units(&program.sampler_units),
        units(&program.image_units),
        program.clip_distance_array_size,
        program.cull_distance_array_size
    );
    for (kind, blocks) in [
        ("ubo", &program.uniform_blocks),
        ("ssbo", &program.storage_blocks),
    ] {
        for (i, block) in blocks.iter().enumerate() {
            _ = writeln!(
                text,
                "{kind} {i} {} binding={} size={}",
                block.name, block.binding, block.size
            );
            for member in &block.members {
                _ = writeln!(text, "  {} offset={}", member.name, member.offset);
            }
        }
    }
    for (i, uniform) in program.uniforms.iter().enumerate() {
        let opaque = match uniform.opaque_index {
            Some(index) => format!("1,{index}"),
            None => "0,255".to_owned(),
        };
        _ = writeln!(
            text,
            "uniform {i} {} {} elements={} opaque={opaque}{}",
            uniform.name,
            uniform.ty.name(),
            uniform.array_elements,
            if uniform.in_block { " block" } else { "" }
        );
    }
    text
}

fn units(units: &[u8]) -> String {
    units.iter().map(|unit| format!(" {unit}")).collect()
}

fn describe_slots(slots: &Slots) -> String {
    [
        ("inputs_read", slots.inputs_read),
        ("dual_slot_inputs", slots.dual_slot_inputs),
        ("outputs_written", slots.outputs_written),
        ("secondary_outputs_written", slots.secondary_outputs_written),
        ("patch_inputs_read", slots.patch_inputs_read.into()),
        ("patch_outputs_written", slots.patch_outputs_written.into()),
        ("system_values_read", slots.system_values_read),
    ]
    .iter()
    .map(|(name, bits)| format!("{name} {bits:#x}\n"))
    .collect()
}

/// The original's text without what the program does not keep.
fn reduce(text: &str) -> String {
    let mut result = String::new();
    for line in text.lines() {
        if line.starts_with("samplers=") || line.starts_with("  0x") {
            continue;
        }
        let mut words: Vec<_> = line.split(' ').collect();
        let find = |start| words.iter().position(|word| word.starts_with(start));
        match (words[0], find("offset=")) {
            ("ubo" | "ssbo", _) => words.truncate(5),
            ("uniform", _) => {
                let in_block = !words.contains(&"block=-1");
                words.truncate(6);
                if in_block {
                    words.push("block");
                }
            }
            ("", Some(offset)) => words = vec!["", "", words[2], words[offset]],
            (first, _) if first.starts_with("ubos=") => words = words[2..4].to_vec(),
            _ => {}
        }
        result += &words.join(" ");
        result.push('\n');
    }
    result
}

fn check(dump: &Dump) -> Result<bool, String> {
    if !dump.has("compiled") {
        return Ok(false);
    }
    let shader = read(&dump.text("compiled")?, dump.stage).map_err(|e| e.to_string())?;
    let mut result = Ok(());
    let step = |step: &'static str, program: &mut Program| -> Result<(), String> {
        if OTHER_PASSES.contains(&step) {
            let shader = read(&dump.text(step)?, dump.stage).map_err(|e| e.to_string())?;
            program.ir = shader.ir;
            return Ok(());
        }
        dump.compare(step, &write(&program.ir, None))?;
        if step == "link-uniforms" {
            let theirs = reduce(&dump.text("link-program")?);
            let ours = describe(program);
            for (theirs, ours) in theirs.lines().zip(ours.lines()) {
                if theirs != ours {
                    return Err(format!(
                        "program\n    original: {theirs}\n    ours:     {ours}"
                    ));
                }
            }
            if theirs.len() != ours.len() {
                return Err("program has another length".to_owned());
            }
        }
        Ok(())
    };
    let program = link(shader, &mut |name, program| {
        if result.is_ok() {
            result = step(name, program);
        }
    });
    result?;
    if dump.has("link-inouts") {
        let lowered =
            read(&dump.text("lowered-outputs")?, dump.stage).map_err(|e| e.to_string())?;
        let theirs = dump.text("link-inouts")?;
        let ours = describe_slots(&Slots::of_shader(&lowered.ir, dump.stage));
        if let Some(line) = ours
            .lines()
            .find(|line| !theirs.lines().any(|l| l == *line))
        {
            return Err(format!("other slots: {line}"));
        }
    }
    match program {
        Ok(_) if dump.has("linked") => Ok(true),
        Ok(_) => Err("the original fails to link".to_owned()),
        Err(log) => {
            let messages = format!("Shader failed to link.\n{log}\n");
            if dump.text("stderr")?.ends_with(&messages) {
                Ok(true)
            } else {
                Err(format!("other messages: {messages}"))
            }
        }
    }
}

fn main() -> ExitCode {
    uam_check::main(check)
}
