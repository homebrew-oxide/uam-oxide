#version 120
uniform sampler2D dummy_never_used;
varying vec2 v_texcoord;
varying vec4 v_color;
void main() {
    vec4 c = v_color * v_texcoord.xyxy;
    if (c.a < 0.5) discard;
    gl_FragColor = c;
}
