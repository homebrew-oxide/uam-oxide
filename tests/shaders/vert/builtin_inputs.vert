#version 460
#extension GL_ARB_shader_draw_parameters : enable
layout(location = 0) out vec4 color;
layout(location = 1) flat out ivec4 ids;
out gl_PerVertex { vec4 gl_Position; float gl_PointSize; float gl_ClipDistance[6]; float gl_CullDistance[2]; };
void main() {
    vec2 corner = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
    gl_Position = vec4(corner * 2.0 - 1.0, float(gl_InstanceID) * 0.01, 1.0);
    gl_PointSize = float(gl_InstanceID + 1);
    for (int i = 0; i < 6; i++)
        gl_ClipDistance[i] = dot(gl_Position, vec4(i, 1, 0, 0.5));
    gl_CullDistance[0] = corner.x;
    gl_CullDistance[1] = corner.y - 0.25;
    ids = ivec4(gl_BaseVertex, gl_BaseInstance, gl_DrawID, gl_VertexID + gl_BaseVertexARB);
    color = vec4(ids) / 255.0;
}
