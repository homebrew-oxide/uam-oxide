#version 140
#extension GL_ARB_explicit_attrib_location : warn
#extension GL_ARB_fragment_coord_conventions : warn
#extension GL_ARB_conservative_depth : warn
#extension GL_AMD_conservative_depth : warn
#extension GL_ARB_uniform_buffer_object : warn
layout(origin_upper_left) in vec4 gl_FragCoord;
layout(depth_less) out float gl_FragDepth;
layout(location = 0) out vec4 color;
layout(std140) uniform;
layout(std140) uniform Uniforms { layout(row_major) mat4 a; layout(column_major) float b; };
void main() { color = gl_FragCoord; gl_FragDepth = 0.5; }
