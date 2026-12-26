// What a ray meets, with its light, as the screen shows it. Only in the shaders that are built with
// RAYS, see `rays.rs`. Everything here stands in for a picture of the surroundings.

#include "lamps.glsl"
#include "tree.glsl"

vec3 lit_now(vec3 place, vec3 normal, vec3 beam_normal, vec3 off, bool has_glare, bool has_beam);

// Whether what rays find goes into pictures of its own, which `soft.frag` smooths.
layout(constant_id = 2) const uint SPLITS = 0;

// One ray for each pixel is not enough for anything that is not sharp. So the pixels of each 4 x 4 take
// turns with 16 directions, and `soft.frag` brings them together. `question` keeps two rays of the same
// pixel from going the same way.
float turn_of(uint question) {
    // Neighbours are far from each other in the order.
    const int ORDER[16] = int[](0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5);
    ivec2 at = (ivec2(gl_FragCoord.xy) + ivec2(question, question >> 2)) & 3;
    return float(ORDER[at.y * 4 + at.x]);
}

// The point of a disc with a radius of 1 whose turn it is.
vec2 on_disc(uint question) {
    if (SPLITS == 0) {
        // Nobody would smooth the grain.
        return vec2(0.0);
    }
    return disc_at(turn_of(question));
}

vec3 turned_aside(vec3 way, float most, uint question) {
    return normalize(way + most * (across(way) * on_disc(question)));
}

// Into the half of space above a surface, the more often the straighter up.
vec3 anywhere_above(vec3 normal, uint question) {
    vec2 at = on_disc(question);
    return normalize(across(normal) * at + sqrt(1.0 - dot(at, at)) * normal);
}

// The same light as in `model.frag`.
vec3 light_of_model(Record own, uint placed, uvec3 at, vec3 shares, vec3 place, vec3 n) {
    if ((own.kind & IS_MOVING) == 0 && number_at(own.vertices, at.x + 17) > 0.5) {
        uint from = own.vertices;
        return mat3(triple(from, at.x + 14), triple(from, at.y + 14), triple(from, at.z + 14)) * shares;
    }
    uint from;
    uint first = place_of(placed, from);
    vec3 share = n * n;
    vec3 sum = share.x * triple(from, first + (n.x < 0.0 ? 15 : 12))
             + share.y * triple(from, first + (n.y < 0.0 ? 21 : 18))
             + share.z * triple(from, first + (n.z < 0.0 ? 27 : 24));
    for (uint number = 30; number < 34; number++) {
        float lamp = number_at(from, first + number);
        if (lamp < 0.0) {
            break;
        }
        vec3 toward;
        vec3 color = light_of(lamps[int(lamp)], place, toward);
        float facing = dot(n, toward);
        if ((own.flags & IS_SOFT) != 0) {
            facing = 0.5 * facing + 0.5;
            facing *= facing;
        }
        sum += color * max(facing, 0.0);
    }
    return sum;
}

// The color of what was hit as the screen shows it, without fog, and how much it covers: nothing
// where it has a hole.
vec4 color_at(Hit hit, Record own, vec3 place, float width) {
    Thing thing = things[hit.thing];
    uvec3 at = corners(own, hit.triangle);
    vec3 shares = all_shares(hit.shares);
    float glow;
    vec4 color = painted_at(own, at, shares, width, glow);
    vec3 shine = own.color.rgb;
    if ((own.flags & IS_LIT) != 0) {
        vec3 n = normal_at(own, thing, hit.triangle, at, shares);
        vec3 falling;
        if ((own.kind & IS_MODEL) != 0) {
            falling = light_of_model(own, thing.placed, at, shares, place, n);
        } else {
            uint from = own.vertices;
            vec2 spot = mat3x2(pair(from, at.x + 10), pair(from, at.y + 10), pair(from, at.z + 10))
                      * shares;
            // As in `map.vert` where the map has no light.
            falling = spot.x >= 0.0 ? textureLod(light, spot, 0.0).rgb
                                    : vec3(0.65 + dot(n, vec3(0.08, 0.14, 0.25)));
        }
        shine *= falling + lit_now(place, n, n, n, true, part.beam.w > 0.0);
    }
    shine = mix(shine, own.glow, glow);
    float alpha = own.color.a * thing.opacity;
    if ((own.kind & HOW_MIXED) == CUTOUT && color.a < own.threshold) {
        alpha = 0.0;
    }
    if ((own.flags & USES_TEXTURE_ALPHA) != 0) {
        alpha *= color.a;
    }
    if ((own.flags & FADES) != 0) {
        uint from = own.vertices;
        // Strips have a color in place of a normal.
        color.rgb *= mat3(triple(from, at.x + 3), triple(from, at.y + 3), triple(from, at.z + 3)) * shares;
        alpha *= 1.0 - dot(of_corners(from, at, 13), shares);
    }
    color.rgb *= pow(max(shine, 0.0), vec3(1.0 / SCREEN));
    return vec4((own.kind & HOW_MIXED) == COVERING ? color.rgb : min(color.rgb, 1.0), alpha);
}

// How much of a point the fog covers. The distance is that in the map.
float fog_of(float distance, vec4 fog, vec4 range) {
    return clamp((distance - range.x) * range.y, 0.0, 1.0) * fog.a;
}

// A part of what the ray may meet on its way.
struct Stage {
    // Map, room or flat sky, see above.
    uint what;
    vec3 from;
    // How long the way to the eyes was already, and how many units of the map one unit here is.
    float before;
    float scale;
    vec4 fog;
    vec4 fog_range;
};

// Puts something over the color behind it: that becomes `kept` times itself and `added`.
void cover_with(vec4 color, uint how, inout vec3 added, inout vec3 kept) {
    if (how == ADDED) {
        added += kept * color.rgb * color.a;
    } else if (how == MODULATED) {
        kept *= color.rgb;
    } else if (how == MODULATED_TWICE) {
        kept *= 2.0 * color.rgb;
    } else {
        added += kept * color.rgb * color.a;
        kept *= 1.0 - color.a;
    }
}

// How far away it was, in the map.
float seen_distance = 0.0;

// What is seen from a place of the thing that is being drawn, as the screen shows it. `normal` tells
// where its surface faces.
//
// The ray goes from one thing to the next, the nearest first, until one hides the rest. It never asks
// about things that it may still pass: a software driver (llvmpipe of Mesa 25.0) crashes then.
vec3 seen_along(vec3 place, vec3 way, vec3 normal) {
    // Bumps can turn a ray into the wall itself.
    way = normalize(way - 2.0 * min(dot(way, normal), 0.0) * normal);
    float before = length(place - part.eyes.xyz);
    vec3 from = place + normal * (GAP + before * 0.0002);
    bool is_in_room = part.eyes.w != 1.0;
    Stage stage = Stage(is_in_room ? ROOM : MAP, from, before, part.eyes.w, part.fog, part.fog_range);
    vec3 color = cover.rgb;
    seen_distance = FAR;
    vec3 added = vec3(0.0), kept = vec3(1.0);
    // Of the stickers on the thing that hides the rest.
    vec3 own_added = vec3(0.0), own_kept = vec3(1.0);
    bool is_on_wall = false;
    float start = 0.0, end = FAR;
    for (int number = 0; number < MOST_STEPS; number++) {
        rayQueryEXT ray;
        uint what = is_on_wall ? stage.what << STICKERS
                  : stage.what == MAP ? DARKENS | CLEAR : stage.what;
        uint flags = gl_RayFlagsOpaqueEXT | ONE_SIDED;
        rayQueryInitializeEXT(ray, tree, flags, what, stage.from, start, way, end);
        while (rayQueryProceedEXT(ray)) {
        }
        uint kind = IS_WINDOW;
        Hit hit;
        Record own;
        if (rayQueryGetIntersectionTypeEXT(ray, true) != gl_RayQueryCommittedIntersectionNoneEXT) {
            hit = Hit(rayQueryGetIntersectionTEXT(ray, true),
                      rayQueryGetIntersectionInstanceIdEXT(ray, true), 0,
                      rayQueryGetIntersectionPrimitiveIndexEXT(ray, true),
                      rayQueryGetIntersectionBarycentricsEXT(ray, true));
            hit.record = things[hit.thing].first_record
                       + rayQueryGetIntersectionGeometryIndexEXT(ray, true);
            own = records[hit.record];
            kind = own.kind;
        } else if (is_on_wall) {
            break;
        }
        if ((kind & IS_WINDOW) != 0) {
            // The sky, or nothing at all.
            if (stage.what == FLAT || cover.a > 0.5) {
                break;
            }
            if (stage.what == MAP && room.w > 0.0 && (kind & IS_FLAT_WINDOW) == 0) {
                stage = Stage(ROOM, room.xyz + stage.from / room.w, stage.before / room.w, room.w,
                              room_fog, room_fog_range);
            } else {
                stage = Stage(FLAT, vec3(0.0), 0.0, 1.0, vec4(0.0), vec4(0.0));
            }
            start = 0.0;
            continue;
        }

        float distance = stage.before + hit.distance;
        vec4 seen = color_at(hit, own, stage.from + way * hit.distance, distance * pixel);
        uint how = kind & HOW_MIXED;
        // Where the fog covers all, nothing is added to it and nothing changes it.
        vec3 lost = how == ADDED ? vec3(0.0)
                  : how == MODULATED ? vec3(1.0)
                  : how == MODULATED_TWICE ? vec3(0.5) : stage.fog.rgb;
        seen.rgb = mix(seen.rgb, lost, fog_of(distance * stage.scale, stage.fog, stage.fog_range));
        start = hit.distance * 1.00001 + BEHIND;
        bool is_hole = how == CUTOUT && seen.a <= 0.0;
        if (is_on_wall) {
            // shortcut: of several stickers right on each other only one is seen.
            cover_with(seen, how, own_added, own_kept);
        } else if ((kind & IS_THIN) != 0 || is_hole || things[hit.thing].opacity < 1.0) {
            cover_with(seen, how, added, kept);
            if (max(kept.r, max(kept.g, kept.b)) < 0.01) {
                color = vec3(0.0);
                break;
            }
        } else {
            color = seen.rgb;
            seen_distance = distance * stage.scale - before * part.eyes.w;
            if (stage.what == FLAT) {
                break;
            }
            is_on_wall = true;
            start = max(hit.distance - ON_WALL, 0.0);
            end = hit.distance + ON_WALL;
        }
    }
    color = color * own_kept + own_added;
    return min(color * kept + added, 1.0);
}

float brightness(vec3 light) {
    return dot(light, vec3(0.2126, 0.7152, 0.0722));
}

// OUR CHOICE: the sun is a disc of half a degree seen from far away.
const float SUN = 0.01;
// Things that are nearer than this keep the light away that comes from everywhere.
const float TOUCH = 28.0;
// The light of a lamp that is a smaller share of all gets no ray.
const float LEAST_SHARE = 0.03;
// No more than so much of the baked light comes straight from lamps, whatever the numbers say: the rest
// has come back from walls, and without it a shadow would be a black hole.
const float MOST_DIRECT = 0.85;

// The way of a ray that asks whether the light of a lamp arrives, and how long it is. Not longer than 0: the
// lamp is right here.
vec3 way_to(Lamp lamp, vec3 from, uint question, out float end) {
    bool is_sun = lamp.kind < 0.5;
    vec3 way = is_sun ? -FAR * lamp.direction : lamp.place - from;
    float distance = max(length(way), 1.0);
    end = distance - AT_LAMP;
    return turned_aside(way / distance, is_sun ? SUN : (lamp.kind > 2.5 ? PIECE : BULB) / distance, question);
}

// Lamps whose shadows this pixel has found in another way, if any.
vec4 lamps_of_wall = vec4(-1.0);

// How much is left of the baked light of a place that does not move, near things that do. The light of
// each lamp was baked into it, and what comes from everywhere too, but none of these things.
float left_of_baked(vec3 place, vec3 normal, vec3 baked) {
    vec3 from = place + normal * OFF_MODEL;
    ivec3 cell = ivec3(floor((from - low_corner) / CELL));
    float all = brightness(baked);
    if (level < SHADOWS || all <= 0.0 || any(lessThan(cell, ivec3(0))) || any(greaterThanEqual(cell, CELLS))) {
        return 1.0;
    }
    uvec2 left = cells[cell.x + CELLS.x * (cell.y + CELLS.y * cell.z)];
    // How much of the light from everywhere is left, and how much of that of lamps is lost.
    float open = 1.0, lost = 0.0;
    bool is_touch = (left.y & IS_NEAR) != 0;
    left.y &= ~IS_NEAR;
    // One ray after the other: what is near, then for each lamp whether something that moves is in the way,
    // and if so whether a wall is there too. Then the light was never there.
    bool is_again = false;
    vec3 way = anywhere_above(normal, 7);
    float end = TOUCH, own = 0.0;
    for (int count = 0; count < 4 && (is_touch || is_again || left != uvec2(0));) {
        if (!is_touch && !is_again) {
            uint number = left.x != 0 ? findLSB(left.x) : 32 + findLSB(left.y);
            if (left.x != 0) {
                left.x &= left.x - 1;
            } else {
                left.y &= left.y - 1;
            }
            if (any(equal(lamps_of_wall, vec4(near_lamps[number])))) {
                continue;
            }
            Lamp lamp = lamps[near_lamps[number]];
            vec3 toward;
            own = brightness(light_of(lamp, from, toward)) * max(dot(normal, toward), 0.0);
            // Only walls have the light of a shining piece weaker to its sides.
            if (lamp.kind > 2.5) {
                own *= max(-dot(toward, lamp.direction), 0.0);
            }
            way = way_to(lamp, from, count + 1, end);
            if (own < LEAST_SHARE * all || end <= 0.0) {
                continue;
            }
        }
        Hit hit;
        Record what;
        bool is_hit = is_stopped(from, way, end, is_again ? MAP | DOORS : MOVES, hit, what);
        if (is_touch) {
            open = is_hit ? hit.distance / TOUCH : 1.0;
            is_touch = false;
        } else {
            lost += is_again && !is_hit ? own : 0.0;
            is_again = is_hit && !is_again;
            count += is_again ? 0 : 1;
        }
    }
    return (1.0 - min(lost / all, MOST_DIRECT)) * open;
}
