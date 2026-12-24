// SPDX-License-Identifier: Zlib

//! Compiles the shaders in `tests/shaders` and compares the results with those of the original in
//! `tests/expected.txt`. Each line of it is a shader and the hashes of the messages, and of the
//! DKSH file, the code and the TGSI text if there are any.
//!
//! Constants that need the math library of the system, such as `sin(1.0)`, can have another last
//! bit elsewhere, as in the original. The file is from macOS on ARM.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::{fs, thread};

use uam::Stage;

const STAGES: [(&str, Stage); 6] = [
    ("vert", Stage::Vertex),
    ("tesc", Stage::TessCtrl),
    ("tese", Stage::TessEval),
    ("geom", Stage::Geometry),
    ("frag", Stage::Fragment),
    ("comp", Stage::Compute),
];

fn tests() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests")
}

fn files(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(&path, found);
        } else {
            found.push(path);
        }
    }
}

/// 64-bit FNV-1a.
fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    })
}

fn compile(path: &Path) -> (String, String) {
    let extension = path.extension().unwrap().to_str().unwrap();
    let (_, stage) = STAGES.iter().find(|(name, _)| *name == extension).unwrap();
    let source = fs::read(path).unwrap();
    let (messages, files) = match uam::compile(&source, *stage) {
        Ok(shader) => (
            shader.warnings().to_owned(),
            vec![shader.dksh(), shader.code(), shader.tgsi().into_bytes()],
        ),
        Err(error) => (error.to_string(), Vec::new()),
    };
    let mut hashes = format!("{:016x}", hash(messages.as_bytes()));
    for file in files {
        write!(hashes, " {:016x}", hash(&file)).unwrap();
    }
    (hashes, messages)
}

#[test]
fn same_as_the_original() {
    let expected = fs::read_to_string(tests().join("expected.txt")).unwrap();
    let mut expected: BTreeMap<&str, &str> = expected
        .lines()
        .map(|line| line.split_once(' ').unwrap())
        .collect();
    let dir = tests().join("shaders");
    let mut paths = Vec::new();
    files(&dir, &mut paths);
    paths.sort();
    let results: Vec<_> = thread::scope(|scope| {
        let chunks = paths.chunks(paths.len().div_ceil(4));
        let work = |paths: &[PathBuf]| paths.iter().map(|path| compile(path)).collect::<Vec<_>>();
        let threads: Vec<_> = chunks.map(|c| scope.spawn(move || work(c))).collect();
        let results = threads.into_iter().flat_map(|t| t.join().unwrap());
        results.collect()
    });
    let mut wrong = String::new();
    for (path, (hashes, messages)) in paths.iter().zip(results) {
        let name = path.strip_prefix(&dir).unwrap().to_str().unwrap();
        let name = name.replace('\\', "/");
        if expected.remove(&*name) != Some(&hashes) {
            writeln!(wrong, "{name} {hashes}\n{messages}").unwrap();
        }
    }
    assert!(wrong.is_empty(), "not as expected:\n{wrong}");
    assert!(expected.is_empty(), "no shaders for {expected:?}");
}

#[test]
fn deeply_nested_loops_end() {
    let mut source =
        "#version 460\nout vec4 o;\nlayout(binding = 0) uniform U { int n; };\nvoid main() {\n"
            .to_owned();
    source += "o = vec4(0.0);\n";
    source += &"for (int i = 0; i < n; i++) {".repeat(100);
    source += "o.x += 1.0;";
    source += &"}".repeat(101);
    let shader = uam::compile(source.as_bytes(), Stage::Fragment).unwrap();
    assert!(!shader.code().is_empty());
}
