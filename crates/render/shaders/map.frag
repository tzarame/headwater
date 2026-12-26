#version 450
#extension GL_GOOGLE_include_directive : require

#include "surface.glsl"

layout(location = 0) in vec3 own_light;
// For the textures with colors, and for those with normals.
layout(location = 1) in vec4 uvs;
// For strips, which have no second texture, it tells how much of them is gone.
layout(location = 2) in float blend;
layout(location = 3) in vec3 light_place;
// In the space where things are drawn.
layout(location = 4) in vec3 place;
layout(location = 5) in vec3 normal;

// 0 is the light without a direction.
vec3 light_from(float number) {
    vec2 place = light_place.xy + vec2(number * light_place.z, 0.0);
    return textureLod(light, place, 0.0).rgb;
}

// The directions in which u and v grow are found by comparing neighbouring pixels.
vec3 bumped(vec3 bump, vec3 n) {
    vec2 normal_uv = uvs.zw;
    vec3 dx = dFdx(place), dy = dFdy(place);
    vec2 du = dFdx(normal_uv), dv = dFdy(normal_uv);
    vec3 along_u = cross(dy, n) * du.x + cross(n, dx) * dv.x;
    vec3 along_v = cross(dy, n) * du.y + cross(n, dx) * dv.y;
    // Their sign is that of the side from which the picture shows the surface.
    float side = dot(cross(dx, dy), n) < 0.0 ? -1.0 : 1.0;
    float size = max(dot(along_u, along_u), dot(along_v, along_v));
    float scale = side / sqrt(max(size, 1e-30));
    return normalize(mat3(along_u * scale, along_v * scale, n) * direction(bump));
}

#ifdef RAYS
// How much of each lamp of a wall has reached a sample of the baked light.
vec4 reached(uint sample_number) {
    return unpackUnorm4x8(floatBitsToUint(number_at(REACHED, 2 * sample_number + 1)));
}

float strength_at(uint sample_number) {
    return float(floatBitsToUint(number_at(REACHED, 2 * sample_number)) >> 24) / 255.0;
}

// How much brighter or darker the baked light of a wall is with the shadows that its lamps cast now. Only the
// difference between now and then counts: where the shadows are the same, nothing changes. `baked` is the light
// without a direction: bumps would make this so uneven that smoothing it leaves them too deep.
//
// shortcut: the color stays, so the shadow of a red lamp in white light is grey. Keep the difference as a
// color, and smooth that, if it is ever seen.
float lamps_on_wall(vec3 baked, vec3 n) {
    uint width = textureSize(light, 0).x;
    vec2 spot = max(light_place.xy * vec2(textureSize(light, 0)) - 0.5, 0.0);
    uint first = uint(spot.y) * width + uint(spot.x);
    uint wall = floatBitsToUint(number_at(REACHED, 2 * first)) & 0xffffff;
    if (wall == 0) {
        return 1.0;
    }
    vec2 between = fract(spot);
    float strength = mix(mix(strength_at(first), strength_at(first + 1), between.x),
                         mix(strength_at(first + width), strength_at(first + width + 1), between.x), between.y);
    vec4 then = mix(mix(reached(first), reached(first + 1), between.x),
                    mix(reached(first + width), reached(first + width + 1), between.x), between.y);
    vec3 from = place + n * OFF_MODEL;
    float all = max(brightness(baked), 0.0001), now = all;
    for (int number = 0; number < 4; number++) {
        float lamp_number = number_at(WALLS, NUMBERS_OF_WALL * (wall - 1) + 5 * number + 4);
        if (lamp_number < 0.0) {
            break;
        }
        lamps_of_wall[number] = lamp_number;
        Lamp lamp = lamps[int(lamp_number)];
        vec3 toward;
        float own_light = strength * brightness(light_of(lamp, place, toward)) * max(dot(n, toward), 0.0);
        // Only walls have the light of a shining piece weaker to its sides.
        if (lamp.kind > 2.5) {
            own_light *= max(-dot(toward, lamp.direction), 0.0);
        }
        if (own_light <= LEAST_SHARE * all) {
            continue;
        }
        float end;
        vec3 way = way_to(lamp, from, number + 1, end);
        bool is_lit = end <= 0.0 || !is_dark(from, way, end, DARKENS);
        now += (float(is_lit) - then[number]) * own_light;
    }
    // The picture of the colors is not exact enough for more.
    return clamp(now / all, 1.0 - MOST_DIRECT, 8.0);
}
#endif

void main() {
    vec3 n = normalize(normal);
#ifdef RAYS
    smooth_normal = n;
#endif
    vec2 uv = uvs.xy, normal_uv = uvs.zw;
    // Only a texture that multiplies lies in its own way, and it has no normals beside it.
    Paint paint = painted(uv, has(MULTIPLIES) ? normal_uv : uv, blend);
    vec4 bump = has(HAS_NORMALS) ? bump_at(normal_uv, blend) : vec4(0.0);
    // Negative places mean that the light does not come from the map.
    vec3 falling = own_light;
    if (light_place.x >= 0.0) {
        if (has(HAS_NORMALS) && light_place.z > 0.0) {
            vec3 share = shares(bump.rgb);
            falling = share.x * light_from(1.0) + share.y * light_from(2.0)
                    + share.z * light_from(3.0);
        } else {
            falling = light_from(0.0);
        }
    }
    // Normals that hold shares of light tell no direction, so there the surface counts as flat.
    vec3 facing = n;
    if (has(HAS_DIRECTIONS) && (has(REFLECTS) || has_beam())) {
        facing = bumped(bump.rgb, n);
    }
#ifdef RAYS
    if (SPLITS != 0 && has(IS_LIT) && light_place.x >= 0.0) {
        if (has_walls != 0) {
            left_over = lamps_on_wall(light_from(0.0), n);
        }
        left_over *= left_of_baked(place, n, light_from(0.0));
    }
    vec3 before = has(IS_LIT) ? falling + shines_at(place, n, 1) : vec3(1.0);
    falling = before + lit_now_here(place, n, facing, n);
    keep_added(before, falling);
    if (SPLITS != 0 && has(IS_LIT)) {
        bounced = bounce_at(place, n);
    }
#else
    falling = has(IS_LIT) ? falling + glare_at(place, n) + shines_at(place, n, 1) : vec3(1.0);
    if (has_beam()) {
        falling += beam_at(place, facing, n);
    }
#endif
    vec3 reflection = vec3(0.0);
    if (has(REFLECTS)) {
#ifdef RAYS
        if (has(HAS_DIRECTIONS) && has(TRACES)) {
            facing = bumped(smooth_bump_at(normal_uv, blend).rgb, n);
        }
#endif
        reflection = reflected(paint, uv, bump.a, place, facing);
    }
    if (has(FADES)) {
        paint.opacity = 1.0 - blend;
        // Strips have a color in place of a normal.
        paint.color.rgb *= normal;
    }
    show(paint, falling, reflection, place);
}
