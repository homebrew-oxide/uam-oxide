// SPDX-License-Identifier: MIT

//! Each call becomes a copy of its function, so a short shader can grow without end.

use uam_types::Stage;

fn link(source: &str, stage: Stage) -> Result<(), String> {
    let mut state = uam_parse::parse(source.as_bytes(), stage);
    let shader = uam_hir::compile(&mut state);
    let shader = shader.unwrap_or_else(|| panic!("{}", state.info_log));
    uam_link::link(shader, &mut |_, _| {}).map(|_| ())
}

/// `count` functions, each with `body`, where `f` stands for the function before.
fn functions(count: usize, body: &str) -> String {
    let mut source = "#version 460\nfloat f0(float a) { return a * a; }\n".to_owned();
    for i in 1..count {
        let body = body.replace("f(", &format!("f{}(", i - 1));
        source += &format!("float f{i}(float a) {{ return {body}; }}\n");
    }
    let last = count - 1;
    source + &format!("void main() {{ gl_Position = vec4(f{last}(float(gl_VertexID))); }}\n")
}

const TOO_LARGE: &str = "error: the calls of functions make the shader too large\n";

#[test]
fn long_chain() {
    let chain = |count| link(&functions(count, "f(a) + 1.0"), Stage::Vertex);
    assert_eq!(chain(50), Ok(()));
    assert_eq!(chain(3000), Err(TOO_LARGE.to_owned()));
}

#[test]
fn doubled_calls() {
    let tree = |count| link(&functions(count, "f(a) + f(a + 1.0)"), Stage::Vertex);
    assert_eq!(tree(6), Ok(()));
    assert_eq!(tree(40), Err(TOO_LARGE.to_owned()));
    assert_eq!(tree(200), Err(TOO_LARGE.to_owned()));
}

/// The compiler cannot see it, because the uniform can stand for any function.
#[test]
fn recursion_through_a_subroutine() {
    let source = include_str!("../../../tests/shaders/errors/link_recursive_subroutine.frag");
    let message = "error: function `float again(float)' has static recursion.\n";
    assert_eq!(link(source, Stage::Fragment), Err(message.to_owned()));
}
