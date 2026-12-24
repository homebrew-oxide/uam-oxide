// SPDX-License-Identifier: MIT

//! Compares each step with the original.

use std::process::ExitCode;

use uam_check::Dump;
use uam_nv50::ProgInfo;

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
    let prog = uam_codegen::from_tgsi(&tgsi, info).map_err(|e| e.to_string())?;
    dump.compare("info-scan", &prog.driver.write())?;
    dump.compare("mir-tgsi", &prog.write())?;
    Ok(true)
}

fn words(dump: &Dump) -> Result<Vec<u32>, String> {
    let text = dump.text("tgsi-tokens")?;
    let words = text.split_whitespace();
    let words = words.map(|word| u32::from_str_radix(word, 16));
    words.collect::<Result<_, _>>().map_err(|e| e.to_string())
}
