// SPDX-License-Identifier: Zlib
// Copyright (C) 2018-2020 fincs

use uam_nv50::ProgInfo;
use uam_tgsi::Primitive;
use uam_types::Stage;

use crate::header;

const MAGIC: u32 = u32::from_le_bytes(*b"DKSH");
const HEADER_SIZE: u32 = 24;
const PROGRAM_HEADER_SIZE: usize = 64;
/// The number of threads that share one piece of scratch memory.
const THREADS_PER_WARP: u32 = 32;
/// The size of the stack for control flow in a compute shader.
const COMPUTE_CALL_STACK: u32 = 0x800;

/// The code of a graphics shader starts here. The GPU wants it at a multiple of 128 bytes, and the
/// shader program header right in front of it.
const CODE_OFFSET: usize = 0x80;
const PADDING: &[u8] = b"lol nvidia why did you make us waste space here";

const NOP: u64 = 0x50b0_0000_0007_0f00;
/// A jump to itself, as the first and as a later instruction of a group.
const BRANCH_TO_SELF: [u64; 2] = [0xe240_0fff_ff07_000f, 0xe240_0fff_ff87_000f];

/// Puts an endless loop behind the code and fills it up, so that its size is a multiple of 64
/// bytes. Each group has one word for the scheduling and three instructions.
#[doc(alias = "RetrieveAndPadCode")]
pub fn pad_code(code: &mut Vec<u64>) {
    let mut has_branch = false;
    loop {
        let position = code.len() % 4;
        if position == 0 {
            code.push(0);
            continue;
        }
        let (instruction, schedule) = if has_branch {
            (NOP, 0x7e0)
        } else {
            (BRANCH_TO_SELF[usize::from(position != 1)], 0x7ff)
        };
        has_branch = true;
        code.push(instruction);
        let group = code.len() - 1 - position;
        let shift = 21 * (position - 1);
        code[group] = code[group] & !(0x1f_ffff << shift) | schedule << shift;
        if code.len().is_multiple_of(8) {
            return;
        }
    }
}

/// Builds the file that deko3d loads. `code` is padded with [`pad_code`], `constants` is what the
/// program expects in its constant buffer 1.
#[doc(alias = "OutputDksh")]
pub fn dksh(info: &ProgInfo, code: &[u64], constants: &[u32]) -> Vec<u8> {
    let is_compute = info.stage == Stage::Compute;
    let local_memory = info.bin.tls_space.next_multiple_of(16);

    let mut section = Vec::new();
    if !is_compute {
        let header = header::shader_program_header(info, local_memory);
        section.extend(PADDING);
        section.resize(CODE_OFFSET - header.len(), 0);
        section.extend(header);
    }
    section.extend(code.iter().flat_map(|word| word.to_le_bytes()));
    pad(&mut section);
    let constants_offset = section.len() as u32;
    section.extend(constants.iter().flat_map(|word| word.to_le_bytes()));
    pad(&mut section);

    let control_size = (HEADER_SIZE + PROGRAM_HEADER_SIZE as u32).next_multiple_of(256);
    let mut file = Vec::with_capacity(control_size as usize + section.len());
    for word in [
        MAGIC,
        HEADER_SIZE,
        control_size,
        section.len() as u32,
        HEADER_SIZE,
        1,
    ] {
        put(&mut file, word);
    }

    let call_stack = if is_compute { COMPUTE_CALL_STACK } else { 0 };
    let entry = if is_compute {
        0
    } else {
        CODE_OFFSET - header::SIZE
    };
    let start = file.len();
    put(&mut file, info.stage.pipe_number());
    put(&mut file, entry as u32);
    put(&mut file, (i32::from(info.bin.max_gpr) + 1).max(4) as u32);
    put(
        &mut file,
        if constants.is_empty() {
            0
        } else {
            constants_offset
        },
    );
    put(&mut file, 4 * constants.len() as u32);
    put(&mut file, local_memory * THREADS_PER_WARP + call_stack);
    stage_header(&mut file, info, local_memory);
    file.resize(start + PROGRAM_HEADER_SIZE, 0);
    pad(&mut file);
    file.extend(section);
    file
}

/// The part of the program header that is different for each stage.
fn stage_header(file: &mut Vec<u8>, info: &ProgInfo, local_memory: u32) {
    match info.stage {
        Stage::Vertex | Stage::TessCtrl => {}
        Stage::Fragment => {
            let prop = &info.fragment;
            file.extend([
                0,
                prop.early_frag_tests.into(),
                prop.post_depth_coverage.into(),
                prop.persample_invocation.into(),
            ]);
            file.extend([0; 16]);
            let blending = if !prop.writes_depth && prop.num_colour_results >= 3 {
                0x2080_6080
            } else {
                0x087f_6080
            };
            put(file, blending);
            let zcull = if prop.has_zcull_test_mask {
                prop.zcull_test_mask as u16
            } else if prop.writes_depth {
                0x11
            } else {
                0
            };
            file.extend(zcull.to_le_bytes());
        }
        Stage::Geometry => file.push(info.io.layer_viewport_relative.into()),
        Stage::TessEval => put(file, tessellation_mode(info)),
        Stage::Compute => {
            for size in info.compute.num_threads {
                put(file, size.into());
            }
            put(file, info.bin.smem_size.next_multiple_of(256));
            put(file, local_memory);
            put(file, 0);
            put(file, COMPUTE_CALL_STACK);
            put(file, info.num_barriers.into());
        }
    }
}

/// The value of the register `NVC0_3D_TESS_MODE`.
fn tessellation_mode(info: &ProgInfo) -> u32 {
    let is_lines = info.tess.domain == Some(Primitive::Lines);
    let primitive = match info.tess.domain {
        Some(Primitive::Lines) => 0,
        Some(Primitive::Triangles) => 1,
        _ => 2,
    };
    // The numbers of `pipe_tess_spacing`.
    let spacing = match info.tess.partitioning {
        0 => 1,
        1 => 2,
        _ => 0,
    };
    let output = if info.tess.output_prim == Some(Primitive::Points) {
        0
    } else if is_lines {
        1
    } else if info.tess.winding == 0 {
        2
    } else {
        3
    };
    primitive | spacing << 4 | output << 8
}

fn put(bytes: &mut Vec<u8>, word: u32) {
    bytes.extend(word.to_le_bytes());
}

fn pad(bytes: &mut Vec<u8>) {
    bytes.resize(bytes.len().next_multiple_of(256), 0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_ends_with_a_loop() {
        let mut code = vec![u64::MAX, 1];
        pad_code(&mut code);
        assert_eq!(code.len(), 8);
        assert_eq!(code[1..4], [1, BRANCH_TO_SELF[1], NOP]);
        assert_eq!(code[0] >> 42 & 0x1f_ffff, 0x7e0);
        assert_eq!(code[0] >> 21 & 0x1f_ffff, 0x7ff);
        assert_eq!(code[0] & 0x1f_ffff, 0x1f_ffff);
        assert_eq!(code[4], 0x7e0 | 0x7e0 << 21 | 0x7e0 << 42);
        assert_eq!(code[5..], [NOP; 3]);

        let mut code = vec![2; 8];
        pad_code(&mut code);
        assert_eq!((code.len(), code[9]), (16, BRANCH_TO_SELF[0]));
    }

    #[test]
    fn constants_are_behind_the_code() {
        let mut info = ProgInfo::new(Stage::Vertex, 3);
        info.bin.max_gpr = 6;
        info.bin.tls_space = 20;
        let file = dksh(&info, &[NOP; 24], &[0x1234_5678]);
        assert_eq!(file.len(), 256 + 512 + 256);
        let word = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap());
        // Size of the code, entry, registers, place and size of the constants, scratch memory.
        assert_eq!(
            [12, 28, 32, 36, 40, 44].map(word),
            [768, 48, 7, 512, 4, 1024]
        );
        assert_eq!(word(256 + 128), NOP as u32);
        assert_eq!(word(256 + 512), 0x1234_5678);
    }
}
