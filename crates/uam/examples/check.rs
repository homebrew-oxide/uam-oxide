// SPDX-License-Identifier: Zlib

//! Compiles the result of the original front end and compares the files and messages.

use std::process::ExitCode;

use uam::Compiled;
use uam_check::Dump;

fn main() -> ExitCode {
    uam_check::main(|dump| {
        if !dump.has("compiled") {
            return Ok(false);
        }
        let shader =
            uam_ir::read(&dump.text("compiled")?, dump.stage).map_err(|e| e.to_string())?;
        check(dump, uam::generate(shader))?;
        Ok(true)
    })
}

fn check(dump: &Dump, result: Result<Compiled, uam::Error>) -> Result<(), String> {
    let compiled = match result {
        Ok(compiled) => compiled,
        Err(error) => return dump.compare("stderr", &error.to_string()),
    };
    dump.compare("stderr", compiled.warnings())?;
    if !dump.has("out.dksh") {
        return Err("the original has no code".to_owned());
    }
    dump.compare("out.tgsi", &compiled.tgsi())?;
    compare(dump, "out.raw", &compiled.code())?;
    compare(dump, "out.dksh", &compiled.dksh())
}

fn compare(dump: &Dump, name: &str, ours: &[u8]) -> Result<(), String> {
    let theirs = dump.bytes(name)?;
    if ours == theirs {
        return Ok(());
    }
    let same = ours.iter().zip(&theirs).take_while(|(a, b)| a == b).count();
    let (ours, theirs) = (ours.len(), theirs.len());
    Err(format!(
        "{name}: {ours} bytes, original: {theirs}, the first {same} are the same"
    ))
}
