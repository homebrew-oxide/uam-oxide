// SPDX-License-Identifier: MIT

//! Compares the TGSI of each shader with the original.

use std::fmt::Write;
use std::process::ExitCode;
use std::str::FromStr;

use uam_check::Dump;
use uam_ir::{Block, StageInfo};
use uam_to_tgsi::{Error, Linked, Slots};
use uam_types::{DepthLayout, Stage};

fn main() -> ExitCode {
    uam_check::main(check)
}

fn check(dump: &Dump) -> Result<bool, String> {
    if !dump.has("linked-data") {
        return Ok(false);
    }
    let shader = uam_ir::read(&dump.text("lowered-outputs")?, dump.stage);
    let ir = shader.map_err(|e| e.to_string())?.ir;
    let (linked, slots) = linked(&dump.text("linked-data")?, dump.stage)?;
    let translation = match uam_to_tgsi::translate(&ir, dump.stage, &linked, slots) {
        Err(Error::Unsupported(messages)) => {
            // One message of the original goes to the standard output, which is not in the dump.
            let printed = !dump.text("stderr")?.is_empty();
            if printed {
                dump.compare("stderr", &messages)?;
            }
            return Ok(printed);
        }
        translation => translation.map_err(|e| e.to_string())?,
    };
    if !dump.text("stderr")?.starts_with(&translation.warnings) {
        dump.compare("stderr", &translation.warnings)?;
    }
    if !dump.has("tgsi-tokens") {
        // The original crashed on the way.
        return Ok(false);
    }
    let shader = translation.shader;
    // The code generator of the original can crash before it writes this.
    if dump.has("out.tgsi") {
        dump.compare("out.tgsi", &shader.program.to_string())?;
    }
    let mut words = String::new();
    for word in shader.program.encode() {
        let _ = writeln!(words, "{word:08x}");
    }
    dump.compare("tgsi-tokens", &words)?;
    dump.compare("program", &shader.params.write())?;
    Ok(true)
}

fn linked(text: &str, stage: Stage) -> Result<(Linked, Slots), String> {
    let used = numbers::<u64>(text, "used")?;
    let slots = Slots {
        inputs_read: used[0],
        outputs_written: used[1],
        secondary_outputs_written: used[2],
        dual_slot_inputs: used[3],
        patch_inputs_read: used[4] as u32,
        patch_outputs_written: used[5] as u32,
        system_values_read: used[6],
    };
    let layout = numbers::<i32>(text, "layout")?;
    let clip_cull = numbers(text, "clip_cull")?;
    let is_fragment = stage == Stage::Fragment;
    // The original keeps the number of invocations of a geometry shader in the same place.
    let has_shared_size = matches!(stage, Stage::Compute | Stage::Geometry);
    let info = match stage {
        Stage::Vertex | Stage::Fragment => StageInfo::None,
        Stage::TessCtrl => StageInfo::TessCtrl {
            vertices_out: layout[0],
        },
        Stage::TessEval => StageInfo::TessEval {
            primitive_mode: layout[0],
            spacing: layout[1],
            vertex_order: if layout[2] == 1 { 0x901 } else { 0x900 },
            point_mode: layout[3],
        },
        Stage::Geometry => StageInfo::Geometry {
            input_type: layout[0],
            output_type: layout[1],
            vertices_out: layout[2],
            invocations: layout[3],
        },
        Stage::Compute => StageInfo::Compute {
            local_size: [layout[0], layout[1], layout[2]].map(|n| n as u32),
            local_size_variable: false,
        },
    };
    let block = |size, binding| Block {
        name: String::new(),
        members: Vec::new(),
        binding,
        size,
    };
    let depth_layout = if is_fragment { layout[1] as u32 } else { 0 };
    let linked = Linked {
        opaque_index: numbers(text, "opaque")?,
        sampler_units: numbers(text, "sampler_units")?
            .try_into()
            .map_err(|_| "sampler_units")?,
        image_units: numbers(text, "image_units")?,
        uniform_blocks: numbers(text, "uniform_blocks")?
            .as_chunks()
            .0
            .iter()
            .map(|&[size, binding]| block(size, binding))
            .collect(),
        storage_blocks: numbers(text, "storage_blocks")?
            .into_iter()
            .map(|binding| block(16, binding))
            .collect(),
        clip_distances: clip_cull[0],
        cull_distances: clip_cull[1],
        layer_viewport_relative: numbers::<u32>(text, "viewport_relative")? == [1],
        early_fragment_tests: is_fragment && layout[0] == 1,
        depth_layout: DepthLayout::from_number(depth_layout).ok_or("depth layout")?,
        info,
        shared_size: if has_shared_size { layout[3] as u32 } else { 0 },
    };
    Ok((linked, slots))
}

/// The numbers in the line that starts with `name`.
fn numbers<T: FromStr>(text: &str, name: &str) -> Result<Vec<T>, String> {
    let line = text.lines().find_map(|line| {
        let (first, rest) = line.split_once(' ').unwrap_or((line, ""));
        (first == name).then_some(rest)
    });
    let line = line.ok_or_else(|| format!("no {name}"))?;
    let numbers = line.split_whitespace().map(|n| n.parse());
    let numbers: Result<_, _> = numbers.collect();
    numbers.map_err(|_| format!("bad number in {name}"))
}
