#version 460
layout(location = 0) in vec4 p;
layout(location = 1) flat in ivec4 i;
layout(location = 0) out vec4 color;
layout(binding = 0) uniform sampler1DShadow a1;
layout(binding = 1) uniform sampler1DArrayShadow a2;
layout(binding = 2) uniform sampler2DShadow a3;
layout(binding = 3) uniform sampler2DArrayShadow a4;
layout(binding = 4) uniform samplerCubeShadow a5;
layout(binding = 5) uniform samplerCubeArrayShadow a6;
layout(binding = 6) uniform sampler2DRectShadow a7;
layout(binding = 7) uniform sampler2DShadow many[4];
void main() {
    float s = texture(a1, p.xyz) + texture(a2, p.xyz) + texture(a3, p.xyz, 1.0) + texture(a4, p) + texture(a5, p) + texture(a6, p, 0.25) + texture(a7, p.xyz);
    s += textureLod(a1, p.xyz, 1.0) + textureLod(a2, p.xyz, 1.0) + textureLod(a3, p.xyz, p.w) + textureLodOffset(a3, p.xyz, 0.0, ivec2(2));
    s += textureGrad(a3, p.xyz, p.xy, p.zw) + textureGrad(a4, p, p.xy, p.zw) + textureGrad(a5, p, p.xyz, p.yzw) + textureProjGrad(a3, p, p.xy, p.yx);
    s += textureProj(a1, p) + textureProj(a3, p) + textureProjLod(a3, p, 2.0) + textureProj(a7, p) + textureProjOffset(a3, p, ivec2(1, 0));
    s += textureOffset(a4, p, ivec2(4, 5)) + textureOffset(a2, p.xyz, 1) + textureGradOffset(a7, p.xyz, p.xy, p.zw, ivec2(1));
    s += texture(many[i.x], p.xyz) + texture(many[3], p.xyz);
    color = textureGather(a3, p.xy, p.z) + textureGather(a5, p.xyz, p.w) + textureGather(a6, p, 0.5) + textureGather(a4, p.xyz, p.w) + textureGather(a7, p.xy, 0.5);
    color += textureGatherOffset(a3, p.xy, p.z, i.xy) + textureGatherOffset(a4, p.xyz, p.w, ivec2(1, 2));
    color += textureGatherOffsets(a3, p.xy, p.z, ivec2[](ivec2(1, 2), ivec2(3, 4), ivec2(5, 6), ivec2(7, 0))) + s;
    color.xy += vec2(textureSize(a3, 1)) + textureQueryLod(a3, p.xy) + textureQueryLevels(a6) + vec2(textureSize(a2, 0));
}
