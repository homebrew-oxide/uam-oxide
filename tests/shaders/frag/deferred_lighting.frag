#version 460
struct Light { vec4 position; vec3 color; float radius; };
layout(std140, binding = 0) uniform Frame { vec4 eye; mat4 inverse_projection; ivec2 size; int light_count; };
layout(std430, binding = 0) readonly buffer Lights { Light lights[]; };
layout(binding = 0) uniform sampler2D albedo;
layout(binding = 1) uniform sampler2D normals;
layout(binding = 2) uniform sampler2D depth;
layout(binding = 3) uniform samplerCube sky;
layout(location = 0) in vec2 uv;
layout(location = 0) out vec4 o;
const float PI = 3.14159265359;
float ggx(float nh, float r) { float a = r * r; float d = nh * nh * (a * a - 1.0) + 1.0; return a * a / (PI * d * d); }
vec3 fresnel(float c, vec3 f0) { return f0 + (1.0 - f0) * pow(clamp(1.0 - c, 0.0, 1.0), 5.0); }
void main() {
    vec4 a = texture(albedo, uv);
    vec3 n = normalize(texture(normals, uv).xyz * 2.0 - 1.0);
    vec4 p = inverse_projection * vec4(uv * 2.0 - 1.0, texelFetch(depth, ivec2(gl_FragCoord.xy), 0).r, 1.0);
    p /= p.w;
    vec3 v = normalize(eye.xyz - p.xyz);
    vec3 sum = textureLod(sky, reflect(-v, n), a.w * 8.0).rgb * fresnel(max(dot(n, v), 0.0), vec3(0.04));
    for (int i = 0; i < light_count; ++i) {
        vec3 l = lights[i].position.xyz - p.xyz;
        float d = length(l);
        if (d > lights[i].radius) continue;
        l /= d;
        vec3 h = normalize(l + v);
        float nl = max(dot(n, l), 0.0);
        sum += (a.rgb / PI + ggx(max(dot(n, h), 0.0), a.w) * fresnel(dot(h, v), a.rgb)) * lights[i].color * nl / (d * d + 1.0);
    }
    o = vec4(pow(sum / (sum + 1.0), vec3(1.0 / 2.2)), 1.0);
}
