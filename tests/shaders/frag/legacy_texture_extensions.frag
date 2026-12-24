#version 120
#extension GL_ARB_shader_texture_lod : enable
#extension GL_ARB_texture_rectangle : enable
#extension GL_EXT_texture_array : enable
#extension GL_ARB_texture_gather : enable
#extension GL_ARB_texture_query_lod : enable
#extension GL_ARB_shading_language_420pack : enable
layout(binding = 0) uniform sampler1D a; layout(binding = 1) uniform sampler2D b; layout(binding = 2) uniform sampler3D c; layout(binding = 3) uniform samplerCube d; layout(binding = 4) uniform sampler1DShadow e; layout(binding = 5) uniform sampler2DShadow f;
layout(binding = 6) uniform sampler2DRect g; layout(binding = 7) uniform sampler2DRectShadow h; layout(binding = 8) uniform sampler1DArray i; layout(binding = 9) uniform sampler2DArray j; layout(binding = 10) uniform sampler1DArrayShadow k; layout(binding = 11) uniform sampler2DArrayShadow l;
varying vec4 v;
void main() {
    vec4 s = texture1DLod(a, v.x, 1.0) + texture1DGradARB(a, v.x, v.y, v.z) + texture2DGradARB(b, v.xy, v.zw, v.xy) + texture3DGradARB(c, v.xyz, v.xyz, v.yzw) + textureCubeGradARB(d, v.xyz, v.xyz, v.yzw);
    s += shadow1DGradARB(e, v.xyz, v.x, v.y) + shadow2DGradARB(f, v.xyz, v.xy, v.zw) + texture2DProjGradARB(b, v, v.xy, v.zw) + texture2DLod(b, v.xy, 2.0) + textureCubeLod(d, v.xyz, 1.0);
    s += texture2DRect(g, v.xy) + texture2DRectProj(g, v.xyz) + texture2DRectProj(g, v) + shadow2DRect(h, v.xyz) + shadow2DRectProj(h, v) + texture2DRectGradARB(g, v.xy, v.zw, v.xy);
    s += texture1DArray(i, v.xy) + texture1DArray(i, v.xy, 0.5) + texture2DArray(j, v.xyz) + texture2DArray(j, v.xyz, 0.5) + shadow1DArray(k, v.xyz) + shadow2DArray(l, v) + texture1DArrayLod(i, v.xy, 1.0) + texture2DArrayLod(j, v.xyz, 1.0);
    s += textureGather(b, v.xy) + vec4(textureQueryLOD(b, v.xy), 0.0, 0.0);
    gl_FragColor = s;
}
