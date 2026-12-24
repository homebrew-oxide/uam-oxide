//: 0:5(8): error: early_fragment_tests layout qualifier only valid in fragment shaders
//: 0:5(1): error: input layout qualifiers only valid in geometry, tessellation, fragment and compute shaders
//: 0:5(1): error: invalid input layout qualifiers used
#version 460
layout(early_fragment_tests) in;
