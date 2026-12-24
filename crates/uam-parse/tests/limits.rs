// SPDX-License-Identifier: MIT

//! No text may crash the parser, however long, deep or broken it is.

use std::thread;

use uam_types::Stage;

/// The messages for a shader. Debug builds need more stack to free a deep tree.
fn messages(source: impl Into<Vec<u8>>) -> String {
    let source = source.into();
    let run = move || uam_parse::parse(&source, Stage::Fragment).info_log;
    let thread = thread::Builder::new().stack_size(16 << 20).spawn(run);
    thread.unwrap().join().unwrap()
}

fn nested(before: &str, open: &str, middle: &str, close: &str, after: &str) -> String {
    let (open, close) = (open.repeat(20_000), close.repeat(20_000));
    format!("#version 460\n{before}{open}{middle}{close}{after}")
}

#[test]
fn deep_expressions() {
    for (open, middle, close) in [
        ("(", "1", ")"),
        ("-", "1", ""),
        ("1 + (", "1", ")"),
        ("", "1", " + 1"),
        ("a ? 1 : ", "1", ""),
        ("a ? ", "1", " : 1"),
        ("a = ", "1", ""),
        ("a[", "1", "]"),
        ("f(", "1", ")"),
        ("", "a", ".x"),
        ("", "a", "[0]"),
        ("", "a", "++"),
        ("{", "1", "}"),
    ] {
        let source = nested("int a = ", open, middle, close, ";\n");
        let messages = messages(source);
        assert!(
            messages.contains("memory exhausted"),
            "{open}{middle}{close}: {messages}"
        );
    }
}

#[test]
fn deep_statements() {
    for (open, middle, close) in [
        ("{", "", "}"),
        ("if (true) ", ";", ""),
        ("if (true) ; else ", ";", ""),
        ("while (true) ", ";", ""),
        ("for (;;) ", ";", ""),
        ("do ", ";", " while (true);"),
        ("switch (1) { case 1: ", ";", "}"),
    ] {
        let source = nested("void main() {", open, middle, close, "}\n");
        let messages = messages(source);
        assert!(
            messages.contains("memory exhausted"),
            "{open}{middle}{close}: {messages}"
        );
    }
}

#[test]
fn long_lists() {
    let many = "#extension GL_ARB_gpu_shader5 : enable\n".repeat(11_000);
    assert_eq!(messages(format!("#version 460\n{many}int a;")), "");
    let many = "int a() { return 1; }\n".repeat(11_000);
    assert_eq!(messages(format!("#version 460\n{many}")), "");
    let many = "a = 1;".repeat(11_000);
    assert_eq!(
        messages(format!("#version 460\nvoid main() {{ int a; {many} }}")),
        ""
    );
    let many = "1, ".repeat(11_000);
    assert_eq!(
        messages(format!("#version 460\nint a[] = {{ {many} 1 }};")),
        ""
    );
}

#[test]
fn deep_directives() {
    let conditions = nested("", "#if 1\n", "int a;\n", "#endif\n", "");
    assert_eq!(messages(conditions), "");
    let parentheses = nested("#if ", "(", "1", ")", "\n#endif\n");
    assert!(messages(parentheses).contains("memory exhausted"));
    let signs = nested("#if ", "- ", "1", "", "\n#endif\n");
    assert!(messages(signs).contains("memory exhausted"));
}

#[test]
fn growing_macros() {
    let mut source = String::from("#version 460\n#define A0(x) x x x x\n");
    for level in 1..40 {
        let before = level - 1;
        source +=
            &format!("#define A{level}(x) A{before}(x) A{before}(x) A{before}(A{before}(x))\n");
    }
    source += "int a = A39(1);\n";
    assert!(messages(source).contains("the macros make the shader too large"));

    let calls = nested("#define F(x) x\nint a = ", "F(", "1", ")", ";\n");
    assert!(messages(calls).contains("the macros make the shader too large"));

    let mut source = String::from("#version 460\n#define F(x) x\n#define A0 1\n");
    for level in 1..5_000 {
        source += &format!("#define A{level} F(A{})\n", level - 1);
    }
    source += "int a = A4999;\n";
    assert!(messages(source).contains("calls of macros are nested too deep"));
}

#[test]
fn any_bytes() {
    let parts: [&[u8]; 24] = [
        b"#",
        b"define ",
        b"A",
        b"(",
        b")",
        b",",
        b"##",
        b"\n",
        b"\\\n",
        b"\r",
        b"/*",
        b"*/",
        b"//",
        b"\"",
        b"\xff\xfe",
        b"\xc3\xa9",
        b"0x",
        b"1e",
        b"9999999999999",
        b"#if ",
        b"#version ",
        b"layout(",
        b"{",
        b"}",
    ];
    let mut random = 1_u32;
    let mut next = || {
        random ^= random << 13;
        random ^= random >> 17;
        random ^= random << 5;
        random as usize
    };
    for _ in 0..2_000 {
        let mut source = Vec::new();
        for _ in 0..next() % 40 {
            if next() % 4 == 0 {
                source.push(next() as u8);
            } else {
                source.extend(parts[next() % parts.len()]);
            }
        }
        uam_parse::parse(&source, Stage::Vertex);
    }
}
