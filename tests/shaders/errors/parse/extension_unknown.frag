//: 0:4(12): warning: extension `GL_foo' unsupported in fragment shader
//: 0:5(12): error: extension `GL_foo' unsupported in fragment shader
#version 460
#extension GL_foo : warn
#extension GL_foo : require
