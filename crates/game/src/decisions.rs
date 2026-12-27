//! What `docs/behaviour/map-logic.md` and `map-physics.md` leave to the engine or call unknown, in one
//! place. How moving things treat the player is decided in `headwater_movement`, in `carry` and `ladder`.

use headwater_movement::{Body, PLACEHOLDERS};

/// Signals delivered within one step. The rest waits for the next one. A chain of signals without
/// delay that is longer than this never ends by itself, so it is cut (2.5).
pub const MOST_DELIVERIES: usize = 4096;
/// Signals that wait for their time. More are dropped: they multiply without an end.
pub const MOST_WAITING: usize = 65_536;
/// Things in the map. Templates create no more than this.
pub const MOST_OBJECTS: usize = 16_384;

/// How far the use key reaches from the eyes, in units (3.6, question 10).
pub const USE_REACH: f64 = 100.0;
/// So far behind the surface of something else, in units, a thing can still be used.
pub const SUNK: f64 = 4.0;

/// Whoever falls into water faster than this makes a splash, in units per second. No document tells it.
pub const SPLASHES_FROM: f64 = 200.0;

/// How often `ai_script_conditions` looks at everything, in seconds, and how far people see then.
pub const CONDITIONS_EVERY: f64 = 0.1;
pub const ACTORS_SEE: f64 = 2048.0;
/// If a scene waits for a condition, it goes on after so many seconds in any case, while the player is
/// this near. The document says 30 (7.8), but also that the scene of `d1_trainstation_06` still waits
/// after a minute (7.9).
pub const PASSES_AFTER: f64 = 90.0;
pub const PASSES_WITHIN: f64 = 1024.0;

/// A guard who shoves the player away reaches so far and so many degrees to each side. The player ends
/// so much farther away, and looks a little higher, in degrees (7.4).
pub const SHOVE_REACH: f64 = 64.0;
pub const SHOVE_ANGLE: f64 = 45.0;
pub const SHOVE_WAY: f64 = 48.0;
pub const SHOVE_JERK: f32 = 3.0;

/// So far somebody has gone who has left a queue, in units (`docs/behaviour/acting.md`, 7.3): what
/// `d1_trainstation_01` does half a second later needs them 30 units away.
pub const SETS_OUT: f64 = 4.0;

/// A vortigaunt who charges the suit (7.10): the units in a second, how near the player has to be, and
/// after how many seconds the map hears in any case that it is over.
pub const UNITS_EACH_SECOND: f64 = 10.0;
pub const CHARGES_WITHIN: f64 = 128.0;
pub const GIVES_UP_CHARGING: f64 = 20.0;
/// So far below the eyes of the player the beams end, in units.
pub const CHEST: f64 = 16.0;

/// Dog (`docs/behaviour/way-eli-town.md`, section 3): he takes what is so near, in units, and after so
/// many seconds it gets into his hand from anywhere.
pub const DOG_REACH: f64 = 80.0;
pub const FETCHES_WITHIN: f64 = 10.0;
/// He throws to whoever is so many degrees from where he looks, after so many seconds, or if he has
/// not seen anybody for so many.
pub const DOG_AIMS: f64 = 10.0;
pub const DOG_WAITS: f64 = 1.5;
pub const THROWS_UNSEEN: f64 = 5.0;
/// Units in a second along the ground, and the shortest and the longest time of a throw, in seconds.
pub const DOG_SPEED: f64 = 450.0;
pub const DOG_FLIGHT: [f64; 2] = [0.8, 1.5];
/// A car flies faster, like a grenade out of the hand of the player (`docs/behaviour/enemies.md`, 22.2).
pub const DOG_HURLS: f64 = 900.0;
/// So long flies what people throw (`docs/behaviour/way-ravenholm.md`, 3.1).
pub const TOSS_TIME: f64 = 0.8;
/// He catches what comes so near to his chest, in units.
pub const CATCHES_WITHIN: f64 = 120.0;

/// The body that triggers notice of people: as large as the player (3.1 names only that one).
pub const PERSON: Body = Body {
    width: PLACEHOLDERS.width,
    height: PLACEHOLDERS.standing_height,
};

/// Whether a trigger that is switched off or removed says that everybody left (question 2).
pub const ENDS_TOUCH_WHEN_SWITCHED_OFF: bool = false;
/// Whether doors that can be closed by hand (bit 32) also close after `wait` (question 6).
pub const TOGGLED_DOORS_CLOSE_THEMSELVES: bool = false;
/// Whether a button that does not move sends `OnIn` and, after `wait`, `OnOut` (question 9).
pub const STILL_BUTTONS_REPORT_ENDS: bool = true;

/// A door that has met somebody while it closed stands open for so long, in seconds, before it tries
/// again.
pub const CLOSES_AGAIN: f64 = 1.0;
/// So long the player waits for somebody who has to come along, in seconds
/// (`docs/behaviour/way-eli-town.md`, section 6).
pub const WAITS_FOR_GUIDE: f64 = 15.0;

/// How long a `func_rotating` with bit 16 takes to its full speed, in seconds for each part of `fanfriction`, and what
/// counts for that key if it is not above 0 (`docs/behaviour/map-logic.md`, 3.8).
pub const SPIN_UP: f64 = 14.0;
pub const USUAL_FRICTION: f64 = 20.0;
/// `trigger_hurt` hurts this often, in seconds (3.3).
pub const HURTS_EVERY: f64 = 0.5;

/// How fast people go to where a script wants them if they have no walk of their own, in units per
/// second. That of a man is so fast (`docs/formats/animation.md`, 4.5).
pub const WALK_SPEED: f64 = 80.0;
/// Whoever would need longer than this for the way, in seconds, is there after this time.
pub const LONGEST_WALK: f64 = 30.0;

// How people walk (`docs/behaviour/acting.md`, 2.2, 2.3, 3.6 and 5.2).

/// The body for which people look for their way, and the highest step that they take.
pub const WALKER: Body = Body {
    width: 26.0,
    height: 72.0,
};
pub const STEP_OF_PEOPLE: f64 = 20.0;
/// Where it is too narrow for them to reach the place itself, this near is good enough, in units.
pub const WITHIN_REACH: f64 = 32.0;
/// Nodes farther away than this are no way in or out, and only so many are tried.
pub const FARTHEST_NODE: f64 = 800.0;
pub const MOST_TRIED_NODES: usize = 32;
/// The same for enemies, and how many corners of the way they try to cut at once: they look for a new
/// way whenever somebody has gone on, and all of it has to fit into one step.
pub const NODES_OF_ENEMIES: usize = 10;
pub const CORNERS_OF_ENEMIES: usize = 2;
/// How many strides they try in one search before they give up for now. One takes 4 to 9 microseconds.
pub const STRIDES_OF_ENEMIES: usize = 150;

/// Standing turns into walking and back within this time, in seconds.
pub const SET_OUT: f64 = headwater_world::acting::SET_OUT as f64;
/// How fast people turn on their way, in degrees per second.
pub const TURN_ON_WAY: f64 = 180.0;
/// How long people wait for somebody else in their way before they walk through them, in seconds.
pub const PATIENCE_WITH_PEOPLE: f64 = 1.0;
/// Enemies never do: after this time, which has to be shorter, they look for another way
/// (`docs/behaviour/enemies.md`, 2.6).
pub const LOOKS_FOR_ANOTHER_WAY: f64 = 0.5;
/// How far it steps back then from whoever stands there.
pub const STEPS_BACK: f64 = 24.0;
/// People open doors (5.4): so many seconds go by until the leaf moves, and it is out of the way when
/// so many units are left. If something held it they try again after so many seconds.
pub const HANDLE_TIME: f64 = 0.27;
pub const OPENS_BEFORE: f64 = 20.0;
pub const ASKS_DOORS_AGAIN: f64 = 1.0;
/// A door does not close by itself while somebody is this near to its opening, in units.
pub const DOORWAY: f64 = 32.0;
/// Whoever does not get on for this long is put where they want to go as soon as the player does not
/// look there. Nobody can hold up the map for longer than the second time.
pub const STUCK: f64 = 10.0;
pub const STUCK_FOR_EVER: f64 = 30.0;

// How people turn and look (3.5).

/// A turn without a curve takes so long, in seconds, but is never faster than this, in degrees per
/// second.
pub const TURN_TIME: f64 = 0.6;
pub const FASTEST_TURN: f64 = 360.0;
/// People without anything to do look at a player who is this near, in units, and not farther to the
/// side than this, in degrees. How long it takes until they do or do not any more, in seconds.
pub const NOTICES_WITHIN: f64 = 200.0;
pub const NOTICES_TO_THE_SIDE: f64 = 60.0;
pub const TAKES_NOTICE: f64 = 0.5;

/// Between the warnings of a guard, in seconds (7.4).
pub const WARNS_EVERY: f64 = 2.0;

/// Cops with a baton (7.5, and `enemies.md`, 2.3 and 3): how often they look for the player and after
/// how long without a sight they give up, in seconds.
pub const LOOKS_EVERY: f64 = 0.2;
pub const FORGETS_AFTER: f64 = 10.0;
/// They strike when they are this near, in units, and rest after it, in seconds.
pub const STRIKES_WITHIN: f64 = 50.0;
pub const BATON_REST: f64 = 1.0;
/// Our own, so that he does not shut the player in: so far he steps back after a blow, or a little less,
/// and so long before the end of his rest he comes again.
pub const BATON_STEPS_BACK: [f64; 2] = [48.0, 32.0];
pub const BATON_COMES_AGAIN: f64 = 0.4;
/// So far a blow reaches in its moment, up to the middle of the player, and when that is, if the
/// movement does not tell it.
pub const BATON_REACH: f64 = 52.0 + 16.0;
pub const BATON_MOMENT: f64 = 0.37;
/// What it takes, and how far it turns the look up and aside, in degrees.
pub const BATON_BLOW: f64 = 10.0;
pub const BATON_JERK: [f32; 2] = [5.0, 8.0];
/// Whoever has to stun the player for the map does so after this time wherever the player is.
pub const STUNS_AFTER: f64 = 15.0;

/// How long everything takes to end that a scene does not lead any more, in seconds (2.4).
pub const LETS_GO: f64 = 0.2;

// Loose things: what `docs/behaviour/map-physics.md` calls a decision or leaves unknown. Units,
// kilograms, seconds; a force is in kg * units / s^2. None of it is measured yet.

/// The same for things as for the player (2.6).
pub const GRAVITY: f64 = PLACEHOLDERS.gravity;
/// What the player weighs on whatever is below the feet, and how hard someone who runs into a thing
/// hits it (6.2, question 5). A round number for a person with some things in the pockets.
pub const PLAYER_MASS: f64 = 80.0;
/// How hard the player pushes at most (5.3). Friction holds a thing with 0.8 * 700 for each
/// kilogram, so this moves up to about 180 kg on an ordinary floor.
pub const PUSH_FORCE: f64 = 100_000.0;
/// Things from this weight on count as too heavy to be pushed aside.
pub const HEAVIEST_PUSHED: f64 = 180.0;

/// The heaviest thing that hands can lift (5.1).
pub const HEAVIEST_LIFTED: f64 = 35.0;
/// How far in front of the eyes a thing is held, from the eyes to its nearest side (5.1).
pub const HOLD_DISTANCE: f64 = 24.0;
/// The hands let go of a thing that stays behind this far (5.1).
pub const LONGEST_ARM: f64 = 48.0;
/// How hard the hands pull, and how fast they move a thing at most.
pub const HOLD_FORCE: f64 = 120_000.0;
pub const HOLD_SPEED: f64 = 600.0;
/// How fast a thrown thing leaves the hands, more than the player.
pub const THROW_SPEED: f64 = 400.0;

/// How hard a blow pushes for each point of harm, in kg * units / s, and how fast a light thing is after
/// it at most. A bullet of the pistol moves a crate of 30 kg with 17 units per second, the crowbar one
/// for supplies with 67.
pub const PUSH_OF_HARM: f64 = 100.0;
pub const FASTEST_AFTER_BLOW: f64 = 300.0;

/// `env_physexplosion` (`docs/behaviour/map-physics.md`, 2.12): kilograms times units in a second for each
/// unit of `magnitude`, the highest speed that it gives, how far it reaches if it names neither that nor a
/// target, and how far beside the middle of a thing it pushes, in units: so a thing turns slowly.
pub const PUSH_OF_BLAST: f64 = 37.0 * 8.0;
pub const FASTEST_AFTER_BLAST: f64 = 300.0;
pub const BLAST_REACHES: f64 = 128.0;
/// The same for what hangs on ropes, if the magnitude is below 1: units a second for each unit of it.
pub const SWINGS_WITH: f64 = 200.0;
pub const BESIDE_THE_MIDDLE: f64 = 1.0;

/// Things that reach into each other are moved apart no faster than this (4.3).
pub const PART_SPEED: f64 = 20.0;
/// Whoever is deeper than this in something that is not loose sleeps there until it is touched (4.3).
pub const TOO_DEEP: f64 = 4.0;
/// Things on joints pass for good through what they are in deeper than this when they are tied up: it
/// is their axle or their bearing.
pub const BEARING: f64 = 0.25;
/// For so long loose things may settle before anybody sees the map (4.4).
pub const SETTLE_TIME: f64 = 2.0;
/// In steps of so many ticks, and whoever lies still for so long, in seconds, sleeps. Both only save time
/// while a map is opened.
pub const SETTLE_PACE: u64 = 2;
pub const SETTLE_STILLNESS: f64 = 0.2;
/// Whatever has stayed this near to one place, in units, for this long falls asleep, even if it still
/// trembles: some things of the maps are wedged between walls that reach into each other.
pub const CALM_WAY: f64 = 2.0;
pub const CALM_TIME: f64 = 5.0;
/// A thing that goes no farther than this in a step takes the player along if there is room. Faster ones
/// give way themselves.
pub const CREEPS: f64 = 1.0 / 32.0;
/// Nothing gets faster (6.2).
pub const FASTEST: f64 = 4000.0;
/// A thing that a door has pressed this far into itself is stuck, and the door gives way (5.6). A
/// thing that is only pushed along gets about as deep as the door goes in one step.
pub const PINCH: f64 = 4.0;

/// Things on joints lose this share of their speed, see 2.4 for its meaning. Without it a turnstile would turn
/// and a swing would swing forever (3.3). Where the map names a number for a thing itself, that one counts: the
/// beam of d1_canals_07 shall lose nothing on its way to the gate.
pub const JOINT_DAMPING: f64 = 0.5;
/// Motors (3.7): the highest speed in degrees per second, and how firmly they hold it: this share of what
/// is missing comes back in a second, times the inertia of the thing. So something wedged stops them.
pub const FASTEST_MOTOR: f64 = 3600.0;
pub const MOTOR_GRIP: f64 = 300.0;
/// What water and poison weigh, in kilograms per cubic metre: a thing swims as deep as its material is
/// dense against that (2.9).
pub const WATER_DENSITY: f64 = 1000.0;
pub const SLIME_DENSITY: f64 = 2000.0;
/// Whatever is below water as a whole loses half of its speed and of its spin in half a second (2.9, rule 4):
/// the natural logarithm of 2 by that time. Fast things lose more.
pub const WATER_DRAG: f64 = std::f64::consts::LN_2 / 0.5;
/// `hingefriction` and others are read as newton metres (3.2, question 4).
pub const FRICTION_UNIT: f64 = 39.370_078_74 * 39.370_078_74;
/// `forcelimit` is read as pounds of force, `torquelimit` as the same times a unit (3.1, question 6).
pub const LOAD_UNIT: f64 = 4.448_222 * 39.370_078_74;
/// `forcetoenablemotion` is a force in the units of the simulation. A hit is a thing that comes at
/// least this fast: what lies on something does not hit it (1.2, question 6).
pub const SLOWEST_HIT: f64 = 40.0;

/// A blade on a motor that turns faster than this, in degrees a second, takes so much from whoever it
/// touches, and no sooner again than after so many seconds (`way-ravenholm.md`, 4).
pub const BLADE_CUTS_FROM: f64 = 300.0;
pub const BLADE_HARM: f64 = 100.0;
pub const BLADE_CUTS_EVERY: f64 = 0.3;
/// How fast a `phys_thruster` pulls a thing along a rail (`docs/behaviour/way-ravenholm.md`, 2.6): the cart
/// of the mine needs 13 seconds for its way up.
pub const CART_SPEED: f64 = 250.0;

/// Claws push the view (`enemies.md`, 6): degrees for each point of harm and the most, 3 and 7.5 for a
/// zombie as on the maps with `env_viewpunch`. It takes as long as the hand needs for the width of the
/// player, and goes back with the red edge of the screen.
pub const JOLT_OF_HARM: f64 = 0.3;
pub const LARGEST_JOLT: f64 = 8.0;
pub const JOLT_COMES: f64 = 0.1;
pub const JOLT_GOES: f64 = 0.8;

/// A car on a rope goes up by this much in so many seconds, and whoever is below when it falls is harmed so
/// much (`way-ravenholm.md`, 4): its counterweight has a way of 143, and from there a jump of 40 reaches
/// the ledge 38 to 56 above its roof.
pub const HOIST_HEIGHT: f64 = 160.0;
pub const HOIST_TIME: f64 = 4.0;
pub const CRUSHES: f64 = 500.0;

/// Things that come together slower than this are not heard, and neither are those that slide slower than the
/// second, in units per second (`docs/behaviour/sound.md`, 6.6).
pub const SOFTEST_HIT: f64 = 40.0;
pub const SLOWEST_SCRAPE: f64 = 20.0;
/// A hit at this speed by a thing of this mass in kg is as loud as one can be.
pub const LOUDEST_HIT: f64 = 400.0;
pub const HEAVY_HIT: f64 = 10.0;
/// Whoever comes down faster than this makes the noise of a step: after a tenth of a second in the air, as in
/// `docs/behaviour/sound.md`, 2.2.
pub const SOFTEST_LANDING: f64 = 60.0;

/// So many pieces of broken things are there at most, and so fast those of brushes fly apart, in units a
/// second, the fastest half as much more (`docs/behaviour/map-physics.md`, 2.8 and 2.10). Weak devices get
/// fewer. shortcut: every ARM processor counts as weak, ask for the real speed when a fast one matters.
pub const MOST_DEBRIS: usize = if cfg!(target_arch = "aarch64") {
    24
} else {
    64
};
pub const FLIES_APART: f64 = 200.0;
/// The pieces of brushes (2.10): one for so many square units of the largest side, so few and so many of them.
pub const PIECE_COVERS: f64 = 300.0;
pub const PIECES_OF_BRUSH: [f64; 2] = [2.0, 10.0];
/// How fast they fly apart: usually, away from whoever has broken it, where the map says, and in the middle of an
/// explosion, at whose edge it is the first. Then how far aside the second and third fly, in degrees, and how much
/// each speed differs.
pub const FLIES: f64 = 50.0;
pub const FLIES_AWAY: f64 = 100.0;
pub const FLIES_ALONG: f64 = 200.0;
pub const FLIES_IN_BLAST: f64 = 200.0;
pub const FLIES_ASIDE: [f64; 2] = [30.0, 15.0];
pub const FLIES_UNEVENLY: f64 = 0.3;
/// Panes that break cell by cell (2.11): everything but a bullet knocks out all cells so near, in units, and so
/// many of them fly at most. Whoever wants to go faster than that into a pane breaks it.
pub const BREAKS_AROUND: f64 = 35.0;
pub const MOST_CELLS_FLYING: usize = 15;
pub const RUNS_THROUGH: f64 = 200.0;
/// The lightest of them that the gravity gun takes, in kg.
pub const LIGHTEST_PIECE_PULLED: f64 = 5.0;

/// Limits for damaged maps (6.4). No map of Half-Life 2 has more than 273, 949 and 100.
pub const MOST_THINGS: usize = 4096;
pub const MOST_PIECES: usize = 65_536;
pub const MOST_JOINTS: usize = 1024;
/// Of those that move at the same time, the ones farthest from the player are stopped.
pub const MOST_AWAKE: usize = 512;

// Fire (`docs/behaviour/weapons.md`, 6.8).

/// What the poison of a black headcrab takes comes back (`docs/behaviour/enemies.md`, 12.4): after so
/// many seconds, when the suit has said that there is poison in the blood, 5.04 s, and so much in a second
/// as what water has taken.
pub const CURES_AFTER: f64 = 5.0;
pub const CURES: f64 = 10.0;

/// Harm in a second for things that burn and whoever touches something that does, so near in units. The
/// drum #545 of `d1_canals_01a` has 10 health left and has to last longer than 1.5 s, but not 2.9 s.
pub const BURNS: f64 = 5.0;
/// The same for people and enemies who burn: the policeman of that map has 26 health and runs 400 units
/// in flames, for 8.1 s, before the map kills him.
pub const BURNS_PEOPLE: f64 = 3.0;
pub const SCORCHES_WITHIN: f64 = 16.0;
/// How long a body goes on burning, in seconds (`docs/behaviour/enemies.md`, 12.5): one round of its
/// sound, `General.BurningFlesh`, so that this does not break off.
pub const SMOULDERS: f64 = 3.2;
/// What a fire gives to each other one in a second.
pub const HEAT: f64 = 10.0;
/// The radius of an explosion that the map does not tell, whatever its harm: the three that the files
/// tell, for 100, 120 and 125, are 250, 256 and 250. Where a map tells one it is always smaller.
pub const BLAST_REACH: f64 = 250.0;
/// How far a fire falls to its floor. No document tells it.
pub const FIRE_FALLS: f64 = 256.0;

// The gravity gun: `docs/behaviour/weapons.md`, 4.6, measurements 12 to 14.

/// What it can take, in kilograms.
pub const HEAVIEST_PULLED: f64 = 250.0;
/// From how far it pulls, from how near it takes something, and how near is what it pushes.
pub const PULLS_WITHIN: f64 = 500.0;
pub const TAKES_WITHIN: f64 = 160.0;
pub const PUSHES_WITHIN: f64 = 200.0;
/// It looks for things with a box this wide if there is none on the line.
pub const PULL_WIDTH: f64 = 16.0;
/// How fast light things and the heaviest one come, and after how many seconds they do.
pub const PULL_SPEEDS: [f64; 2] = [400.0, 150.0];
pub const PULL_GAINS_IN: f64 = 0.3;
/// How fast light things and the heaviest one leave, and the momentum of still heavier ones.
pub const PUSH_SPEEDS: [f64; 2] = [1200.0, 600.0];
pub const PUSH_OF_HEAVY: f64 = 150_000.0;
/// From the eyes to the nearest side of what it holds, and after how many seconds out of reach that is
/// lost.
pub const GUN_DISTANCE: f64 = 40.0;
pub const GUN_LOSES_AFTER: f64 = 0.25;
/// Degrees in a second of what turns around its own axis when it is thrown.
pub const SPIN_OF_BLADES: f64 = 1200.0;
/// What it has thrown passes through the player for so many seconds.
pub const PASSES_FOR: f64 = 0.3;
/// The share of the turn that a push beside the middle would give: all of it would turn half of the
/// things of the maps faster than 2558 degrees in a second, twice as fast as blades.
pub const SPIN_OF_PUSH: f64 = 0.5;
/// Seconds after a push or a throw, and after it has taken or put down something.
pub const PUSH_PAUSE: f64 = 0.6;
pub const TAKE_PAUSE: f64 = 0.4;
/// Seconds until its claws are open, and until they close when there is nothing to take: the sound of
/// the opening is loud for so long.
pub const CLAWS_OPEN_IN: f64 = 0.2;
pub const CLAWS_WAIT: f64 = 0.9;
/// What its push does to those who live: harm, the smallest whole number and what a manhack takes too,
/// because it must not look like a way to kill; the share of the health of a headcrab, which the
/// reference tells; and how fast a headcrab and a manhack fly away. A headcrab comes down 203 units away
/// then, farther than it jumps itself, so it needs some speed up too. A manhack flies as from a crowbar.
pub const PULSE_HARM: f64 = 1.0;
pub const PULSE_TAKES: f64 = 1.0 / 3.0;
pub const PULSE_THROWS: [f64; 2] = [400.0, 400.0];
pub const PULSE_LIFTS: f64 = 150.0;
/// Something sharp that flies faster than this stays in the wall, so deep.
pub const STICKS_FROM: f64 = 400.0;
pub const STICKS_DEEP: f64 = 4.0;

// What a boat runs into, and what it sounds and looks like: `docs/behaviour/vehicles.md`, 8 and 10.1. In units a
// second.

/// Slower ones harm nobody.
pub const RAMS_FROM: f64 = 100.0;
/// Whoever is run over flies as fast as the boat, and up with this share of it.
pub const RAM_LIFTS: f64 = 0.3;
/// The floats scrape over something solid from this speed on, and are rough from this friction on.
pub const SCRAPES_FROM: f64 = 100.0;
pub const ROUGH: f64 = 0.8;
/// It comes down hard. Its next noise of this kind or scraping comes so many seconds later.
pub const LANDS_HARD: f64 = 300.0;
pub const NOISE_EVERY: f64 = 0.5;
/// There are rings on the water behind it from this speed on, one on so much of its way.
pub const WAKE_FROM: f64 = 100.0;
pub const WAKE_EVERY: f64 = 24.0;
/// Policemen jump out of its way if it is so near and there within so many seconds, and this far beside its
/// middle at most.
pub const SEES_BOAT_FROM: f64 = 400.0;
pub const SEES_BOAT_BEFORE: f64 = 1.0;
pub const BOAT_REACHES: f64 = 64.0;

// What flies into somebody or something: `docs/behaviour/weapons.md`, 4.6. In units a second.

/// Slower things do not harm those who live, and things themselves stand hits up to this.
pub const HARMFUL_SPEED: f64 = 200.0;
pub const HARMLESS_FOR_THINGS: f64 = 250.0;
/// The same for glass and pottery.
pub const HARMLESS_FOR_GLASS: f64 = 150.0;
/// Things heavier than this crush whoever they press against something, if they press with this share of their
/// weight and the way out is shut for so many units.
pub const PINS_FROM: f64 = 250.0;
/// They kill an enemy of the player from this speed on, and do not stop at him (4.6).
pub const CRUSHES_ABOVE: f64 = 40.0;
pub const PINS_WITH: f64 = 0.25;
pub const WAY_OUT: f64 = 4.0;
/// Kilograms times units a second for one point of harm, and the most that one hit does.
pub const HIT_UNIT: f64 = 250.0;
pub const MOST_HARM_OF_HIT: f64 = 500.0;
/// What nobody has thrown harms the player only from so many kilograms on. What maps drop beside the player
/// on the way weighs 555 at most, and the logs of `d1_town_05`, which are meant to hit, 4490.
pub const CRUSHES_FROM: f64 = 1000.0;
/// The same thing hits the same one again after so many seconds, and has lost this share of its speed.
pub const HIT_EVERY: f64 = 0.5;
pub const KEEPS_AFTER_HIT: f64 = 0.5;
/// Our own decision: a thing that a zombie has swatted takes no more health from the player than its
/// strongest blow does, which has this name in `cfg/skill.cfg`.
pub const SWATTED_LIKE: &str = "sk_zombie_dmg_both_slash";
/// For so many seconds it is known who has thrown a thing.
pub const THROWN_FOR: f64 = 5.0;

// Bodies that fall: `docs/behaviour/map-physics.md`, 3.8.

/// A part gets no more speed than this from the movement in which somebody dies, in units and radians
/// per second, and no more than that from everything together.
pub const FASTEST_IN_MOVEMENT: [f64; 2] = [400.0, 15.0];
pub const FASTEST_LIMB: f64 = 600.0;
/// So far towards the pose of death everybody goes who falls, within this time in seconds.
pub const TO_DEATH_POSE: f64 = 0.5;
pub const DEATH_POSE_TIME: f64 = 0.1;
/// How hard a blow pushes who dies of it, for each point of harm, and an explosion upwards. Bullets
/// count together that have come within this time.
pub const PUSH_OF_DEATH: f64 = 150.0;
pub const LIFT_OF_BLAST: f64 = 1.0 / 3.0;
pub const PUSHES_COUNT_FOR: f64 = 0.1;
/// Joints that a movement has bent too far are back within their limits after this time.
pub const BENDS_BACK: f64 = 0.5;
/// How fast a joint loses its speed: this share in a second, and so many times more at first.
pub const JOINTS_CALM: f64 = 2.0;
pub const STIFF_AT_FIRST: f64 = 4.0;
pub const STIFF_FOR: f64 = 0.8;
/// Whoever moves slower than this for that long sleeps, and after this time everybody does.
pub const LIMP_IS_CALM: f64 = 5.0;
pub const LIMP_RESTS_AFTER: f64 = 0.5;
pub const LIMP_MOVES_FOR: f64 = 10.0;
/// More of them never move at once. Our own: whoever dies when so many are in the air topples over in
/// one piece, and one whose parts are all slower than this lies already and can stop.
pub const MOST_LIMP: usize = 6;
pub const LIMP_LIES: f64 = 40.0;
/// An explosion that is this near moves them again.
pub const BLAST_WAKES: f64 = 256.0;
/// What they lose of their speed in the air, as all files say, and in water, and how much of their
/// weight pulls them up there.
pub const LIMB_DAMPING: f64 = 0.01;
pub const SLOW_IN_WATER: f64 = 1.0;
pub const FLOATS: f64 = 0.2;
/// Our own: maps put bodies there that still stand, and they fall before anybody sees them. Whoever has
/// gone farther than this has got through something, and stays as the map says.
pub const SETTLES_WITHIN: f64 = 128.0;
/// A magnet gives all parts so many times its force divided by the mass, but no more speed than that.
pub const MAGNET_SHARE: f64 = 2.0;
pub const FASTEST_BY_MAGNET: f64 = 400.0;

// What goes along into the next map (`docs/behaviour/map-transition.md`, 3).

/// Without a volume that says it: where nothing tells what is seen from the landmark, all within this reach,
/// and a boat within that one, seen or not (`docs/behaviour/vehicles.md`, 1.2).
pub const CROSSES_WITHIN: f64 = 1343.0;
pub const BOATS_CROSS_WITHIN: f64 = 2048.0;
/// The same thing in the next map stands so near to where this one stood.
pub const SAME_PLACE: f64 = 16.0;

// The boat of the canals: `docs/behaviour/vehicles.md`, 4 and 7. Units, seconds and degrees. What only the
// files tell is in `headwater_world::vehicles`.

/// The buggy (15.5). How hard its engine pushes, in units a second in each second, up to these shares of its
/// top speed, and backwards, and with the boost: that is one and a half of its weight.
pub const GEARS: [(f64, f64); 5] = [
    (0.27, 435.0),
    (0.5, 326.0),
    (0.75, 204.0),
    (0.95, 136.0),
    (1.0, 114.0),
];
pub const GEARS_BACK: f64 = 326.0;
pub const BOOST: f64 = 900.0;
/// How much of that the wheels in front get, and those behind.
pub const OF_AXLES: [f64; 2] = [0.3, 0.7];
/// What it loses without gas, and so many times more if it goes downhill faster than its top speed by this.
pub const ROLLS_OUT: f64 = 60.0;
pub const OVER: f64 = 1.1;
pub const AUTOBRAKE: f64 = 3.0;
/// The friction of its wheels while they roll, while they slide aside, and while they are braked.
pub const GRIP: f64 = 1.07;
pub const SLIDES: f64 = 0.5;
pub const BRAKING_GRIP: f64 = 0.7;
/// How much of what the foot brake does the wheels in front do, and those behind. The hand brake locks those
/// behind instead.
pub const BRAKES_OF_AXLES: [f64; 2] = [0.4, 0.6];
/// A wheel that rolls holds with all of its friction while it goes aside by less than the first of these angles,
/// and slides as a whole from the second one on: as far as its wheels are turned at most while it is boosted,
/// and while it is fast (15.5).
pub const SLIPS: [f64; 2] = [11.0, 18.0];
/// It is so much heavier while it touches the ground (`addgravity`).
pub const HEAVIER_ON_GROUND: f64 = 0.5;
/// How far the wheels are pressed in by its weight, how soon that comes to rest: 2 would be without any
/// swing, and with how many times its weight each spring pushes at most.
pub const PRESSED_IN: f64 = 5.6;
pub const SETTLES_BY: f64 = 1.4;
pub const MOST_SPRING: f64 = 6.0;
/// The driver turns the wheels so many times as fast while it is boosted, and while it is braked.
pub const TURNS_BOOSTED: f64 = 1.7;
pub const BRAKES_TURN: f64 = 6.0;
/// How hard its tail swings out with the hand brake.
pub const SWINGS_OUT: f64 = 250.0;
/// In the air it loses its spin at this rate, and never spins faster than that many degrees a second. Boosted
/// over an edge it goes up a bit.
pub const SPINS_OUT: f64 = 2.0;
pub const SPINS_AT_MOST: f64 = 720.0;
pub const LIFTS_OFF: f64 = 60.0;
/// Leaning over more than so many degrees it is pulled back, in radians a second in each second.
pub const LEANS_FROM: f64 = 35.0;
pub const LEANS_BACK: f64 = 4.0;
/// It lies if it has turned over and is slower than this for so long: its engine dies (15.7).
pub const LIES_BELOW: f64 = 50.0;
pub const DIES_AFTER: f64 = 1.0;
/// The gravity gun or the use key, held for so long, turns it upright within this time, while it is thrown
/// up so fast. Leaning over more than so many degrees it lies on its back, and goes the way
/// where it was hit. One that stands is pushed away with the last speed (15.7).
pub const HOLD_TO_RIGHT: f64 = 1.5;
pub const RIGHTED_IN: f64 = 0.8;
pub const RIGHTED_JUMPING: f64 = 250.0;
pub const ON_ITS_BACK: f64 = 150.0;
pub const PUSH_OF_BUGGY: f64 = 100.0;
/// It is stuck if it has gas for so long and stays slower than this, with a wheel off the ground. Boosted it
/// hops then, as fast upwards as along its nose (15.7).
pub const STRAINS_FOR: f64 = 1.5;
pub const STRAINS_BELOW: f64 = 31.0;
pub const HOPS: f64 = 150.0;
/// After so many hops the same way, no farther than this from where the first one began, the player is told
/// that there are other ways too (15.7).
pub const HOPS_IN_VAIN: u32 = 3;
/// Under water its engine does not start. That is heard for so long, and not again before (15.9).
pub const STARTS_IN_VAIN: f64 = 1.51;
pub const HOPPED_OFF: f64 = 150.0;

/// The gun (9): the bullets in a second, how far they leave its aim in degrees, for how many seconds it fires
/// in a row, and after how many without a shot it begins to fill up again, and in how many it is full then.
pub const CANNON_RATE: f64 = 66.0;
pub const CANNON_SPREAD: f64 = 1.0;
pub const CANNON_LASTS: f64 = 5.0;
pub const CANNON_RESTS: [f64; 2] = [1.0, 5.0];
/// How far the barrel gets round, in degrees, as the model says: to the right and to the left of the nose, up
/// and down.
pub const CANNON_YAW: [f64; 2] = [-165.0, 75.0];
pub const CANNON_PITCH: [f64; 2] = [-60.0, 10.0];
/// Its bullets push so many times as hard as others, and of so many one can be seen: the gap between two
/// traces is longer than a trace then (9.3).
pub const CANNON_PUSHES: f64 = 2.0;
pub const TRACE_OF_EVERY: u64 = 3;
/// So many seconds after the gun is there the boat is not locked any more, whatever became of the scene (1.5).
pub const UNLOCKS_AFTER: f64 = 60.0;

/// Whoever sees the boat within this reach can get in.
pub const GETS_IN_FROM: f64 = 100.0;
/// The eyes get to where the movement begins, and from its end to those of the driver, in this time.
pub const EYES_JOIN_IN: f64 = 0.2;
/// The way out has to be free for a box this wide.
pub const WAY_OUT_WIDTH: f64 = 16.0;
/// The view takes over this share of how the boat is tilted, within this time, and the height of the eyes
/// within that one. It is never farther above and below the place where it belongs than this: beyond that there is
/// a bar over the head of the driver, and the seat (4.3).
pub const VIEW_TILTS: f64 = 1.0 / 3.0;
pub const VIEW_TILTS_IN: f64 = 0.2;
pub const EYES_RISE_IN: f64 = 0.1;
pub const EYES_ABOVE: f64 = 5.0;
pub const EYES_BELOW: f64 = 20.0;
/// How deep it lies in water at rest.
pub const DRAUGHT: f64 = 3.4;
/// What the propeller and the brakes do, in units per second squared, and the propeller where nothing touches
/// the boat (7.3): the engine as its script has it. Without that it does not get over the sill of the dam of
/// d1_canals_13.
pub const THRUST: f64 = 400.0;
pub const THRUST_IN_AIR: f64 = 996.0;
pub const BRAKES: f64 = 600.0;
/// The share of its speed that it loses in water in a second along its nose without the propeller, and
/// aside.
pub const COASTS: f64 = 0.4;
pub const DRIFTS: f64 = 1.5;
pub const FASTEST_BOAT: f64 = 1200.0;
/// How far it turns in a second, how soon it does so, and the share of it that is left in the air and
/// for whoever only sets out. Our own: from this speed on it turns as it should.
pub const TURNS_BY: f64 = 90.0;
pub const TURNS_IN: f64 = 0.3;
pub const TURNS_LITTLE: f64 = 1.0 / 3.0;
pub const TURNS_FROM: f64 = 100.0;
/// It lies down on what is below its floats within this time. Our own: what is farther below them is out
/// of their reach.
pub const LEVELS_IN: f64 = 0.5;
pub const FLOATS_REACH: f64 = 16.0;
/// Edges below this height above its bottom do not stop it: so far its nose is raised (section 3 says the
/// same). An edge is what is steeper than this, in degrees.
pub const HIGHEST_EDGE: f64 = 5.0;
pub const STEEPEST_FLOOR: f64 = 40.0;
/// It has turned over if its upper side is so far from upright, and gets up after the first time within
/// the second one.
pub const TURNED_OVER: f64 = 60.0;
pub const LIES_FOR: f64 = 2.0;
pub const GETS_UP_IN: f64 = 1.0;
/// Slower than this for so long it sleeps, if nobody drives it.
pub const BOAT_IS_CALM: f64 = 5.0;
pub const BOAT_SLEEPS_AFTER: f64 = 1.0;
/// The propeller is as fast as it gets after this time, turns by so many degrees in a second then, and is
/// only a blur from this share on.
pub const PROPELLER_STARTS_IN: f64 = 1.0;
pub const PROPELLER_TURNS: f64 = 2000.0;
pub const PROPELLER_BLURS: f64 = 0.3;
/// Our own: how long its floats stay bent after they have hit the water.
pub const FLOATS_BEND_FOR: f64 = 0.3;

// The cranes of the coast: `docs/behaviour/vehicles.md`, 15.10. Units, seconds and degrees.

/// How far it turns in a second, and its boom goes from one end to the other in five. Both start and stop within
/// the third one.
pub const CRANE_TURNS: f64 = 25.0;
pub const BOOM_GOES: f64 = 2.0 / 5.0;
pub const CRANE_STARTS_IN: f64 = 0.5;
/// OUR CHOICE: the driver of `d2_coast_01` takes more time for that. Otherwise the load swings so far that it is
/// not above its goal for a long time.
pub const DRIVER_STARTS_IN: f64 = 4.0;
/// OUR CHOICE: after so long the driver no longer waits for the magnet to hang still above the goal. Half a turn
/// takes 11 seconds and the swing after it five, and this is twice that. The player sits locked up in the load.
pub const DRIVER_LOSES_PATIENCE: f64 = 30.0;
/// The cable goes down and up so fast, and down so far.
pub const CABLE_GOES: f64 = 300.0;
pub const LONGEST_CABLE: f64 = 1500.0;
/// OUR CHOICE: while it goes down it is never so much longer than the way to the magnet. Then it does not jerk when
/// that has fallen into it.
pub const CABLE_GIVES: f64 = 16.0;
/// OUR CHOICE: it pulls with so many times the weight of what hangs on it, and no more, if that is held fast.
pub const WINCH_PULLS: f64 = 4.0;
/// OUR CHOICE: the magnet loses this share of its speed against the end of the boom in a second, while it is not let
/// down. With nothing but the damping of the map it is still 200 units aside three seconds after the crane has
/// stopped, and no load can be set down.
pub const MAGNET_CALMS: f64 = 1.2;
/// OUR CHOICE: slower than this the magnet hangs still.
pub const MAGNET_IS_CALM: f64 = 40.0;
/// The driver lets go of a load this high above the goal: 850 on `d2_coast_01`, where the goal is at 537.
pub const SETS_DOWN_FROM: f64 = 313.0;
/// With a load it creaks so many seconds after the last time, while it moves.
pub const CREAKS_EVERY: [f64; 2] = [4.0, 8.0];
/// The first times somebody sits down in it the keys are shown.
pub const SHOWS_KEYS: u32 = 3;
