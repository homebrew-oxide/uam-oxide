#version 460
layout(early_fragment_tests) in;
layout(rgba8, binding = 2) uniform image2D images[2][3];
layout(r32ui, binding = 0) uniform uimage2D count[2];
layout(location = 0) flat in ivec2 i;
layout(location = 0) out vec4 color;
void main() {
    color = imageLoad(images[i.x][i.y], i) + imageLoad(images[1][i.y], i);
    imageStore(images[i.x][2], i, color);
    imageAtomicAdd(count[i.x], i, 1u);
    color.x += imageSize(images[i.y][0]).x;
}
