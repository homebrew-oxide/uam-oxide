#version 460 core
#extension GL_ARB_gpu_shader5 : enable
#extension all : warn
#pragma optimize(on)
#pragma debug(off)
#define A 1
#define ADD(x, y) ((x) + (y))
#define JOIN(x, y) x ## y
#define EMPTY
#define TWICE(f) f f
#ifdef DEKO3D
#define VERSION DEKO3D
#elif defined(GL_core_profile) && !defined GL_ES
#error unreachable
#endif
#if A == 1 && (VERSION / 100) << 2 == 4 && !(0x10 != 020 + 0)
#define VALUE 1.0
#else
#define VALUE bad
#endif
#if 0
this is skipped ' "
#if 1
#endif
#elif __VERSION__ >= 460
#define LINE __LINE__
#endif
#undef A
#ifndef A
layout(location = 0) out vec4 o; // comment
#endif
/* a longer
   comment */
#line 100 3
layout(location = 0) in vec4 JOIN(colo, red);
void main() {
    o = vec4(ADD(VALUE, 2.0), LINE, __FILE__, 1.0) EMPTY + JOIN(colo, red) \
        * 2.0;
    TWICE(o += 1.0;)
}
