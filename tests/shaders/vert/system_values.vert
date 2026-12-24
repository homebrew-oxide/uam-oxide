#version 460
layout(location = 0) out vec4 v;
out float gl_ClipDistance[6];
out float gl_CullDistance[2];
void main() {
    int i = gl_VertexID & 3;
    gl_Position = vec4(gl_VertexID, gl_InstanceID, gl_BaseVertex, gl_BaseInstance);
    v = vec4(gl_DrawID);
    gl_ClipDistance[i] = 1.0; gl_ClipDistance[5] = v.x;
    gl_CullDistance[i & 1] = 2.0;
    gl_PointSize = 4.0;
}
