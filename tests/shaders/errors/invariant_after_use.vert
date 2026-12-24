#version 460
layout(location = 0) in vec4 value;
layout(location = 0) out vec4 result;
layout(location = 1) out vec4 second;
void main() {
    gl_Position = value; result = value; second = value;
    invariant result;
    precise second;
}
invariant gl_Position;
invariant result;
precise second;
