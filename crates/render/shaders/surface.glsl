// What the surfaces of the map and of models have in common.
//
// The picture holds what the screen shows, and textures hold colors in the same way. Only light is
// linear: a point of the screen is `color × (light) ^ (1 / 2.2)`.

#ifdef RAYS
#extension GL_EXT_ray_query : require
#extension GL_EXT_nonuniform_qualifier : require
#endif

#include "draw.glsl"

#include "looks.glsl"

// How it goes together with what is behind it. Must match `Mixing::number` in `scene.rs`.
layout(constant_id = 0) const uint MIXING = 0;
// See `DIRECTED_LIGHT` in `color.rs`.
layout(constant_id = 1) const float DIRECTED_LIGHT = 1.0;

layout(set = 0, binding = 0) uniform sampler2D base;
layout(set = 0, binding = 1) uniform sampler2D second;
layout(set = 0, binding = 2) uniform sampler2D normals;
layout(set = 0, binding = 3) uniform sampler2D second_normals;
layout(set = 0, binding = 4) uniform sampler2D detail;
layout(set = 0, binding = 5) uniform sampler2D mask;
layout(set = 0, binding = 6) uniform sampler2D light;
layout(set = 1, binding = 1) uniform samplerCube around;
// The picture that a beam throws, and how far it is from its lamp to the first thing.
layout(set = 1, binding = 3) uniform sampler2D spot;
layout(set = 1, binding = 4) uniform sampler2DShadow shadow;

layout(location = 0) out vec4 result;

#ifdef RAYS
// The direction away from the surface, as smooth as the model has it. Each shader sets it first.
vec3 smooth_normal;

// Numbers have so many steps up to a place in the map. With fewer than 16 of them from one pixel to the next
// nothing can be told from the difference.
const float FINEST = 16.0 / 8388608.0;

// That of the triangle at a place, on the side of the eyes. Through a lens that shows a few degrees of something
// near there is no telling, and the smooth one has to do: `d1_trainstation_01` begins like that.
vec3 flat_side(vec3 place) {
    vec3 dx = dFdx(place), dy = dFdy(place);
    vec3 most = abs(place);
    float least = FINEST * max(most.x, max(most.y, most.z));
    vec3 side = min(length(dx), length(dy)) < least ? smooth_normal : normalize(cross(dx, dy));
    return faceforward(side, place - part.eyes.xyz, side);
}
#endif

struct Paint {
    // As textures store it.
    vec4 color;
    // A factor for the light.
    vec3 detail;
    // How much of the light is that of the texture itself.
    float glow;
    float opacity;
};

bool has(uint flags) {
    return (draw.flags & flags) != 0;
}

// `share` is how much of the second texture is there, if it covers the first one.
Paint painted(vec2 uv, vec2 second_uv, float share) {
    Paint paint = Paint(texture(base, uv), vec3(1.0), 0.0, 1.0);
    float glow = paint.color.a;
    if (has(IS_SCREEN)) {
        // How bright the eye finds each color.
        float grey = dot(paint.color.rgb, vec3(0.30, 0.59, 0.11));
        paint.color = vec4(max(mix(vec3(grey), paint.color.rgb, draw.glow.a), 0.0), 1.0);
        second_uv += draw.reflection.xy;
    }
    if (has(HAS_SECOND)) {
        vec4 other = texture(second, second_uv);
        if (has(COVERS)) {
            paint.color = vec4(mixed(paint.color.rgb, other.rgb, share),
                               mix(paint.color.a, other.a, share));
            glow = paint.color.a;
        } else if (has(MULTIPLIES)) {
            paint.color.rgb *= other.rgb;
        } else if (has(IRIS)) {
            paint.color.rgb = mixed(paint.color.rgb, other.rgb, other.a * share);
        } else {
            glow = has(GLOW_ALPHA) ? other.a : other.r;
        }
    }
    if (has(GLOWS)) {
        paint.glow = glow;
    }
    if (draw.detail_strength != 0.0) {
        // Not turned into light: the middle of what a byte can hold changes nothing.
        vec3 other = 2.0 * texture(detail, uv * draw.detail_scale).rgb - 1.0;
        paint.detail = max(1.0 + draw.detail_strength * other, 0.0);
    }
    return paint;
}

// Only for materials that have normals. The alpha can tell which parts are shiny.
vec4 bump_at(vec2 uv, float blend) {
    vec4 texel = texture(normals, uv);
    if (has(COVERS)) {
        texel = mix(texel, texture(second_normals, uv), blend);
    }
    return texel;
}

#ifdef RAYS
// The same for a ray: so many levels smaller, which leaves out the grain. One ray for each pixel would
// make sparks of it, where a cubemap is too blurred to show any. A choice from pictures.
const float SMOOTHER = 5.0;
vec4 smooth_bump_at(vec2 uv, float blend) {
    vec4 texel = texture(normals, uv, SMOOTHER);
    if (has(COVERS)) {
        texel = mix(texel, texture(second_normals, uv, SMOOTHER), blend);
    }
    return texel;
}
#endif

// Along u, along v and away from the surface.
vec3 direction(vec3 bump) {
    vec3 normal = 2.0 * bump - 1.0;
    return normal / max(length(normal), 0.0001);
}

// How much the light from each of the three directions counts.
vec3 shares(vec3 bump) {
    if (has(HAS_SHARES)) {
        return bump;
    }
    const mat3 FROM = mat3(
        vec3(0.8164966, 0.0, 0.5773503),
        vec3(-0.4082483, 0.7071068, 0.5773503),
        vec3(-0.4082483, -0.7071068, 0.5773503)
    );
    vec3 share = max(direction(bump) * FROM, 0.0);
    share *= share;
    return DIRECTED_LIGHT * share / max(share.x + share.y + share.z, 0.0001);
}

#ifdef RAYS
#include "rays.glsl"

layout(location = 1) out vec4 shine_apart;
layout(location = 2) out vec4 shade_apart;
// Over how many pixels a reflection is spread.
float spread = 0.0;
// How much of the light that `show` gets is left, and light that comes on top of that, both to be
// smoothed. The second one counts for a white texture.
float left_over = 1.0;
vec3 bounced = vec3(0.0);

#endif

// The light that comes back from a shiny surface. `normal_alpha` is that of its normals.
vec3 reflected(Paint paint, vec2 uv, float normal_alpha, vec3 place, vec3 normal) {
    float share = 1.0;
    if (has(BASE_IS_MASK)) {
        share = 1.0 - paint.color.a;
    } else if (has(NORMALS_ARE_MASK)) {
        share = normal_alpha;
    } else if (has(HAS_MASK)) {
        share = texture(mask, uv).r;
    }
    vec3 way = reflect(place - part.eyes.xyz, normal);
    vec3 color = texture(around, way).rgb;
#ifdef RAYS
    // That of the triangle: the other one may be bent by bumps or smoothed.
    vec3 flat_normal = flat_side(place);
    float strength = share * max(draw.reflection.r, max(draw.reflection.g, draw.reflection.b));
    if (has(TRACES) && strength > LEAST_REFLECTION) {
        // A cubemap shows nothing smaller than one of its pixels, and the materials were made for that. So
        // a ray may leave the exact way by half of one.
        float most = SPLITS != 0 ? 0.25 * 3.14159265 / float(textureSize(around, 0).x) : 0.0;
        color = seen_along(place, turned_aside(normalize(way), most, 0), flat_normal);
        float to_surface = length(place - part.eyes.xyz);
        spread = max(spread, max(most * seen_distance / (to_surface + seen_distance) / pixel, 0.01));
    }
#endif
    color = pow(color, vec3(SCREEN));
    color = mix(color, color * color, draw.reflection.a);
    float grey = (color.r + color.g + color.b) / 3.0;
    color = max(mix(vec3(grey), color, draw.glow.a), 0.0);
    return draw.reflection.rgb * color * share;
}

bool has_beam() {
    return part.beam.w > 0.0 && has(TAKES_BEAM);
}

// The light of the beam at a place that faces it so much, if nothing is in the way.
vec3 beam_on(vec3 place, float facing) {
    vec4 at = part.beam_view * vec4(place, 1.0);
    float distance = max(length(part.beam.xyz - place), 1.0);
    // Behind the lamp, or nearer than it shines, or beside its picture, or too far away.
    if (at.w <= 0.0 || at.z > at.w || max(abs(at.x), abs(at.y)) >= at.w || distance >= part.beam.w || facing <= 0.0) {
        return vec3(0.0);
    }
    // No texture may choose its level here: the neighbours of this pixel may have left already.
    vec3 color = pow(textureLod(spot, 0.5 * at.xy / at.w + 0.5, 0.0).rgb, vec3(SCREEN));
    color *= part.beam_color.rgb * min(facing * part.beam_fall.z, 1.0) / max(distance * part.beam_fall.x, 1.0);
    return color * min((part.beam.w - distance) * part.beam_fall.y, 1.0);
}

// How the edge of the cone of a lamp that moves fades, a choice of the engine.
const float EDGE = 0.1;

// The light of lamps that move. `kind`: 1 for the map, 2 for a model.
vec3 shines_at(vec3 place, vec3 normal, uint kind) {
    vec3 sum = vec3(0.0);
    for (int n = 0; n < 12; n += 3) {
        vec4 lamp = part.shines[n], color = part.shines[n + 1], cone = part.shines[n + 2];
        if (lamp.w <= 0.0 || (uint(color.a) & kind) == 0) {
            continue;
        }
        vec3 way = lamp.xyz - place;
        float distance = max(length(way), 1.0);
        way /= distance;
        float share = max(1.0 - distance / lamp.w, 0.0) * max(dot(normal, way), 0.0);
        sum += color.rgb * share * smoothstep(cone.w, cone.w + EDGE, -dot(way, cone.xyz));
    }
    return sum;
}

// How much of the beam arrives, as the picture of its shadows tells. `off` leads away from the surface.
float beam_left(vec3 place, vec3 off) {
    // From a little before the surface, or it would cast shadows on itself.
    vec4 at = part.beam_view * vec4(place, 1.0);
    vec3 before = place + off * (2.0 * part.beam_fall.w * at.w + 0.25);
    at = part.beam_view * vec4(before, 1.0);
    vec3 there = vec3(0.5 * at.xy / at.w + 0.5, at.z / at.w);
    float lit = 0.0;
    for (int n = 0; n < 4; n++) {
        vec2 beside = part.beam_color.w * (vec2(n & 1, n >> 1) - 0.5);
        lit += 0.25 * textureLod(shadow, there + vec3(beside, 0.0), 0.0);
    }
    return lit;
}

#ifndef RAYS
// The light of a shot on something that faces `normal`.
vec3 glare_at(vec3 place, vec3 normal) {
    if (part.glare.w <= 0.0) {
        return vec3(0.0);
    }
    vec3 way = part.glare.xyz - place;
    float distance = max(length(way), 1.0);
    float share = max(1.0 - distance / part.glare.w, 0.0);
    return part.glare_color.rgb * share * share * max(dot(normal, way) / distance, 0.0);
}

// The light of the beam on something that faces `normal`. `flat_normal` is that of the surface as a whole.
vec3 beam_at(vec3 place, vec3 normal, vec3 flat_normal) {
    vec3 way = part.beam.xyz - place;
    float distance = max(length(way), 1.0);
    // What has two sides is seen from the back too, a leaf or a fence.
    float side = gl_FrontFacing ? 1.0 : -1.0;
    float facing = has(IS_LIT_EVENLY) ? 1.0 : side * dot(normal, way) / distance;
    vec3 color = beam_on(place, facing);
    if (color == vec3(0.0) || part.beam_color.w <= 0.0) {
        return color;
    }
    return color * beam_left(place, side * flat_normal);
}
#else
// The light of one source that shines only now, a shot, a flame or the beam, which is the last one, on a
// place that faces `normal`, if nothing is in the way. `way` leads to the source.
vec3 light_now(uint number, vec3 place, vec3 normal, out vec3 way, out float distance) {
    bool is_beam = number == shining_count;
    way = (is_beam ? part.beam.xyz : shining[number].place) - place;
    distance = max(length(way), 1.0);
    way /= distance;
    float facing = dot(normal, way);
    if (is_beam) {
        return beam_on(place, facing);
    }
    float share = max(1.0 - distance / shining[number].radius, 0.0);
    return shining[number].color * share * share * max(facing, 0.0);
}

// The light of all of them. What is in the way keeps it off. `off` leads away from the surface. A
// `beam_normal` of 0 means that the surface faces the beam everywhere.
vec3 lit_now(vec3 place, vec3 normal, vec3 beam_normal, vec3 off, bool has_glare, bool has_beam) {
    vec3 sum = vec3(0.0);
    for (uint number = has_glare ? 0 : shining_count; number < shining_count + (has_beam ? 1 : 0); number++) {
        vec3 facing = number < shining_count ? normal : beam_normal;
        if (facing == vec3(0.0)) {
            facing = normalize(part.beam.xyz - place);
        }
        vec3 way;
        float distance;
        vec3 color = light_now(number, place, facing, way, distance);
        if (color == vec3(0.0)) {
            continue;
        }
        if (level < SHADOWS) {
            // As without rays: a shot has no shadow, and the beam that of a picture.
            bool has_picture = number == shining_count && part.beam_color.w > 0.0;
            sum += has_picture ? color * beam_left(place, off) : color;
            continue;
        }
        // What is at the source belongs to it: a gun, or somebody who burns.
        if (!is_dark(place + off * OFF_MODEL, way, max(distance - AT_LAMP, 0.0), DARKENS)) {
            sum += color;
        }
    }
    return sum;
}

// That light on the surface that is drawn. `normal` and the one for the beam may be bent by bumps.
vec3 lit_now_here(vec3 place, vec3 normal, vec3 beam_normal, vec3 flat_normal) {
    // What has two sides is seen from the back too, a leaf or a fence.
    float side = gl_FrontFacing ? 1.0 : -1.0;
    beam_normal = has(IS_LIT_EVENLY) ? vec3(0.0) : side * beam_normal;
    return lit_now(place, normal, beam_normal, side * flat_normal, has(IS_LIT), has_beam());
}

// The same light after it came back once from a wall. `bounce.comp` has found 16 places for each source, and
// each pixel looks at one of them. That stands for a sixteenth of all that the source shines on, and for the
// whole of it after `soft.frag` has brought 16 pixels together.
vec3 bounce_at(vec3 place, vec3 normal) {
    vec3 from = place + normal * OFF_MODEL;
    vec3 sum = vec3(0.0);
    if (level < EVERYTHING) {
        return sum;
    }
    for (uint number = 0; number < shining_count + (part.beam.w > 0.0 ? 1 : 0); number++) {
        bool is_beam = number == shining_count;
        vec3 lamp = is_beam ? part.beam.xyz : shining[number].place;
        if (distance(lamp, place) >= 2.0 * (is_beam ? part.beam.w : shining[number].radius)) {
            continue;
        }
        // Such light has no edges. Pixels that get none of it count too, or the mean would be too bright.
        spread = max(spread, 3.0);
        uint at = NUMBERS_OF_BOUNCE * (16 * number + uint(turn_of(is_beam ? 13 : 9 + number)));
        float area = number_at(BOUNCES, at + 3);
        if (area <= 0.0) {
            continue;
        }
        vec3 there = triple(BOUNCES, at), facing = triple(BOUNCES, at + 4);
        vec3 toward = there - from;
        float far = max(dot(toward, toward), 1.0);
        toward /= sqrt(far);
        float seen = max(dot(normal, toward), 0.0) * max(-dot(facing, toward), 0.0);
        // Next to a wall the place would be too small for all that it stands for.
        float share = min(area * seen / (3.14159265 * far), 1.0);
        if (share < 0.002 || is_dark(from, toward, max(sqrt(far) - 1.0, 0.0), DARKENS)) {
            continue;
        }
        vec3 way;
        float distance;
        sum += share * triple(BOUNCES, at + 8) * light_now(number, there, facing, way, distance);
    }
    return sum;
}

// Only the light before was dimmed by `left_over`, and not what came on top of it.
void keep_added(vec3 before, vec3 after) {
    float added = brightness(max(after - before, 0.0));
    left_over = (left_over * brightness(before) + added) / max(brightness(before) + added, 0.0001);
}
#endif

// How much of a point the fog covers. The distance is that in the map.
float fog_at(vec3 place) {
    if (part.fog.a <= 0.0 || !has(HAS_FOG)) {
        return 0.0;
    }
    float distance = 1.0 / gl_FragCoord.w;
    if (part.fog_range.z > 0.5) {
        distance = length(place - part.eyes.xyz) * part.eyes.w;
    }
    return clamp((distance - part.fog_range.x) * part.fog_range.y, 0.0, 1.0) * part.fog.a;
}

// The last step for everything. The game mixes fog the way the screen shows it.
void finish(vec4 color, vec3 place) {
    float share = fog_at(place);
    // Where the fog covers all, nothing is added to it and nothing changes it.
    vec3 end = part.fog.rgb;
    if (MIXING == ADDED) {
        end = vec3(0.0);
    } else if (MIXING == MODULATED) {
        end = vec3(1.0);
    } else if (MIXING == MODULATED_TWICE) {
        end = vec3(0.5);
    }
    result = vec4(mix(color.rgb, end, share), color.a);
    if (MIXING == COVERING) {
        result.rgb *= color.a;
    }
}

// Comes last: no texture may be read after a pixel was discarded. The light is 1 for what has none.
void show(Paint paint, vec3 falling_light, vec3 reflection, vec3 place) {
#ifdef RAYS
    vec3 facing = flat_side(place);
#endif
    if (MIXING == CUTOUT && paint.color.a < draw.threshold) {
        discard;
    }
    vec3 shine = draw.color.rgb * falling_light;
    shine = mix(shine, draw.glow.rgb, paint.glow) * paint.detail;
    float alpha = draw.color.a * paint.opacity;
    if (has(USES_TEXTURE_ALPHA)) {
        alpha *= paint.color.a;
    }
    vec3 color = paint.color.rgb * pow(max(shine, 0.0), vec3(1.0 / SCREEN));
#ifdef RAYS
    // What a thing gives off itself is never in the shade.
    left_over = mix(left_over, 1.0, paint.glow);
    reflection += pow(paint.color.rgb, vec3(SCREEN)) * draw.color.rgb * (1.0 - paint.glow) * bounced;
#endif
#ifdef RAYS
    if (SPLITS != 0) {
        float left = 1.0 - fog_at(place);
        shine_apart = vec4(reflection * left, spread);
        // Two numbers are enough to tell surfaces apart.
        shade_apart = vec4(mix(1.0, left_over, left), facing.xy + facing.z, part.eyes.w / gl_FragCoord.w);
    } else
#endif
    if (has(REFLECTS)) {
        color = pow(pow(color, vec3(SCREEN)) + reflection, vec3(1.0 / SCREEN));
    }
    finish(vec4(MIXING == COVERING ? color : min(color, 1.0), alpha), place);
}
