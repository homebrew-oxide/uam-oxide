#version 460
layout(location = 0) out vec4 color;
layout(binding = 0, offset = 0) uniform atomic_uint counter;
layout(binding = 0, offset = 2) uniform atomic_uint misaligned;
atomic_uint local;
uniform atomic_uint no_binding;
void main() { color = vec4(atomicCounterIncrement(counter)); }
