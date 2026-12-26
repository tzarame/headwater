// Triangles, buffers and the search for what stops a ray. Also for shaders that draw nothing. Built with
// RAYS, see `rays.rs`.

#include "looks.glsl"

// Triangles with one material. Must match `Record` in `rays.rs`.
struct Record {
    vec4 color;
    vec3 glow;
    float threshold;
    // `NO_INDICES`: the corners follow each other.
    uint first_index;
    int first_vertex;
    // Number of the buffer with the vertices.
    uint vertices;
    // Where the corners are that the bones have moved, counted in numbers.
    uint moved;
    uint flags;
    // Number of the base texture. The second one follows.
    uint texture_number;
    uint kind;
    uint rest;
};

// One place where some of them stand. Must match `Thing` in `rays.rs`.
struct Thing {
    // Number of a `Placed` of `scene.rs`, `OF_FRAME` if it is one of this frame.
    uint placed;
    uint first_record;
    float opacity;
    uint rest;
};

// `level`. Each one shows also what those before it do. Must match `RayLevel` in `rays.rs`.
const uint REFLECTIONS = 1;
const uint SHADOWS = 2;
const uint EVERYTHING = 3;

const uint NO_INDICES = 0xffffffff;
const uint OF_FRAME = 0x80000000;

// `Record.kind`. Must match `rays.rs`. The lowest bits hold how it mixes with what is behind it.
const uint HOW_MIXED = 0x7;
const uint IS_MODEL = 0x8;
const uint IS_MOVING = 0x10;
const uint IS_WINDOW = 0x20;
const uint IS_FLAT_WINDOW = 0x40;
// It hides nothing: glass, a flame, a sticker.
const uint IS_THIN = 0x80;

// What a ray may meet: the map, the room of the 3D sky, the flat sky, and so many bits higher the
// stickers in each of them. Must match `rays.rs`.
const uint MAP = 0x1;
const uint ROOM = 0x2;
const uint FLAT = 0x4;
const uint STICKERS = 3;
// Models that can move: the baked light of the map knows nothing of them.
const uint MOVES = 0x40;
// What casts no shadow: thin things, and models of which the map says so, often because a lamp is inside.
const uint CLEAR = 0x80;
// Doors and all else of brushes that is an entity: the baked light knows nothing of them either. The bit would
// be that of stickers in the flat sky, which has none.
const uint DOORS = 0x20;
// What keeps light off now.
const uint DARKENS = MAP | MOVES | DOORS;

const uint NUMBERS_OF_MAP = 14;
const uint NUMBERS_OF_MODEL = 18;
const uint NUMBERS_OF_PLACE = 34;
// The corners of all triangles go around the other way than rays expect it, so this leaves out those
// that are seen from behind.
const uint ONE_SIDED = gl_RayFlagsCullFrontFacingTrianglesEXT;
// Longer than any way through a map.
const float FAR = 100000.0;
// A ray starts so far from its surface, in units, and stickers lie at most so far from their wall.
const float GAP = 0.1;
const float ON_WALL = 0.5;
// After something that hides nothing a ray goes on so far behind it.
const float BEHIND = 0.02;
// So many things a ray may meet. More holes, panes and flames one behind the other end it.
const int MOST_STEPS = 32;
// No ray for a reflection that is weaker than this. One step of a dark color is 0.0005.
const float LEAST_REFLECTION = 0.0005;

layout(set = 3, binding = 0) uniform accelerationStructureEXT tree;
layout(std430, set = 3, binding = 1) readonly buffer Records {
    Record records[];
};
// Cells around the eyes. Each has a bit for each of `near_lamps` whose light something that moves can keep
// off there, and the last bit tells that such a thing is near. Must match `shades.rs`.
const float CELL = 128.0;
const ivec3 CELLS = ivec3(32, 32, 16);
const uint IS_NEAR = 0x80000000;

// A light that is there only now, a shot or a flame. Must match `Shining` in `rays.rs`.
struct Shining {
    vec3 place;
    float radius;
    vec3 color;
    float rest;
};
const uint MOST_SHINING = 4;

layout(std430, set = 3, binding = 2) readonly buffer Things {
    // The camera in the room of the 3D sky, and how many times smaller the room is. 0: no room.
    vec4 room;
    // Its fog as in `Part`.
    vec4 room_fog;
    vec4 room_fog_range;
    // What lies behind everything, and 1 if that is in place of the sky.
    vec4 cover;
    // The size of a pixel at a distance of 1.
    float pixel;
    uint last_texture;
    uint shining_count;
    // Whether rays find the shadows of lamps on walls, see `WALLS`.
    uint has_walls;
    vec3 low_corner;
    // How much rays show, see `REFLECTIONS`.
    uint level;
    Shining shining[MOST_SHINING];
    uint near_lamps[64];
    uvec2 cells[CELLS.x * CELLS.y * CELLS.z];
    Thing things[];
};
// Which of the buffers with numbers is which. Must match `rays.rs`, which tells those with vertices.
const uint INDICES = 5;
const uint STILL_PLACES = 6;
const uint PLACES = 7;
const uint MOVED = 8;
// Only while rays find the shadows of lamps on walls: all samples of the baked light, up to four lamps for
// each wall, and two numbers for each sample: that of its wall, from 1, with how strong the lamps are there in
// the highest 8 bits, and how much of each lamp has reached it.
const uint LUXELS = 9;
const uint WALLS = 10;
const uint REACHED = 11;
// Where the light of shots, flames and the beam meets walls: 16 places for each source, see `bounce.comp`.
const uint BOUNCES = 12;
const uint BUFFERS = 13;
// Of each lamp its place, its kind and its number, negative where there is none.
const uint NUMBERS_OF_WALL = 20;
// The place and what it stands for, 0 if there is none; how it faces; its color. Each takes four.
const uint NUMBERS_OF_BOUNCE = 12;

// Vertices, indices and places as plain numbers. In buffers with an end: whatever is wrong, nothing
// can be read outside of them.
layout(std430, set = 3, binding = 3) readonly buffer Numbers {
    float at[];
} numbers[BUFFERS];
// The same two at a time, for places that are even.
layout(std430, set = 3, binding = 3) readonly buffer Pairs {
    vec2 at[];
} pairs[BUFFERS];
layout(set = 3, binding = 4) uniform sampler2D textures[];


struct Hit {
    float distance;
    uint thing;
    uint record;
    uint triangle;
    vec2 shares;
};


float number_at(uint from, uint at) {
    return numbers[nonuniformEXT(from)].at[at];
}

vec2 pair(uint from, uint at) {
    return vec2(number_at(from, at), number_at(from, at + 1));
}

vec2 even_pair(uint from, uint at) {
    return pairs[nonuniformEXT(from)].at[at >> 1];
}

vec3 triple(uint from, uint at) {
    return vec3(pair(from, at), number_at(from, at + 2));
}

// The same number of all three corners.
vec3 of_corners(uint from, uvec3 at, uint number) {
    return vec3(number_at(from, at.x + number), number_at(from, at.y + number),
                number_at(from, at.z + number));
}

// Where the numbers of the three corners begin.
uvec3 corners(Record own, uint triangle) {
    uvec3 all = 3 * triangle + uvec3(0, 1, 2);
    if (own.first_index != NO_INDICES) {
        all = floatBitsToUint(triple(INDICES, own.first_index + all.x));
    }
    return (all + own.first_vertex)
         * ((own.kind & IS_MODEL) != 0 ? NUMBERS_OF_MODEL : NUMBERS_OF_MAP);
}

vec3 all_shares(vec2 shares) {
    return vec3(1.0 - shares.x - shares.y, shares);
}

// Never a number without a texture: some drivers read textures even for pixels whose ray has met
// nothing, and the number is anything then.
uint known(uint number) {
    return min(number, last_texture);
}


// A shadow is never seen as sharp as the thing itself, so one level of the texture will do for all.
float alpha_at(Record own, Hit hit) {
    uvec3 at = corners(own, hit.triangle);
    uint from = own.vertices;
    mat3x2 uvs = mat3x2(even_pair(from, at.x + 6), even_pair(from, at.y + 6), even_pair(from, at.z + 6));
    return textureLod(textures[nonuniformEXT(known(own.texture_number))], uvs * all_shares(hit.shares),
                      1.0).a;
}

// The nearest thing of this kind that stops a ray. What has holes, and what is thin, lets it through.
//
// Compilers put all of this in every place that calls it, and need long for that: keep those few.
bool is_stopped(vec3 from, vec3 way, float end, uint what, out Hit hit, out Record own) {
    float start = 0.0;
    for (int number = 0; number < 8; number++) {
        rayQueryEXT ray;
        rayQueryInitializeEXT(ray, tree, gl_RayFlagsOpaqueEXT | ONE_SIDED, what, from, start, way, end);
        while (rayQueryProceedEXT(ray)) {
        }
        if (rayQueryGetIntersectionTypeEXT(ray, true) == gl_RayQueryCommittedIntersectionNoneEXT) {
            return false;
        }
        hit = Hit(rayQueryGetIntersectionTEXT(ray, true), rayQueryGetIntersectionInstanceIdEXT(ray, true), 0,
                  rayQueryGetIntersectionPrimitiveIndexEXT(ray, true),
                  rayQueryGetIntersectionBarycentricsEXT(ray, true));
        Thing thing = things[hit.thing];
        hit.record = thing.first_record + rayQueryGetIntersectionGeometryIndexEXT(ray, true);
        own = records[hit.record];
        // Behind a window there is only the sky.
        if ((own.kind & IS_WINDOW) != 0) {
            return false;
        }
        if ((own.kind & IS_THIN) == 0 && thing.opacity >= 1.0
            && ((own.kind & HOW_MIXED) != CUTOUT || alpha_at(own, hit) >= own.threshold)) {
            return true;
        }
        start = hit.distance * 1.00001 + BEHIND;
    }
    return false;
}

bool is_dark(vec3 from, vec3 way, float end, uint what) {
    Hit hit;
    Record own;
    return is_stopped(from, way, end, what, hit, own);
}


// What is so near to a lamp belongs to it and hides nothing.
const float AT_LAMP = 16.0;

// Rays start so far from a surface, or models with few triangles would shade themselves.
const float OFF_MODEL = 0.6;

// OUR CHOICES, in units: a lamp is a ball of this size, and a shining piece of a wall a larger one. That makes
// the edges of shadows soft.
const float BULB = 3.0;
const float PIECE = 12.0;

// One of 16 points of a disc with a radius of 1.
vec2 disc_at(float number) {
    float turn = 2.399963 * number;
    return sqrt((number + 0.5) / 16.0) * vec2(cos(turn), sin(turn));
}

// Two directions across this one.
mat2x3 across(vec3 way) {
    vec3 aside = normalize(cross(way, abs(way.z) < 0.9 ? vec3(0.0, 0.0, 1.0) : vec3(1.0, 0.0, 0.0)));
    return mat2x3(aside, cross(way, aside));
}

// The level of a texture that fits a pixel which is so wide where the ray ends: how many units of
// the texture there are in one of the map.
float level_of(uint number, mat3x2 uvs, mat3 places, float width) {
    vec2 size = vec2(textureSize(textures[nonuniformEXT(known(number))], 0));
    vec2 a = (uvs[1] - uvs[0]) * size, b = (uvs[2] - uvs[0]) * size;
    float texels = abs(a.x * b.y - a.y * b.x);
    float area = length(cross(places[1] - places[0], places[2] - places[0]));
    return log2(max(width * sqrt(texels / max(area, 1e-9)), 1.0));
}

// The two textures of a point, mixed. The alpha of the result is that of the base texture or how much
// covers what is behind it, and `glow` how much of the light is its own.
vec4 painted_at(Record own, uvec3 at, vec3 shares, float width, out float glow) {
    uint from = own.vertices;
    mat3x2 uvs = mat3x2(even_pair(from, at.x + 6), even_pair(from, at.y + 6), even_pair(from, at.z + 6));
    mat3 places = mat3(triple(from, at.x), triple(from, at.y), triple(from, at.z));
    float level = level_of(own.texture_number, uvs, places, width);
    vec4 color = textureLod(textures[nonuniformEXT(known(own.texture_number))], uvs * shares, level);
    glow = color.a;
    if ((own.flags & HAS_SECOND) != 0) {
        mat3x2 other_uvs = mat3x2(even_pair(from, at.x + 8), even_pair(from, at.y + 8), even_pair(from, at.z + 8));
        bool is_blend = (own.flags & COVERS) != 0;
        vec4 other = textureLod(textures[nonuniformEXT(known(own.texture_number + 1))],
                                (is_blend ? uvs : other_uvs) * shares, level);
        if (is_blend) {
            float share = (own.kind & IS_MODEL) != 0 ? 0.0 : dot(of_corners(from, at, 13), shares);
            color = vec4(mixed(color.rgb, other.rgb, share), mix(color.a, other.a, share));
            glow = color.a;
        } else if ((own.flags & MULTIPLIES) != 0) {
            color.rgb *= other.rgb;
        } else if ((own.flags & IRIS) != 0) {
            color.rgb = mixed(color.rgb, other.rgb, other.a);
        } else {
            glow = (own.flags & GLOW_ALPHA) != 0 ? other.a : other.r;
        }
    }
    if ((own.flags & GLOWS) == 0) {
        glow = 0.0;
    }
    return color;
}

// Where the numbers of a place begin, and in which buffer.
uint place_of(uint placed, out uint from) {
    from = (placed & OF_FRAME) != 0 ? PLACES : STILL_PLACES;
    return NUMBERS_OF_PLACE * (placed & ~OF_FRAME);
}

vec3 normal_at(Record own, Thing thing, uint triangle, uvec3 at, vec3 shares) {
    vec3 n;
    if ((own.kind & IS_MOVING) != 0) {
        uvec3 all = own.moved + 12 * triangle + uvec3(0, 4, 8);
        uvec3 normals = floatBitsToUint(of_corners(MOVED, all, 3));
        n = mat3(unpackSnorm4x8(normals.x).xyz, unpackSnorm4x8(normals.y).xyz,
                 unpackSnorm4x8(normals.z).xyz) * shares;
    } else {
        uint from = own.vertices;
        n = mat3(triple(from, at.x + 3), triple(from, at.y + 3), triple(from, at.z + 3)) * shares;
        // shortcut: a door that has turned keeps the normals of its start, which only matter in
        // the light of a shot. Ask the ray for its matrix if they ever matter more.
        if ((own.kind & IS_MODEL) != 0) {
            uint first = place_of(thing.placed, from);
            n = vec3(dot(triple(from, first), n), dot(triple(from, first + 4), n),
                     dot(triple(from, first + 8), n));
        }
    }
    return n / max(length(n), 0.0001);
}
