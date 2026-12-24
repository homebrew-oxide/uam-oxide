// SPDX-License-Identifier: MIT

//! Lowers the linked shaders of the original, translates them and compares each state and the
//! TGSI. Needs the states behind each pass.

use std::fmt::Write;
use std::process::ExitCode;

use uam_check::Dump;
use uam_ir::{Ir, StageInfo};
use uam_link::Program;
use uam_opt::lower_shared_reference;
use uam_to_tgsi::Error;

fn main() -> ExitCode {
    uam_check::main(check)
}

fn check(dump: &Dump) -> Result<bool, String> {
    if !dump.has("link-optimised") || !dump.has("linked-dead") {
        return Ok(false);
    }
    let mut program = link(dump)?;
    check_lower(dump, &mut program)?;
    let translation = match uam_to_tgsi::translate(&program) {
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
    let mut shader = translation.shader;
    // The code generator of the original can crash before it writes this.
    if dump.has("out.tgsi") {
        dump.compare("out.tgsi", &shader.program.to_string())?;
    }
    let mut words = String::new();
    for word in shader.program.encode() {
        let _ = writeln!(words, "{word:08x}");
    }
    dump.compare("tgsi-tokens", &words)?;
    if let StageInfo::Geometry { invocations, .. } = program.info {
        // The original has both numbers in the same place.
        shader.params.shared_size = invocations as u32;
    }
    dump.compare("program", &shader.params.write())?;
    Ok(true)
}

fn read(dump: &Dump, name: &str) -> Result<Ir, String> {
    let shader = uam_ir::read(&dump.text(name)?, dump.stage);
    Ok(shader.map_err(|e| e.to_string())?.ir)
}

/// Links the shader, but takes the IR of the original where the linker leaves out a pass.
fn link(dump: &Dump) -> Result<Program, String> {
    let shader = uam_ir::read(&dump.text("compiled")?, dump.stage).map_err(|e| e.to_string())?;
    let mut result = Ok(());
    let program = uam_link::link(shader, &mut |step, program| {
        if ["link-optimised", "linked", "linked-dead"].contains(&step) && result.is_ok() {
            result = read(dump, step).map(|ir| program.ir = ir);
        }
        if step == "link-optimised" {
            program.shared_size = lower_shared_reference(&mut program.ir.clone());
        }
    });
    result.and(program)
}

/// Compares the IR behind each pass that the original has written down.
fn check_lower(dump: &Dump, program: &mut Program) -> Result<(), String> {
    let mut files = dump
        .files
        .iter()
        .skip_while(|file| file.name != "linked-dead")
        .skip(1);
    let mut result = Ok(());
    uam_to_tgsi::lower(&mut program.ir, program.stage, &mut |pass, ir| {
        if result.is_err() {
            return;
        }
        let file = files.next().filter(|file| {
            let name = &file.name;
            let name = name.strip_prefix("st-").or(name.strip_prefix("opt-"));
            name.unwrap_or(&file.name) == pass
        });
        result = match file {
            Some(file) => file.compare(&uam_ir::write(ir, None)),
            None => Err(format!("{pass} is not the next pass of the original")),
        };
    });
    result
}
