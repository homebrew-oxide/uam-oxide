#version 460
layout(location = 0) out vec4 color;
struct Hidden { sampler2D s; };
subroutine float kind(float x);
precise float good(float x) { return x; }
float twice(float x) { return x; }
float twice(float x) { return x * 2.0; }
int twice(float x);
float direction(in float x);
float direction(out float x) { x = 1.0; return x; }
void unnamed(float) {}
void unnamed2(float);
void nothing(void v) {}
void nothing2(void, float x) {}
void nothing3(float x, void) {}
void same(float x, float x) {}
void array_parameter(float x[]) {}
void constant(const out float x) { x = 1.0; }
void opaque(out sampler2D s) {}
void opaque2(inout Hidden s) {}
uniform float qualified_return() { return 1.0; }
sampler2D opaque_return() { }
Hidden hidden_return() { }
kind subroutine_return() { }
float[] unsized_return() { return float[1](1.0); }
int missing_return(int x) { x++; }
void returns_value() { return 1.0; }
float returns_nothing() { return; }
float returns_wrong() { return true; }
int returns_wrong2() { return 1.0; }
vec4 returns_vec3() { return vec3(1.0); }
int variable;
void variable() {}
subroutine void not_allowed_here() {}
subroutine(kind) float shared_type(float x, float y) { return x; }
subroutine(kind) int shared_return(float x) { return 1; }
subroutine(missing) float unknown_type(float x) { return x; }
subroutine(kind) layout(index = 70000) float big_index(float x) { return x; }
int main(int argument) {
    void inner();
    float good(float);
    return 0;
}
