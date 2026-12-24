//: 0:4(8): error: interlock layout qualifiers: pixel_interlock_ordered, pixel_interlock_unordered, sample_interlock_ordered and sample_interlock_unordered, only valid in fragment shader input layout declaration.
//: 0:4(8): error: unrecognized layout identifier `pixel_interlock_ordered'
#version 460
layout(pixel_interlock_ordered) in;
