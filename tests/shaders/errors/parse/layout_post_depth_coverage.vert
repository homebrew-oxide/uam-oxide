//: 0:5(8): error: post_depth_coverage layout qualifier only valid in fragment shaders
//: 0:5(8): error: post_depth_coverage layout qualifier present, but the GL_ARB_post_depth_coverage extension is not enabled.
//: 0:5(8): error: unrecognized layout identifier `post_depth_coverage'
#version 460
layout(post_depth_coverage) in;
