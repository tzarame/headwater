// What is the same for everything that is seen from one place. Must match `Part` in `around.rs`.
layout(std140, set = 1, binding = 0) uniform Part {
    // From the space where things are drawn to the picture.
    mat4 view;
    // The eyes in that space, and how many units of the map one unit there stands for.
    vec4 eyes;
    // Its color, and how much it covers at most. 0 if there is no fog.
    vec4 fog;
    // Where it begins, one divided by the way from there to its end, and 1 if distances count from
    // the eyes and not from the plane through them.
    vec4 fog_range;
    // Of the picture of a mirror: the size of a pixel of the main one, and at which height the
    // mirror lies. The fourth number is 1 if there is one.
    vec4 mirror;
    // The light of a shot: its place and how far it reaches, 0 if there is none, and its color.
    vec4 glare;
    vec4 glare_color;
    // For water: seconds since the start, how near things are seen, and 1 if there is a copy of what
    // lies behind it.
    vec4 waves;
    // The beam of a lamp: from the map to the picture that it throws, its place and how far it reaches, 0
    // if there is none, its color, and one divided by how far it is as bright as can be and by how long
    // its dark end is, and how many times brighter what it grazes is. The last two fourth numbers are for a
    // pixel of its shadows: which share of them it is, 0 without any, and how wide it is at a distance of 1.
    mat4 beam_view;
    vec4 beam;
    vec4 beam_color;
    vec4 beam_fall;
    // Four lamps that move, three for each: its place and how far it reaches, 0 for none; its color, and 1 if it
    // lights the map plus 2 if it lights models; where it shines, and the cosine of how far to each side.
    vec4 shines[12];
} part;

// Must match `Constants` in `scene.rs`.
// For water some of these mean something else, see `water.frag`.
layout(push_constant) uniform Draw {
    // Rows of a matrix: how far the brushes of an entity have moved.
    mat3x4 way;
    vec4 color;
    // The fourth number is the saturation of reflections.
    vec4 glow;
    // The strength of reflections, and their contrast.
    vec4 reflection;
    float threshold;
    float detail_scale;
    // 0 if there is no detail.
    float detail_strength;
    // See the numbers in `surface.glsl`.
    uint flags;
} draw;
