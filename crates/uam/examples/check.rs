// SPDX-License-Identifier: Zlib

//! Compares the files and messages for each shader with the original.

use std::process::ExitCode;

use uam_check::Dump;

fn main() -> ExitCode {
    uam_check::main(|dump| {
        check(dump)?;
        Ok(true)
    })
}

fn check(dump: &Dump) -> Result<(), String> {
    let compiled = match uam::compile(&dump.bytes("source.glsl")?, dump.stage) {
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
