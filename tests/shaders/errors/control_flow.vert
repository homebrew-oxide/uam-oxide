#version 460
layout(location = 0) in ivec4 value;
void main() {
    int i = value.x; float f = 1.0; uint u = 2u;
    if (i) i++;
    if (bvec2(true)) i++;
    while (i) i++;
    for (int j = 0; j; j++) i++;
    for (int j = 0; 1.0; j++) i++;
    do { i++; } while (f);
    break;
    continue;
    discard;
    switch (f) { case 1: i++; }
    switch (value) { case 1: i++; }
    switch (i) { case 1: i++; case 1: i--; }
    switch (i) { case value.x: i++; }
    switch (i) { default: i++; break; default: i--; }
    switch (i) { case 1.0: i++; }
    switch (i) { case true: i++; }
    switch (u) { case 1: i++; case 2u: i--; }
    switch (i) { case 1u: i++; case 2: i--; }
    switch (i) { case 1: continue; }
    if (i == 1) { int k = 0; } k = 1;
    gl_Position = vec4(i);
}
