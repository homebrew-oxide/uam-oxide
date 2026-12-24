#version 460
layout(location = 0) in vec4 c;
layout(location = 0) out vec4 o;
layout(binding = 0) uniform sampler1DShadow s1;
layout(binding = 1) uniform sampler2DShadow s2;
layout(binding = 2) uniform samplerCubeShadow sc;
layout(binding = 3) uniform sampler1DArrayShadow s1a;
layout(binding = 4) uniform sampler2DArrayShadow s2a;
layout(binding = 5) uniform samplerCubeArrayShadow sca;
layout(binding = 6) uniform sampler2DRectShadow sr;
void main() {
    o.x = texture(s1, c.xyz) + texture(s2, c.xyz) + texture(sc, c) + texture(s1a, c.xyz);
    o.y = texture(s2a, c) + texture(sca, c, 0.5) + texture(sr, c.xyz);
    o.z = textureLod(s2, c.xyz, c.w) + textureProj(s2, c) + textureOffset(s2, c.xyz, ivec2(1, -2)) + textureLodOffset(s1, c.xyz, 1.0, 3);
    o.w = textureGrad(s2, c.xyz, dFdx(c.xy), dFdy(c.xy)) + textureGrad(sc, c, dFdx(c.xyz), dFdy(c.xyz)) + textureProjLod(s1, c, 2.0);
    o += textureGather(s2, c.xy, c.z) + textureGather(sca, c, 0.25) + textureGatherOffset(s2a, c.xyz, 0.5, ivec2(3, 4));
}
