//: 0:7(10): error: `gl_Position' redeclared
//: 0:7(1): error: `gl_Position' has already been redeclared using gl_PerVertex
//: 0:9(11): error: `gl_PointSize' redeclared
//: 0:9(1): error: `gl_PointSize' has already been redeclared using gl_PerVertex
#version 460
out gl_PerVertex { vec4 gl_Position; float gl_PointSize; };
out vec4 gl_Position;
invariant gl_Position;
out float gl_PointSize;
void main() { gl_Position = vec4(1.0); }
