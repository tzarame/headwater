#ifndef LOOKS
#define LOOKS
// How things look: numbers of materials that all shaders share, also those that draw nothing.

// `MIXING`, see `surface.glsl`.
const uint CUTOUT = 1;
const uint ADDED = 2;
const uint MODULATED = 3;
const uint MODULATED_TWICE = 4;
const uint COVERING = 5;
// Must match `SCREEN` in `color.rs`.
const float SCREEN = 2.2;

// `draw.flags`. Must match `flags` in `scene.rs`.
const uint IS_LIT = 0x1;
const uint USES_TEXTURE_ALPHA = 0x2;
// Lamps light a model softly.
const uint IS_SOFT = 0x4;
const uint GLOWS = 0x8;
const uint HAS_FOG = 0x10;
const uint REFLECTS = 0x20;
// Which parts reflect: where the alpha of the base texture is low, where that of the normals is
// high, or where the texture for it is bright.
const uint BASE_IS_MASK = 0x40;
const uint NORMALS_ARE_MASK = 0x80;
const uint HAS_MASK = 0x100;
// The textures with normals hold directions, or shares of light.
const uint HAS_DIRECTIONS = 0x200;
const uint HAS_SHARES = 0x400;
// What the second texture does, see `Second` in `headwater_world::materials`.
const uint COVERS = 0x800;
const uint MULTIPLIES = 0x1000;
const uint IRIS = 0x2000;
const uint GLOW_ALPHA = 0x4000;
const uint GLOW_COLOR = 0x8000;

// Its blend tells how much of it is gone.
const uint FADES = 0x10000;
// The beam of a lamp falls on it, and as if it faced that everywhere.
const uint TAKES_BEAM = 0x20000;
const uint IS_LIT_EVENLY = 0x40000;
// Its pictures of the surroundings are of the map itself, so a ray can take their place.
const uint TRACES = 0x80000;

// The base texture is what a camera of the map sees. `draw.reflection` moves the second one.
const uint IS_SCREEN = 0x100000;

const uint HAS_NORMALS = HAS_DIRECTIONS | HAS_SHARES;
const uint HAS_SECOND = COVERS | MULTIPLIES | IRIS | GLOW_ALPHA | GLOW_COLOR;

// Mixes stored colors the way light does.
vec3 mixed(vec3 from, vec3 to, float share) {
    vec3 sum = mix(pow(from, vec3(SCREEN)), pow(to, vec3(SCREEN)), share);
    return pow(sum, vec3(1.0 / SCREEN));
}
#endif
