//: 0:9(1): error: layout(binding = 0) exceeds the maximum number of atomic counter buffer bindings (0)
//: 0:9(1): error: atomic counters require explicit binding point
//: 0:12(14): error: redeclaration cannot change qualification of `gl_FragCoord'
//: 0:13(60): warning: uniform block layout qualifiers row_major and column_major applied to non-matrix types may be rejected by older compilers
//: 0:13(94): warning: uniform block layout qualifiers row_major and column_major applied to non-matrix types may be rejected by older compilers
//: 0:14(1): error: layout(binding = 0) exceeds the maximum number of atomic counter buffer bindings (0)
//: 0:14(1): error: Unsized array of atomic_uint is not allowed
#version 460
layout(binding = 0) uniform lowp atomic_uint counter;
layout(location = 0) out vec4 color;
layout(location = 0, index = 1) subroutine uniform vec4 indexed;
uniform vec4 gl_FragCoord;
layout(binding = 0) uniform Block { layout(row_major) vec4 plain; layout(column_major) float numbers[2]; mat4 real; };
layout(binding = 0) uniform atomic_uint many[];
layout(binding = 1) buffer Storage { float inside; };
void main() { color = vec4(1.0); }
