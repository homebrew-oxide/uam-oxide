#version 460
#define two(a, b) a + b
#define none() 1
float a = two(1);
float b = two(1, 2, 3);
float c = none(1);
float d = two();
void main() {}
