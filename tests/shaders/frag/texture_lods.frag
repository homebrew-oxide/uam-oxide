#version 460
layout(location = 0) in vec4 v;
layout(binding = 0) uniform sampler2D plain;
layout(binding = 1) uniform samplerCubeArray cubes;
layout(binding = 2) uniform sampler2DShadow shadow;
layout(binding = 3) uniform sampler3D volumes[2];
layout(binding = 5) uniform sampler1DArray lines;
layout(binding = 6) uniform sampler2DArrayShadow layered_shadow;
layout(binding = 7) uniform samplerCube cube;
layout(std140, binding = 8) uniform Input { int n; };
layout(location = 0) out vec4 color;
void main() {
    color.x = textureQueryLod(plain, v.xy).x;
    color.y = textureQueryLod(cubes, v.xyz).y;
    color.zw = textureQueryLod(volumes[n], v.xyz);
    color += textureQueryLod(shadow, v.xy).yxyx;
    color += textureGrad(lines, v.xy, v.z, v.w) + textureGrad(volumes[n], v.xyz, v.xxx, v.yyy);
    color += textureGrad(layered_shadow, v, v.xy, v.zw) + textureGrad(cube, v.xyz, v.xxy, v.yyz) + textureGrad(cubes, v, v.xxy, v.yyz);
    color += textureGradOffset(plain, v.xy, v.xy, v.zw, ivec2(3, -2)) + textureGradOffset(volumes[1], v.xyz, v.xyz, v.zww, ivec3(1, 2, -3));
    color += textureGradOffset(layered_shadow, v, v.xy, v.zw, ivec2(1, -1)) + textureProjGrad(plain, v, v.xy, v.zw);
}
