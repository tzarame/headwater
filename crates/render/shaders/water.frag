#version 450
#extension GL_GOOGLE_include_directive : require

// Water mirrors its surroundings, the more so the flatter one looks at it. The rest is its own
// color, through which the ground is seen, the less the longer the way through the water is. Waves
// bend both. `docs/formats/materials.md`, 9.1. The beam of a lamp lights that color wherever it goes into
// the water, and the ground below it is lit already.

#include "surface.glsl"

// Only here: this picture cannot be read while it is drawn itself.
layout(set = 1, binding = 2) uniform sampler2D mirror;
// What was drawn before the water, and its depth.
layout(set = 1, binding = 5) uniform sampler2D behind;
layout(set = 1, binding = 6) uniform sampler2D behind_depth;
// In place of `normals`: pictures of waves that follow each other.
layout(set = 0, binding = 2) uniform sampler2DArray waves;

// The same places as in `map.frag`.
layout(location = 1) in vec4 uvs;
layout(location = 4) in vec3 place;
layout(location = 5) in vec3 normal;

// What the constants mean for water. Must match `Look::of_water` in `look.rs`.
// Pictures in a second, and how much waves bend what is mirrored and what is seen below.
#define RATE draw.glow.x
#define BENDS_MIRRORED draw.glow.y
#define BENDS_SEEN draw.glow.z
// After which way through the water its color begins to cover the ground, and after which it covers
// all. Both are 0 if that is unknown.
#define MURK vec2(draw.glow.w, draw.threshold)
// How far each of three layers moves in a second. The last two may be missing.
#define SHIFT draw.reflection.xy
#define SECOND_SHIFT draw.reflection.zw
#define THIRD_SHIFT vec2(draw.detail_scale, draw.detail_strength)

// Must match `SAME_HEIGHT` in `scene.rs`.
const float SAME_HEIGHT = 0.5;
// Where the way through the water is shorter than this, in units, waves bend less: the edge at the
// shore stays whole. A choice.
const float SHALLOW = 16.0;

// How much the waves lean, along u and along v. The alpha makes them weaker far away.
vec2 lean_of(vec2 uv, float number) {
    vec4 wave = texture(waves, vec3(uv, number));
    return (2.0 * wave.xy - 1.0) * wave.a;
}

vec2 lean() {
    float seconds = part.waves.x;
    float number = mod(floor(seconds * RATE), float(textureSize(waves, 0).z));
    vec2 sum = lean_of(uvs.zw + seconds * SHIFT, number);
    if (SECOND_SHIFT != vec2(0.0) || THIRD_SHIFT != vec2(0.0)) {
        sum += lean_of(uvs.zw + seconds * SECOND_SHIFT, number)
             + lean_of(uvs.zw + seconds * THIRD_SHIFT, number);
        sum /= 3.0;
    }
    return sum;
}

// How long the way is from the surface to what lies behind it at this place of the picture. Less
// than 0 if that is in front of the water.
float way_at(vec2 at, float to_surface) {
    float depth = textureLod(behind_depth, at, 0.0).r;
    return (part.waves.y * gl_FragCoord.w / max(depth, 1e-9) - 1.0) * to_surface;
}

void main() {
    vec3 n = normalize(normal);
#ifdef RAYS
    smooth_normal = n;
#endif
    vec3 look = place - part.eyes.xyz;
    float to_surface = length(look);
    look /= max(to_surface, 0.0001);
    float share = pow(1.0 - min(abs(dot(look, n)), 1.0), 5.0);
    vec2 bend = lean();
#ifdef RAYS
    // Any water shows what is really there, also at other heights and where nothing is level.
    n = faceforward(n, look, n);
    vec3 leaning = normalize(n + 0.5 * BENDS_MIRRORED * vec3(bend, 0.0));
    vec3 mirrored = seen_along(place, reflect(look, leaning), n);
    vec2 at = gl_FragCoord.xy * part.mirror.xy;
#else
    vec3 leaning = normalize(n + 0.5 * BENDS_MIRRORED * vec3(bend, 0.0));
    vec3 mirrored = texture(around, reflect(look, leaning)).rgb;
    // It is upside down.
    vec2 at = gl_FragCoord.xy * part.mirror.xy;
    vec3 exact = texture(mirror, vec2(at.x, 1.0 - at.y) + 0.5 * BENDS_MIRRORED * bend).rgb;
    if (part.mirror.w > 0.5 && n.z > 0.5 && abs(place.z - part.mirror.z) < SAME_HEIGHT) {
        mirrored = exact;
    } else if (!has(REFLECTS)) {
        share = 0.0;
    }
#endif

    float cover = draw.color.a;
    vec3 seen = vec3(0.0);
    bool has_behind = part.waves.z > 0.5;
    if (has_behind) {
        float way = way_at(at, to_surface);
        vec2 bent = at + 0.5 * BENDS_SEEN * bend * clamp(way / SHALLOW, 0.0, 1.0);
        // Beyond the edge of the picture it goes on mirrored.
        bent = 1.0 - abs(1.0 - abs(bent));
        float bent_way = way_at(bent, to_surface);
        if (bent_way > 0.0) {
            way = bent_way;
        } else {
            bent = at;
        }
        seen = textureLod(behind, bent, 0.0).rgb;
        if (MURK.y > MURK.x && n.z > 0.5) {
            cover = clamp((way - MURK.x) / (0.5 * (MURK.y - MURK.x)), 0.0, 1.0);
        }
    }
    float own = cover * (1.0 - share);
    float alpha = own + share;
    vec3 color = draw.color.rgb;
    if (has_beam()) {
#ifdef RAYS
        color *= 1.0 + lit_now(place, n, n, n, false, true);
#else
        color *= 1.0 + beam_at(place, n, n);
#endif
    }
    color = pow(color, vec3(1.0 / SCREEN));
    finish(vec4((color * own + mirrored * share) / max(alpha, 0.0001), alpha), place);
    if (has_behind) {
        // It has its fog already.
        result = vec4(mix(seen, result.rgb, result.a), 1.0);
    }
}
