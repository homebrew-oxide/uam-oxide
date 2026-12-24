//: 0:11(1): error: layout(binding = 0) exceeds the maximum number of atomic counter buffer bindings (0)
//: 0:11(1): error: atomic counters require explicit binding point
//: 0:12(1): error: layout(binding = 1) exceeds the maximum number of atomic counter buffer bindings (0)
//: 0:12(1): error: atomic counters require explicit binding point
//: 0:13(1): error: layout(binding = 2) exceeds the maximum number of atomic counter buffer bindings (0)
//: 0:13(1): error: atomic counters require explicit binding point
//: 0:14(1): error: layout(binding = 2) exceeds the maximum number of atomic counter buffer bindings (0)
//: 0:14(1): error: atomic counters require explicit binding point
#version 460
layout(binding = 0, offset = 2) uniform atomic_uint;
layout(binding = 0) uniform atomic_uint misaligned;
layout(binding = 1, offset = 6) uniform atomic_uint odd;
layout(binding = 2) uniform atomic_uint first;
layout(binding = 2, offset = 0) uniform atomic_uint overlapping;
layout(location = 0) out vec4 color;
void main() { color = vec4(atomicCounter(misaligned)); }
