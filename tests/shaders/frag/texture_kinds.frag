#version 460
layout(location = 0) in vec4 c;
layout(location = 0) out vec4 o;
layout(binding = 0) uniform sampler1D s1;
layout(binding = 1) uniform sampler2D s2;
layout(binding = 2) uniform sampler3D s3;
layout(binding = 3) uniform samplerCube sc;
layout(binding = 4) uniform sampler1DArray s1a;
layout(binding = 5) uniform sampler2DArray s2a;
layout(binding = 6) uniform samplerCubeArray sca;
layout(binding = 7) uniform sampler2DRect sr;
layout(binding = 8) uniform samplerBuffer sb;
layout(binding = 9) uniform sampler2DMS sms;
layout(binding = 10) uniform sampler2DMSArray smsa;
layout(binding = 11) uniform isampler2D i2;
layout(binding = 12) uniform usampler3D u3;
void main() {
    o = texture(s1, c.x) + texture(s2, c.xy) + texture(s3, c.xyz) + texture(sc, c.xyz);
    o += texture(s1a, c.xy) + texture(s2a, c.xyz) + texture(sca, c) + texture(sr, c.xy);
    o += texelFetch(sb, int(c.x)) + texelFetch(sms, ivec2(c.xy), 2) + texelFetch(smsa, ivec3(c.xyz), int(c.w));
    o += vec4(texture(i2, c.xy)) + vec4(texture(u3, c.xyz));
}
