#version 120
varying vec3 normal;
void main() {
    vec4 sum = gl_Color + gl_SecondaryColor + gl_FogFragCoord;
    
    gl_FragColor = sum + vec4(normal, gl_PointCoord.x) + gl_Fog.color * gl_DepthRange.near;
}
