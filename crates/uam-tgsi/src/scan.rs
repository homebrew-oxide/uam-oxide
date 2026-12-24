// SPDX-License-Identifier: MIT
// Copyright 2008 VMware, Inc.

use uam_types::Stage;

use crate::{File, Opcode, Primitive, Program, Property, Semantic, Token};

/// What the code generator wants to know before it reads a program.
#[doc(alias = "tgsi_shader_info")]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scan {
    file_size: [u32; File::ALL.len()],
    pub num_instructions: usize,
    pub num_immediates: usize,
    /// Whether a fragment shader writes the depth.
    pub writes_z: bool,
    pub uses_kill: bool,
}

impl Scan {
    /// The number of registers in a file, counted up to the highest one with a declaration.
    #[doc(alias = "file_max")]
    pub fn file_size(&self, file: File) -> u32 {
        self.file_size[file as usize]
    }
}

impl Program {
    #[doc(alias = "tgsi_scan_shader")]
    pub fn scan(&self) -> Scan {
        let mut scan = Scan::default();
        for token in &self.tokens {
            match token {
                Token::Declaration(decl) => {
                    let size = &mut scan.file_size[decl.file as usize];
                    *size = (*size).max(u32::from(decl.range.1) + 1);
                    scan.writes_z |= self.stage == Stage::Fragment
                        && decl.file == File::Output
                        && decl.semantic_name() == Semantic::Position;
                }
                Token::Immediate(_) => scan.num_immediates += 1,
                Token::Instruction(i) => {
                    scan.num_instructions += 1;
                    scan.uses_kill |= matches!(i.opcode, Opcode::KillIf | Opcode::Kill);
                }
                // The declarations of a geometry shader do not say how many vertices there are.
                Token::Property(Property::GsInputPrim, primitive) => {
                    let vertices = vertices_per_primitive(*primitive);
                    let size = &mut scan.file_size[File::Input as usize];
                    *size = (*size).max(vertices);
                }
                Token::Property(..) => {}
            }
        }
        scan.file_size[File::Immediate as usize] = scan.num_immediates as u32;
        scan
    }
}

#[doc(alias = "u_vertices_per_prim")]
fn vertices_per_primitive(primitive: u32) -> u32 {
    match Primitive::from_number(primitive) {
        Some(Primitive::Points) => 1,
        Some(Primitive::Lines | Primitive::LineLoop | Primitive::LineStrip) => 2,
        Some(Primitive::LinesAdjacency | Primitive::LineStripAdjacency) => 4,
        Some(Primitive::TrianglesAdjacency | Primitive::TriangleStripAdjacency) => 6,
        _ => 3,
    }
}
