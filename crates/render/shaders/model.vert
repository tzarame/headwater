#version 450
#extension GL_GOOGLE_include_directive : require

#include "draw.glsl"

layout(location = 0) in vec3 position;
layout(location = 1) in vec3 normal;
layout(location = 2) in vec4 uvs;
layout(location = 3) in vec4 tangent;
// The fourth number is 1 if the vertex has light of its own.
layout(location = 4) in vec4 own_light;

// For each place where the model stands: rows of a matrix, light from +x, -x, +y, -y, +z, -z, and
// numbers of lamps.
layout(location = 5) in vec4 row_x;
layout(location = 6) in vec4 row_y;
layout(location = 7) in vec4 row_z;
layout(location = 8) in vec3 cube[6];
layout(location = 14) in vec4 lamps;

layout(location = 0) out vec4 out_light;
layout(location = 1) out vec4 out_uvs;
layout(location = 2) out vec3 out_normal;
layout(location = 3) out vec4 out_tangent;
layout(location = 4) out vec3 out_place;
layout(location = 5) flat out vec4 out_lamps;
layout(location = 6) flat out vec3 out_cube[6];

void main() {
    mat3x4 matrix = mat3x4(row_x, row_y, row_z);
    out_place = vec4(position, 1.0) * matrix;
    gl_Position = part.view * vec4(out_place, 1.0);
    out_light = own_light;
    out_uvs = uvs;
    out_normal = vec4(normal, 0.0) * matrix;
    out_tangent = vec4(vec4(tangent.xyz, 0.0) * matrix, tangent.w);
    out_lamps = lamps;
    out_cube = cube;
}
