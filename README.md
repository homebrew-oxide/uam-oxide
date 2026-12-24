# uam-oxide

[![Sponsor](https://img.shields.io/badge/Sponsor-DevYukine-EA4AAA?logo=githubsponsors&logoColor=white)](https://github.com/sponsors/DevYukine)

uam-oxide compiles GLSL shaders for the GPU of the Nintendo Switch, for homebrew that draws with [deko3d](https://github.com/devkitPro/deko3d). It is a Rust rewrite of [uam](https://github.com/devkitPro/uam) and not a binding to it.

[Features](#supported-features) · [Install](#install) · [Quick start](#quick-start) · [Library](#use-it-from-a-build-script) · [Differences](#differences-from-uam)

## Supported features

| Area | What is there |
|---|---|
| Language | GLSL 1.10 to 4.60 and GLSL ES 1.00 to 3.20, with the extensions of uam 1.1.0 |
| Stages | Vertex, tessellation control and evaluation, geometry, fragment, compute |
| Output | DKSH files for deko3d, raw Maxwell code, TGSI text |
| Program | `uam` with the options, messages and exit codes of the original |
| Library | The `uam` crate, without `unsafe` code or dependencies outside of this repository |

## Install

You need [rustup](https://rustup.rs/). It reads `rust-toolchain.toml` and installs the nightly toolchain that the project names.

```sh
# Install the program into ~/.cargo/bin
cargo install --locked --path crates/uam
```

If devkitPro is installed, put `~/.cargo/bin` before `$DEVKITPRO/tools/bin` in `PATH`.

## Quick start

Save this as `triangle.vert`:

```glsl
#version 460

layout(location = 0) in vec3 position;
layout(location = 1) in vec4 color;
layout(location = 0) out vec4 out_color;

void main() {
    gl_Position = vec4(position, 1.0);
    out_color = color;
}
```

```sh
# Compile it to a file that deko3d loads
uam -s vert -o triangle.dksh triangle.vert
```

deko3d finds inputs and resources by number, not by name:

- Give uniform and storage blocks a `layout(binding = N)`. Without it, compiling fails.
- Give samplers and images a `binding` too, and inputs and outputs a `location`.
- Put other uniforms into a block. A `uniform vec4 color;` outside of one is an error.

## Options

| Option | Use it to |
|---|---|
| `-s`, `--stage=<name>` | Name the stage: `vert`, `tess_ctrl`, `tess_eval`, `geom`, `frag` or `comp` |
| `-o`, `--out=<file>` | Write the DKSH file |
| `-r`, `--raw=<file>` | Write only the Maxwell code |
| `-t`, `--tgsi=<file>` | Write the TGSI text, the form between GLSL and machine code |
| `-v`, `--version` | Show the version |

## Use it from a build script

A program can compile its shaders while Cargo builds it, without a separate tool. With the repository next to your project, add this to `Cargo.toml`:

```toml
[build-dependencies]
uam = { path = "../uam-oxide/crates/uam" }
```

This `build.rs` compiles the shader:

```rust
use std::{env, fs};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo::rerun-if-changed=triangle.vert");
    let shader = uam::compile(&fs::read("triangle.vert")?, uam::Stage::Vertex)?;
    print!("{}", shader.warnings());
    fs::write(format!("{}/triangle.dksh", env::var("OUT_DIR")?), shader.dksh())?;
    Ok(())
}
```

Include the result with `include_bytes!(concat!(env!("OUT_DIR"), "/triangle.dksh"))`.

## Differences from uam

The files, messages and exit codes match those of uam 1.1.0 byte for byte, with these exceptions:

| Case | Difference |
|---|---|
| An output file cannot be written | An error message and exit code 1. The original ends with exit code 0 |
| `--version` | Also names the version of uam-oxide |
| Shaders that crash the original | They compile, or end with an error message. An example is an array of storage blocks with a dynamic index if none has binding 0 |
| `min`, `max` and `clamp` of 64-bit integers with constants | The code is right. The original can lose a bound, so that `clamp(x, 3L, 5L)` always gives 5 |
| Arrays with a dynamic index and more than about 32,768 elements | An error message. The original compiles them to wrong code |
| Shaders that become very large, by calls of functions, unrolled loops or copies of arrays | An error message before the memory is full. The original can need many gigabytes or crash |
| A constant index far outside of an array of inputs or outputs | The first input or output, or an error message. The original uses memory that belongs to something else |
| 64-bit vertex inputs with a swizzle such as `a.wzyx` | The code is right. The original can read something that is not an input |
| Loops or `switch` nested deeper than about 20 levels | They compile. The time that the original needs doubles with each level |
| Some shaders with branches | The result is always the same. The original reads memory that it has not set, so one delay in the code can change from run to run |

Constants such as `sin(1.0)` are calculated with the math library of the computer that compiles, as in the original. Another system can give another last bit.

The program is compared with the original on macOS, with the shaders in `tests/shaders`, the examples of devkitPro and random shaders. It is not tested on Windows or Linux.

## Development

```sh
cargo test
```

The tests run on your computer and need no console. Each step of the compiler is a crate of its own, in this order:

| Crate | Step |
|---|---|
| `uam-parse` | Preprocessor and parser: GLSL text to syntax tree (`uam-ast`) |
| `uam-hir` | Type checks and built-in functions: syntax tree to GLSL IR (`uam-ir`) |
| `uam-opt` | Optimizations of the GLSL IR |
| `uam-link` | Locations, bindings, uniforms and blocks |
| `uam-to-tgsi` | GLSL IR to TGSI (`uam-tgsi`) |
| `uam-codegen` | TGSI to machine IR (`uam-nv50`), with optimizations |
| `uam-emit` | Registers, scheduling and machine code |
| `uam` | DKSH files and the program |

## Contributing

Issues are welcome, and so are changes with a test shader. `tests/expected.txt` holds the hashes of the original's results, and a failing test prints the line for a shader that is not in it. Commit subjects follow [Conventional Commits](https://www.conventionalcommits.org/).

## License

[MIT and Zlib](LICENSE), the licenses of Mesa and uam. [NOTICE](NOTICE) names the upstream version.

## Acknowledgments

The design and behavior come from [uam](https://github.com/devkitPro/uam) by fincs and devkitPro, and from [Mesa](https://mesa3d.org) and its authors, on which uam is based.
