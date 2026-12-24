#version 460
layout(location = 0) in vec4 a;
layout(location = 0) out vec4 color;
layout(binding = 0) uniform sampler2D s;
layout(binding = 1) uniform sampler2D t;
layout(binding = 2) uniform sampler2DShadow d;
layout(binding = 3) uniform sampler2DMS m;
#define MIX(x, y) color += mix(vec4(x), vec4(y), a.w);
void main() {
    color = vec4(0.0);
    // Only equal values are not mixed.
    MIX(texture(s, a.xy), texture(s, a.xy))
    MIX(texture(s, a.xy), texture(t, a.xy))
    MIX(texture(s, a.xy), texture(s, a.yx))
    MIX(texture(s, a.xy), textureLod(s, a.xy, a.z))
    MIX(texture(s, a.xy, a.z), texture(s, a.xy, a.z))
    MIX(texture(s, a.xy, a.z), texture(s, a.xy, a.w))
    MIX(textureLod(s, a.xy, a.z), textureLod(s, a.xy, a.z))
    MIX(textureLod(s, a.xy, a.z), textureLod(s, a.xy, a.w))
    MIX(textureGrad(s, a.xy, a.zw, a.xy), textureGrad(s, a.xy, a.zw, a.xy))
    MIX(textureGrad(s, a.xy, a.zw, a.xy), textureGrad(s, a.xy, a.zw, a.yx))
    MIX(textureProj(s, a.xyz), textureProj(s, a.xyz))
    MIX(textureProj(s, a.xyz), textureProj(s, a.xyw))
    MIX(textureOffset(s, a.xy, ivec2(1)), textureOffset(s, a.xy, ivec2(1)))
    MIX(textureOffset(s, a.xy, ivec2(1)), textureOffset(s, a.xy, ivec2(2)))
    MIX(textureGather(s, a.xy, 1), textureGather(s, a.xy, 1))
    MIX(textureGather(s, a.xy, 1), textureGather(s, a.xy, 2))
    MIX(texture(d, a.xyz), texture(d, a.xyz))
    MIX(texture(d, a.xyz), texture(d, a.xyw))
    MIX(texelFetch(m, ivec2(a.xy), 1), texelFetch(m, ivec2(a.xy), 1))
    MIX(texelFetch(m, ivec2(a.xy), 1), texelFetch(m, ivec2(a.xy), 2))
}
