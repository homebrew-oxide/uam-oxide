// SPDX-License-Identifier: MIT
// Copyright 2008 VMware, Inc.

use uam_types::text::{Error, List, Result, Writer, hex, number, parse};

use crate::Program;

/// Everything that the GLSL compiler gives to the code generator.
#[derive(Clone, Debug, PartialEq)]
pub struct Shader {
    pub program: Program,
    pub params: Params,
}

/// What is needed besides the program.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Params {
    /// The location of each input of a vertex shader, -1 for none. Empty for other shaders.
    pub vertex_locations: Vec<i8>,
    /// The words that the program expects in its constant buffer 1.
    pub constants: Vec<u32>,
    /// The size of the shared variables of a compute shader in bytes.
    pub shared_size: u32,
}

impl Params {
    pub fn write(&self) -> String {
        let mut w = Writer::new(1);
        w.open("shader")
            .atom(format_args!("shared={}", self.shared_size));
        w.line().open("locations");
        for location in &self.vertex_locations {
            w.atom(location);
        }
        w.close().line().open("constants");
        for word in &self.constants {
            w.atom(format_args!("0x{word:08x}"));
        }
        w.close().close();
        w.out.push('\n');
        w.out
    }

    pub fn read(text: &str) -> Result<Self> {
        let list = parse(text)?;
        let atoms = |kind: &str| -> Result<Vec<&str>> {
            list.expect(kind).map(List::atoms).map(Iterator::collect)
        };
        let word = |text| {
            let word = hex(text)?.try_into();
            word.map_err(|_| Error::new(format_args!("{text} has more than 32 bits")))
        };
        let locations = atoms("locations")?.into_iter().map(number);
        let constants = atoms("constants")?.into_iter().map(word);
        Ok(Self {
            vertex_locations: locations.collect::<Result<_>>()?,
            constants: constants.collect::<Result<_>>()?,
            shared_size: list.attr("shared", 0)?,
        })
    }
}
