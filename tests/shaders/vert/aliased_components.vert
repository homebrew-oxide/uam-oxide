#version 460
layout(location = 0, component = 0) in vec3 a;
layout(location = 0, component = 2) in vec2 b;
void main() { gl_Position = vec4(a.xy, b); }
