// SPDX-License-Identifier: MIT

//! Runs the passes in the order of the original and compares the result with the text behind each
//! pass that changed something. After a difference it goes on with the text of the original.

use std::process::ExitCode;

use uam_check::Dump;
use uam_ir::{Declared, Inst, Ir, VarMode};
use uam_opt::*;
use uam_types::Stage;
use uam_types::context::options::MAX_IF_DEPTH;

struct Replay<'a> {
    dump: &'a Dump,
    /// The number of the file behind the next pass.
    next: usize,
    errors: Vec<String>,
}

impl<'a> Replay<'a> {
    /// Starts with the text `name`.
    fn start(dump: &'a Dump, name: &str) -> Result<(Self, Ir), String> {
        let ir = uam_ir::read(&dump.text(name)?, dump.stage).map_err(|e| e.to_string())?;
        let position = dump.files.iter().position(|file| file.name == name);
        let replay = Self {
            dump,
            next: position.unwrap_or(0) + 1,
            errors: Vec::new(),
        };
        Ok((replay, ir.ir))
    }

    /// Compares the result of a pass with the next text.
    fn compare(&mut self, name: &str, ir: &mut Ir) {
        // The rest cannot be compared without the same passes.
        if self.errors.len() > 3 {
            return;
        }
        let Some(file) = self.dump.files.get(self.next) else {
            return;
        };
        self.next += 1;
        if file.name != name {
            let text = format!("{name} changed something, original: {}", file.name);
            self.errors.push(text);
            self.next = usize::MAX;
            return;
        }
        if let Err(error) = file.compare(&uam_ir::write(ir, None)) {
            self.errors.push(error);
            match file.text().map(|text| uam_ir::read(&text, self.dump.stage)) {
                Ok(Ok(original)) => *ir = original.ir,
                _ => self.next = usize::MAX,
            }
        }
    }

    fn optimize(&mut self, ir: &mut Ir, linked: bool, assigned: bool) -> bool {
        let stage = self.dump.stage;
        do_common_optimization_with(ir, linked, assigned, stage, &mut |name, ir| {
            self.compare(&format!("opt-{name}"), ir);
        })
    }
}

fn check_compile(dump: &Dump) -> Result<Vec<String>, String> {
    let (_, mut ir) = Replay::start(dump, "hir-raw")?;
    let functions = ir.iter(ir.body).filter_map(|node| match ir[node] {
        Inst::Function(function) => Some(function),
        _ => None,
    });
    let subroutines: Vec<_> = functions
        .filter(|&function| !ir[function].subroutine_types.is_empty())
        .collect();
    lower_subroutine(&mut ir, &subroutines);
    let text = uam_ir::write(&ir, None);
    let (mut replay, mut ir) = Replay::start(dump, "hir")?;
    if text != uam_ir::write(&ir, None) {
        replay.errors.push("lower_subroutine differs".to_owned());
    }
    while replay.optimize(&mut ir, false, false) {}
    replay.compare("before-dead_builtin_variables", &mut ir);

    let mut shader = uam_ir::read(&dump.text("hir")?, dump.stage).map_err(|e| e.to_string())?;
    optimize_shader(&mut shader.ir, dump.stage);
    let text = uam_ir::write(&shader.ir, Some(&shader));
    replay.errors.extend(dump.compare("compiled", &text).err());
    Ok(replay.errors)
}

/// The linker does this between two of the passes.
#[doc(alias = "disable_varying_optimizations_for_sso")]
fn set_always_active_io(ir: &mut Ir, stage: Stage) {
    for node in ir.nodes(ir.body) {
        let Inst::Variable(var) = ir[node] else {
            continue;
        };
        let data = &mut ir[var].data;
        let is_open = match data.mode {
            VarMode::ShaderIn => !matches!(stage, Stage::Vertex | Stage::Compute),
            VarMode::ShaderOut => stage != Stage::Fragment,
            _ => false,
        };
        data.always_active_io |= is_open && data.how_declared != Declared::Implicitly;
    }
}

fn check_link(dump: &Dump) -> Result<Vec<String>, String> {
    let (mut replay, mut ir) = Replay::start(dump, "link-named_interface_blocks")?;
    if dump.has("link-discard_flow") {
        lower_discard_flow(&mut ir);
        replay.compare("link-discard_flow", &mut ir);
    }
    set_always_active_io(&mut ir, dump.stage);
    lower_clip_cull_distance(&mut ir);
    replay.compare("link-clip_cull_distance", &mut ir);
    let mut errors = replay.errors;

    let (mut replay, mut ir) = Replay::start(dump, "link-tess_level")?;
    while replay.optimize(&mut ir, true, false) {}
    if lower_const_arrays_to_uniforms(&mut ir, dump.stage) {
        while replay.optimize(&mut ir, true, false) {}
    }
    propagate_invariance(&mut ir);
    replay.compare("link-optimised", &mut ir);
    errors.append(&mut replay.errors);
    Ok(errors)
}

fn check_lower(dump: &Dump) -> Result<Vec<String>, String> {
    let stage = dump.stage;
    let (mut replay, mut ir) = Replay::start(dump, "linked-dead")?;
    if stage == Stage::Fragment {
        lower_variable_index_to_cond_assign(&mut ir);
    }
    lower_64bit_integer_instructions(&mut ir);
    replay.compare("st-lower_64bit_integer_instructions", &mut ir);
    lower_packing_builtins(&mut ir);
    replay.compare("st-lower_packing_builtins", &mut ir);
    do_mat_op_to_vec(&mut ir);
    replay.compare("st-do_mat_op_to_vec", &mut ir);
    let compiled = uam_ir::read(&dump.text("compiled")?, stage).map_err(|e| e.to_string())?;
    lower_blend_equation_advanced(&mut ir, compiled.blend_support);
    lower_instructions(&mut ir, Lower::Missing);
    replay.compare("st-lower_instructions", &mut ir);
    do_vec_index_to_cond_assign(&mut ir);
    lower_vector_insert(&mut ir, true);
    lower_quadop_vector(&mut ir);
    replay.compare("st-lower_quadop_vector", &mut ir);
    lower_noise(&mut ir);
    replay.compare("st-lower_noise", &mut ir);
    loop {
        let mut progress = replay.optimize(&mut ir, true, true);
        progress |= lower_if_to_cond_assign(&mut ir, stage, MAX_IF_DEPTH);
        if !progress {
            break;
        }
    }
    do_vec_index_to_cond_assign(&mut ir);
    replay.compare("lowered", &mut ir);
    Ok(replay.errors)
}

fn main() -> ExitCode {
    uam_check::main(|dump| {
        let mut errors = Vec::new();
        for (last, check) in [
            ("compiled", check_compile as fn(&Dump) -> _),
            ("link-optimised", check_link),
            ("lowered", check_lower),
        ] {
            if dump.has(last) {
                errors.extend(check(dump)?);
            }
        }
        if errors.is_empty() {
            Ok(dump.has("compiled"))
        } else {
            Err(errors.join("\n"))
        }
    })
}
