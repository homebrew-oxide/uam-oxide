// SPDX-License-Identifier: MIT

//! Compares one part of the compiler with the original.
//!
//! A build of the original with print statements between its parts writes a directory for each
//! shader. The files in it are `NNN-<name>.txt`, one for each state of the data. A part reads the
//! file in front of it, runs, writes its result in the same form and compares it with the file
//! behind it, so it can be checked while the parts around it do not exist yet.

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
    /// All files in the order in which they were written.
    pub files: Vec<File>,
}

/// One state of the data, or a result of the original program.
pub struct File {
    /// The name without number and `.txt`: `source.glsl`, `ast`, `tgsi`, `out.dksh` and so on. The
    /// states behind each pass have the name of the pass, so there can be several with one name.
    pub name: String,
    pub path: PathBuf,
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
        let mut paths: Vec<_> = fs::read_dir(dir)
            .ok()?
            .flatten()
            .map(|e| e.path())
            .collect();
        // The numbers have the same length.
        paths.sort();
        let files = paths.into_iter().filter_map(File::new).collect();
        let dump = Self {
            stage,
            dir: dir.to_owned(),
            files,
        };
        dump.has("source.glsl").then_some(dump)
    }

    fn file(&self, name: &str) -> Option<&File> {
        self.files.iter().find(|file| file.name == name)
    }

    /// Whether the original came far enough to print this.
    pub fn has(&self, name: &str) -> bool {
        self.file(name).is_some()
    }

    pub fn bytes(&self, name: &str) -> Result<Vec<u8>, String> {
        self.file(name).ok_or(format!("no {name}"))?.bytes()
    }

    pub fn text(&self, name: &str) -> Result<String, String> {
        self.file(name).ok_or(format!("no {name}"))?.text()
    }

    /// Compares a text with the one of the original and tells the first line that differs.
    pub fn compare(&self, name: &str, ours: &str) -> Result<(), String> {
        self.file(name).ok_or(format!("no {name}"))?.compare(ours)
    }

    /// Like [`File::compare_without`] for the file with this name.
    pub fn compare_without(&self, name: &str, ours: &str, ignored: &[&str]) -> Result<(), String> {
        let file = self.file(name).ok_or(format!("no {name}"))?;
        file.compare_without(ours, ignored)
    }
}

impl File {
    fn new(path: PathBuf) -> Option<Self> {
        let file = path.file_name()?.to_str()?;
        let name = file.strip_suffix(".txt").unwrap_or(file);
        let name = match name.split_once('-') {
            Some((number, name)) if number.bytes().all(|b| b.is_ascii_digit()) => name,
            _ => name,
        };
        Some(Self {
            name: name.to_owned(),
            path,
        })
    }

    pub fn bytes(&self) -> Result<Vec<u8>, String> {
        fs::read(&self.path).map_err(|e| format!("{}: {e}", self.path.display()))
    }

    pub fn text(&self) -> Result<String, String> {
        String::from_utf8(self.bytes()?).map_err(|_| format!("{} is not UTF-8", self.name))
    }

    /// Compares a text with this one and tells the first line that differs.
    pub fn compare(&self, ours: &str) -> Result<(), String> {
        self.compare_texts(&self.text()?, ours)
    }

    /// Like [`compare`](Self::compare), but without the attributes `ignored`, for those that the
    /// original does not always set.
    pub fn compare_without(&self, ours: &str, ignored: &[&str]) -> Result<(), String> {
        let clean = |text: &str| {
            let words = text.split_inclusive(' ').filter(|word| {
                let name = word.split_once('=').map(|(name, _)| name);
                name.is_none_or(|name| !ignored.contains(&name))
            });
            words.collect::<String>()
        };
        self.compare_texts(&clean(&self.text()?), &clean(ours))
    }

    fn compare_texts(&self, theirs: &str, ours: &str) -> Result<(), String> {
        if ours == theirs {
            return Ok(());
        }
        let out = env::temp_dir().join("uam-check");
        let mut parts: Vec<_> = self
            .path
            .iter()
            .rev()
            .take(3)
            .map(|part| part.display())
            .collect();
        parts.reverse();
        let parts: Vec<_> = parts.iter().map(ToString::to_string).collect();
        let saved = out.join(parts.join("-"));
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
            "{} differs in line {}\n    original: {}\n    ours:     {}\n    diff {} {}",
            self.name,
            line + 1,
            show(theirs),
            show(ours),
            self.path.display(),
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
