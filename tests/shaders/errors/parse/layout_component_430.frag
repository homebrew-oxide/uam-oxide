//: 0:4(22): error: component qualifier requires GLSL 4.40 or ARB_enhanced_layouts
//: 0:4(22): error: unrecognized layout identifier `component'
#version 430
layout(location = 0, component = 1) in float a;
