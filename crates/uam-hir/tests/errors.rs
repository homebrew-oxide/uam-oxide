// SPDX-License-Identifier: MIT

//! The shaders in `tests/shaders/errors/hir` start with the messages that they cause, each line of
//! them behind `//:`.

use std::fs;
use std::path::Path;

use uam_types::Stage;

#[test]
fn messages() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/shaders/errors/hir");
    let mut count = 0;
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let stage = match path.extension().unwrap().to_str().unwrap() {
            "vert" => Stage::Vertex,
            "tesc" => Stage::TessCtrl,
            "tese" => Stage::TessEval,
            "geom" => Stage::Geometry,
            "frag" => Stage::Fragment,
            "comp" => Stage::Compute,
            other => panic!("{other} is not a stage"),
        };
        let source = fs::read_to_string(&path).unwrap();
        let expected = source.lines().map_while(|line| line.strip_prefix("//:"));
        let expected: Vec<&str> = expected.map(str::trim).collect();
        let mut state = uam_parse::parse(source.as_bytes(), stage);
        assert!(!state.error, "{}: {}", path.display(), state.info_log);
        assert!(uam_hir::compile(&mut state).is_none(), "{}", path.display());
        let messages = state.info_log.lines().map(str::trim);
        let messages: Vec<&str> = messages.filter(|line| !line.is_empty()).collect();
        assert_eq!(messages, expected, "{}", path.display());
        count += 1;
    }
    assert!(count > 40);
}
