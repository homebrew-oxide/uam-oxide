//: 0:11(10): error: length called on unsized array only available with ARB_shader_storage_buffer_object
//: 0:12(10): error: length method on matrix only available with ARB_shading_language_420pack
//: 0:13(10): error: length method on matrix only available with ARB_shading_language_420pack
//: 0:14(10): error: length called on scalar.
//: 0:15(17): error: C-style initialization requires the GL_ARB_shading_language_420pack extension
#version 120
uniform float list[];
uniform vec4 v;
uniform mat4 m;
void main() {
    int a = list.length();
    int b = v.length();
    int c = m.length();
    int d = v.x.length();
    float e[2] = { 1.0, 2.0 };
    gl_FragColor = v;
}
