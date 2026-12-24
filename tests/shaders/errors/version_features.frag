#version 110
uniform int a;
void main() {
    int b = a & 1;
    b = a % 2;
    b = a << 1;
    b = ~a;
    b |= 1;
    bool c = vec2(1.0) == vec2(1.0);
    float d[2] = float[2](1.0, 2.0);
    int e = d.length();
    float f = 1;
    mat4 g = mat4(mat3(1.0));
    ivec2 h = ivec2(1.0);
    gl_FragColor = vec4(f);
}
