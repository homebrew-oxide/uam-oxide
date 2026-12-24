#version 330
layout(location = 0) out float a;
layout(location = 2) out vec4 b;
layout(location = 3, index = 0) out vec4 c;
layout(std140) uniform Block { vec4 d; };
layout(location = 0) in vec4 f;
layout(location = 0) uniform vec4 g;
in Interface { layout(location = 1) vec4 h; } inside;
void main() { b = f; }
