// SPDX-License-Identifier: MIT

//! Translates the shaders in `tests/shaders`. Those in `errors/hir` start with the messages that
//! they cause, each line of them behind `//:`.

use std::fs;
use std::path::{Path, PathBuf};

use uam_ast::State;
use uam_types::Stage;

const STAGES: [(&str, Stage); 6] = [
    ("vert", Stage::Vertex),
    ("tesc", Stage::TessCtrl),
    ("tese", Stage::TessEval),
    ("geom", Stage::Geometry),
    ("frag", Stage::Fragment),
    ("comp", Stage::Compute),
];

fn shaders(dir: &str) -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/shaders")
        .join(dir);
    let entries = fs::read_dir(dir).unwrap();
    entries.map(|entry| entry.unwrap().path()).collect()
}

fn parse(path: &Path, source: &str) -> State {
    let extension = path.extension().unwrap().to_str().unwrap();
    let (_, stage) = STAGES.iter().find(|(name, _)| *name == extension).unwrap();
    let state = uam_parse::parse(source.as_bytes(), *stage);
    assert!(!state.error, "{}: {}", path.display(), state.info_log);
    state
}

#[test]
fn valid_shaders() {
    for path in STAGES.iter().flat_map(|(dir, _)| shaders(dir)) {
        let mut state = parse(&path, &fs::read_to_string(&path).unwrap());
        let shader = uam_hir::compile(&mut state);
        assert!(shader.is_some(), "{}: {}", path.display(), state.info_log);
    }
}

#[test]
fn messages() {
    let paths = shaders("errors/hir");
    assert!(paths.len() > 40);
    for path in paths {
        let source = fs::read_to_string(&path).unwrap();
        let expected = source.lines().map_while(|line| line.strip_prefix("//:"));
        let expected: Vec<&str> = expected.map(str::trim).collect();
        let mut state = parse(&path, &source);
        assert!(uam_hir::compile(&mut state).is_none(), "{}", path.display());
        let messages: Vec<&str> = state.info_log.lines().map(str::trim).collect();
        assert_eq!(messages, expected, "{}", path.display());
    }
}
