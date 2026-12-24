//: 0:19(19): error: function call parameter `i' drops `volatile' qualifier
//: 0:19(27): error: function call parameter `i' drops `restrict' qualifier
//: 0:19(35): error: function call parameter `i' drops `readonly' qualifier
//: 0:19(43): error: function call parameter `i' drops `writeonly' qualifier
//: 0:19(51): error: function call parameter `i' drops `coherent' qualifier
//: 0:19(81): error: function call parameter `i' drops `writeonly' qualifier
//: 0:19(94): error: function call parameter `i' drops `volatile' qualifier
#version 460
layout(binding = 0, r32f) uniform volatile image2D a;
layout(binding = 1, r32f) uniform restrict image2D b;
layout(binding = 2, r32f) uniform readonly image2D c;
layout(binding = 3, r32f) uniform writeonly image2D d;
layout(binding = 4, r32f) uniform coherent image2D e;
void use(image2D i) {}
void use_volatile(volatile image2D i) {}
void use_read(readonly image2D i) {}
void use_array(image2D i[2]) {}
layout(location = 0) out vec4 color;
void main() { use(a); use(b); use(c); use(d); use(e); use_volatile(a); use_read(d); use_read(a); color = vec4(1.0); }
