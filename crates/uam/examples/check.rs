// SPDX-License-Identifier: Zlib

//! Builds the output files from the results of the original code generator and compares them.

use std::process::ExitCode;

use uam::Compiled;
use uam_nv50::ProgInfo;
use uam_tgsi::{Params, Program, Shader};

fn main() -> ExitCode {
    uam_check::main(|dump| {
        if !dump.has("info-out") {
            return Ok(false);
        }
        let info = ProgInfo::read(&dump.text("info-out")?).map_err(|e| e.to_string())?;
        let words: Result<Vec<_>, _> = dump
            .text("tgsi-tokens")?
            .lines()
            .map(|line| u32::from_str_radix(line, 16))
            .collect();
        let words = words.map_err(|e| e.to_string())?;
        let shader = Shader {
            program: Program::decode(&words).map_err(|e| e.to_string())?,
            params: Params::read(&dump.text("program")?).map_err(|e| e.to_string())?,
        };
        let mut raw = dump.bytes("out.raw")?;
        let padded = raw.clone();
        raw.truncate(info.bin.code_size as usize);
        let (code, []) = raw.as_chunks() else {
            return Err("the size of the code is no multiple of 8".to_owned());
        };
        let code = code
            .iter()
            .map(|bytes| u64::from_le_bytes(*bytes))
            .collect();

        let compiled = Compiled::new(shader, info, code);
        if compiled.code() != padded {
            return Err("the padding of the code differs".to_owned());
        }
        dump.compare("out.tgsi", &compiled.tgsi())?;
        dump.compare("stderr", compiled.warnings())?;
        let theirs = dump.bytes("out.dksh")?;
        let ours = compiled.dksh();
        let same = ours.iter().zip(&theirs).take_while(|(a, b)| a == b).count();
        if ours != theirs {
            return Err(format!("out.dksh differs at {same:#x}"));
        }
        Ok(true)
    })
}
