#version 460
out vec4 a;
flat out dvec4 b[2];
flat out dmat3 c;
out float d;
flat out dvec2 e[3];
layout(location = 3) flat out dvec3 f;
void main() {
    gl_Position = vec4(0.0);
    a = vec4(1.0);
    b[1] = dvec4(1.0);
    c = dmat3(1.0);
    d = 1.0;
    e[2] = dvec2(1.0);
    f = dvec3(3.0);
}
