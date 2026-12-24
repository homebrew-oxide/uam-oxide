// SPDX-License-Identifier: MIT

//! Compares each step with the original, all in a row and each one alone on what the original has
//! in front of it.

use std::process::ExitCode;

use uam_check::Dump;
use uam_codegen::{POST_RA_STEPS, SSA_STEPS};
use uam_nv50::{ProgInfo, Program};

/// What the original leaves uninitialized in new instructions.
const UNSET: [&str; 2] = ["serial", "sched"];

/// The highest level, which the original always has.
const LEVEL: u32 = 3;

fn main() -> ExitCode {
    uam_check::main(check)
}

fn check(dump: &Dump) -> Result<bool, String> {
    if !dump.has("info-in") {
        return Ok(false);
    }
    let error = |e: uam_types::text::Error| e.to_string();
    let tgsi = uam_tgsi::Program::decode(&words(dump)?).map_err(|e| e.to_string())?;
    let params = uam_tgsi::Params::read(&dump.text("program")?).map_err(error)?;
    let info = ProgInfo {
        vertex_locations: params.vertex_locations,
        ..ProgInfo::read(&dump.text("info-in")?).map_err(error)?
    };
    let mut prog = uam_codegen::from_tgsi(&tgsi, info).map_err(|e| e.to_string())?;
    dump.compare("info-scan", &prog.driver.write())?;
    compare(dump, "mir-tgsi", &prog)?;
    prog.parse_driver_info();
    check_alone(dump, &prog.driver)?;
    for name in ["mir-legal-pre", "mir-ssa", "mir-opt", "mir-legal-ssa"] {
        let run = step(name).ok_or("no step")?;
        run(&mut prog);
        compare(dump, name, &prog)?;
    }
    Ok(true)
}

/// Runs each step on the text in front of it.
fn check_alone(dump: &Dump, driver: &ProgInfo) -> Result<(), String> {
    for files in dump.files.windows(2) {
        let [before, after] = files else { continue };
        // The text behind the last pass is that of the whole step.
        let is_whole = before.name.starts_with("pass-") && after.name.starts_with("mir-");
        let Some(run) = step(&after.name).filter(|_| !is_whole) else {
            continue;
        };
        let mut prog = Program::read(&before.text()?, driver.clone())
            .map_err(|e| format!("{}: {e}", before.name))?;
        run(&mut prog);
        after
            .compare_without(&prog.write(), &UNSET)
            .map_err(|e| format!("alone: {e}"))?;
    }
    Ok(())
}

/// The function whose result has this name.
fn step(name: &str) -> Option<fn(&mut Program)> {
    if let Some(pass) = name.strip_prefix("pass-") {
        let step = SSA_STEPS
            .iter()
            .chain(&POST_RA_STEPS)
            .find(|step| step.name == pass)?;
        return Some(step.run);
    }
    Some(match name {
        "mir-legal-pre" => uam_codegen::legalize_pre_ssa,
        "mir-ssa" => uam_codegen::convert_to_ssa,
        "mir-opt" => |prog| uam_codegen::optimize_ssa(prog, LEVEL),
        "mir-legal-ssa" => uam_codegen::legalize_ssa,
        "mir-legal-post" => uam_codegen::legalize_post_ra,
        "mir-opt-post" => |prog| uam_codegen::optimize_post_ra(prog, LEVEL),
        _ => return None,
    })
}

fn compare(dump: &Dump, name: &str, prog: &Program) -> Result<(), String> {
    dump.compare_without(name, &prog.write(), &UNSET)
}

fn words(dump: &Dump) -> Result<Vec<u32>, String> {
    let text = dump.text("tgsi-tokens")?;
    let words = text.split_whitespace();
    let words = words.map(|word| u32::from_str_radix(word, 16));
    words.collect::<Result<_, _>>().map_err(|e| e.to_string())
}
