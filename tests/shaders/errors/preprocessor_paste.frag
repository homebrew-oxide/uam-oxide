#version 460
#define paste(a, b) a ## b
int a = paste(1, +);
int b = paste(+, +);
int c = paste(name, 1);
int d = paste(1, 2);
void main() {}
