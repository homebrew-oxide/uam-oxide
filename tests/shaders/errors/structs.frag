#version 460
layout(location = 0) out vec4 color;
struct Twice { float a; };
struct Twice { float a; };
struct Twice { int b; };
struct Members { float a; float a; };
struct Unsized { float a[]; };
struct Opaque { image2D i; atomic_uint c; };
struct Nested { struct Inner { float a; } inner; };
const struct Constant { float a; } constant = { 1.0 };
struct { float a; } unnamed;
struct Zero { float a[0]; };
void main() {
    struct Local { float a; } local;
    Twice t;
    local.b = 1.0;
    local = t;
    float Twice = 1.0;
}
