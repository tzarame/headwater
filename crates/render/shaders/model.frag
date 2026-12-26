#version 450
#extension GL_GOOGLE_include_directive : require

#include "surface.glsl"
#ifndef RAYS
#include "lamps.glsl"
#endif

layout(location = 0) in vec4 own_light;
// For the base texture and for the second one.
layout(location = 1) in vec4 uvs;
layout(location = 2) in vec3 normal;
// The fourth number tells on which side of it v grows. For an eye it is how far in front of its
// middle the point lies.
layout(location = 3) in vec4 tangent;
// In the space of the map.
layout(location = 4) in vec3 place;
// Numbers of the lamps that light the model the most. Negative where there is none.
layout(location = 5) flat in vec4 own_lamps;
layout(location = 6) flat in vec3 cube[6];

vec3 lit_by(Lamp lamp, vec3 place, vec3 n) {
    vec3 toward;
    vec3 color = light_of(lamp, place, toward);
    float facing = dot(n, toward);
    if (has(IS_SOFT)) {
        facing = 0.5 * facing + 0.5;
        facing *= facing;
    }
    return color * max(facing, 0.0);
}

// Light from everywhere around and straight from lamps. All models get theirs here, whether they
// move or not.
vec3 light_at(vec3 place, vec3 n) {
    vec3 share = n * n;
    vec3 sum = share.x * (n.x < 0.0 ? cube[1] : cube[0])
             + share.y * (n.y < 0.0 ? cube[3] : cube[2])
             + share.z * (n.z < 0.0 ? cube[5] : cube[4]);
#ifdef RAYS
    // What is near keeps some of that away, and what is in the way all that a lamp gives.
    vec3 flat_normal = flat_side(place);
    vec3 from = place + flat_normal * OFF_MODEL;
    // The baked light of the walls around knows nothing of doors, and a thing must not be darker than they are.
    uint keeps_lamps_off = has_walls != 0 ? DARKENS : MAP | MOVES;
    vec3 whole = sum, color = vec3(0.0);
    vec3 way = anywhere_above(flat_normal, 7);
    float end = TOUCH;
    // Nobody would smooth what has only one direction here.
    for (int number = SPLITS != 0 && level >= SHADOWS ? -1 : 0; number < 4; number++) {
        if (number >= 0) {
            if (own_lamps[number] < 0.0) {
                break;
            }
            Lamp lamp = lamps[int(own_lamps[number])];
            color = lit_by(lamp, place, n);
            whole += color;
            way = way_to(lamp, from, number + 1, end);
            if (level < SHADOWS || end <= 0.0 || brightness(color) <= LEAST_SHARE * brightness(whole)) {
                sum += color;
                continue;
            }
        }
        Hit hit;
        Record own;
        bool is_hit = is_stopped(from, way, end, number < 0 ? DARKENS : keeps_lamps_off, hit, own);
        if (number < 0) {
            sum *= is_hit ? hit.distance / TOUCH : 1.0;
        } else if (!is_hit) {
            sum += color;
        }
    }
    if (SPLITS != 0) {
        left_over = min(brightness(sum) / max(brightness(whole), 0.0001), 1.0);
        return whole;
    }
#else
    for (int number = 0; number < 4 && own_lamps[number] >= 0.0; number++) {
        sum += lit_by(lamps[int(own_lamps[number])], place, n);
    }
#endif
    return sum;
}

void main() {
    // Only an iris covers something here, and only on the front of the eye.
    float share = has(IRIS) && tangent.w > 0.0 ? 1.0 : 0.0;
    Paint paint = painted(uvs.xy, uvs.zw, share);
    vec3 flat_normal = normalize(normal);
    vec3 n = flat_normal;
#ifdef RAYS
    smooth_normal = n;
#endif
    // Where a mirror would face.
    vec3 mirror = n;
    float normal_alpha = 1.0;
    if (has(HAS_NORMALS)) {
        vec3 along_u = tangent.xyz - n * dot(n, tangent.xyz);
        along_u /= max(length(along_u), 0.0001);
        vec3 along_v = cross(n, along_u) * sign(tangent.w);
        vec4 bump = bump_at(uvs.xy, 0.0);
        mat3 surface = mat3(along_u, along_v, n);
        n = surface * direction(bump.rgb);
#ifdef RAYS
        mirror = has(TRACES) ? surface * direction(smooth_bump_at(uvs.xy, 0.0).rgb) : n;
#else
        mirror = n;
#endif
        normal_alpha = bump.a;
    }
    vec3 reflection = vec3(0.0);
    if (has(REFLECTS)) {
        reflection = reflected(paint, uvs.xy, normal_alpha, place, mirror);
    }
    vec3 falling = own_light.a > 0.5 ? own_light.rgb : light_at(place, n);
#ifdef RAYS
    if (own_light.a > 0.5 && SPLITS != 0 && has(IS_LIT)) {
        left_over = left_of_baked(place, flat_normal, falling);
    }
    vec3 before = has(IS_LIT) ? falling + shines_at(place, n, 2) : vec3(1.0);
    falling = before + lit_now_here(place, n, n, flat_normal);
    keep_added(before, falling);
    if (SPLITS != 0 && has(IS_LIT)) {
        bounced = bounce_at(place, flat_normal);
    }
#else
    falling = has(IS_LIT) ? falling + glare_at(place, n) + shines_at(place, n, 2) : vec3(1.0);
    if (has_beam()) {
        falling += beam_at(place, n, flat_normal);
    }
#endif
    show(paint, falling, reflection, place);
}
