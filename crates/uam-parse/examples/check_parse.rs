// SPDX-License-Identifier: MIT

//! Compares the text behind the preprocessor, the syntax tree and the messages with the ones of
//! the original.

use std::fs;
use std::process::ExitCode;

fn main() -> ExitCode {
    uam_check::main(|dump| {
        let preprocessed = uam_parse::preprocess(&dump.bytes("source.glsl")?);
        // Comments and strings can have bytes that are no UTF-8.
        if dump.has("preprocessed") && dump.bytes("preprocessed")? != preprocessed.text {
            dump.compare("preprocessed", &String::from_utf8_lossy(&preprocessed.text))?;
        }
        let state = uam_parse::parse_preprocessed(preprocessed, dump.stage);
        if dump.has("ast") {
            dump.compare("ast", &uam_ast::write(&state))?;
        }
        // Behind our messages stand those of the next step. A shader without errors has none at all.
        let messages = fs::read(dump.dir.join("stderr.txt")).map_err(|e| e.to_string())?;
        let messages = String::from_utf8_lossy(&messages);
        let theirs = messages.strip_prefix("Shader failed to compile.\n");
        let same = match theirs {
            Some(theirs) if state.error => theirs.strip_suffix('\n') == Some(&state.info_log),
            Some(theirs) => theirs.starts_with(&state.info_log),
            None => !state.error,
        };
        if !same {
            return Err(format!("the messages differ:\n{}", state.info_log));
        }
        Ok(true)
    })
}
