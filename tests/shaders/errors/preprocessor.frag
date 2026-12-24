#version 460
#define GL_reserved 1
#define with__underscores 1
#define defined 1
#define same 1
#define same 1
#define same 2
#define function(a, b) a + b
#define function(a, b) a + b
#define function(a, c) a + c
#define function(a) a
#define function 3
#define twice(a, a) a
#define spaces  a  b
#define spaces a b
#define spaces ab
#undef __LINE__
#undef GL_core_profile
#undef under__scores
#undef __VERSION__
#undef missing
#if
#endif
#if 0
#elif
#endif
#if 1
#else
#elif 1
#else
#endif
#if 0
#else
#elif
#endif
#error this text is the message
#error
#else
#elif 1
#elif
#endif
float a = function(1);
void main() {}
