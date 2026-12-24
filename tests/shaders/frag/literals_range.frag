#version 460
layout(location = 0) out vec4 color;
void main() {
    int b = 2147483648;
    int c = 0xffffffff;
    int g = -2147483648;
    float h = 1e100;
    float i = 1e-100;
    color = vec4(b, c, h, i);
}
