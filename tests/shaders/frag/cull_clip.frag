#version 460
in float gl_ClipDistance[5];
in float gl_CullDistance[2];
layout(location = 0) flat in int i;
layout(location = 0) out vec4 color;
void main() {
    color = vec4(gl_ClipDistance[i], gl_CullDistance[1], gl_ClipDistance[4], gl_CullDistance[i]);
}
