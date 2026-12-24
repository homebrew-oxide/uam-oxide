#version 100
#extension GL_EXT_shader_texture_lod : enable
#extension GL_OES_standard_derivatives : enable
#extension GL_OES_texture_3D : enable
#extension GL_EXT_frag_depth : enable
precision mediump float;
uniform sampler2D a; uniform samplerCube b;
varying vec4 v;
void main() {
    gl_FragColor = texture2D(a, v.xy) + texture2D(a, v.xy, 0.5) + texture2DProj(a, v.xyz) + texture2DProj(a, v) + textureCube(b, v.xyz) + dFdx(v) + fwidth(v);
    gl_FragColor += texture2DLodEXT(a, v.xy, 1.0) + texture2DProjLodEXT(a, v, 1.0) + textureCubeLodEXT(b, v.xyz, 1.0) + texture2DGradEXT(a, v.xy, v.xy, v.zw) + textureCubeGradEXT(b, v.xyz, v.xyz, v.yzw);
    gl_FragDepthEXT = 0.5;
}
