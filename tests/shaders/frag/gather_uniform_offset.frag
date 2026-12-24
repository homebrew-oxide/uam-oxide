#version 460
layout(location = 0) in vec4 a;
layout(location = 1) flat in ivec2 k[3];
layout(location = 0) out vec4 color;
layout(binding = 0) uniform sampler2D t;
layout(binding = 1) uniform sampler2DShadow u;
layout(std140, binding = 0) uniform B { ivec2 at[4]; ivec4 one; };
void main() {
    int i = k[0].x;
    ivec2 local[2] = ivec2[](ivec2(a.xy), ivec2(a.zw));
    color = textureGatherOffset(t, a.xy, one.zw, 1) + textureGatherOffset(t, a.xy, at[i]) + textureGatherOffset(t, a.xy, k[i], 2);
    color += textureGatherOffset(u, a.xy, a.z, at[2]) + textureGatherOffset(t, a.xy, local[i]) + textureGatherOffset(t, a.xy, k[1].yx * 2);
}
