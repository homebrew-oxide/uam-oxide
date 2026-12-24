#version 460
layout(location = 0) out vec4 color;
layout(location = 0) in vec4 value;
layout(binding = 0) uniform sampler2D tex;
layout(binding = 0, rgba8) coherent volatile restrict readonly uniform image2D source;
layout(binding = 1, rgba8) writeonly uniform image2D target;
layout(binding = 0) uniform U { vec4 uni; int index; };
subroutine float kind(float x);
subroutine(kind) float double_it(float x) { return x * 2.0; }
subroutine uniform kind chosen;
subroutine uniform kind several[2];
void plain(image2D i) {}
void fill(out vec4 v) { v = vec4(1.0); }
void change(inout vec4 v) { v += vec4(1.0); }
void change_int(inout int v) { v += 1; }
void overload(vec2 v) {}
void overload(ivec3 v, float f) {}
void main() {
    vec4 v = value; int i = 1; float f;
    plain(source);
    plain(target);
    fill(value);
    fill(uni);
    fill(v + v);
    fill(vec4(1.0));
    fill(i);
    change(v.xxxx);
    change(v.xy);
    change_int(f);
    change(1.0);
    missing(v);
    overload(v);
    overload();
    overload(ivec3(1), 1.0, 2.0);
    f = sin();
    f = sin(tex);
    f = sin(1.0, 2.0);
    v = texture(tex, 1.0);
    v = texture(tex, vec2(1.0), 1.0, 2.0, 3.0);
    v = textureOffset(tex, vec2(1.0), ivec2(i));
    v = textureGatherOffsets(tex, vec2(1.0), ivec2[4](ivec2(i), ivec2(0), ivec2(0), ivec2(0)));
    v = textureGather(tex, vec2(1.0), i);
    v = interpolateAtCentroid(v);
    v = interpolateAtCentroid(value.xy);
    v = interpolateAtSample(value * 2.0, 1);
    f = chosen(1.0, 2.0);
    f = chosen(true);
    f = several[index](1.0);
    f = several(1.0);
    f = missing[1](1.0);
    f = atomicAdd(i, 1);
    f = frexp(f, 1);
    f = modf(f, 2.0);
    f = main();
    color = fill(v);
    v.xy(1.0);
    v = value.normalize();
}
