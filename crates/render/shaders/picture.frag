#version 450

layout(set = 0, binding = 0) uniform sampler2D picture;

layout(location = 0) in vec2 uv;
// What the colors are multiplied with, and then their power.
layout(location = 1) in vec4 color;

layout(location = 0) out vec4 result;

void main() {
    result = vec4(pow(texture(picture, uv).rgb * color.rgb, vec3(color.a)), 1.0);
}
