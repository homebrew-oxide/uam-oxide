// SPDX-License-Identifier: MIT

//! Reads GLSL: the preprocessor, the lexer and the parser that makes the syntax tree.

mod directive;
mod glsl;
mod lr;
mod preprocess;

use uam_ast::{Loc, State};
use uam_types::Stage;

pub use preprocess::{Preprocessed, preprocess};

/// Reads a shader. What is wrong with it stands in [`State::info_log`], and [`State::error`] says
/// whether it can go on.
///
/// The syntax tree can be 10,000 levels deep. This function and the one that frees the tree need a
/// stack of 8 MiB for that, the default size of a thread is too small.
#[doc(alias = "_mesa_glsl_compile_shader")]
pub fn parse(source: &[u8], stage: Stage) -> State {
    parse_preprocessed(preprocess(source), stage)
}

/// Does the part of [`parse`] behind the preprocessor.
pub fn parse_preprocessed(source: Preprocessed, stage: Stage) -> State {
    let mut state = State::new(stage);
    state.info_log = source.messages;
    state.error = source.failed;
    if state.error {
        return state;
    }
    let mut state = glsl::parse(state, &source.text);
    if stage == Stage::Compute && !state.has_compute_shader() {
        let message = "Compute shaders require GLSL 4.30 or GLSL ES 3.10";
        state.error(Loc::default(), message);
    }
    state
}
