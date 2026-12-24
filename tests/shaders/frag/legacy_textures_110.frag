#version 110
#extension GL_ARB_shading_language_420pack : enable
layout(binding = 0) uniform sampler1D a; layout(binding = 1) uniform sampler2D b; layout(binding = 2) uniform sampler3D c; layout(binding = 3) uniform samplerCube d; layout(binding = 4) uniform sampler1DShadow e; layout(binding = 5) uniform sampler2DShadow f;
varying vec4 v;
void main() {
    vec4 s = texture1D(a, v.x) + texture1D(a, v.x, 0.5) + texture1DProj(a, v.xy) + texture1DProj(a, v) + texture1DProj(a, v.xy, 0.5);
    s += texture2D(b, v.xy) + texture2D(b, v.xy, 0.5) + texture2DProj(b, v.xyz) + texture2DProj(b, v) + texture2DProj(b, v, 0.5);
    s += texture3D(c, v.xyz) + texture3D(c, v.xyz, 0.5) + texture3DProj(c, v) + texture3DProj(c, v, 0.5) + textureCube(d, v.xyz) + textureCube(d, v.xyz, 0.5);
    s += shadow1D(e, v.xyz) + shadow1D(e, v.xyz, 0.5) + shadow1DProj(e, v) + shadow2D(f, v.xyz) + shadow2D(f, v.xyz, 0.5) + shadow2DProj(f, v) + shadow2DProj(f, v, 0.5);
    gl_FragColor = s + dFdx(v) + noise4(v);
}
