//: 0:5(8): error: inner_coverage layout qualifier only valid in fragment shaders
//: 0:5(8): error: inner_coverage layout qualifier present, but the INTEL_conservative_rasterization extension is not enabled.
//: 0:5(8): error: unrecognized layout identifier `inner_coverage'
#version 460
layout(inner_coverage) in;
