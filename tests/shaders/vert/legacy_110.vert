attribute vec4 a_position;
attribute vec2 a_texcoord;
varying vec2 v_texcoord;
varying vec4 v_color;
void main() {
    v_texcoord = a_texcoord;
    v_color = vec4(gl_DepthRange.near, gl_DepthRange.far, gl_DepthRange.diff, 1.0);
    gl_Position = a_position;
    gl_PointSize = 2.0;
}
