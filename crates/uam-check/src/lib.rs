// SPDX-License-Identifier: MIT

//! Compares one part of the compiler with the original.
//!
//! A build of the original with print statements between its parts writes a directory for each
//! shader. The files in it are `NNN-<name>.txt`, one for each state of the data. A part reads the
//! file in front of it, runs, writes its result in the same form and compares it with the file
//! behind it, so it can be checked while the parts around it do not exist yet.

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{env, fs, thread};

use uam_types::Stage;
use uam_types::types::release_types;

/// Shaders with deep nesting need more than the usual stack.
const STACK: usize = 256 << 20;

/// What the original printed for one shader.
pub struct Dump {
    pub stage: Stage,
    pub dir: PathBuf,
    files: BTreeMap<String, PathBuf>,
}

impl Dump {
    fn open(dir: &Path) -> Option<Self> {
        let stage = match dir.parent()?.file_name()?.to_str()? {
            "vert" => Stage::Vertex,
            "tesc" => Stage::TessCtrl,
            "tese" => Stage::TessEval,
            "geom" => Stage::Geometry,
            "frag" => Stage::Fragment,
            "comp" => Stage::Compute,
            _ => return None,
        };
        let mut files = BTreeMap::new();
        for entry in fs::read_dir(dir).ok()?.flatten() {
            let file = entry.file_name().into_string().ok()?;
            let name = file.strip_suffix(".txt").unwrap_or(&file);
            let name = match name.split_once('-') {
                Some((number, name)) if number.bytes().all(|b| b.is_ascii_digit()) => name,
                _ => name,
            };
            files.insert(name.to_owned(), entry.path());
        }
        files.contains_key("source.glsl").then_some(Self {
            stage,
            dir: dir.to_owned(),
            files,
        })
    }

    /// Whether the original came far enough to print this.
    pub fn has(&self, name: &str) -> bool {
        self.files.contains_key(name)
    }

    /// The names of all files.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    /// The content of a file: `source.glsl`, `ast`, `tgsi`, `out.dksh` and so on.
    pub fn bytes(&self, name: &str) -> Result<Vec<u8>, String> {
        let path = self.files.get(name).ok_or(format!("no {name}"))?;
        fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn text(&self, name: &str) -> Result<String, String> {
        String::from_utf8(self.bytes(name)?).map_err(|_| format!("{name} is not UTF-8"))
    }

    /// Compares a text with the one of the original and tells the first line that differs.
    pub fn compare(&self, name: &str, ours: &str) -> Result<(), String> {
        let theirs = self.text(name)?;
        if ours == theirs {
            return Ok(());
        }
        let out = env::temp_dir().join("uam-check");
        let saved = out.join(format!(
            "{}-{}-{name}.txt",
            self.dir
                .parent()
                .and_then(Path::file_name)
                .unwrap_or_default()
                .display(),
            self.dir.file_name().unwrap_or_default().display()
        ));
        let _ = fs::create_dir_all(&out);
        let _ = fs::write(&saved, ours);
        let line = ours
            .lines()
            .zip(theirs.lines())
            .take_while(|(a, b)| a == b)
            .count();
        let show = |text: &str| {
            let line = text.lines().nth(line).unwrap_or("<end>");
            line.trim_start().chars().take(300).collect::<String>()
        };
        Err(format!(
            "{name} differs in line {}\n    original: {}\n    ours:     {}\n    diff {} {}",
            line + 1,
            show(&theirs),
            show(ours),
            self.files[name].display(),
            saved.display()
        ))
    }
}

/// Runs `check` for each shader below the directories of the command line and prints what
/// differs. `check` returns `false` if there is nothing to compare for a shader.
///
/// Options: `-k TEXT` takes only shaders with this text in the path, `-q` prints only the totals.
pub fn main(check: impl Fn(&Dump) -> Result<bool, String> + Sync) -> ExitCode {
    let mut quiet = false;
    let mut filter = String::new();
    let mut dumps = Vec::new();
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-q" => quiet = true,
            "-k" => filter = args.next().unwrap_or_default(),
            _ => find(Path::new(&arg), &mut dumps),
        }
    }
    dumps.retain(|d| d.dir.to_string_lossy().contains(&filter));
    if dumps.is_empty() {
        eprintln!("usage: [-q] [-k text] <directory with dumps>...");
        return ExitCode::from(2);
    }
    let next = AtomicUsize::new(0);
    let totals = Mutex::new([0usize; 3]);
    let work = || {
        while let Some(dump) = dumps.get(next.fetch_add(1, Ordering::Relaxed)) {
            release_types();
            let result = catch_unwind(AssertUnwindSafe(|| check(dump)))
                .unwrap_or_else(|_| Err("panic".to_owned()));
            let mut totals = totals.lock().unwrap_or_else(|e| e.into_inner());
            match result {
                Ok(true) => totals[0] += 1,
                Ok(false) => totals[2] += 1,
                Err(message) => {
                    totals[1] += 1;
                    if !quiet {
                        println!("{}: {message}", dump.dir.display());
                    }
                }
            }
        }
    };
    thread::scope(|scope| {
        for _ in 0..2 {
            // A thread that does not start leaves its work to the other one.
            let _ = thread::Builder::new()
                .stack_size(STACK)
                .spawn_scoped(scope, work);
        }
    });
    let [same, different, skipped] = totals.into_inner().unwrap_or_else(|e| e.into_inner());
    println!("{same} same, {different} different, {skipped} skipped");
    if different == 0 && same > 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn find(dir: &Path, dumps: &mut Vec<Dump>) {
    if let Some(dump) = Dump::open(dir) {
        dumps.push(dump);
        return;
    }
    let mut dirs: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    for dir in dirs {
        find(&dir, dumps);
    }
}
