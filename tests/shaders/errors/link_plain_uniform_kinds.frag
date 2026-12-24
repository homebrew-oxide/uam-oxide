#version 460
struct Light { vec3 pos; float radius; int kind[4]; };
layout(location = 5) uniform vec4 color_at;
uniform float loose[8];
uniform mat4 transform = mat4(1.0);
uniform vec3 defaults[2] = vec3[2](vec3(1.0), vec3(2.0));
uniform bool flag = true;
uniform dvec2 wide = dvec2(1.0, 2.0);
uniform Light lights[2][3];
uniform struct { float a; } anonymous;
layout(binding = 3) uniform sampler2D tex[2][3];
layout(rgba16f, binding = 1) uniform image2D img[2];
layout(location = 0) out vec4 color;
layout(location = 0) flat in int i;
void main() {
    color = color_at + loose[5] + transform[0] + vec4(defaults[i], 1.0) + (flag ? 1.0 : 0.0);
    color += vec4(wide, wide) + anonymous.a + lights[1][i].radius + float(lights[0][2].kind[i]);
    color += texture(tex[1][2], vec2(0.5)) + imageLoad(img[1], ivec2(0));
}
