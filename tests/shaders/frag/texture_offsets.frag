#version 460
layout(location = 0) in vec4 v;
layout(binding = 0) uniform sampler2D plain[2];
layout(binding = 2) uniform sampler2DArray layers;
layout(binding = 3) uniform sampler2DShadow shadow;
layout(binding = 4) uniform sampler2DArrayShadow layered_shadow;
layout(binding = 5) uniform sampler2DMS samples;
layout(binding = 6) uniform sampler2DMSArray sample_layers;
layout(binding = 7) uniform samplerBuffer texels;
layout(binding = 8) uniform sampler3D volume;
layout(std140, binding = 8) uniform Input { ivec4 n; };
layout(location = 0) out vec4 color;
const ivec2 offsets[4] = ivec2[4](ivec2(1, 2), ivec2(-3, 4), ivec2(5, -6), ivec2(-7, -8));
void main() {
    color = textureGather(plain[n.x], v.xy, 1) + textureGatherOffset(plain[0], v.xy, n.xy, 2) + textureGatherOffsets(plain[1], v.xy, offsets, 3);
    color += textureGather(shadow, v.xy, v.z) + textureGatherOffset(shadow, v.xy, v.z, n.xy) + textureGatherOffsets(shadow, v.xy, v.z, offsets);
    color += textureGather(layered_shadow, v.xyz, v.w) + textureGatherOffset(layered_shadow, v.xyz, v.w, n.yz) + textureGatherOffsets(layers, v.xyz, offsets);
    color += texelFetch(samples, n.xy, 2) + texelFetch(sample_layers, n.xyz, n.w) + texelFetch(texels, n.x);
    color += texelFetchOffset(layers, n.xyz, n.w, ivec2(1, 2)) + texelFetchOffset(volume, n.xyz, 0, ivec3(1, 2, 3)) + texelFetch(layers, ivec3(n.xy, 3), 0);
    color += textureLodOffset(plain[n.x], v.xy, 0.0, ivec2(1)) + textureLod(plain[1], v.xy, 0.0) + textureLodOffset(shadow, v.xyz, v.w, ivec2(2));
    color += textureOffset(shadow, v.xyz, ivec2(1, -1), 0.5) + textureOffset(layers, v.xyz, ivec2(-1), v.w) + textureProjOffset(plain[0], v, ivec2(1));
    color += vec4(textureQueryLevels(volume), textureSamples(samples), textureSize(layers, n.x).z, textureSize(sample_layers).y);
}
