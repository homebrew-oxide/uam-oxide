#version 460
layout(location = 0) out vec4 color;
layout(location = 0) in vec4 v;
layout(location = 1) in vec4 w;
layout(binding = 0) uniform sampler1D a; layout(binding = 1) uniform sampler2D b; layout(binding = 2) uniform sampler3D c; layout(binding = 3) uniform samplerCube d; layout(binding = 4) uniform sampler1DArray e; layout(binding = 5) uniform sampler2DArray f; layout(binding = 6) uniform samplerCubeArray g; layout(binding = 7) uniform sampler2DRect h;
layout(binding = 8) uniform sampler1DShadow i; layout(binding = 9) uniform sampler2DShadow j; layout(binding = 10) uniform samplerCubeShadow k; layout(binding = 11) uniform sampler2DArrayShadow l; layout(binding = 12) uniform sampler2DRectShadow m; layout(binding = 13) uniform sampler1DArrayShadow n;
void main() {
    color = textureGrad(a, v.x, w.x, w.y) + textureGrad(b, v.xy, w.xy, w.zw) + textureGrad(c, v.xyz, w.xyz, w.yzw) + textureGrad(d, v.xyz, w.xyz, w.yzw) + textureGrad(e, v.xy, w.x, w.y) + textureGrad(f, v.xyz, w.xy, w.zw) + textureGrad(g, v, w.xyz, w.yzw) + textureGrad(h, v.xy, w.xy, w.zw);
    color += textureGradOffset(b, v.xy, w.xy, w.zw, ivec2(1, -2)) + textureGradOffset(c, v.xyz, w.xyz, w.yzw, ivec3(1, -2, 3)) + textureGradOffset(f, v.xyz, w.xy, w.zw, ivec2(-8, 7)) + textureProjGrad(b, v, w.xy, w.zw) + textureProjGradOffset(b, v.xyz, w.xy, w.zw, ivec2(3));
    color += textureGrad(i, v.xyz, w.x, w.y) + textureGrad(j, v.xyz, w.xy, w.zw) + textureGrad(k, v, w.xyz, w.yzw) + textureGrad(l, v, w.xy, w.zw) + textureGrad(m, v.xyz, w.xy, w.zw) + textureGrad(n, v.xyz, w.x, w.y) + textureGradOffset(j, v.xyz, w.xy, w.zw, ivec2(1));
}
