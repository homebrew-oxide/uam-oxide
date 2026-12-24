#version 460
layout(isolines, fractional_even_spacing) in;
void main() { gl_Position = mix(gl_in[0].gl_Position, gl_in[1].gl_Position, gl_TessCoord.x) + gl_TessCoord.yyyy; }
