#version 450
#extension GL_GOOGLE_include_directive : require

#include "draw.glsl"

// For each bone the rows of a matrix that takes vertices from the file to their place in the map.
// Must match MAX_BONES in `moving.rs`.
layout(set = 2, binding = 0) uniform Pose {
    mat3x4 bones[256];
} pose;

layout(location = 0) in vec3 position;
layout(location = 1) in vec3 normal;
layout(location = 2) in vec4 uvs;
layout(location = 3) in vec4 tangent;
// How much the vertex follows each of its bones, together 1.
layout(location = 4) in vec3 shares;
// As in `model.vert`.
layout(location = 5) in vec3 cube[6];
layout(location = 11) in vec4 lamps;
layout(location = 12) in uvec4 bones;

// The same as in `model.vert`.
layout(location = 0) out vec4 out_light;
layout(location = 1) out vec4 out_uvs;
layout(location = 2) out vec3 out_normal;
layout(location = 3) out vec4 out_tangent;
layout(location = 4) out vec3 out_place;
layout(location = 5) flat out vec4 out_lamps;
layout(location = 6) flat out vec3 out_cube[6];

void main() {
    mat3x4 matrix = shares.x * pose.bones[bones.x]
                  + shares.y * pose.bones[bones.y]
                  + shares.z * pose.bones[bones.z];
    out_place = vec4(position, 1.0) * matrix;
    gl_Position = part.view * vec4(out_place, 1.0);
    // Things that move have no light of their own.
    out_light = vec4(0.0);
    out_uvs = uvs;
    vec4 turned = tangent;
    if (bones.w > 0u) {
        // An iris: the point on the eye as seen along the axes of an eye that has turned to the left
        // and down. The tangent holds how large the picture is and how far the point is in front.
        vec4 eyes = pose.bones[bones.w][0];
        vec3 at = vec3((uvs.z - 0.5) / tangent.x, (0.5 - uvs.w) / tangent.x, tangent.w);
        at.xz = vec2(at.x * eyes.y - at.z * eyes.x, at.z * eyes.y + at.x * eyes.x);
        at.yz = vec2(at.y * eyes.w + at.z * eyes.z, at.z * eyes.w - at.y * eyes.z);
        out_uvs.zw = vec2(0.5 + tangent.x * at.x, 0.5 - tangent.x * at.y);
        turned.w = at.z;
    }
    out_normal = vec4(normal, 0.0) * matrix;
    out_tangent = vec4(vec4(turned.xyz, 0.0) * matrix, turned.w);
    out_lamps = lamps;
    out_cube = cube;
}
