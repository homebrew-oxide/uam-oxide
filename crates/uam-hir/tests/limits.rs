// SPDX-License-Identifier: MIT

//! No depth that the parser allows and no size may crash the translation.

use std::thread;

use uam_types::Stage;

/// Translates `depth` times `open` around `middle` in the main function, on a thread with the
/// stack that the documentation asks for in a debug build.
fn translate(depth: usize, open: &str, middle: &str, close: &str) -> Result<(), String> {
    let source = format!(
        "#version 460\n\
         layout(location = 0) in float x;\n\
         float f(float x) {{ return x; }}\n\
         void main() {{ float a = x; bool b = x > 0.0; int i = int(x); int list[2] = {{ 1, 2 }};\n\
         {}{middle}{};}}\n",
        open.repeat(depth),
        close.repeat(depth),
    );
    let run = move || {
        let mut state = uam_parse::parse(source.as_bytes(), Stage::Fragment);
        if state.error || uam_hir::compile(&mut state).is_none() {
            return Err(state.info_log);
        }
        Ok(())
    };
    let thread = thread::Builder::new().stack_size(64 << 20).spawn(run);
    thread.unwrap().join().unwrap()
}

#[test]
fn deep_expressions() {
    for (depth, open, middle, close) in [
        (9900, "- ", "a", ""),
        (9900, "", "a", "+ a"),
        (9900, "", "1.0", "+ 1.0"),
        (9900, "", "b", "|| (b = true)"),
        (9900, "", "vec4(1.0)", ".xyzw"),
        (3000, "f(", "a", ")"),
        (3000, "sin(", "1.0", ")"),
        (3000, "a = ", "1.0", ""),
        (1900, "list[", "i", "]"),
        (1900, "b ? ", "a", " : a"),
    ] {
        let result = translate(depth, open, middle, close);
        assert_eq!(result, Ok(()), "{open} {close}");
    }
}

#[test]
fn deep_statements() {
    for (open, close) in [
        ("{", "}"),
        ("if (b) ", ""),
        ("if (b) a = 1.0; else ", ""),
        ("for (int j = 0; j < 3; j++) ", ""),
        ("do ", " while (b);"),
        ("switch (i) { case 1: ", "}"),
    ] {
        let result = translate(1200, open, "a = 2.0;", close);
        assert_eq!(result, Ok(()), "{open}");
    }
}

#[test]
fn huge_sizes() {
    let source = "#version 460\n\
        struct Big { vec4 a[0x20000000]; dvec4 b[0x20000000]; };\n\
        layout(xfb_buffer = 0, xfb_offset = 0) out Captured { vec4 c[0x20000000]; vec4 d; };\n\
        out vec4 many[0x7fffffff];\n\
        out Big big;\n\
        uniform Block { mat4 e[0x20000000]; Big f[0x100]; float g; };\n\
        layout(std430) buffer Storage { layout(offset = 0x7ffffff0) vec4 h; float i[0x7fffffff]; float j[]; };\n\
        uniform float k[0x7fffffff][0x7fffffff];\n\
        void main() { gl_Position = vec4(float(c.length() + k[1].length())); }\n";
    let mut state = uam_parse::parse(source.as_bytes(), Stage::Vertex);
    assert!(uam_hir::compile(&mut state).is_some(), "{}", state.info_log);
}

/// Each element is compared alone.
#[test]
fn comparison_of_large_arrays() {
    let compare = |size| {
        let arrays = format!("float c[{size}][2], d[{size}][2]; ");
        translate(1, &arrays, "b = c == d", "")
    };
    assert_eq!(compare("1000"), Ok(()));
    for size in ["20000", "0x7fffffff"] {
        let messages = compare(size).unwrap_err();
        let message = "error: operands of `==' are too large to be compared\n";
        assert!(messages.contains(message), "{messages}");
    }
}
