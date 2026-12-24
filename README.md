# uam-oxide

uam-oxide is a Rust rewrite of [uam](https://github.com/devkitPro/uam), the compiler that turns GLSL shaders into code for the GPU of the Nintendo Switch and [deko3d](https://github.com/devkitPro/deko3d).

It cannot compile shaders yet. The repository has the data types of each step (syntax tree, IR, TGSI, machine IR) with a text form that is compared with the original. The parser, the optimizer and the code generator are missing.

## License

[MIT and Zlib](LICENSE), the licenses of uam and of Mesa, which most of it comes from. [NOTICE](NOTICE) names the upstream version.
