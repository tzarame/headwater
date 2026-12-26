/// Everything about the player that has to be measured in the game (tasks 2.4 and 7.4 of
/// `openspec/changes/open-first-map/tasks.md`). In units, seconds and degrees.
#[derive(Clone, Copy, Debug)]
pub struct Numbers {
    /// Side of the square the player stands on.
    pub width: f64,
    pub standing_height: f64,
    pub crouched_height: f64,
    /// Height of the eyes above the feet.
    pub standing_eyes: f64,
    pub crouched_eyes: f64,
    /// Time to crouch or to stand up.
    pub crouch_time: f64,

    /// Speeds along the horizon.
    pub walk_speed: f64,
    pub run_speed: f64,
    pub crouch_speed: f64,
    /// How fast the speed approaches the wanted one. The difference shrinks as
    /// `exp(-rate * time)`, so a rate is 1 / (the time until 37% of the difference is left).
    pub speeding_up: f64,
    /// The same without any key for walking.
    pub stopping: f64,
    /// The same in the air, where without a key the speed stays as it is.
    pub steering_in_air: f64,

    pub gravity: f64,
    pub fastest_fall: f64,
    /// How far the feet rise in a jump from level ground.
    pub jump_height: f64,
    /// The highest step that needs no jump.
    pub step_height: f64,
    /// The steepest floor one can stand on, as an angle to the horizon.
    pub steepest_floor: f64,

    pub climb_speed: f64,
    /// From how far away one gets onto a ladder.
    pub ladder_reach: f64,

    /// Whoever stands walks in water up to this depth, and swims in deeper one. The deeper it is, the
    /// slower one walks, down to the speed of swimming.
    pub wading_depth: f64,
    pub swimming_speed: f64,
    /// Without any key.
    pub sinking_speed: f64,
    /// How far the eyes are above the surface.
    pub dry_eyes: f64,
    /// The highest edge above the surface that one gets onto, from how far away from the middle of the
    /// body, and how long it takes.
    pub highest_edge: f64,
    pub edge_reach: f64,
    pub edge_time: f64,
}
headwater_world::keep!(struct Numbers {
    width, standing_height, crouched_height, standing_eyes, crouched_eyes, crouch_time, walk_speed,
    run_speed, crouch_speed, speeding_up, stopping, steering_in_air, gravity, fastest_fall, jump_height,
    step_height, steepest_floor, climb_speed, ladder_reach, wading_depth, swimming_speed,
    sinking_speed, dry_eyes, highest_edge, edge_reach, edge_time,
});

/// PLACEHOLDERS, hardly anything here is known yet: round values chosen by the project so that one can
/// walk around. They say nothing about any game.
///
/// Two have limits, because there is no other way through the first maps. Both are not measured either:
/// - `jump_height`: onto a barrel, 45 high, and from there over a fence of `d1_canals_01`. From a crate,
///   39.6 high, into the window of the storage room of `d1_trainstation_01`, 80 above its floor
///   (`docs/behaviour/map-physics.md`, 5.2).
/// - `crouched_height`: into the air duct behind that fence, 40 high inside.
///
/// The width, the height of somebody who stands and that of the eyes come from the files of the game
/// (`docs/behaviour/movement.md`, 9.1).
///
/// Those about water come from `docs/behaviour/movement.md`, 13.1: chosen so that all places of the first
/// maps can be passed. `edge_reach`: the six edges that one needs lie 16 ahead at most, half of the body.
/// Whoever faces a wall looks at it up to 45 degrees aslant, and along that look it is 22.6.
pub const PLACEHOLDERS: Numbers = Numbers {
    width: 32.0,
    standing_height: 72.0,
    crouched_height: 38.0,
    standing_eyes: 64.0,
    crouched_eyes: 30.0,
    crouch_time: 0.2,

    walk_speed: 150.0,
    run_speed: 300.0,
    crouch_speed: 75.0,
    speeding_up: 10.0,
    stopping: 10.0,
    steering_in_air: 2.0,

    gravity: 700.0,
    fastest_fall: 3000.0,
    jump_height: 46.0,
    step_height: 20.0,
    steepest_floor: 45.0,

    climb_speed: 100.0,
    ladder_reach: 24.0,

    wading_depth: 40.0,
    swimming_speed: 150.0,
    sinking_speed: 20.0,
    dry_eyes: 4.0,
    highest_edge: 64.0,
    edge_reach: 23.0,
    edge_time: 0.3,
};
