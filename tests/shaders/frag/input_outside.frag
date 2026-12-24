#version 460
layout(location = 1) in vec4 a[3];
layout(location = 5) flat in ivec4 b[2];
layout(location = 0) out vec4 color;
int seven = 7;
void main() {
    color = a[seven] + a[1] + interpolateAtOffset(a[seven + 1], vec2(0.25)) + vec4(b[-seven]);
    color.x += a[seven * 11 + 3].y;
}
