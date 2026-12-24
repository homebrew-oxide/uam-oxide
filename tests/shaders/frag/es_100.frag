#version 100
precision mediump float;
varying lowp vec4 v_color;
varying highp vec2 v_uv;
void main() { gl_FragColor = v_color * vec4(v_uv, 0.0, 1.0); }
