// SPDX-License-Identifier: Zlib
// Copyright (C) 2018-2020 fincs

use std::path::Path;
use std::process::ExitCode;
use std::{env, fs};

use uam::Stage;

const STAGES: [(&str, Stage); 6] = [
    ("vert", Stage::Vertex),
    ("tess_ctrl", Stage::TessCtrl),
    ("tess_eval", Stage::TessEval),
    ("geom", Stage::Geometry),
    ("frag", Stage::Fragment),
    ("comp", Stage::Compute),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Flag {
    Out,
    Raw,
    Tgsi,
    Stage,
    Help,
    Version,
}

const FLAGS: [(char, &str, Flag); 6] = [
    ('o', "out", Flag::Out),
    ('r', "raw", Flag::Raw),
    ('t', "tgsi", Flag::Tgsi),
    ('s', "stage", Flag::Stage),
    ('?', "help", Flag::Help),
    ('v', "version", Flag::Version),
];

impl Flag {
    fn has_value(self) -> bool {
        !matches!(self, Self::Help | Self::Version)
    }
}

#[derive(Default)]
struct Options {
    out: Option<String>,
    raw: Option<String>,
    tgsi: Option<String>,
    stage: Option<String>,
    files: Vec<String>,
}

/// What the arguments ask for.
enum Command {
    Compile(Options),
    Help,
    Version,
}

/// Reads arguments like `getopt_long`: options can stand behind the file, and long options can be
/// shortened.
fn parse(args: impl IntoIterator<Item = String>) -> Result<Command, String> {
    let mut args = args.into_iter();
    let mut options = Options::default();
    while let Some(arg) = args.next() {
        if arg == "--" {
            options.files.extend(args);
            break;
        }
        if let Some(long) = arg.strip_prefix("--") {
            let (name, mut value) = match long.split_once('=') {
                Some((name, value)) => (name, Some(value.to_owned())),
                None => (long, None),
            };
            let mut matching = FLAGS.iter().filter(|flag| flag.1.starts_with(name));
            let flag = match (matching.next(), matching.next()) {
                (Some(&(.., flag)), None) => flag,
                (None, _) => return Err(format!("unrecognized option `--{name}'")),
                _ => return Err(format!("option `--{name}' is ambiguous")),
            };
            if flag.has_value() {
                value = value.or_else(|| args.next());
                if value.is_none() {
                    return Err(format!("option `--{name}' requires an argument"));
                }
            } else if value.is_some() {
                return Err(format!("option `--{name}' doesn't allow an argument"));
            }
            if let Some(command) = options.set(flag, value) {
                return Ok(command);
            }
        } else if let Some(letters) = arg.strip_prefix('-').filter(|l| !l.is_empty()) {
            let mut letters = letters.chars();
            while let Some(letter) = letters.next() {
                let Some(&(.., flag)) = FLAGS.iter().find(|flag| flag.0 == letter) else {
                    return Err(format!("invalid option -- {letter}"));
                };
                let mut value = None;
                if flag.has_value() {
                    let rest: String = letters.by_ref().collect();
                    value = if rest.is_empty() {
                        args.next()
                    } else {
                        Some(rest)
                    };
                    if value.is_none() {
                        return Err(format!("option requires an argument -- {letter}"));
                    }
                }
                if let Some(command) = options.set(flag, value) {
                    return Ok(command);
                }
            }
        } else {
            options.files.push(arg);
        }
    }
    Ok(Command::Compile(options))
}

impl Options {
    /// Gives a command back if the option decides alone what happens.
    fn set(&mut self, flag: Flag, value: Option<String>) -> Option<Command> {
        match flag {
            Flag::Out => self.out = value,
            Flag::Raw => self.raw = value,
            Flag::Tgsi => self.tgsi = value,
            Flag::Stage => self.stage = value,
            Flag::Help => return Some(Command::Help),
            Flag::Version => return Some(Command::Version),
        }
        None
    }
}

fn usage(program: &str) {
    eprint!(
        "Usage: {program} [options] file\n\
         Options:\n\
         \x20 -o, --out=<file>   Specifies the output deko3d shader module file (.dksh)\n\
         \x20 -r, --raw=<file>   Specifies the file to which output raw Maxwell bytecode\n\
         \x20 -t, --tgsi=<file>  Specifies the file to which output intermediary TGSI code\n\
         \x20 -s, --stage=<name> Specifies the pipeline stage of the shader\n\
         \x20                    (vert, tess_ctrl, tess_eval, geom, frag, comp)\n\
         \x20 -v, --version      Displays version information\n"
    );
}

fn compile(options: &Options, file: &str) -> Result<(), String> {
    let stage = options.stage.as_deref();
    let stage = stage.ok_or("Missing pipeline stage argument (--stage)\n")?;
    if options.out.is_none() && options.raw.is_none() && options.tgsi.is_none() {
        return Err("No output file specified\n".to_owned());
    }
    let &(_, stage) = STAGES
        .iter()
        .find(|(name, _)| *name == stage)
        .ok_or_else(|| format!("Unrecognized pipeline stage: `{stage}'\n"))?;
    let source = fs::read(file).map_err(|_| format!("Could not open input file: {file}\n"))?;

    let shader = uam::compile(&source, stage).map_err(|e| e.to_string())?;
    eprint!("{}", shader.warnings());
    let write = |path: &Option<String>, bytes: &dyn Fn() -> Vec<u8>| match path {
        Some(path) => fs::write(path, bytes())
            .map_err(|e| format!("Could not write output file: {path}: {e}\n")),
        None => Ok(()),
    };
    write(&options.out, &|| shader.dksh())?;
    write(&options.raw, &|| shader.code())?;
    write(&options.tgsi, &|| shader.tgsi().into_bytes())
}

fn main() -> ExitCode {
    let mut args = env::args_os().map(|arg| arg.to_string_lossy().into_owned());
    let program = args.next().unwrap_or_else(|| "uam".to_owned());
    match parse(args) {
        Ok(Command::Compile(options)) => {
            let [file] = &options.files[..] else {
                usage(&program);
                return ExitCode::FAILURE;
            };
            match compile(&options, file) {
                Ok(()) => ExitCode::SUCCESS,
                Err(messages) => {
                    eprint!("{messages}");
                    ExitCode::FAILURE
                }
            }
        }
        Ok(Command::Version) => {
            println!("uam 1.1.0 - uam-oxide {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Ok(Command::Help) => {
            usage(&program);
            ExitCode::SUCCESS
        }
        // The original also gives back success here.
        Err(message) => {
            let name = Path::new(&program).file_name().unwrap_or_default();
            eprintln!("{}: {message}", name.display());
            usage(&program);
            ExitCode::SUCCESS
        }
    }
}
