//: 0:19(15): error: no matching function for call to `clock2x32ARB()'; candidates are:
//: 0:20(2): error: no matching function for call to `beginInvocationInterlockARB()'; candidates are:
//: 0:21(2): error: no function with name 'unknown'
//: 0:22(2): error: no matching function for call to `EmitVertex()'; candidates are:
//: 0:23(2): error: no matching function for call to `fma(vec4, vec4)'; candidates are:
//: 0:23(2): error:    float fma(float, float, float)
//: 0:23(2): error:    vec2 fma(vec2, vec2, vec2)
//: 0:23(2): error:    vec3 fma(vec3, vec3, vec3)
//: 0:23(2): error:    vec4 fma(vec4, vec4, vec4)
//: 0:23(2): error:    double fma(double, double, double)
//: 0:23(2): error:    dvec2 fma(dvec2, dvec2, dvec2)
//: 0:23(2): error:    dvec3 fma(dvec3, dvec3, dvec3)
//: 0:23(2): error:    dvec4 fma(dvec4, dvec4, dvec4)
//: 0:24(10): error: no matching function for call to `memoryBarrierShared()'; candidates are:
#version 460
layout(location = 0) in vec4 v;
layout(location = 0) out vec4 color;
void main() {
    uvec2 time = clock2x32ARB();
    beginInvocationInterlockARB();
    unknown(1.0);
    EmitVertex();
    fma(v, v);
    color = memoryBarrierShared();
}
