// SPDX-License-Identifier: MIT

//! Turns the grammars in `grammar/` into tables for `src/lr.rs`.
//!
//! The original has its parsers from Bison. What such a parser says about a syntax error, and when
//! it asks the lexer for the next token, depends on the way Bison builds its tables, so these are
//! built in the same way.

mod grammar;
mod lalr;
mod rust;

use std::path::Path;
use std::{env, fs};

fn main() {
    println!("cargo::rerun-if-changed=build");
    let out = env::var("OUT_DIR").expect("Cargo sets OUT_DIR");
    for name in ["glcpp", "glsl"] {
        let path = format!("grammar/{name}.y");
        println!("cargo::rerun-if-changed={path}");
        let text = fs::read_to_string(&path).expect("the grammar is there");
        let grammar = grammar::parse(&text);
        let tables = lalr::tables(&grammar);
        let code = rust::write(&grammar, &tables);
        fs::write(Path::new(&out).join(format!("{name}.rs")), code).expect("OUT_DIR is writable");
    }
}
