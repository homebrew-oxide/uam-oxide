#version 460
uniform Block { void v; } block;
struct Broken { void v; vec4 w; };
void main() {}
