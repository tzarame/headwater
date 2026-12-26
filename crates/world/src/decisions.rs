//! TEMPORARY NUMBERS: everything that `docs/behaviour/weapons.md` and `hud.md` leave to the engine, in
//! one place. None of it is known about the game. `M` and a number is the measurement in section 8.2
//! of `weapons.md` that will settle it, `H` and a number the question in section 7 of `hud.md`.
//! Units, seconds, degrees.

// What the player sees of a weapon.

/// Field of view across a picture of 4:3 for what the hands hold (4.2). M1.
pub const HANDS_FIELD: f32 = 50.0;
/// Nothing of the hands that is nearer is shown.
pub const HANDS_NEAR: f32 = 1.0;
/// Size of the picture of a shot at the barrel, from and to, that at the guns of others, and for how
/// long it is seen (5.3). M1.
pub const FLASH_SIZE: [f32; 2] = [6.0, 9.0];
pub const FLASH_SIZE_OF_OTHERS: [f32; 2] = [12.0, 16.0];
pub const FLASH_TIME: f64 = 0.05;
/// A bullet that can be seen: units a second, and how long and wide it is (5.3).
pub const TRACE_SPEED: f32 = 8000.0;
pub const TRACE_LENGTH: f32 = 130.0;
pub const TRACE_WIDTH: f32 = 2.0;
/// The light of a shot: how far it reaches, its color as the screen shows it, how long it takes to
/// go out (5.3). M1.
pub const GLARE_RADIUS: f32 = 128.0;
/// How far a flame lights things, if rays show it: more than a shot, which is gone at once. OUR CHOICE.
pub const FLAME_RADIUS: f32 = 200.0;
/// How often its light changes in a second.
pub const FLAME_FLICKERS: f64 = 9.0;
pub const GLARE_COLOR: [f32; 3] = [1.0, 210.0 / 255.0, 120.0 / 255.0];
pub const GLARE_TIME: f64 = 0.1;
/// Marks of blows and bullets in a map. The oldest make room (5.2).
pub const MOST_MARKS: usize = 256;

// The flashlight and the glasses of the suit (`flashlight-zoom.md`). None of this was measured in the game, so
// it may change as a whole.

/// How wide the picture of the beam is, in degrees, how far it reaches, and its light in the units of the
/// light of the map.
pub const LAMP_FIELD: f32 = 50.0;
pub const LAMP_REACH: f32 = 1024.0;
pub const LAMP_COLOR: [f32; 3] = [1.0; 3];
/// As bright as can be up to this distance, then the weaker the farther. It ends softly on the last part
/// of its way, which is so long.
pub const LAMP_FULL: f32 = 128.0;
pub const LAMP_ENDS: f32 = 256.0;
/// The headlight of a boat or a buggy hardly turns to the road before it, so what it only grazes is lit so many
/// times as much, but no more than what faces it: as far as the buggy needs to stop, divided by how high its
/// lamp is (`vehicles.md`, 15.9).
pub const HEADLIGHT_GRAZES: f32 = 10.0;
/// So much of it falls on what the hands hold.
pub const LAMP_ON_HANDS: f32 = 0.25;
/// To the right of the eyes and below them. It crosses the look at this distance.
pub const LAMP_FROM: [f64; 2] = [6.0, 8.0];
pub const LAMP_AIMS: f64 = 256.0;
/// Seconds until it has used up the energy of the suit, and how much has to be there to light it up.
pub const LAMP_TIME: f64 = 30.0;
pub const LAMP_NEEDS: f64 = 0.1;
/// What the glasses show across a picture of 4:3, in degrees, in how many seconds, and how much slower
/// the view turns then.
pub const ZOOM_FIELD: f32 = 30.0;
pub const ZOOM_TIME: f64 = 0.25;
pub const ZOOM_TURNS: f32 = 0.35;

// Weapons (4.4).

/// How far the crowbar reaches from the eyes, how much farther straight down, and the side of the box that is
/// tried if a ray meets nothing. M2.
pub const CLUB_REACH: f64 = 56.0;
pub const CLUB_STOOPS: f64 = 20.0;
pub const CLUB_WIDTH: f64 = 16.0;
/// Until the next blow after a hit and after a miss, if there are no movements that tell it. M2.
pub const CLUB_HIT_TIME: f64 = 0.50;
pub const CLUB_MISS_TIME: f64 = 0.67;
/// The shortest time between two shots of the pistol, and between those while the key is held. M2.
pub const PISTOL_FASTEST: f64 = 0.13;
pub const PISTOL_HELD: f64 = 0.40;
/// How far a bullet can miss the aim, in degrees: the first one, how much more after each shot in a row, and
/// the most. With one magazine one can kill one soldier from 700 away, half the way to an enemy in the maps,
/// if the aim stays on the chest (`docs/behaviour/weapons.md`, 4.4 and 4.9).
pub const PISTOL_SPREAD: [f64; 3] = [1.0, 1.0, 2.0];
pub const SMG_SPREAD: [f64; 3] = [3.0, 0.0, 3.0];
pub const AR2_SPREAD: [f64; 3] = SMG_SPREAD;
/// Its authors say that the first bullet of the .357 goes where it is aimed, and each one after it less so.
pub const REVOLVER_SPREAD: [f64; 3] = [0.0, 1.0, 5.0];
/// After so many seconds beyond its pause it is as at first.
pub const REVOLVER_CALM: f64 = 1.0;
/// After so many seconds the row of shots of a gun that is held ends.
pub const ROW_ENDS: f64 = 0.5;
pub const BULLET_RANGE: f64 = 8192.0;
/// The SMG1 and the AR2: from one shot to the next one, and shots that come quicker than the second one are
/// a row.
pub const SMG_EVERY: f64 = 0.1;
pub const SMG_ROW: f64 = 0.2;
/// The .357: the movement of its shot is that long.
pub const REVOLVER_EVERY: f64 = 0.8;

/// The shotgun with the first key and with the other one (4.7). Pellets: seven are the fewest that end one
/// with a health of 50 from near, 7 x 8, and twice as many take two rounds. How far one leaves the aim,
/// in degrees, and how far it flies. M15.
pub const PELLETS: [usize; 2] = [7, 14];
pub const PELLET_SPREAD: [f64; 2] = [5.0, 7.0];
pub const PELLET_RANGE: f64 = 1024.0;
/// How long its movements take, if there are none that tell it: the two shots, the pump, and to open it,
/// to put one round in and to close it.
pub const SHOTGUN_FIRES: [f64; 2] = [0.33, 0.5];
pub const PUMP_TIME: f64 = 0.53;
pub const SHOTGUN_OPENS: f64 = 0.5;
pub const ROUND_GOES_IN: f64 = 0.4;
pub const SHOTGUN_CLOSES: f64 = 0.43;

/// Its grenade: the pause between two is as long as its movement, `altfire`. How fast it leaves the
/// barrel, ahead and up: from where such grenades lie in the maps enemies are seen 1335 units away, and
/// to throw that far takes 967 with our gravity.
pub const SHELL_PAUSE: f64 = 0.53;
pub const SHELL_SPEED: [f64; 2] = [1000.0, 0.0];
/// It explodes after so many seconds if it has met nothing.
pub const SHELL_LIVES: f64 = 10.0;

// The look of the gravity gun (4.6). All of it is our own.

/// Half of the size of its light and how strong it is, while it pulls or holds something and else.
pub const PULLS: (f32, f32) = (5.0, 1.0);
pub const WAITS: (f32, f32) = (2.5, 0.5);
/// The beam: units, how many units show the picture once, and how often in a second it flows by.
pub const BEAM_WIDTH: f32 = 4.0;
pub const BEAM_REPEATS: f32 = 64.0;
pub const BEAM_FLOWS: f64 = 2.0;
/// The beam of a sniper is this wide (`docs/behaviour/enemies.md`, 20), and else like that one.
pub const SNIPER_BEAM_WIDTH: f32 = 1.0;
/// The hands have a narrower view: a point has to be so much farther aside in the map to be seen there.
pub const HANDS_IN_MAP: f32 = 1.65;

// The ball of the AR2 (4.9).

/// From the key to the moment in which it leaves, as with the soldiers who have it, and how long the hands
/// are busy after that if no movement tells it.
pub const BALL_CHARGES: f64 = 0.53;
pub const BALL_FIRES: f64 = 0.7;
/// How wide it is, how fast, and for how long it flies. M17.
pub const BALL_WIDTH: f64 = 14.0;
pub const BALL_SPEED: f64 = 800.0;
pub const BALL_LIVES: f64 = 3.0;
/// At its end it pushes things that are nearer than this. So many of them fly at once.
pub const BALL_PUSHES: f64 = 128.0;
pub const MOST_BALLS: usize = 8;
/// What it does to things: they break like from this harm.
pub const BALL_HARM: f64 = 100.0;
/// Our own look: the light is twice as wide as the ball, and its trail as long as the way of a twentieth of
/// a second, 40 units.
pub const BALL_GLOW: f32 = 28.0;
pub const BALL_TRAIL_TIME: f32 = 0.05;

// The crossbow (4.11).

/// How long its shot and its reload take, if no movement tells it.
pub const CROSSBOW_FIRES: f64 = 0.67;
pub const CROSSBOW_LOADS: f64 = 1.83;
/// Units in a second, in the air and in water.
pub const BOLT_SPEED: f64 = 3000.0;
pub const BOLT_IN_WATER: f64 = 0.5;
/// How long it sticks in a wall, how many there are at once, and under which angle to a wall it bounces
/// off, in degrees.
pub const BOLT_STICKS: f64 = 20.0;
pub const MOST_BOLTS: usize = 32;
pub const BOLT_BOUNCES: f64 = 15.0;
/// It carries whoever it has killed so far to a wall or a floor. On the maps where the player has a crossbow every
/// second soldier has one so near behind him (`docs/behaviour/weapons.md`, 4.11).
pub const BOLT_PINS: f64 = 400.0;
/// Our own: no map is so large that it would fly longer without meeting anything.
pub const BOLT_LIVES: f64 = 20.0;
/// Through the sight, in degrees across a picture of 4:3, how long it takes to get there, and how much
/// slower the view turns then.
pub const SIGHT_FIELD: f32 = 25.0;
pub const SIGHT_TIME: f64 = 0.1;
pub const SIGHT_TURNS: f32 = SIGHT_FIELD / 75.0;

// The launcher of rockets (4.10).

/// How long its shot and the next rocket take, if no movement tells it, and when another weapon comes into the
/// hands after the last one.
pub const RPG_FIRES: f64 = 1.13;
pub const RPG_LOADS: f64 = 1.67;
pub const RPG_IS_EMPTY: f64 = 1.0;
/// It leaves with the first speed, lights after so long, and has the second one so many seconds later.
pub const ROCKET_SPEEDS: [f64; 2] = [400.0, 1000.0];
pub const ROCKET_LIGHTS: f64 = 0.15;
pub const ROCKET_GETS_FAST: f64 = 0.5;
/// Degrees in a second that it turns to the light, but not to one so near behind it.
pub const ROCKET_TURNS: f64 = 120.0;
pub const ROCKET_FORGETS: f64 = 200.0;
pub const ROCKET_LIVES: f64 = 12.0;
pub const ROCKET_REACH: f64 = 256.0;
/// Who shoots it takes only this share of the harm. Nearer to a wall than this it explodes at once.
pub const ROCKET_SPARES: f64 = 0.5;
pub const ROCKET_ROOM: f64 = 40.0;
/// The light has at least this many points of the picture. Our own: near by it is as wide as this.
pub const LASER_POINTS: f32 = 4.0;
pub const LASER_WIDTH: f32 = 1.0;

// Grenades (4.5).

/// Units in a second ahead and up: thrown and lobbed. Rolled along the floor.
pub const THROWN: [f64; 2] = [900.0, 200.0];
pub const LOBBED: [f64; 2] = [300.0, 100.0];
pub const ROLLED: f64 = 500.0;
/// It appears so far ahead of the eyes.
pub const LEAVES_HAND: f64 = 16.0;
/// Our own: whoever crouches and looks down more than this rolls it.
pub const LOOKS_DOWN: f64 = 45.0;
/// Seconds from the hand to the explosion. How often it blips, at first and at last: fast blips mean
/// that nobody can run out of its 250 units any more, which takes a policeman 1.4 s. Two slow ones fit
/// into the time before. The sound takes 0.07 s, so each of the fast ones is still heard alone.
pub const FUSE: f64 = 3.0;
pub const BLIP_SLOW: f64 = 0.8;
pub const BLIP_FAST: f64 = 0.2;
pub const BLIPS_FAST_FOR: f64 = 1.4;
/// Our own: how far it turns in the air, in radians for each unit.
pub const GRENADE_SPINS: f64 = 0.03;
/// When it leaves the hand, and how long that takes, if no movement tells it.
pub const PULLED_BACK: f64 = 0.2;
pub const THROW_TIME: f64 = 0.55;
pub const LEAVES_AT: f64 = 0.05;

// Explosions: clouds of fire that grow and fade, and a light. How large and how long is our own.

pub const BLAST_SIZE: [f32; 2] = [96.0, 224.0];
pub const BLAST_TIME: f64 = 0.35;
pub const BLAST_RADIUS: f32 = 512.0;

/// Its smoke gets as wide as the fire: from 60 to 100 units in the file, with a size of 1.
pub const BLAST_SMOKE: f32 = 1.4;

/// For how long the logic tells of sparks. They fly for half of that.
pub const SPARK_TIME: f64 = 0.2;
/// The rings on the water behind a boat (`docs/behaviour/vehicles.md`, 8): for how long they are seen, how wide
/// they are at first and at the end, and their opacity at first.
pub const WAKE_TIME: f64 = 1.5;
pub const WAKE_SIZES: [f32; 2] = [48.0, 200.0];
pub const WAKE_OPACITY: f32 = 0.35;

/// To take new rounds, to draw and to click, if there are no movements that tell it.
pub const RELOAD_TIME: f64 = 1.43;
pub const DRAW_TIME: f64 = 0.80;
pub const CLICK_TIME: f64 = 0.37;
/// A list of weapons without a key for so long is closed (`hud.md`, 4).
pub const CHOICE_TIME: f64 = 3.0;

// Things for the player (3).

/// A thing is taken if the body of the player, wider by this much on each side, touches it. M10.
pub const PICKUP_REACH: f64 = 12.0;
/// Units that a charger gives in a second. Not faster, so that its first sound and one round of the
/// next one, 3.5 s for the suit, fit into its 75 units. M10.
pub const CHARGE_RATE: f64 = 20.0;
/// The most of health and of the charge of the suit, where a charger does not say more (3.1).
pub const FULL_HEALTH: f64 = 100.0;
pub const FULL_ARMOR: f64 = 100.0;
/// Supplies decide what they are once the player is so near, and what others of them have given counts as long as it
/// lies so near to the player (3.4).
pub const RESUPPLY_REACH: f64 = 2048.0;
/// Those that a signal has made wait so many seconds for the weapon that comes with them, and whoever finds nothing
/// that the player lacks looks again after so many.
pub const RESUPPLY_WAITS: f64 = 0.2;
pub const RESUPPLY_LOOKS_EVERY: f64 = 1.0;
/// What the player ought to have where no supply of the map is the master, as shares of the most: health, charge, and
/// rounds for the pistol, the SMG1, its grenades, the .357, grenades, the AR2, the shotgun, rockets and bolts.
pub const RESUPPLY_SHARES: [f64; 11] = [1.0, 0.3, 0.5, 0.5, 0.1, 0.0, 0.1, 0.4, 0.5, 0.0, 0.0];
/// If less health than this is missing, a small bottle does.
pub const KIT_FROM: f64 = 25.0;

// Harm (6).

/// The share of `damage` that `trigger_hurt` takes each time. M6.
pub const HURT_SHARE: f64 = 0.5;
/// A `trigger_hurt` that doubles its harm starts anew after nobody was inside for so long (6.3).
pub const HURT_REST: f64 = 2.0;
/// The share of a blow that the suit takes, as long as it has a charge. M5.
pub const SUIT_SHARE: f64 = 0.5;
/// Falls up to the first height do nothing, those from the second on take all health. M4.
pub const FALL_HEIGHTS: [f64; 2] = [200.0, 600.0];
/// Water that is deeper breaks a fall (6.5). M4.
pub const SOFT_WATER: f64 = 32.0;
/// How long the air lasts below water: the bar has ten pieces, one for each second. It comes back no
/// faster than it goes, like the breath of whoever runs. What the lack of it takes, in one hit a second
/// because the sound of one takes 0.84 to 1.09 s: the deepest place that one has to go to is 3.8 s from
/// the air, so whoever turns at the first hit loses 40 at most. The same comes back in a second above
/// water. M7, H2.
pub const AIR_TIME: f64 = 10.0;
/// The same energy lets the player run for so long, and this much of it is needed to begin: one of the ten
/// pieces, else somebody who is out of breath would stumble. `docs/behaviour/hud.md`, section 3.
pub const RUN_TIME: f64 = 10.0;
pub const RUN_NEEDS: f64 = 0.1;
pub const AIR_RETURN: f64 = 10.0;
pub const DROWNING: f64 = 10.0;
pub const RECOVERY: f64 = 10.0;
/// The eyes of a dead player sink to the floor in this time, up to this height above it. After the
/// second time a key starts the map again (6.7).
pub const COLLAPSE: f64 = 0.5;
pub const DEAD_EYES: f64 = 10.0;
pub const DEAD_WAIT: f64 = 2.0;

// The screen (`hud.md`).

/// The flash of a scanner makes the screen white, which fades within this time: as long as its sound
/// (`docs/behaviour/enemies.md`, 8).
pub const DAZZLED: f64 = 0.9;

/// A blow that takes more is a heavy one (3): ordinary ones take up to 25, explosions, rockets and
/// guns 30 and more. The suit speaks of a large wound from there on too.
pub const HEAVY_BLOW: f64 = 25.0;
/// Blows from less than the first angle beside the look come from ahead, those from more than the
/// second one from behind (3).
pub const BLOW_ANGLES: [f64; 2] = [45.0, 135.0];
/// Less health or charge than this is little (2.2).
pub const LITTLE: f64 = 20.0;
/// How round the corners of panels are, in units of 1/480 of the height (1.2). H4.
pub const CORNER: f32 = 8.0;
/// How long the list of what was taken shows a thing, and how long it fades (4): as long as one sees
/// that the number has grown, 0.7 s through a heap of things and 2.1 s of its glow. H3.
pub const HISTORY_TIME: f64 = 3.0;
pub const HISTORY_FADE: f64 = 1.0;
