// SPDX-License-Identifier: MIT

//! The shaders in `tests/shaders/errors/parse` start with the messages that they cause, each line
//! of them behind `//:`.

use std::fs;
use std::path::Path;

use uam_types::Stage;

#[test]
fn messages() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/shaders/errors/parse");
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
        let expected: Vec<&str> = expected.map(|line| line.trim_start()).collect();
        let state = uam_parse::parse(source.as_bytes(), stage);
        let messages: Vec<&str> = state.info_log.lines().map(str::trim).collect();
        assert_eq!(messages, expected, "{}", path.display());
        assert!(state.error, "{}", path.display());
        count += 1;
    }
    assert!(count > 100);
}
