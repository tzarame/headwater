#version 450
#extension GL_GOOGLE_include_directive : require

// Lets the light through the holes of a texture. What has none needs no shader for its shadow.

#include "draw.glsl"

layout(set = 0, binding = 0) uniform sampler2D base;

// The same place as in `map.vert`, `model.vert` and `moving.vert`.
layout(location = 1) in vec4 uvs;

void main() {
    if (texture(base, uvs.xy).a < draw.threshold) {
        discard;
    }
}
