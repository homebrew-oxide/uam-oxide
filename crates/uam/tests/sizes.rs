// SPDX-License-Identifier: MIT

//! An array can have any size, but only the elements that a shader uses cost something.

use uam::Stage;

fn code(size: u32, main: &str) -> Vec<u8> {
    let source = format!(
        "#version 460
         struct Values {{ float v[{size}]; vec4 w; }};
         layout(location = 0) in float x;
         layout(location = 0) out vec4 color;
         void main() {{ {main} }}"
    )
    .replace("SIZE", &size.to_string());
    let shader = uam::compile(source.as_bytes(), Stage::Fragment);
    shader.unwrap_or_else(|error| panic!("{error}")).code()
}

/// Small arrays give the same code as the original.
fn check(main: &str) {
    let small = code(100, main);
    assert!(code(100_000, main) == small);
    assert!(code(i32::MAX as u32, main) == small);
}

#[test]
fn elements() {
    check("float a[SIZE]; a[0] = x; a[99] = x * x; color = vec4(a[0], a[99], a[5], 1.0);");
}

#[test]
fn copies_of_arrays() {
    check(
        "float a[SIZE], b[SIZE], c[SIZE];
         a[0] = x; a[99] = x * x;
         b = a;
         if (x > 0.5) c = b; else c[99] = 1.0;
         color = vec4(b[0], c[99], c[0], 1.0);",
    );
}

#[test]
fn copies_of_structures() {
    check(
        "Values a, b;
         a.v[3] = x; a.w = vec4(x * x);
         b = a;
         color = b.w + b.v[3];",
    );
}
