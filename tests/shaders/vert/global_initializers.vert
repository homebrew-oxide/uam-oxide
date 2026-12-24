#version 460
layout(location = 0) in vec4 a;
vec4 g = a * 2.0;
vec4 h = g + 1.0;
int counter;
vec4 next() { counter++; return h; }
void main() { gl_Position = next() + g + float(counter); }
