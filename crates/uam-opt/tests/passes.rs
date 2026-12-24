// SPDX-License-Identifier: MIT

//! Runs single passes on short pieces of IR.

use uam_ir::Ir;
use uam_opt::*;
use uam_types::Stage;

const VARIABLES: &str = r#"
  (v $0 vec4 "a" shader_in read_only=1 location=32)
  (v $1 vec4 "color" shader_out location=4)
  (v $2 float "x" auto)
  (v $3 int "i" auto)
  (v $4 int64_t "wide" auto)
  (v $5 bool "flag" auto)
"#;

fn parse(body: &str) -> Ir {
    let text = format!(
        "(ir (types) (vars {VARIABLES}) (extern) (body (var $0) (var $1)
          (function \"main\" (sig @0 void defined=1 (params) (body
           (var $2) (var $3) (var $4) (var $5) {body})))))"
    );
    let shader = uam_ir::read(&text, Stage::Fragment);
    shader.unwrap_or_else(|error| panic!("{error}")).ir
}

/// Compares what a pass makes of `before` with `after`.
fn check(pass: impl FnOnce(&mut Ir) -> bool, before: &str, after: &str) {
    let mut ir = parse(before);
    let progress = pass(&mut ir);
    let ours = uam_ir::write(&ir, None);
    assert_eq!(ours, uam_ir::write(&parse(after), None));
    assert_eq!(progress, before != after);
}

#[test]
fn limits_of_64_bit_integers() {
    check(
        do_minmax_prune,
        "(= x $4 (e min int64_t (e max int64_t $4 (c int64_t 5)) (c int64_t 3)))",
        "(= x $4 (c int64_t 3))",
    );
}

#[test]
fn operations_that_change_nothing() {
    check(
        do_algebraic,
        "(= x $2 (e add float (e mul float $2 (c float 0x3f800000)) (c float 0x00000000)))",
        "(= x $2 $2)",
    );
    let product = "(= x $2 (e mul float $2 (swiz x float $0)))";
    check(do_algebraic, product, product);
}

#[test]
fn values_move_to_where_they_are_read() {
    check(
        do_tree_grafting,
        "(= x $2 (swiz y float $0)) (= x $1 (e sqrt float $2))",
        "(= x $1 (e sqrt float (swiz y float $0)))",
    );
    // The index changes in between.
    let changed = "(= x $2 (e i2f float $3)) (= x $3 (c int 1)) (= x $1 $2)";
    check(do_tree_grafting, changed, changed);
}

#[test]
fn overwritten_components() {
    check(
        |ir| {
            // It only tells about the last basic block, which is the one around the function.
            !do_dead_code_local(ir)
        },
        "(= xy $1 (swiz xy vec2 $0)) (= x $1 (swiz z float $0))",
        "(= y $1 (swiz y float (swiz xy vec2 $0))) (= x $1 (swiz z float $0))",
    );
}

#[test]
fn branches_become_conditions() {
    check(
        opt_conditional_discard,
        "(if $5 (then (discard nil)) (else))",
        "(discard $5)",
    );
    check(
        opt_flatten_nested_if_blocks,
        "(if $5 (then (if (e less bool $2 (c float 0x00000000)) (then (= x $3 (c int 1))) (else))) (else))",
        "(if (e logic_and bool $5 (e less bool $2 (c float 0x00000000))) (then (= x $3 (c int 1))) (else))",
    );
}

#[test]
fn loops_with_a_known_count() {
    let mut ir = parse(
        "(= x $2 (swiz x float $0))
         (= x $3 (c int 0))
         (loop
          (if (e gequal bool $3 (c int 3)) (then (break)) (else))
          (= x $2 (e mul float $2 (swiz y float $0)))
          (= x $3 (e add int $3 (c int 1))))
         (= x $1 $2)",
    );
    while do_common_optimization(&mut ir, true, false, Stage::Fragment) {}
    let text = uam_ir::write(&ir, None);
    assert!(!text.contains("(loop"));
    assert_eq!(text.matches("(e mul float").count(), 3);
}
