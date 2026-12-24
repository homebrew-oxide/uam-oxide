//: 0:15(1): error: precision qualifiers can't be applied to structures
//: 0:16(1): warning: empty declaration with precision qualifier, to set the default precision, use `precision highp Named;'
//: 0:17(1): warning: empty declaration with precision qualifier, to set the default precision, use `precision highp bool;'
//: 0:18(1): warning: empty declaration
//: 0:19(1): warning: empty declaration
//: 0:20(1): error: array size must be explicitly or implicitly defined
//: 0:20(1): warning: empty declaration
//: 0:21(1): warning: empty declaration with precision qualifier, to set the default precision, use `precision highp vec4;'
//: 0:22(16): error: default precision statements apply only to float, int, and opaque types
//: 0:23(16): error: default precision statements apply only to float, int, and opaque types
//: 0:24(16): error: precision qualifiers do not apply to structures
#version 310 es
precision highp float;
struct Named { float x; };
highp struct Precise { float x; };
highp Named;
highp bool;
float;
float[2];
float[];
highp vec4;
precision lowp Named;
precision lowp vec4;
precision lowp struct Default { float x; };
out vec4 color;
void main() { color = vec4(1.0); }
