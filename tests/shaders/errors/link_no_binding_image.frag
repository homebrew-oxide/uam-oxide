#version 460
layout(location = 0) out vec4 color;
layout(rgba8) readonly uniform image2D img;
void main() { color = imageLoad(img, ivec2(0)); }
