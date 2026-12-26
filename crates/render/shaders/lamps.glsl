// Must match `Lamp` in `headwater_world::lighting`, which also tells what the numbers mean.
struct Lamp {
    vec3 place;
    float kind;
    vec3 color;
    float exponent;
    vec3 direction;
    float inner;
    vec3 falloff;
    float outer;
};
layout(std430, set = 0, binding = 7) readonly buffer Lamps {
    Lamp lamps[];
};

// The light of a lamp on something at a place that faces it, and where the lamp is from there. The
// same as `Lamp::light` in `headwater_world::lighting`.
vec3 light_of(Lamp lamp, vec3 place, out vec3 toward) {
    if (lamp.kind < 0.5) {
        toward = -lamp.direction;
        return lamp.color;
    }
    vec3 way = lamp.place - place;
    float distance = max(length(way), 1.0);
    toward = way / distance;
    float fall = dot(lamp.falloff, vec3(1.0, distance, distance * distance));
    if (fall <= 0.0) {
        return vec3(0.0);
    }
    float share = 1.0 / fall;
    float facing = -dot(toward, lamp.direction);
    if (lamp.kind > 2.5) {
        return facing > 0.0 ? lamp.color * share : vec3(0.0);
    }
    if (lamp.kind > 1.5) {
        if (facing <= lamp.outer) {
            return vec3(0.0);
        }
        share *= max(facing, 0.0);
        if (facing < lamp.inner) {
            share *= pow((facing - lamp.outer) / (lamp.inner - lamp.outer), lamp.exponent);
        }
    }
    return lamp.color * share;
}
