#version 460
layout(location = 0) in vec4 c;
layout(location = 1) flat in ivec4 n;
layout(location = 0) out vec4 o;
layout(binding = 0) uniform sampler2D s;
layout(binding = 1) uniform sampler3D v;
layout(binding = 2) uniform sampler2DArray a;
layout(binding = 3) uniform samplerCube q;
layout(binding = 4) uniform sampler2DMS ms;
layout(binding = 5) uniform samplerCubeArray qa;
void main() {
    o = texture(s, c.xy, -1.0) + textureLod(s, c.xy, c.z) + textureOffset(s, c.xy, ivec2(-8, 7)) + textureOffset(s, c.xy, ivec2(1, 2), 0.5);
    o += textureProj(s, c.xyz) + textureProj(s, c, 1.0) + textureProjLod(s, c.xyz, 0.0) + textureProjOffset(s, c, ivec2(1));
    o += textureGrad(s, c.xy, c.zw, c.wz) + textureGradOffset(s, c.xy, c.zw, c.wz, ivec2(2, 3)) + textureProjGrad(s, c.xyz, c.xy, c.yx) + textureGrad(v, c.xyz, c.xxx, c.yyy) + textureGrad(q, c.xyz, dFdx(c.xyz), dFdy(c.xyz)) + textureGrad(qa, c, dFdx(c.xyz), dFdy(c.xyz));
    o += texelFetch(s, n.xy, n.z) + texelFetchOffset(s, n.xy, 0, ivec2(1, 1)) + texelFetch(a, n.xyz, 1) + textureLod(qa, c, 1.0) + texture(q, c.xyz, 0.75);
    o += textureGather(s, c.xy) + textureGather(s, c.xy, 2) + textureGatherOffset(s, c.xy, n.xy, 1) + textureGatherOffsets(s, c.xy, ivec2[4](ivec2(0, 1), ivec2(2, 3), ivec2(-4, 5), ivec2(6, -7)), 3) + textureGather(a, c.xyz, 1) + textureGather(q, c.xyz, 3);
    o.xy += textureQueryLod(s, c.xy) + textureQueryLod(q, c.xyz);
    ivec3 size = textureSize(a, n.x) + ivec3(textureSize(s, 0), textureQueryLevels(s)) + ivec3(textureSize(ms), textureSamples(ms));
    o.zw += vec2(size.xy) * float(size.z);
}
