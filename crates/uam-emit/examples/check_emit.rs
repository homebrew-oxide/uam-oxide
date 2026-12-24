// SPDX-License-Identifier: MIT

//! Compares the register allocation and the machine code with the original.

use uam_check::Dump;
use uam_nv50::{ProgInfo, Program};

fn main() -> std::process::ExitCode {
    uam_check::main(|dump| {
        let has_registers = dump.has("mir-legal-ssa");
        if has_registers {
            check_registers(dump)?;
        }
        let has_code = dump.has("mir-opt-post");
        if has_code {
            check_code(dump)?;
        }
        Ok(has_registers || has_code)
    })
}

/// Reads the state in front of a step.
fn read(dump: &Dump, name: &str) -> Result<Program, String> {
    let info = ProgInfo::read(&dump.text("info-scan")?).map_err(|e| e.to_string())?;
    let mut prog = Program::read(&dump.text(name)?, info).map_err(|e| e.to_string())?;
    prog.parse_driver_info();
    Ok(prog)
}

fn check_registers(dump: &Dump) -> Result<(), String> {
    let mut prog = read(dump, "mir-legal-ssa")?;
    let done = uam_emit::allocate_registers(&mut prog).is_ok();
    match (done, dump.has("mir-ra")) {
        (true, true) => {
            let ours = without_control(&prog.write());
            if ours == without_control(&dump.text("mir-ra")?) {
                return Ok(());
            }
            dump.compare("mir-ra", &ours)
        }
        (false, false) => Ok(()),
        (true, false) => Err("the original does not have enough registers".to_owned()),
        (false, true) => Err("the original has enough registers".to_owned()),
    }
}

/// Removes the control words, which the original does not set before it makes the code.
fn without_control(text: &str) -> String {
    let mut parts = text.split(" sched=0x");
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |text, part| {
        text + part.trim_start_matches(|c: char| c.is_ascii_hexdigit())
    })
}

fn check_code(dump: &Dump) -> Result<(), String> {
    let mut prog = read(dump, "mir-opt-post")?;
    let code = uam_emit::emit(&mut prog);
    let mut code = match (code, dump.has("mir-emit")) {
        (Ok(code), true) => code,
        (Err(_), false) => return Ok(()),
        (Ok(_), false) => return Err("the original does not make code".to_owned()),
        (Err(error), true) => return Err(error.to_string()),
    };
    dump.compare("mir-emit", &prog.write())?;
    dump.compare("info-out", &prog.driver.write())?;
    uam_emit::pad(&mut code);
    let theirs = dump.bytes("out.raw")?;
    if code.len() * 8 != theirs.len() {
        return Err(format!(
            "{} bytes instead of {}",
            code.len() * 8,
            theirs.len()
        ));
    }
    for (at, (ours, theirs)) in code.iter().zip(theirs.as_chunks().0).enumerate() {
        let theirs = u64::from_le_bytes(*theirs);
        if *ours != theirs {
            return Err(format!(
                "word {at} is {ours:016x} instead of {theirs:016x}, difference {:016x}",
                ours ^ theirs
            ));
        }
    }
    Ok(())
}
