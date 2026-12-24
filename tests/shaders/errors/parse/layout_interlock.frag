//: 0:4(8): error: interlock layout qualifier present, but the GL_ARB_fragment_shader_interlock or GL_NV_fragment_shader_interlock extension is not enabled.
//: 0:4(8): error: unrecognized layout identifier `sample_interlock_unordered'
#version 460
layout(sample_interlock_unordered) in;
