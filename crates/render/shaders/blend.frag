#version 450

// How `script_intro` mixes two pictures: `docs/behaviour/opening.md`, 2.2. The formulas are choices of the
// engine.

layout(set = 0, binding = 0) uniform sampler2D picture;
layout(set = 1, binding = 0) uniform sampler2D second;

// Must match `Mix` in `overlay.rs`. It lies behind `Sizes`.
layout(push_constant) uniform Mix {
    layout(offset = 16) uvec2 modes;
    // How much of the second way of mixing counts.
    float share;
    bool has_second;
} how;

layout(location = 0) in vec2 uv;
// The fourth number is a power, as in `picture.frag`.
layout(location = 1) in vec4 color;

layout(location = 0) out vec4 result;

float grey(vec3 color) {
    return dot(color, vec3(0.299, 0.587, 0.114));
}

vec3 mixed(uint mode, vec3 a, vec3 b) {
    float bright = grey(a);
    // Where the first is neither bright nor dark one sees through it.
    float window = 1.0 - abs(2.0 * bright - 1.0);
    switch (mode) {
    case 0:
        return a * min(1.0, 1.5 - grey(b));
    case 1:
        return 1.0 - a + grey(b);
    case 2:
        return bright * b;
    case 3:
        return mix(vec3(bright), b, window);
    case 4:
        return mix(a, b, window);
    case 5:
        return b == vec3(0.0) ? floor(a * 3.0 + 0.5) / 3.0 : b;
    case 6:
        return a + b;
    case 7:
        return b;
    case 9:
        return mix(a, b, grey(b));
    default:
        return a;
    }
}

void main() {
    vec3 a = texture(picture, uv).rgb;
    // Nothing is black.
    vec3 b = how.has_second ? texture(second, uv).rgb : vec3(0.0);
    vec3 before = min(mixed(how.modes.x, a, b), 1.0);
    vec3 after = min(mixed(how.modes.y, a, b), 1.0);
    result = vec4(pow(mix(before, after, how.share), vec3(color.a)), 1.0);
}
