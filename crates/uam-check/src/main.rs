// SPDX-License-Identifier: MIT

//! Reads each file that the original printed and writes it again, which has to give the same text.

use std::fmt::Write;
use std::process::ExitCode;

use uam_check::Dump;

fn main() -> ExitCode {
    uam_check::main(|dump| {
        let mut checked = false;
        for name in dump.names() {
            checked |= round_trip(dump, name)?;
        }
        Ok(checked)
    })
}

fn round_trip(dump: &Dump, name: &str) -> Result<bool, String> {
    if name == "tgsi-tokens" {
        return tokens(dump, name).map(|()| true);
    }
    let text = dump.text(name);
    let read_error = |error| format!("{name}: {error}");
    let written = match text.as_deref().map(|t| t.split_whitespace().next()) {
        Ok(Some("(ast")) => {
            let state = uam_ast::read(&text?).map_err(read_error)?;
            uam_ast::write(&state)
        }
        Ok(Some("(ir")) => {
            let text = text?;
            let shader = uam_ir::read(&text, dump.stage).map_err(read_error)?;
            let info = text.starts_with("(ir\n (shader").then_some(&shader);
            uam_ir::write(&shader.ir, info)
        }
        Ok(Some("(shader")) => {
            let params = uam_tgsi::Params::read(&text?).map_err(read_error)?;
            params.write()
        }
        Ok(Some("(prog_info")) => {
            let info = uam_nv50::ProgInfo::read(&text?).map_err(read_error)?;
            if name == "info-scan" {
                slots(dump, &info)?;
            }
            info.write()
        }
        Ok(Some("(program")) => {
            let info = uam_nv50::ProgInfo::new(dump.stage, 3);
            let program = uam_nv50::Program::read(&text?, info).map_err(read_error)?;
            program.write()
        }
        _ => return Ok(false),
    };
    dump.compare(name, &written)?;
    Ok(true)
}

/// Gives the inputs and outputs their places again.
fn slots(dump: &Dump, info: &uam_nv50::ProgInfo) -> Result<(), String> {
    let params = uam_tgsi::Params::read(&dump.text("program")?).map_err(|e| e.to_string())?;
    let mut ours = info.clone();
    ours.vertex_locations = params.vertex_locations;
    for varying in ours.inputs.iter_mut().chain(&mut ours.outputs) {
        varying.slot = [0; 4];
    }
    ours.assign_slots();
    dump.compare("info-scan", &ours.write())
}

/// The words of a TGSI program, which also have to give the text of `--tgsi`.
fn tokens(dump: &Dump, name: &str) -> Result<(), String> {
    let words = dump
        .text(name)?
        .split_whitespace()
        .map(|word| u32::from_str_radix(word, 16))
        .collect::<Result<Vec<_>, _>>();
    let words = words.map_err(|error| format!("{name}: {error}"))?;
    let program = uam_tgsi::Program::decode(&words).map_err(|error| format!("{name}: {error}"))?;
    let mut written = String::new();
    for word in program.encode() {
        let _ = writeln!(written, "{word:08x}");
    }
    dump.compare(name, &written)?;
    dump.compare("out.tgsi", &program.to_string())
}
