#version 460
layout(location = 0) in vec4 p;
layout(location = 1) flat in ivec4 i;
layout(location = 0) out vec4 color;
layout(binding = 0) uniform sampler1D a1;
layout(binding = 1) uniform sampler1DArray a2;
layout(binding = 2) uniform sampler2DArray a3;
layout(binding = 3) uniform samplerCubeArray a4;
layout(binding = 4) uniform sampler2DRect a5;
layout(binding = 5) uniform samplerBuffer a6;
layout(binding = 6) uniform sampler2DMS a7;
layout(binding = 7) uniform sampler2DMSArray a8;
layout(binding = 8) uniform sampler3D a9;
layout(binding = 9) uniform isampler2D b1;
layout(binding = 10) uniform usampler3D b2;
layout(binding = 11) uniform samplerCube b3;
void main() {
    color = texture(a1, p.x) + texture(a2, p.xy, 1.5) + textureLod(a3, p.xyz, p.w) + texture(a4, p) + texture(a5, p.xy);
    color += texelFetch(a6, i.x) + texelFetch(a7, i.xy, i.z) + texelFetch(a8, i.xyz, 3) + texelFetch(a9, i.xyz, 0);
    color += texelFetch(a9, i.xyz, i.w) + texelFetchOffset(a3, i.xyz, 0, ivec2(3, -4)) + texelFetchOffset(a1, i.x, i.y, 2);
    color += textureProj(a1, p.xy) + textureProj(a1, p) + textureProj(a9, p) + textureProj(a5, p.xyz) + textureProj(a5, p);
    color += textureProjLod(a9, p, 1.0) + textureProjGrad(a9, p, p.xyz, p.yzx) + textureProjOffset(a9, p, ivec3(1, 2, 3), 0.5);
    color += textureGrad(b3, p.xyz, p.yzw, p.zwx) + textureGrad(a4, p, p.yzw, p.zwx) + textureGradOffset(a3, p.xyz, p.xy, p.yx, ivec2(1));
    color += texture(b1, p.xy) + texture(b2, p.xyz, 1.0) + textureOffset(a2, p.xy, 5) + textureLodOffset(a9, p.xyz, 2.0, ivec3(-1));
    color += vec4(textureQueryLod(a3, p.xy), textureQueryLod(b3, p.xyz)) + textureQueryLevels(a4) + textureQueryLevels(b1);
    color += vec4(textureSize(a4, i.x), textureSize(a6)) + vec4(textureSize(a8), textureSamples(a7)) + vec4(textureSize(a5), textureSize(a1, 0), textureSamples(a8));
    color += textureGather(a3, p.xyz, 2) + textureGather(a4, p, 1) + textureGather(b1, p.xy, 3) + textureGather(a5, p.xy);
    color += textureGatherOffset(a3, p.xyz, i.xy, 2) + textureGatherOffset(a5, p.xy, ivec2(3, -7), 1);
    color += textureGatherOffsets(a3, p.xyz, ivec2[](ivec2(1, 2), ivec2(3, 4), ivec2(-5, -6), ivec2(7, 0)), 3);
}
