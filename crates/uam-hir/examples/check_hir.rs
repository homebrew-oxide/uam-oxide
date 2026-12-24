// SPDX-License-Identifier: MIT

//! Compares the translation of syntax trees and its messages with the original.
//!
//! Usage: `check [-q] [-k text] <dump directory>...`

fn main() -> std::process::ExitCode {
    uam_check::main(|dump| {
        if !dump.has("ast") {
            return Ok(false);
        }
        let mut state = uam_ast::read(&dump.text("ast")?).map_err(|e| e.to_string())?;
        if state.error {
            return Ok(false);
        }
        // A negative status is the number of a signal: there are shaders that crash the original.
        let has_result = !dump.text("status")?.starts_with('-') || dump.has("hir");
        let Some((mut shader, subroutines)) = uam_hir::ast_to_hir(&mut state) else {
            if !has_result {
                return Ok(false);
            }
            let messages = format!("Shader failed to compile.\n{}\n", state.info_log);
            dump.compare("stderr", &messages)?;
            return Ok(true);
        };
        if !has_result || !dump.has("hir") && shader.ir.is_empty(shader.ir.body) {
            return Ok(false);
        }
        if dump.has("hir-raw") {
            dump.compare("hir-raw", &uam_ir::write(&shader.ir, None))?;
        }
        uam_hir::lower_subroutine(&mut shader.ir, &subroutines, &mut state);
        shader.info_log = state.info_log;
        dump.compare("hir", &uam_ir::write(&shader.ir, Some(&shader)))?;
        Ok(true)
    })
}
