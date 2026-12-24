// SPDX-License-Identifier: MIT

//! Links, lowers and translates small shaders.

use std::thread;

use uam_ir::{Constant, Inst, NodeId, Op, Rvalue};
use uam_link::Program;
use uam_to_tgsi::{Error, lower, translate};
use uam_types::Stage;

/// ```glsl
/// layout(location = 0) in vec4 position;
/// layout(location = 1) in dvec2 factor;
/// void main() { gl_Position = position / float(factor.y); }
/// ```
const DIVISION: &str = r#"(ir
 (shader version=460 "")
 (types
  (type #0 (interface "gl_PerVertex" (f vec4 "gl_Position" location=0))))
 (vars
  (v $0 vec4 "gl_Position" shader_out used=1 assigned=1 how_declared=2 explicit_location=1 location=0 (ifc #0))
  (v $1 vec4 "position" shader_in read_only=1 used=1 explicit_location=1 location=16)
  (v $2 dvec2 "factor" shader_in read_only=1 used=1 explicit_location=1 location=17))
 (extern)
 (body
  (var $0)
  (var $1)
  (var $2)
  (function "main"
   (sig @0 void defined=1 (params) (body
    (= xyzw $0 (e div vec4 $1 (e d2f float (swiz y double $2)))))))))
"#;

fn link(text: &str) -> Program {
    let shader = uam_ir::read(text, Stage::Vertex).unwrap();
    uam_link::link(shader, &mut |_, _| {}).unwrap()
}

#[test]
fn division_by_a_double() {
    let mut program = link(DIVISION);
    lower(&mut program.ir, Stage::Vertex, &mut |_, _| {});
    let translation = translate(&program).unwrap();
    assert_eq!(translation.warnings, "");
    assert_eq!(translation.shader.params.vertex_locations[..3], [0, 1, -1]);
    assert_eq!(
        translation.shader.program.to_string(),
        "VERT
PROPERTY NEXT_SHADER FRAG
DCL IN[0]
DCL IN[1]
DCL OUT[0], POSITION
DCL TEMP[0..2], LOCAL
  0: D2F TEMP[0].x, IN[1].zwzw
  1: RCP TEMP[1].x, TEMP[0].xxxx
  2: MUL TEMP[2], IN[0], TEMP[1].xxxx
  3: MOV OUT[0], TEMP[2]
  4: END
"
    );
}

/// The lowered shader and its only assignment.
fn lowered() -> (Program, NodeId) {
    let mut program = link(DIVISION);
    lower(&mut program.ir, Stage::Vertex, &mut |_, _| {});
    let ir = &program.ir;
    let last = ir.iter(ir.body).find_map(|node| match ir[node] {
        Inst::Function(function) => ir.last(ir[ir[function].signatures[0]].body),
        _ => None,
    });
    let last = last.unwrap();
    (program, last)
}

/// The shader with `depth` more operations around the value that it writes.
fn nested_values(depth: usize) -> Result<(), Error> {
    let (mut program, assign) = lowered();
    let Inst::Assign(assign) = &mut program.ir[assign] else {
        panic!("no assignment");
    };
    let ty = assign.rhs.ty();
    for _ in 0..depth {
        let value = std::mem::replace(&mut assign.rhs, Rvalue::Error);
        assign.rhs = Rvalue::expr(Op::Sqrt, ty, vec![value]);
    }
    translate(&program).map(|_| ())
}

/// The shader with the assignment in `depth` branches.
fn nested_branches(depth: usize) -> Result<(), Error> {
    let (mut program, mut node) = lowered();
    let ir = &mut program.ir;
    for _ in 0..depth {
        let (then, other) = (ir.new_list(), ir.new_list());
        let condition = Constant::from(true).into();
        let branch = ir.new_node(Inst::If(condition, then, other));
        ir.insert_before(node, branch);
        ir.remove(node);
        ir.push_tail(then, node);
        node = branch;
    }
    translate(&program).map(|_| ())
}

#[test]
fn nesting_has_a_limit() {
    let test = || {
        for nested in [nested_values, nested_branches] {
            assert_eq!(nested(9_000), Ok(()));
            assert_eq!(nested(20_000), Err(Error::TooDeep));
        }
    };
    let thread = thread::Builder::new().stack_size(256 << 20);
    thread.spawn(test).unwrap().join().unwrap();
}
