#version 460
float one() { return 1.0; }
float global = one();
void main() { gl_Position = vec4(global + one()); }
