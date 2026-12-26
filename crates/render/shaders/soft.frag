#version 450

// Puts together what the solid things of a picture look like: their colors and what they reflect. One
// ray for each pixel is not enough for a reflection or a shadow that is not sharp, but its neighbours have
// sent out others: 16 of them that lie together have all directions, see `turn_of` in `rays.glsl`.

layout(set = 0, binding = 0) uniform sampler2D solid;
// The light that comes back, linear, and over how many pixels it is spread, 0 where nothing comes back.
layout(set = 0, binding = 1) uniform sampler2D shine;
// How much of the color is left, two numbers of the direction away from the surface, and how far away
// it is.
layout(set = 0, binding = 2) uniform sampler2D shade;

layout(push_constant) uniform Own {
    // 0 if no ray looks for shadows. Then nothing is in the shade, and there is nothing to smooth.
    uint has_shade;
};

layout(location = 0) out vec4 result;

// Must match `SCREEN` in `color.rs`.
const float SCREEN = 2.2;

// Along a slanted floor the distance changes from pixel to pixel.
vec2 slope;

// The mean of what lies around, up to so many pixels away, but only from the same surface. Those at the
// edge count half: then all of the 16 directions count equally if `reach` is a multiple of 2. None between
// may be left out, or a grid is seen. `is_light`: the light that comes back, from where there is any.
// Otherwise how much is left.
vec3 around(ivec2 here, vec4 own, int reach, bool is_light) {
    ivec2 last = textureSize(solid, 0) - 1;
    vec3 sum = vec3(0.0);
    float all = 0.0;
    int side = 2 * reach + 1;
    for (int number = 0; number < side * side; number++) {
        ivec2 beside = ivec2(number % side, number / side) - reach;
        vec2 way = vec2(beside);
        ivec2 there = clamp(here + beside, ivec2(0), last);
        vec4 other = texelFetch(shade, there, 0);
        float off = abs(other.w - own.w - dot(slope, way))
                  / (0.01 * own.w + 0.5 * dot(abs(slope), abs(way)) + 0.1);
        vec2 bent = other.yz - own.yz;
        float share = max(1.0 - off, 0.0) * max(1.0 - 8.0 * dot(bent, bent), 0.0);
        share *= (abs(beside.x) == reach ? 0.5 : 1.0) * (abs(beside.y) == reach ? 0.5 : 1.0);
        vec4 light = is_light ? texelFetch(shine, there, 0) : vec4(other.x);
        share *= light.a > 0.0 || !is_light ? 1.0 : 0.0;
        sum += share * light.rgb;
        all += share;
    }
    return sum / max(all, 0.0001);
}

void main() {
    ivec2 here = ivec2(gl_FragCoord.xy);
    vec4 own = texelFetch(shade, here, 0);
    vec4 light = texelFetch(shine, here, 0);
    slope = vec2(dFdx(own.w), dFdy(own.w));
    float left = has_shade != 0 ? around(here, own, 2, false).x : 1.0;
    vec3 back = light.a > 1.0 ? around(here, own, light.a < 6.0 ? 2 : 4, true) : light.rgb;
    vec3 color = pow(texelFetch(solid, here, 0).rgb, vec3(SCREEN)) * left + back;
    result = vec4(pow(min(color, 1.0), vec3(1.0 / SCREEN)), 1.0);
}
