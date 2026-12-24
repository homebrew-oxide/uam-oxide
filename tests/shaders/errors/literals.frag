#version 460
layout(location = 0) out vec4 color;
void main() {
    int a = 4294967296;
    int b = 2147483648;
    int c = 0xffffffff;
    int d = 0x100000000;
    int e = 040000000000;
    uint f = 4294967296u;
    int g = -2147483648;
    float h = 1e100;
    float i = 1e-100;
    color = vec4(a + b + c + d);
}
