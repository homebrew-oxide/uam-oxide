#version 460
layout(location = 0) in vec4 p;
layout(location = 1) flat in ivec4 i;
layout(location = 0) out vec4 color;
struct Maps { sampler2D albedo; sampler2DArray layers[2]; };
uniform Maps maps[3];
layout(binding = 12) uniform sampler2D grid[2][3][2];
layout(binding = 28) uniform sampler2D unbound[2];
layout(binding = 30) uniform isampler2D last[2];
void main() {
    color = texture(maps[i.x].albedo, p.xy) + texture(maps[i.y].layers[i.z], p.xyz) + texture(maps[2].layers[i.x], p.xyz);
    color += texture(grid[i.x][i.y][i.z], p.xy) + texture(grid[1][i.y][0], p.xy) + texture(grid[i.x][2][1], p.xy);
    color += texture(unbound[1], p.xy) + texture(last[i.w], p.xy) + textureGatherOffset(grid[i.w][0][1], p.xy, i.xy);
    color += texelFetch(maps[i.x].layers[1], i.xyz, 0) + vec4(textureSize(maps[i.z].albedo, 0), textureQueryLod(grid[0][i.x][i.y], p.xy));
}
