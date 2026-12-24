#version 460
layout(location = 0) out vec4 color;
struct Pair { float a; float b; };
void main() {
    float Pair = 1.0;
    color = Pair(1.0, 2.0).a;
}
