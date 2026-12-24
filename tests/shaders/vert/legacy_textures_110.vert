#version 110
#extension GL_ARB_shading_language_420pack : enable
layout(binding = 0) uniform sampler1D a; layout(binding = 1) uniform sampler2D b; layout(binding = 2) uniform sampler3D c; layout(binding = 3) uniform samplerCube d; layout(binding = 4) uniform sampler1DShadow e; layout(binding = 5) uniform sampler2DShadow f;
void main() {
    vec4 v = gl_Vertex;
    vec4 s = texture1DLod(a, v.x, 1.0) + texture1DProjLod(a, v.xy, 1.0) + texture1DProjLod(a, v, 1.0) + texture2DLod(b, v.xy, 1.0) + texture2DProjLod(b, v.xyz, 1.0) + texture2DProjLod(b, v, 1.0);
    s += texture3DLod(c, v.xyz, 1.0) + texture3DProjLod(c, v, 1.0) + textureCubeLod(d, v.xyz, 1.0) + shadow1DLod(e, v.xyz, 1.0) + shadow2DLod(f, v.xyz, 1.0) + shadow1DProjLod(e, v, 1.0) + shadow2DProjLod(f, v, 1.0);
    gl_Position = ftransform() + s;
}
