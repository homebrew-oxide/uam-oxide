//: 0:3(1): error: duplicate layout(...) qualifiers
#version 330
layout(location = 0) layout(location = 1) in vec4 a;
