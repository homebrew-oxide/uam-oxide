// SPDX-License-Identifier: MIT

//! Links the compiled shaders of the original, lowers and translates them and compares the TGSI and
//! each state on the way that the original has written down.

use std::fmt::Write;
use std::process::ExitCode;

use uam_check::Dump;
use uam_ir::StageInfo;
use uam_link::Program;
use uam_to_tgsi::Error;

fn main() -> ExitCode {
    uam_check::main(check)
}

fn check(dump: &Dump) -> Result<bool, String> {
    if !dump.has("linked-dead") {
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

fn link(dump: &Dump) -> Result<Program, String> {
    let shader = uam_ir::read(&dump.text("compiled")?, dump.stage).map_err(|e| e.to_string())?;
    uam_link::link(shader, &mut |_, _| {})
}

fn check_lower(dump: &Dump, program: &mut Program) -> Result<(), String> {
    let mut files = dump
        .files
        .iter()
        .skip_while(|file| file.name != "linked-dead")
        .skip(1);
    let has_passes = dump.has("st-lower_noise");
    let mut result = Ok(());
    uam_to_tgsi::lower(program, &mut |pass, ir| {
        if result.is_err() || !has_passes && pass != "lowered" {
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
