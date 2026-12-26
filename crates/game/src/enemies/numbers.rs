//! TEMPORARY NUMBERS of the enemies: everything that `docs/behaviour/enemies.md` leaves to the engine,
//! in one place. None of it is known about the game. `E` and a number is the measurement in section
//! 10 of that document that will settle it. Units, seconds, degrees.

// To notice and to forget (2.3).

/// How often an enemy looks around: usually, and if the player is farther away than this or if it
/// sleeps. E1.
pub const LOOKS_EVERY: f64 = 0.2;
pub const LOOKS_SELDOM: f64 = 1.0;
pub const FAR: f64 = 4096.0;
/// How far it sees, and how far beside its look. E1.
pub const SIGHT: f64 = 2048.0;
pub const SIGHT_ANGLE: f64 = 78.0;
/// So many others besides the player and its foe it looks for at once. If it sees none of them, the
/// next ones have their turn: looks are what costs most.
pub const LOOKS_FOR: usize = 4;
/// Whoever is in sight for so long is noticed, but not whoever runs past a doorway (2.3).
pub const NOTICES_AFTER: f64 = 0.4;
/// How far a noise is heard: where it is half as loud as near by, 280 divided by how it fades. A step as loud as it
/// can be and the bolt of a crossbow, a blow, a shot, and an explosion (2.3).
pub const STEP_REACH: f64 = 350.0;
pub const BLOW_REACH: f64 = 750.0;
pub const SHOT_REACH: f64 = 1040.0;
pub const BLAST_REACH: f64 = 1400.0;
/// How long it only looks there before it goes, if it says nothing meanwhile.
pub const LISTENS: f64 = 1.0;
/// The player makes a noise above the first speed, runs above the second one, and steps are as loud as they can be
/// from the last one on (`sound.md`, 2.3).
pub const STANDS_STILL: f64 = 1.0;
pub const LOUD_STEP: f64 = 160.0;
pub const LOUDEST_STEP: f64 = 210.0;
/// Out of sight for so long means lost from sight: as long as it takes to be noticed. Then after how long it is
/// lost at all, and how long it then stands where it saw somebody last.
pub const LOST_FROM_SIGHT: f64 = NOTICES_AFTER;
pub const FORGETS_AFTER: f64 = 10.0;
pub const SEARCHES: f64 = 5.0;
/// How long news take to the others of a squad: each of them needs as long as the first one.
pub const NEWS_TIME: f64 = NOTICES_AFTER;
/// Grigori is left alone unless he is so many times nearer than the player, or the player has not been seen for so
/// many seconds (`way-ravenholm.md`, 3.4).
pub const COMPANION_NEARER: f64 = 2.0;
pub const LOOKS_FOR_PLAYER: f64 = 3.0;

// Pain, death, corpses (2.5).

pub const PAIN_EVERY: f64 = 0.7;
/// A blow that takes a larger share of the full health makes it flinch.
pub const HEAVY_SHARE: f64 = 1.0 / 3.0;
/// How long a flinch takes, if no movement tells it.
pub const FLINCH: f64 = 0.6;
/// How long a corpse takes to lie down.
pub const TOPPLES: f64 = 0.5;
/// More corpses than this make the oldest one go once the player does not look, and it takes so long to fade
/// (`docs/behaviour/map-physics.md`, 3.8).
pub const MOST_CORPSES: usize = 32;
pub const CORPSE_GOES: f64 = 2.0;
/// Those that the map does not want for long go after the first of these times if the player does not look, and after
/// the second one even then. So many of them may lie if the map does not say it.
pub const MARKED_GOES: [f64; 2] = [10.0, 20.0];
pub const MOST_MARKED: usize = 8;
/// Enemies in a map at once. Makers wait if there are more.
pub const MOST_ENEMIES: usize = 128;

// Walking (2.6). Whatever is the same for people is in `crate::decisions`.

/// A foe that has gone farther than this from where the way leads needs another way. How often an
/// enemy looks for one, and how often if there is none: that costs more than all else.
pub const FOLLOWS: f64 = 40.0;
pub const SEEKS_EVERY: f64 = 0.5;
pub const SEEKS_IN_VAIN: f64 = 2.0;
/// Whoever does not get on for so long has arrived.
pub const GIVES_UP: f64 = 2.0;
/// Nearer than this is there.
pub const THERE: f64 = 24.0;

// Policeman (3). E2 unless it says something else; what is not in 3.4 is marked as our own.

/// From how far he stands and shoots with a pistol and with an SMG1. From farther away none of his longest burst
/// would hit, so he comes and shoots on the way (3.4).
pub const PISTOL_RANGE: f64 = 500.0;
pub const SMG_RANGE: f64 = 800.0;
/// The pause between two bursts, from and to, for those of whom the map says nothing: like the middle
/// step of the table in `goals`.
pub const PAUSES: [f64; 2] = [1.0, 2.0];
/// How far a bullet leaves its aim at most, in degrees: the `spread` of the guns that maps fire by themselves,
/// with the sound of the SMG1 at all 12, with that of the AR2 at 14 of 16; the other two miss on purpose
/// (`docs/behaviour/enemies.md`, 14.3, rule 4). The pellets of a shotgun do so, too.
pub const SPREAD: f64 = 5.0;
/// In the first burst after he has noticed his foe: of seven bullets from 500 away one meets the player.
pub const SPREADS_AT_FIRST: f64 = 8.0;
/// Our own: how long he takes aim before the first burst of his turn, so that a player has time to
/// answer.
pub const TAKES_AIM: f64 = 0.5;
/// Our own: how far beside his look a foe may be when he fires.
pub const AIM_ANGLE: f64 = 10.0;
/// Our own: the eyes of somebody who is no player are so far below the top of the body.
pub const EYES_BELOW_TOP: f64 = 8.0;
/// So many of a squad shoot at once. Our own: after so many bursts others can have their turn.
pub const SHOOT_AT_ONCE: usize = 2;
pub const BURSTS_IN_TURN: u32 = 3;
/// How near something to hide behind has to be: so far he runs in the longest pause between two bursts. How long he
/// sits there to load a pistol or another gun, and how often he goes there when he is hurt: about once in a life,
/// which is twelve bullets of an SMG1.
pub const COVER_WITHIN: f64 = 370.0;
pub const SITS: [f64; 2] = [3.3, 3.0];
pub const HIDES_WHEN_HURT: f64 = 0.08;
/// Our own: how long he does not look for something to hide behind again, whatever came of it.
pub const HIDES_AGAIN: f64 = 6.0;
/// Height of the eyes of somebody who crouches (1.2).
pub const LOW_EYES: f64 = 35.0;
/// Our own, for those who have no turn: how far away another place may be, how often he looks for
/// one, how many he tries, how near it may be to his foe, and how long he can be on the way.
pub const MOVES_WITHIN: f64 = 400.0;
pub const MOVES_EVERY: [f64; 2] = [2.0, 4.0];
pub const MOVES_TRIED: usize = 4;
pub const KEEPS_AWAY: f64 = 200.0;
pub const MOVES_FOR: f64 = 6.0;
/// Our own: nobody goes where somebody else is this near.
pub const HUMAN_ROOM: f64 = 40.0;
/// Our own, so that nobody shuts the player in: nobody shoots from nearer than this, or from a passage
/// that is nearer than that. How far he goes to get out of the way, how often he looks for such a place,
/// and how long he waits where he does not see the player.
pub const CLEAR_OF_FOE: f64 = 100.0;
pub const PASSAGE_WITHIN: f64 = 300.0;
pub const OUT_OF_THE_WAY: [f64; 4] = [32.0, 64.0, 96.0, 128.0];
pub const MAKES_WAY_EVERY: f64 = 2.0;
pub const WAITS_OUTSIDE: f64 = 5.0;
/// He runs from a grenade as long as it is nearer than this, the reach of its harm. Our own: how far he wants to get.
pub const FLEES_FROM: f64 = 250.0;
pub const FLEES_TO: f64 = 300.0;
/// He lets his manhack go only if the player is farther away: whoever runs is with him before it is out. Our own:
/// where it leaves his hand.
pub const DEPLOYS_FROM: f64 = 300.0;
pub const MANHACK_HAND: [f64; 3] = [24.0, 12.0, 68.0];
/// The end of the gun of somebody who stands and who crouches, if the model does not tell it.
pub const MUZZLES: [[f64; 3]; 2] = [[28.0, 0.0, 56.0], [28.0, 0.0, 36.0]];
/// How long movements take, and when something happens in them, if they do not tell it (3.1).
pub const DRAW_TIME: f64 = 1.17;
pub const DRAWS_AT: f64 = 0.37;
pub const LOAD_TIME: f64 = 1.33;
pub const LOADS_AT: f64 = 1.13;
pub const DEPLOY_TIME: f64 = 1.67;
pub const DEPLOYS_AT: f64 = 1.1;

// The map leads policemen (3.5). All of it is our own.

/// If there is no way to a point for so long it counts as reached.
pub const NO_WAY_TO_POINT: f64 = 10.0;
/// How fast somebody comes down on a rope, and how long it takes to land, if no movement tells it.
pub const ROPE_SPEED: f64 = 250.0;
/// He gets slower over so much of the way, down to this.
pub const ROPE_BRAKES: f64 = 60.0;
pub const ROPE_ENDS_WITH: f64 = 100.0;
/// The rope hangs so far above where he is at first, and so much of it hangs below him.
pub const HOOK_ABOVE: f64 = 61.0;
pub const ROPE_HANGS: f64 = 100.0;
/// Seconds after he is down: until it falls, and until it is gone.
pub const ROPE_HOLDS: f64 = 0.3;
pub const ROPE_GOES: f64 = 2.0;
pub const ROPE_LANDS: f64 = 1.67;

// Soldier (14.3). What is marked as our own is not in the document.

/// From how far he shoots: at everybody whom he sees, but the pellets of a shotgun fly no farther
/// (`docs/behaviour/weapons.md`, 4.7).
pub const SOLDIER_RANGE: f64 = SIGHT;
pub const SHOTGUN_RANGE: f64 = 1024.0;
/// So near he comes to somebody whom he sees, and with a shotgun.
pub const SOLDIER_COMES: f64 = 800.0;
pub const SHOTGUN_COMES: f64 = 350.0;
/// While the player loads he runs on with it, if he is no farther away than this, up to where most of the
/// pellets meet the player (14.3, rule 7).
pub const SHOTGUN_RUSHES_FROM: f64 = 480.0;
pub const SHOTGUN_RUSHES_TO: f64 = 170.0;
pub const PELLETS: u32 = 7;
/// How long he has his turn to shoot, and how long if he does not see his foe any more.
pub const TURN_LASTS: f64 = 6.0;
pub const TURN_UNSEEN: f64 = 2.0;
/// Whoever has no turn goes around: so far from his foe, and so many degrees to the side of the first one
/// who shoots.
pub const FLANK_RANGE: std::ops::RangeInclusive<f64> = 300.0..=700.0;
pub const FLANK_ANGLE: std::ops::RangeInclusive<f64> = 60.0..=120.0;
/// Our own: how long he can be on the way there. A third of a circle with 700 units around his foe is
/// 1466 long, 7 seconds with the 215 units a second of his run, and no way is that straight.
pub const FLANKS_FOR: f64 = 10.0;
/// Our own: at so many points of the way he looks whether he can be seen, and so many ways he compares.
pub const FLANK_LOOKS: usize = 4;
/// A grenade flies if nobody of the squad has seen the player for so long, from so far away, and if no
/// friend is so near to where it falls. The next one of the squad comes after so many seconds.
pub const GRENADE_UNSEEN: f64 = 3.0;
pub const GRENADE_RANGE: std::ops::RangeInclusive<f64> = 250.0..=1100.0;
pub const GRENADE_ROOM: f64 = 250.0;
pub const GRENADE_EVERY: f64 = 9.0;
/// How long it flies, from the flattest way to the highest, and how fast at most, like that of the player.
pub const GRENADE_FLIES: [f64; 3] = [1.0, 1.3, 1.6];
pub const GRENADE_SPEED: f64 = 900.0;
/// Our own: it may fall this far from its goal. The radius of its explosion is 250, so half of the harm is
/// left there.
pub const GRENADE_MISSES: f64 = 125.0;
/// Behind his cover he leaves one for a player who comes running from nearer than this.
pub const LEAVES_GRENADE: f64 = 300.0;
/// He strikes with his gun, and what that does besides the harm.
pub const BASH_RANGE: f64 = 50.0;
pub const BASH_SHOVES: f64 = 150.0;
pub const BASH_EVERY: f64 = 1.5;
/// How often a soldier whom the player has killed leaves a grenade.
pub const DROPS_GRENADE: f64 = 1.0 / 3.0;
/// The lengths of his movements and the moments in them, if the files do not tell them (14.2).
pub const THROW_TIME: f64 = 1.11;
pub const THROWS_AT: f64 = 0.67;
pub const PLACE_TIME: f64 = 1.29;
pub const PLACES_AT: f64 = 0.71;
pub const BASH_TIME: f64 = 0.9;
pub const BASHES_AT: f64 = 0.43;
pub const SIGNAL_TIME: f64 = 1.27;

// Barnacle (4). E5.

/// Where its tongue ends above the floor if the map does not say it.
pub const TONGUE_REST: f64 = 16.0;
/// The longest tongue.
pub const LONGEST_TONGUE: f64 = 4096.0;
/// How far the tongue swings.
pub const TONGUE_SWING: f64 = 4.0;
/// How fast it pulls, and comes down again without prey.
pub const TONGUE_PULLS: f64 = 60.0;
/// A thing of this mass in kg stays where it is.
pub const HEAVIEST_PREY: f64 = 100.0;
pub const BARNACLE_BITE: f64 = 10.0;
/// Whoever cannot be pulled any farther is let go after this time.
pub const TONGUE_TIRES: f64 = 3.0;
/// The most that the fall from a tongue takes.
pub const SOFT_FALL: f64 = 10.0;
/// When it bites, and how long it eats, if no movement tells it.
pub const BITES_AT: f64 = 0.5;
pub const EATS: f64 = 1.47;
pub const SPITS_AT: f64 = 1.87;

// Headcrab (5). E3.

/// From how far all kinds jump, also from right beside somebody, and how far beside its look the target may be.
/// The jump that the game shows by
/// itself, in `canal5b_sewer_jump`, begins with 430 units a second: that reaches the eyes of the player
/// from 200 units with our gravity.
pub const JUMP_RANGE: f64 = 200.0;
pub const JUMP_ANGLE: f64 = 15.0;
/// Units in a second along the ground, and the shortest and longest flight.
pub const JUMP_SPEED: f64 = 400.0;
pub const JUMP_TIME: [f64; 2] = [0.3, 0.8];
/// Until the next one it stands still for one round of either of these, if the files do not tell how long
/// they are.
pub const JUMP_PAUSES: [(&str, f64); 2] = [("idleb", 1.17), ("idle01", 2.27)];
/// How near it has to come to bite, and the speed with which it bounces back and up.
pub const BITE_REACH: f64 = 4.0;
pub const BOUNCES: [f64; 2] = [120.0, 100.0];
/// Without a foe it digs itself in again at a point that is nearer than this.
pub const DIGS_IN_WITHIN: f64 = 512.0;
pub const DROWNS_AFTER: f64 = 1.5;
/// The moment of the jump, and how long the way out takes, if no movement tells it.
pub const JUMPS_AT: f64 = 0.17;
pub const COMES_OUT: f64 = 1.5;
pub const DIGS: f64 = 1.4;

// Zombie (6). E2.

/// From how far it strikes, and how far beside its look.
pub const STRIKE_RANGE: f64 = 50.0;
pub const STRIKE_ANGLE: f64 = 30.0;
/// The box in front of its chest that has to meet the target: half of its sides.
pub const STRIKE_BOX: [f64; 3] = [16.0, 16.0, 32.0];
/// The headcrab gets away unless the head has taken so much, before that counts more for a head: its own
/// health.
pub const CRAB_TAKES: f64 = 10.0;
/// The cry, the blow and the end of the movement, if it does not tell them.
pub const CRIES_AT: f64 = 0.17;
pub const STRIKES_AT: f64 = 0.83;
pub const STRIKE_TIME: f64 = 1.87;

/// Our own: how near a closed door has to be to be struck, and how long that takes if no movement
/// tells it.
pub const POUNDS_WITHIN: f64 = 24.0;
pub const POUNDS_AT: f64 = 0.47;

/// A thing of this mass in kg that is in its way flies to somebody who is not farther away than this,
/// so fast, as the hand does in that movement, and not more often than this in seconds: a thing takes up to
/// 25, and from afar it must not do more harm than its blows, which take 8.8 in a second. With that speed it
/// goes a little farther than that.
pub const SWATS: std::ops::RangeInclusive<f64> = 5.0..=100.0;
pub const SWATS_WITHIN: f64 = 350.0;
pub const SWAT_SPEED: f64 = 500.0;
pub const SWATS_EVERY: f64 = 3.0;
/// Our own: how near the thing has to be, and from which height on it is struck with a raised arm. The
/// end of the movement and the blow, if it does not tell them.
pub const SWAT_REACH: f64 = 32.0;
pub const SWATS_HIGH: f64 = 24.0;
pub const SWAT_TIME: f64 = 1.4;
pub const SWATS_AT: f64 = 0.45;

// Manhack: the reason for each of them stands in section 7.

pub const FLIGHT_SPEED: f64 = 250.0;
/// Degrees in a second.
pub const FLIGHT_TURNS: f64 = 180.0;
/// How fast it changes its speed, in units per second in a second.
pub const FLIGHT_GAINS: f64 = 500.0;
pub const FLIGHT_BOBS: f64 = 8.0;
/// Those of a swarm keep this far apart.
pub const FLIGHT_ROOM: f64 = 48.0;
/// Our own: nearer than this a corner of its way is passed.
pub const CORNER_REACH: f64 = 40.0;
/// Where it looks for somebody whom it does not see: so high above the feet.
pub const HEAD_HEIGHT: f64 = 56.0;
/// From so near it charges: that takes as long as its cry before it.
pub const CHARGE_RANGE: f64 = 380.0;
pub const CHARGE_SPEED: f64 = 400.0;
pub const CHARGE_EVERY: f64 = 1.5;
/// How often its blades cut, how near it has to be, and how fast it leaps back and up then.
pub const CUTS_EVERY: f64 = 0.8;
pub const CUT_REACH: f64 = 2.0;
pub const LEAPS_BACK: [f64; 2] = [200.0, 80.0];
/// How fast a blow with a club sends it away, and for how long it cannot steer then.
pub const KNOCKED: f64 = 300.0;
pub const REELS: f64 = 0.88;
/// The same after its own cuts and walls.
pub const RECOVERS: f64 = 0.3;
/// How long it works below water.
pub const FLOODS_AFTER: f64 = 1.3;
/// How long it unfolds, if no movement tells it.
pub const UNFOLDS: f64 = 2.1;

// Where a gun points to (`docs/formats/animation.md`, 4.11).

/// The shoulders are so far below the eyes, and the chest is at this share of the height.
pub const SHOULDERS: f64 = 12.0;
pub const CHEST: f64 = 0.7;
/// Degrees in a second towards somebody, and back within 0.3 seconds from the farthest.
pub const AIM_TURNS: f64 = 200.0;
pub const AIM_LEAVES: f64 = 280.0;
pub const AIMS_ASIDE: f64 = 45.0;

// Points of the map (3.6 and 3.7).

/// Nearer than this he has come to a point of an attack.
pub const ARRIVES_WITHIN: f64 = 36.0;
/// So near to one of his points is near enough, and a foe within the other distance frees him.
pub const POINTS_REACH: f64 = 128.0;
pub const FREES_WITHIN: f64 = 150.0;
/// Our own: whoever has not come nearer to a foe for so many seconds goes to his points, and stays
/// there so long.
pub const STOPPED_FOR: f64 = 4.0;
pub const KEEPS_POINTS_FOR: f64 = 20.0;
/// The fight has changed when a foe has gone so far.
pub const FIGHT_CHANGES: f64 = 200.0;
/// After so many bursts he takes cover this much nearer to his foe.
pub const BURSTS_THERE: u32 = 3;
pub const NEARER: [f64; 2] = [100.0, 300.0];

// Scanners (8, and `docs/behaviour/helicopter.md`, 8.2).

pub const SCANNER_SPEED: f64 = 300.0;
/// How far it stays from whom it looks at, and how high above the eyes.
pub const SCANNER_DISTANCE: [f64; 2] = [100.0, 200.0];
/// Our own.
pub const SCANNER_ABOVE: f64 = 40.0;
/// Our own: so far it sees somebody, and at so many it looks when the first ones are hidden.
pub const SCANNER_SEES: f64 = 1024.0;
pub const MOST_LOOKS: usize = 4;
/// Our own: the face of somebody is so far below the top.
pub const SCANNER_FACES: f64 = 8.0;
/// Our own: nearer than this it has passed a corner of its path.
pub const SCANNER_PASSES: f64 = 64.0;
/// Our own: it gives up after so many seconds to look at somebody whom a signal names.
pub const SCANNER_TRIES: f64 = 15.0;
/// Seconds between two pictures, and how long the eye opens and closes.
pub const SCANNER_PAUSE: f64 = 10.0;
pub const SCANNER_OPENS: f64 = 0.63;
pub const SCANNER_CLOSES: f64 = 0.97;
/// Our own: it looks there within so many degrees when it takes a picture.
pub const SCANNER_AIMS: f64 = 15.0;
/// The flash blinds the player from nearer than this.
pub const SCANNER_BLINDS: f64 = 250.0;
/// Our own: policemen this near to the player hear of the picture.
pub const SCANNER_TELLS: f64 = 1024.0;
/// Our own: how far down its lamp shines when it looks at nobody, in degrees.
pub const SCANNER_SHINES: f64 = 25.0;
/// It dives with less than this share of its health, after so many seconds of its siren.
pub const DIVES_BELOW: f64 = 1.0 / 3.0;
pub const SCANNER_WARNS: f64 = 0.5;
pub const DIVE_SPEED: f64 = 600.0;
pub const DIVE_HARM: f64 = 25.0;

// Allies (`docs/behaviour/way-ravenholm.md`, 3, and 15.4).

/// `ai_goal_lead` without its keys.
pub const LEADS_WITHIN: f64 = 128.0;
pub const COMES_BACK_FROM: f64 = 160.0;
/// Our own: he waits and calls for so long before he comes back.
pub const CALLS_FOR: f64 = 5.0;
/// Seconds between two calls (13.6).
pub const CALLS_EVERY: [f64; 2] = [10.0, 15.0];
/// Our own: somebody who is so far beside his look he turns to.
pub const LOOKS_BESIDE: f64 = 20.0;
/// The movement of his shot, one after another, if its file does not tell it, and how far aside a bullet
/// goes, in degrees (`docs/behaviour/way-ravenholm.md`, 3.4, as the next three).
pub const RIFLE_TIME: f64 = 1.63;
pub const RIFLE_LOADS: f64 = 3.93;
pub const RIFLE_AT: f64 = 0.73;
pub const RIFLE_SPREAD: f64 = 2.0;
/// Our own: on his way he stops for an enemy who is so near.
pub const DEFENDS_WITHIN: f64 = 180.0;
/// He runs if a zombie would strike him less than the first of these seconds after his next shot, and goes back when
/// that has become the second. One that walks like most of them is so near then if he has just begun to load.
pub const SPARE_TIME: [f64; 2] = [2.0, 3.0];
pub const RETREATS_FROM: f64 = 350.0;
/// How fast they walk, in units a second: he runs faster than these.
pub const ZOMBIES_WALK: [(&str, f64); 3] = [
    ("npc_zombie", 45.0),
    ("npc_zombie_torso", 31.0),
    ("npc_poisonzombie", 56.0),
];
/// Our own, without a measurement: how far he runs where there is no node, and how much farther from them
/// he has to get.
pub const RETREATS: [f64; 3] = [80.0, 140.0, 200.0];
pub const RETREATS_GAIN: f64 = 40.0;
/// Our own: he runs on as long as nobody is so near to so much of his way. He runs 210 in a second
/// (`run_holding_all`). In that time slow ones get 45 farther, and they reach 50.
pub const PASSES_AHEAD: f64 = 200.0;
pub const PASSES_BESIDE: f64 = STRIKE_RANGE + 45.0;
/// Our own: whoever is so near strikes him already. Then he also runs past others, as near as two bodies
/// of 32 can.
pub const CAUGHT_WITHIN: f64 = STRIKE_RANGE + 10.0;
pub const BREAKS_PAST: f64 = 34.0;
/// Our own: if he does not get away he shoots twice, 1.63 seconds each, before he tries it again.
pub const STANDS_FOR: f64 = 3.3;
/// Our own, without a measurement: how far he steps aside if the player is before his gun, at most this
/// often in seconds.
pub const STEPS_ASIDE: [f64; 5] = [48.0, 80.0, 112.0, 160.0, 240.0];
pub const STEPS_ASIDE_EVERY: f64 = 1.0;
/// If he is not at the point of an attack after so many seconds he is put there: when the player does not
/// look, and in the end all the same (3.3 there). The last point of the cemetery opens the gate: 60
/// seconds after the 91 of the document, which count from 48 before he is sent there.
pub const LATE: f64 = 30.0;
pub const TOO_LATE: f64 = 60.0 + 91.0 - 48.0;
/// Nearer than this he always aims at the head, and farther away at the chest.
pub const AIMS_AT_HEAD: f64 = 300.0;
/// Nobody shoots if the player is this near to the way of the bullet.
pub const SPARES_WITHIN: f64 = 24.0;
/// Our own: an enemy who is so near to the player attacks.
pub const SAVES_WITHIN: f64 = 80.0;

/// Citizens with a gun (15.4): `sk_ally_regen_time`, the seconds for one point of health, if they were not
/// hurt for so many.
pub const CITIZEN_RECOVERS: f64 = 0.2;
pub const RECOVERS_AFTER: f64 = 5.0;

/// Alyx (16.3): the most that she takes in a second, and after how many seconds she is put where the player
/// already waits for her. Our own: twice as long if the player looks there.
pub const ALYX_TAKES: f64 = 20.0;
/// The same for Barney, so that he stands as long under fire as she does (22.1).
pub const BARNEY_TAKES: f64 = 5.0;
pub const ALYX_LATE: f64 = 20.0;

/// Our own: how wide a point is at which somebody shall shoot (2.4), about as wide as a head.
pub const TARGET_WIDTH: f64 = 16.0;

// Sniper (20).

/// How far he and his beam reach. The two of `d1_town_05` watch over 2000 units of road, and nobody else
/// sees farther than 2048; his bullet needs half a second for this.
pub const SNIPER_SEES: f64 = 4096.0;
/// The beam comes to somebody while he notices them, within this time. It stays on the player for so long before
/// he shoots, and on others if the map does not say how long.
pub const SNIPER_COMES: f64 = NOTICES_AFTER;
pub const SNIPER_WARNS: f64 = 1.0;
pub const SNIPER_PAINTS: f64 = 1.0;
pub const SNIPER_BULLET: f64 = 8000.0;
pub const SNIPER_LOADS: f64 = 1.4;
/// So long he waits where somebody has gone.
pub const SNIPER_WAITS: f64 = 2.0;
/// He looks at things that are so near to the line of the look of the player, for so long, and shoots at one
/// of four.
pub const SNIPER_BESIDE: f64 = 200.0;
pub const SNIPER_SEARCHES: f64 = 1.5;
pub const SNIPER_SHOOTS_THINGS: f64 = 0.25;
/// He remembers so many points of the way that somebody has gone, for so long.
pub const SNIPER_REMEMBERS: f64 = 1.0;
pub const SNIPER_POINTS: f64 = 10.0;
/// An explosion of so much harm kills him from nearer than this, and he hides from a grenade there.
pub const SNIPER_BLAST: f64 = 30.0;
pub const SNIPER_FEELS: f64 = 128.0;
/// A bullet is heard that passes the ears nearer than this.
pub const SNIPER_HEARD: f64 = 64.0;
/// Our own: his body begins so far before him, where `d1_town_05` holds the `phys_ragdollmagnet` for it, and
/// flies as fast as the map throws that of the second one, with `m_flVelocity` 150.
pub const SNIPER_FALLS_OUT: f64 = 50.0;
pub const SNIPER_FLIES_OUT: f64 = 150.0;

// Ravenholm (12). Whatever is not in the document has its argument beside it.

/// Fast zombie (12.3): from where it leaps. From nearer it is there sooner on foot, and with its speed
/// it gets no farther than 467 with our gravity.
pub const LEAP_RANGE: [f64; 2] = [125.0, 450.0];
/// How far beside its look: it cannot turn in the air, and its hands reach 23 aside, which is so much at
/// the nearest.
pub const LEAP_ANGLE: f64 = 10.0;
/// How often in seconds: the longest leap takes 2.6 s, and the player has to have time for a shot.
pub const LEAP_EVERY: f64 = 3.5;
/// Along the ground: 600 at 45 degrees, which nine of ten gaps that it has to leap over need.
pub const LEAP_SPEED: f64 = 425.0;
/// What that takes, and how it shoves whom it meets: as fast as it slides itself when it lands.
pub const LEAP_HARM: f64 = 6.0;
pub const LEAP_SHOVES: f64 = 215.0;
/// A blow from this on stops it in the air: two pellets, but no single bullet of a pistol. It gets up
/// after so long, as `leap_land` takes.
pub const LEAP_BREAKS: f64 = 15.0;
pub const LEAP_FALLS_FOR: f64 = 0.6;
/// How near it strikes: its hand is 22 ahead then, and 16 more are the body of the player.
pub const CLAWS_REACH: f64 = 38.0;
/// What each claw takes and what the large blow does, that of an ordinary zombie with one hand. It is
/// every fifth round, when the cry `Frenzy` is over.
pub const CLAW_HARM: f64 = 3.0;
pub const SLASH_HARM: f64 = 10.0;
pub const SLASH_EVERY: u32 = 5;
/// From here on it cries as if it were far away: it needs so long to get here as the cry takes, 3.41 s.
/// The same counts as near when another one dies: the document has no other border between near and far
/// for it.
pub const CRIES_FAR: f64 = 740.0;
/// How often it roars when it sees somebody for the first time. They come in pairs mostly: one roars
/// and the other one runs.
pub const ROARS: f64 = 0.5;
/// The lengths of its movements and the moments in them, for files that do not tell them (12.3).
pub const LEAPS_AT: f64 = 0.27;
pub const LANDS: f64 = 1.1;
pub const CLAWS_FOR: f64 = 0.47;
pub const CLAWS_AT: f64 = 0.10;
pub const SLASHES_FOR: f64 = 1.13;
pub const SLASHES_AT: f64 = 0.60;
pub const ROARS_FOR: f64 = 1.63;
pub const MOUNTS: f64 = 1.0;
pub const DISMOUNTS: f64 = 1.73;
/// The paths of `climbmount`, of a round of `climbloop` and of `climbdismount` in `zombie/fast.mdl`: how
/// far up they lead, and the last one also ahead.
pub const MOUNTS_BY: f64 = 90.8;
pub const DISMOUNTS_BY: [f64; 2] = [53.4, 106.6];

/// Poison zombie (12.4): how near its hand strikes: it has stepped 15 ahead then, its hand is 32 ahead,
/// and 16 more are the body of the player.
pub const POISON_STRIKES: f64 = 63.0;
/// From where it throws: nearer ones leap by themselves, and with that speed it gets no farther than 377
/// with our gravity.
pub const THROW_RANGE: [f64; 2] = [200.0, 375.0];
/// How often: warning and throw take 3.9 s, and the player has to have time to run through this range.
pub const THROWS_EVERY: f64 = 5.0;
/// Along the ground: the hand moves with 500 before it lets go, at 45 degrees.
pub const THROWN_CRAB: f64 = 350.0;
/// Which blows it feels: those from more than a bullet of the .357, which take a third of it.
pub const POISON_FLINCHES: f64 = 40.0;
/// The lengths and moments of its movements (12.4).
pub const WARNS_FOR: f64 = 1.3;
pub const THROWS_FOR: f64 = 2.6;
pub const THROWS_CRAB_AT: f64 = 1.3;
pub const LETS_LEAP_FOR: f64 = 2.67;
pub const LETS_LEAP_AT: f64 = 2.27;

/// Black headcrab (12.4): how long it hides after a bite. In that time it gets 389 units with the 108 in a
/// second of `Scurry`, which nine of ten ways from one cover to another are not longer than. It looks
/// for a place at thirds of that way.
pub const SCURRIES_FOR: f64 = 3.6;
pub const SCURRIES_TO: [f64; 3] = [130.0, 260.0, 389.0];
/// It comes from a side: so far beside the target it goes, which is the reach of its own jump cut in
/// half, so that it can jump from there.
pub const CREEPS_ASIDE: f64 = 100.0;
/// The lengths and moments of its movements (12.4).
pub const THREATENS_FOR: f64 = 1.5;
pub const THREATENS_AT: f64 = 0.1;
pub const TELEGRAPHS_AT: f64 = 0.5;
pub const BLACK_JUMPS_AT: f64 = 1.4;

/// Fast headcrab (12.4): how long it rests, one to three hops.
pub const FAST_JUMP_PAUSE: [f64; 2] = [0.3, 0.9];
/// It hops aside as fast as it runs, and so far up that it lands after the 0.30 s of `hopleft`.
pub const HOPS_ASIDE: f64 = 188.0;
pub const HOPS_FOR: f64 = 0.3;

/// Burning zombies cry this often (12.5): the longest of the six cries takes 1.37 s.
pub const BURNS_CRYING: f64 = 1.5;
/// An explosion that does more tears a zombie in two (12.5), twice as much as its whole life: a barrel or a
/// grenade near by. What is left of one without legs has at least so much health, that of the headcrab
/// that steers it.
pub const BLAST_CUTS: f64 = 100.0;
pub const TORSO_LIVES: f64 = 10.0;
/// The upper half gets so much speed up besides that of the whole: it rises 7 units, enough to come
/// off the legs.
pub const TORSO_LIFTS: f64 = 100.0;
/// Below this height a blade meets the legs: `Bip01_Pelvis` of `zombie/classic.mdl` and
/// `zombie/fast.mdl` is there in the pose of the file.
pub const HIPS: f64 = 38.4;
/// No maker makes another enemy while so many live that makers have made (12.1).
pub const MOST_MADE: usize = 12;

/// Words of policemen (3.3). Before the flight of the player: how near he may come to one of them, after how
/// many seconds there each of them says something, and after how many far away all begins anew.
pub const PERSONAL_SPACE: f64 = 96.0;
pub const MINDS_EVERY: f64 = 2.0;
pub const FORGIVES_AFTER: f64 = 10.0;
/// Up to where they tease the player in passing, and how often somebody in the map does.
pub const TEASES_WITHIN: f64 = 300.0;
pub const TEASES_EVERY: f64 = 10.0;
/// A baton is put away when the player has been far away for so long.
pub const PUTS_AWAY_AFTER: f64 = 3.0;
/// The time until a grenade explodes (14.3): a squad does not shout of the same one twice.
pub const DANGER_LASTS: f64 = 3.0;
/// Words of soldiers (14.2): seconds for which none of a squad has seen their foe, after which they say
/// so, and what a burst has to do to the player to be worth a word.
pub const LOST_FOR: [f64; 2] = [5.0, 10.0];
pub const HARMED_BADLY: f64 = 20.0;
