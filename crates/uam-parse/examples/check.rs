// SPDX-License-Identifier: MIT

//! Compares the text behind the preprocessor, the syntax tree and the messages with the ones of
//! the original.

use std::fs;
use std::process::ExitCode;

fn main() -> ExitCode {
    uam_check::main(|dump| {
        let preprocessed = uam_parse::preprocess(&dump.bytes("source.glsl")?);
        if dump.has("preprocessed") {
            dump.compare("preprocessed", &String::from_utf8_lossy(&preprocessed.text))?;
        }
        let state = uam_parse::parse_preprocessed(preprocessed, dump.stage);
        if dump.has("ast") {
            dump.compare("ast", &uam_ast::write(&state))?;
        }
        if state.error {
            let messages = fs::read(dump.dir.join("stderr.txt")).map_err(|e| e.to_string())?;
            let ours = format!("Shader failed to compile.\n{}\n", state.info_log);
            if String::from_utf8_lossy(&messages) != ours {
                return Err(format!("the messages differ:\n{ours}"));
            }
        }
        Ok(true)
    })
}
