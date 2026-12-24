#version 460
layout(location = 0) in vec4 a;
layout(location = 1) in int which;
layout(location = 0) out vec4 list[4];
layout(location = 4) out Item { vec2 pair; float parts[3]; } items[2];
layout(location = 12, component = 1) out vec2 packed_pair;
layout(location = 12, component = 3) out float packed_one;
layout(location = 13) noperspective centroid out vec3 n;
layout(location = 14) sample out vec3 s;
invariant gl_Position;
void main() {
    for (int i = 0; i < 4; i++) list[i] = a * float(i);
    list[which & 3].y = 5.0;
    for (int i = 0; i < 2; i++) { items[i].pair = a.xy; for (int j = 0; j < 3; j++) items[i].parts[j] = a[j]; }
    packed_pair = a.zw; packed_one = a.x; n = a.xyz; s = a.yyy;
    precise vec4 p = a * 2.0 + 1.0;
    gl_Position = p;
}
