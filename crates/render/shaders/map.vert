#version 450
#extension GL_GOOGLE_include_directive : require

#include "draw.glsl"

layout(location = 0) in vec3 position;
layout(location = 1) in vec3 normal;
layout(location = 2) in vec4 uvs;
layout(location = 3) in vec3 light_place;
layout(location = 4) in float blend;

layout(location = 0) out vec3 out_light;
layout(location = 1) out vec4 out_uvs;
layout(location = 2) out float out_blend;
layout(location = 3) out vec3 out_light_place;
layout(location = 4) out vec3 out_place;
layout(location = 5) out vec3 out_normal;

// Stands in where the map has no light: every direction gets its own brightness, so that shapes can
// be told apart. Up is the brightest.
float shade(vec3 normal) {
    return 0.65 + dot(normal, vec3(0.08, 0.14, 0.25));
}

void main() {
    out_place = vec4(position, 1.0) * draw.way;
    gl_Position = part.view * vec4(out_place, 1.0);
    out_normal = vec4(normal, 0.0) * draw.way;
    out_light = vec3(shade(normal));
    out_uvs = uvs;
    out_blend = blend;
    out_light_place = light_place;
}
