#version 460
vec4 list[];
out vec4 v[];
layout(binding = 0) uniform A { vec4 u[]; };
void main() {
    list[3] = vec4(1.0);
    v[2] = list[1];
    gl_Position = list[2] + u[4];
}
