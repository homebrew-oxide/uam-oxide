#version 460
layout(vertices = 3) out;
void wait() { barrier(); }
void main() {
    if (gl_InvocationID == 0) barrier();
    for (int i = 0; i < 2; i++) { barrier(); }
    wait();
    return;
    barrier();
}
