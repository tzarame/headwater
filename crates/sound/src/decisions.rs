//! Every number that `docs/behaviour/sound.md` and `docs/formats/sound.md` leave to the engine, in one
//! place. The sections in brackets are those of the first of them. A measurement in the game can
//! replace any of these. Those about the files alone are in `headwater_formats::sound`.

// The mixer.

/// Frames per second of what is mixed. Most files of the game have as many.
pub const RATE: u32 = 44_100;
/// Sounds mixed at once, the loudest ones (6.4). Weak devices get half of it.
// shortcut: every ARM processor counts as weak, ask for the real speed when a fast one matters.
pub const MOST_HEARD: usize = if cfg!(target_arch = "aarch64") {
    32
} else {
    64
};
/// Sounds that go on at once, whether they are heard or not. More are not started.
pub const MOST_VOICES: usize = 256;
/// Sounds of one thing at once: a trigger can ask for the same one again and again. The oldest makes
/// room.
pub const MOST_OF_ONE: usize = 4;
/// Loudness and side change within this time, so that nothing clicks (6.3), in seconds.
pub const SMOOTH: f64 = 0.015;
/// When all sounds together are louder than this, they get quieter (6.1). 1 is the loudest that
/// the output can take.
pub const CEILING: f32 = 0.9;
/// How long it takes until they are nearly as loud as before, in seconds.
pub const RECOVERY: f32 = 0.5;
/// Loudness of music and of everything else, from the table of the game (formats, 8). Its other
/// groups are not told apart yet.
pub const MUSIC: f64 = 0.81;
pub const NO_MUSIC: f64 = 0.72;

// Distance and side.

/// A sound with an attenuation of 1 is in full loudness up to this distance, in units (6.2).
pub const FULL_UP_TO: f64 = 140.0;
/// Attenuation times radius for an `ambient_generic` that names a file and so has no level, and the
/// limits of the attenuation (6.2).
pub const RADIUS_TIMES_ATTENUATION: f64 = 600.0;
pub const ATTENUATIONS: [f64; 2] = [0.2, 3.9];
/// From this share of the `radius` on an `ambient_generic` fades out (6.2).
pub const EDGE: f64 = 0.8;
/// Level of all other sounds that have none (6.2).
pub use headwater_formats::sound::USUAL_LEVEL;
/// A sound nearer than the first distance comes from the middle, one farther than the second from
/// its true side (6.3). In units along the horizon: right above there is no side either.
pub const BESIDE: [f64; 2] = [16.0, 64.0];
/// Between these distances a sound marked with `^` goes over from its left channel to the right one
/// (formats, 5.2).
pub const NEAR_AND_FAR: [f64; 2] = [240.0, 1320.0];

// Steps (2).

/// Seconds from one step to the next: this many units divided by the speed, and a fixed time.
pub const STRIDE: f64 = 17.0;
pub const STEP_TIME: f64 = 0.225;
/// Slower than this one slides and does not step, in units per second.
pub const SLOWEST_STEP: f64 = 20.0;
/// From this speed on steps are in full loudness.
pub const LOUDEST_STEP: f64 = 210.0;
/// Below an invisible floor the visible one is looked for this far (2.1).
pub const LOOK_THROUGH: f64 = 32.0;
/// Who was in the air for a shorter time has not landed: so one who appears on the floor is silent.
pub const SHORTEST_FALL: f64 = 0.1;
/// Heights above the feet: water up to the knee, up to the waist, and deeper (2.2).
pub const KNEE: f64 = 18.0;
pub const WAIST: f64 = 38.0;

// Things of the map.

/// Seconds that one step of `fadein`, `fadeout`, `spinup` and `spindown` stands for (3.1).
pub const FADE_UNIT: f64 = 0.1;
/// Something that moves counts as standing after this time without a movement, in seconds: a gate
/// that follows a wheel stops for a moment again and again.
pub const STILL_AFTER: f64 = 0.1;
/// Speed at which a train sounds with its highest pitch (4.4).
pub const HIGHEST_PITCH_AT: f64 = 1000.0;
/// Pitch of a `func_rotating` that only begins to turn, as a share of that at its full speed.
pub const SLOWEST_ROTOR: f64 = 0.3;

// Boats: `docs/behaviour/vehicles.md`, 8.

/// Their engine goes over from idle to full throttle within this time, and the sound of still water to that of
/// a wake, in seconds.
pub const GAS_COMES_IN: f64 = 0.3;
pub const WATER_COMES_IN: f64 = 2.0;

// Things that hit and scrape (6.6).

/// Seconds after the start of a map in which things find their places and nobody hears them.
pub const SETTLING: f64 = 2.0;
/// After a hit a thing is silent for the first time, somebody who has fallen for the second, in seconds,
/// unless a hit is so much louder.
pub const QUIET_AFTER_HIT: f64 = 0.15;
pub const QUIET_AFTER_FALL: f64 = 0.25;
pub const SO_MUCH_LOUDER: f64 = 2.0;
/// New hits in one step, and things that scrape at once.
pub const MOST_HITS: usize = 6;
pub const MOST_SCRAPES: usize = 8;
/// What slides for a longer time scrapes, in full loudness at this speed, and its loudness comes and goes
/// within the last time: as fast as inside of the recordings, which would click without that (`sound.md`, 6.6).
pub const SCRAPES_AFTER: f64 = 0.1;
pub const LOUDEST_SCRAPE: f64 = 200.0;
pub const SCRAPE_CHANGE: f64 = 0.1;

// Soundscapes (5).

/// How often the soundscape is chosen, in seconds.
pub const SCAPE_EVERY: f64 = 0.25;
/// How long one turns into another, in seconds.
pub const SCAPE_CHANGE: f64 = 2.0;
/// The shortest time between two random sounds, in seconds (formats, 11).
pub const SHORTEST_PAUSE: f64 = 0.05;
