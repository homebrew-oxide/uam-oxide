//: 0:5(8): error: #version 150 layout qualifier `points' used
//: 0:5(1): error: invalid input layout qualifiers used
#version 120
#extension GL_ARB_uniform_buffer_object : enable
layout(points) in;
