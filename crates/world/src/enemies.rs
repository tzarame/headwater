//! What enemies look like: which movements and parts of their models the logic can ask for, where
//! blows meet them, and the tongue of a barnacle. `docs/behaviour/enemies.md`, sections 3 to 7.

use std::collections::BTreeSet;

use glam::{Affine3A, Vec3};
use headwater_formats::bsp::{Entity, Map};
use headwater_formats::model::HitBox;

use crate::arms::USABLE;
use crate::effects;
use crate::items;
use crate::objects::{Wish, is_person};
use crate::pose::{Matrix, Motion};

/// Other parts of a model, by the name under which the logic asks for them: a zombie that has lost its
/// headcrab, a manhack whose blade is so fast that it is a blur, and a policeman whose manhack is
/// gone from the belt.
pub const WITHOUT_CRAB: &str = "without_crab";
pub const BLUR: &str = "blur";
pub const WITHOUT_MANHACK: &str = "without_manhack";
/// An antlion in the air (`docs/behaviour/enemies.md`, 13.3).
pub const WINGS: &str = "wings";
/// It has one of so many skins (`docs/behaviour/enemies.md`, 13.1).
pub const SKINS_OF_ANTLIONS: i32 = 4;
/// A poison zombie with so many headcrabs on the back, and all without the one on the head.
pub const BACKS: [&str; 4] = ["back_0", "back_1", "back_2", "back_3"];
/// So many it has if the map does not say it, as both of the samples on `d1_town_02` have
/// (`docs/behaviour/enemies.md`, 12.4).
pub const ON_THE_BACK: usize = 3;

/// What a helicopter drops, and what triggers notice of it. No map has them, so the engine makes both.
pub const BOMB: &str = "bomb of npc_helicopter";
pub const SENSOR: &str = "npc_helicoptersensor";
/// What holds the soldiers of a dropship, and only an explosion breaks it.
pub const CONTAINER: &str = "container of npc_combinedropship";
/// The roller mine, and its look with the spikes out.
pub const ROLLER: &str = "npc_rollermine";
pub const SPIKES: &str = "spikes of npc_rollermine";
/// Whether the scanners of this map have a shield, which looks and sounds otherwise.
pub fn has_shields(map: &str) -> bool {
    map.contains("d3_c17")
}

/// Where a shell of the great mortar will land.
pub const MORTAR_SPOT: &str = "spot of func_tankmortar";
/// The mine that jumps, and the two parts of its lamp: a glow, and a circle that lies on the green one of its model
/// (`docs/behaviour/enemies.md`, 19.1).
pub const HOPPER: &str = "combine_mine";
pub const HOPPER_LAMP: [&str; 2] = ["glow of combine_mine", "circle of combine_mine"];
/// A shell with headcrabs, and how they come out of it: to the left, straight ahead and to the right. The usual ones,
/// the fast ones and the black ones.
pub const CANISTER: &str = "env_headcrabcanister";
pub const CRAWLS: [[&str; 3]; 3] = [
    [
        "cannisterdeploy_a",
        "cannisterdeploy_b",
        "cannisterdeploy_c",
    ],
    [
        "cannisterdeploy_left",
        "cannisterdeploy_middle",
        "cannisterdeploy_right",
    ],
    [
        "cannisterdeploy_left",
        "cannisterdeploy_center",
        "cannisterdeploy_right",
    ],
];
/// Its rockets are for the eyes. No map has them.
pub const LAUNCHER: &str = "npc_launcher";
pub fn missile_of(launcher: &Entity) -> String {
    format!("missile of npc_launcher {}", text(launcher, "missilemodel"))
}
/// The turret on three legs, and all enemies that are loose things as well.
pub const FLOOR_TURRET: &str = "npc_turret_floor";
/// Those that a lift brings up from the floor, those of the ceiling, and a camera: nobody can move them.
pub const GROUND_TURRET: &str = "npc_turret_ground";
pub const CEILING_TURRET: &str = "npc_turret_ceiling";
pub const CAMERA: &str = "npc_combine_camera";
pub const FIXED: [&str; 3] = [GROUND_TURRET, CEILING_TURRET, CAMERA];
pub const LOOSE_ENEMIES: [&str; 3] = [ROLLER, FLOOR_TURRET, HOPPER];
/// The APC, its rocket, and what is left of it: its body, which has its name then, and what flies away.
pub const APC: &str = "prop_vehicle_apc";
/// What falls to the ground of a strider.
pub const STRIDER_BODY: &str = "body of npc_strider";
pub const MISSILE: &str = "rocket of prop_vehicle_apc";
pub const APC_WRECK: &str = "wreck of prop_vehicle_apc";
pub const APC_PIECES: [&str; 5] = [
    "models/combine_apc_destroyed_gib02.mdl",
    "models/combine_apc_destroyed_gib03.mdl",
    "models/combine_apc_destroyed_gib04.mdl",
    "models/combine_apc_destroyed_gib05.mdl",
    "models/combine_apc_destroyed_gib06.mdl",
];
/// What is left of it.
pub const HELICOPTER_PIECES: [&str; 6] = [
    "models/gibs/helicopter_brokenpiece_01.mdl",
    "models/gibs/helicopter_brokenpiece_02.mdl",
    "models/gibs/helicopter_brokenpiece_03.mdl",
    "models/gibs/helicopter_brokenpiece_04_cockpit.mdl",
    "models/gibs/helicopter_brokenpiece_05_tailfan.mdl",
    "models/gibs/helicopter_brokenpiece_06_body.mdl",
];
/// And what is left of a gunship.
pub const GUNSHIP_PIECES: [&str; 8] = [
    "models/gibs/gunship_gibs_eye.mdl",
    "models/gibs/gunship_gibs_nosegun.mdl",
    "models/gibs/gunship_gibs_headsection.mdl",
    "models/gibs/gunship_gibs_sensorarray.mdl",
    "models/gibs/gunship_gibs_midsection.mdl",
    "models/gibs/gunship_gibs_wing.mdl",
    "models/gibs/gunship_gibs_engine.mdl",
    "models/gibs/gunship_gibs_tailsection.mdl",
];
/// An explosion leaves this of an antlion, as its own file tells.
pub const ANTLION_PIECES: [&str; 9] = [
    "models/gibs/antlion_gib_large_1.mdl",
    "models/gibs/antlion_gib_large_2.mdl",
    "models/gibs/antlion_gib_large_3.mdl",
    "models/gibs/antlion_gib_medium_1.mdl",
    "models/gibs/antlion_gib_medium_2.mdl",
    "models/gibs/antlion_gib_medium_3.mdl",
    "models/gibs/antlion_gib_small_1.mdl",
    "models/gibs/antlion_gib_small_2.mdl",
    "models/gibs/antlion_gib_small_3.mdl",
];
/// Under these classes citizens, Alyx and Barney with a gun of [`AIMS`] stand in all tables of enemies: only these
/// fight (`docs/behaviour/enemies.md`, 15 and 16). Their class in the map is that of all others.
pub const ARMED_CITIZEN: &str = "npc_citizen with a gun";
pub const ARMED_ALYX: &str = "npc_alyx with a gun";
pub const ARMED_BARNEY: &str = "npc_barney with a gun";

/// The class of an entity in the tables of enemies.
pub fn fighter(entity: &Entity) -> String {
    let class = text(entity, "classname");
    let weapon = text(entity, "additionalequipment");
    let armed = format!("{class} with a gun");
    let is_armed = AIMS
        .iter()
        .any(|aim| aim.who == armed && aim.weapon == weapon);
    if is_armed { armed } else { class }
}

/// Mark of the text that a citizen with this number has once a signal has given him this weapon.
pub fn armed_mark(number: usize, weapon: &str) -> String {
    format!("{number} with {weapon}")
}

/// Whom signals give a weapon, by the name in lower case, and which.
fn weapons_given(map: &Map) -> BTreeSet<(String, String)> {
    let values = map.entities.iter().flat_map(|entity| &entity.pairs);
    let given = values.filter_map(|(_, value)| {
        let value = String::from_utf8_lossy(value).to_ascii_lowercase();
        let mut fields = value.split(',');
        let (name, input) = (fields.next()?, fields.next()?);
        let weapon = fields.next().filter(|_| input.trim() == "giveweapon")?;
        Some((name.trim().to_owned(), weapon.trim().to_owned()))
    });
    given.collect()
}

/// How somebody holds a gun.
pub struct Aim {
    /// The classes of who has it and of the weapon.
    pub who: &'static str,
    pub weapon: &'static str,
    /// Movements in which they aim, standing and crouched.
    pub movements: [&'static str; 2],
    /// Crouched behind something.
    pub hides: &'static str,
}

pub const AIMS: [Aim; 12] = [
    Aim {
        who: "npc_metropolice",
        weapon: "weapon_pistol",
        movements: ["pistolangryidle2", "lowcover_aim_pistol"],
        hides: "crouch_idle_pistol",
    },
    Aim {
        who: "npc_metropolice",
        weapon: "weapon_smg1",
        movements: ["smg1angryidle1", "lowcover_aim_smg1"],
        hides: "crouch_idle_smg1",
    },
    // He never crouches.
    Aim {
        who: "npc_monk",
        weapon: "weapon_annabelle",
        movements: ["idle_smg1_aim"; 2],
        hides: "idle_smg1_aim",
    },
    Aim {
        who: "npc_combine_s",
        weapon: "weapon_smg1",
        movements: ["combatidle1_smg1", "crouch_aim_sm1"],
        hides: "cover_crouch",
    },
    Aim {
        who: "npc_combine_s",
        weapon: "weapon_ar2",
        movements: ["combatidle1", "crouch_aim_ar2"],
        hides: "cover_crouch",
    },
    // There is no crouched movement for this one alone.
    Aim {
        who: "npc_combine_s",
        weapon: "weapon_shotgun",
        movements: ["combatidle1_sg", "crouch_aim_ar2"],
        hides: "cover_crouch",
    },
    Aim {
        who: ARMED_CITIZEN,
        weapon: "weapon_smg1",
        movements: ["idle_smg1_aim", "crouch_aim_smg1"],
        hides: "crouch_idled",
    },
    Aim {
        who: ARMED_ALYX,
        weapon: "weapon_alyxgun",
        movements: ["idle_smg1_aim", "crouch_aim_smg1"],
        hides: "crouch_idled",
    },
    // Crouched they have one movement for all their guns.
    Aim {
        who: ARMED_CITIZEN,
        weapon: "weapon_ar2",
        movements: ["idle_ar2_aim", "crouch_aim_smg1"],
        hides: "crouch_idled",
    },
    Aim {
        who: ARMED_CITIZEN,
        weapon: "weapon_shotgun",
        movements: ["idle_smg1_aim", "crouch_aim_smg1"],
        hides: "crouch_idled",
    },
    Aim {
        who: ARMED_BARNEY,
        weapon: "weapon_ar2",
        movements: ["idle_ar2_aim", "crouch_aim_smg1"],
        hides: "crouch_idled",
    },
    Aim {
        who: ARMED_CITIZEN,
        weapon: "weapon_rpg",
        movements: ["idle_rpg_aim", "crouch_idle_rpg"],
        hides: "crouch_idle_rpg",
    },
];

/// What enemies of one class look like.
struct Look {
    class: &'static str,
    /// The parts that it has if the map does not choose them, like the key `body`, and others that it
    /// can get.
    body: usize,
    others: &'static [(&'static str, usize)],
    /// Sequences of its model, in lower case.
    movements: &'static [&'static str],
}

/// The number of the parts for the head and so many places on the back: each part has two choices.
const fn back(count: usize) -> usize {
    (2 << count) - 1
}

const BLACK_CRAB: &[&str] = &[
    "run1",
    "tele_attack_a",
    "threatdisplay",
    "scurry",
    "drown",
    CRAWLS[2][0],
    CRAWLS[2][1],
    CRAWLS[2][2],
];

const LOOKS: [Look; 27] = [
    Look {
        class: CANISTER,
        body: 0,
        others: &[],
        movements: &["idle_closed", "open", "idle_open"],
    },
    Look {
        class: CEILING_TURRET,
        body: 0,
        others: &[],
        movements: &["deploy", "idlealert", "fire", "retract"],
    },
    Look {
        class: CAMERA,
        body: 0,
        others: &[],
        movements: &["idlealert"],
    },
    Look {
        class: "npc_strider",
        body: 0,
        others: &[],
        movements: &[
            "idle01",
            "walk_all",
            "gesture_shoot",
            "gesture_death",
            "flinch_gesture",
            "flinch_gesture_big",
        ],
    },
    Look {
        class: "npc_antlionguard",
        body: 0,
        others: &[],
        movements: &[
            "uprun1",
            "floor_break",
            "roar",
            "shove",
            "charge_startfast",
            "charge_loop",
            "charge_cancel",
            "charge_hit",
            "charge_crash",
            "charge_crash02",
            "charge_crash03",
            "charge_stop",
            "physthrow",
            "bark",
            "death01",
            "physhit_fl",
            "physhit_fr",
            "physhit_rl",
            "physhit_rr",
        ],
    },
    Look {
        class: FLOOR_TURRET,
        body: 0,
        others: &[],
        movements: &["deploy", "idlealert", "fire", "retract", "carry_pose"],
    },
    Look {
        class: "npc_antlion",
        body: 0,
        others: &[(WINGS, 1)],
        movements: &[
            "run_all",
            "attack1",
            "attack2",
            "attack3",
            "attack4",
            "attack6",
            "pounce",
            "pounce2",
            "fly_in",
            "jump_glide",
            "jump_stop",
            "flip1",
            "frustration",
            "digout",
            "digin",
            "drown",
            "distract",
            "distract_arrived",
        ],
    },
    Look {
        class: "npc_barnacle",
        body: 0,
        others: &[],
        movements: &[
            "slurp",
            "attack_player",
            "eat_humanoid",
            "chew_humanoid",
            "taste_spit",
            "flinch1",
            "flinch2",
            "death",
            "death2",
        ],
    },
    Look {
        class: ARMED_CITIZEN,
        body: 0,
        others: &[],
        movements: &[
            "idle_smg1_aim",
            "crouch_aim_smg1",
            "crouch_idled",
            "run_aiming_all",
            "run_holding_all",
            "walkholdall1",
            "gesture_shoot_smg1",
            "reload_smg1",
            "crouch_reload_smg1",
            "heal",
            "idle_ar2_aim",
            "run_aiming_ar2_all",
            "gesture_shoot_ar2",
            "reload_ar2",
            "gesture_shoot_shotgun",
            "reload_shotgun1",
            "idle_rpg_aim",
            "crouch_idle_rpg",
            "gesture_shoot_rpg",
        ],
    },
    Look {
        class: ARMED_BARNEY,
        body: 0,
        others: &[],
        movements: &[
            "idle_ar2_aim",
            "crouch_aim_smg1",
            "crouch_idled",
            "run_aiming_ar2_all",
            "run_holding_all",
            "walkholdall1",
            "gesture_shoot_ar2",
            "reload_ar2",
            "crouch_reload_smg1",
        ],
    },
    // Her model has no movement for the shot (`docs/behaviour/enemies.md`, 16.3).
    Look {
        class: ARMED_ALYX,
        body: 0,
        others: &[],
        movements: &[
            "idle_smg1_aim",
            "crouch_aim_smg1",
            "crouch_idled",
            "run_aiming_all",
            "run_holding_all",
            "walkholdall1",
            "reload_smg1",
            "crouch_reload_smg1",
        ],
    },
    Look {
        class: "npc_combine_s",
        body: 0,
        others: &[],
        movements: &[
            "combatidle1",
            "combatidle1_smg1",
            "combatidle1_sg",
            "crouch_aim_ar2",
            "crouch_aim_sm1",
            "cover_crouch",
            "runall",
            "runaimall1",
            "runaimall1_sg",
            "gesture_shoot_ar2",
            "gesture_shoot_shotgun",
            "gesture_shoot_smg1",
            "reload",
            "reload_low",
            "grenthrow",
            "grenplace",
            "melee_gunhit",
            "signal_advance",
            "flinchbig",
            "bugbait_hit",
            "dropship_deploy",
        ],
    },
    Look {
        class: "npc_cscanner",
        body: 0,
        others: &[],
        movements: &["flare", "retract"],
    },
    Look {
        class: "npc_fastzombie",
        body: 1,
        others: &[(WITHOUT_CRAB, 0)],
        movements: &[
            "idle_angry",
            "idle_onfire",
            "run",
            "leap",
            "leapstrike",
            "landleft",
            "landright",
            "melee",
            "br2_attack",
            "br2_roar",
            "climbmount",
            "climbloop",
            "climbdismount",
        ],
    },
    Look {
        class: "npc_headcrab",
        body: 0,
        others: &[],
        movements: &[
            "run1",
            "jumpattack_broadcast",
            "burrowin",
            "burrowout",
            "drown",
            CRAWLS[0][0],
            CRAWLS[0][1],
            CRAWLS[0][2],
        ],
    },
    Look {
        class: "npc_headcrab_black",
        body: 0,
        others: &[],
        movements: BLACK_CRAB,
    },
    Look {
        class: "npc_headcrab_fast",
        body: 0,
        others: &[],
        movements: &[
            "run1",
            "attack",
            "hopleft",
            "hopright",
            "drown",
            CRAWLS[1][0],
            CRAWLS[1][1],
            CRAWLS[1][2],
        ],
    },
    Look {
        class: "npc_headcrab_poison",
        body: 0,
        others: &[],
        movements: BLACK_CRAB,
    },
    Look {
        class: "npc_combinedropship",
        body: 0,
        others: &[],
        movements: &["idle", "cargo_idle"],
    },
    Look {
        class: "npc_combinegunship",
        body: 0,
        others: &[],
        movements: &["prop_turn", "hit_leftside", "hit_rightside"],
    },
    Look {
        class: "npc_helicopter",
        body: 0,
        others: &[],
        movements: &["idle", "deploy"],
    },
    Look {
        class: "npc_manhack",
        // The blade stands still.
        body: 1,
        others: &[(BLUR, 2)],
        movements: &["deploy", "fly"],
    },
    Look {
        class: "npc_metropolice",
        body: 0,
        others: &[(WITHOUT_MANHACK, 0)],
        movements: &[
            "flinch_stomach1",
            "flinch_stomach2",
            "run_all",
            "drawpistol",
            "deploy",
            "rappelloop",
            "rappelland",
            "pistolangryidle2",
            "run_aiming_pistol_all",
            "gesture_shoot_pistol",
            "reload_pistol",
            "crouch_idle_pistol",
            "crouch_reload_pistol",
            "lowcover_aim_pistol",
            "smg1angryidle1",
            "run_aiming_smg1_all",
            "gesture_shoot_smg1",
            "reload_smg1",
            "crouch_idle_smg1",
            "crouch_reload_smg1",
            "lowcover_aim_smg1",
            "deathpose_front",
            "deathpose_back",
            "deathpose_left",
            "deathpose_right",
        ],
    },
    Look {
        class: "npc_monk",
        body: 0,
        others: &[],
        movements: &[
            "idle_smg1_aim",
            "reload_smg1",
            "run_holding_all",
            "shoot_gun",
            "walkholdall1",
        ],
    },
    Look {
        class: "npc_poisonzombie",
        body: back(ON_THE_BACK),
        others: &[
            (WITHOUT_CRAB, 0),
            (BACKS[0], back(0)),
            (BACKS[1], back(1)),
            (BACKS[2], back(2)),
            (BACKS[3], back(3)),
        ],
        movements: &[
            "walk",
            "firewalk",
            "melee_01",
            "throwwarning",
            "throw",
            "headcrab2leap",
            "flinchl",
            "flinchr",
            "flinchc",
        ],
    },
    Look {
        class: "npc_zombie",
        body: 1,
        others: &[(WITHOUT_CRAB, 0)],
        movements: &[
            "walk",
            "walk2",
            "walk3",
            "walk4",
            "firewalk",
            "fireidle",
            "attacka",
            "attackb",
            "attackc",
            "attackd",
            "attacke",
            "attackf",
            "physflinch1",
            "physflinch2",
            "physflinch3",
            "wallpound",
            "swatleftmid",
            "swatrightmid",
            "swatleftlow",
            "swatrightlow",
        ],
    },
    Look {
        class: "npc_zombie_torso",
        body: 1,
        others: &[(WITHOUT_CRAB, 0)],
        movements: &["crawl", "attack"],
    },
];

fn look(class: &[u8]) -> Option<&'static Look> {
    LOOKS.iter().find(|own| own.class.as_bytes() == class)
}

/// Whether an entity is somebody who fights and whom the engine knows.
pub fn is_fighter(entity: &Entity) -> bool {
    look(fighter(entity).as_bytes()).is_some()
}

/// Everything that its logic can ask of an enemy.
pub(crate) fn wishes(entity: &Entity) -> impl Iterator<Item = Wish> {
    let door = ["open", "close"].iter().filter(|_| is_container(entity));
    let door = door.map(|name| Wish::Movement(name.as_bytes().to_owned()));
    look(fighter(entity).as_bytes())
        .into_iter()
        .flat_map(|look| {
            let movements = look
                .movements
                .iter()
                .map(|name| Wish::Act((*name).to_owned()));
            let others = look
                .others
                .iter()
                .map(|(name, body)| Wish::Body((*name).to_owned(), *body));
            let skins = if look.class == "npc_antlion" {
                0..SKINS_OF_ANTLIONS
            } else {
                0..0
            };
            movements.chain(others).chain(skins.map(Wish::Skin))
        })
        .chain(door)
}

/// The parts of the model where the map does not choose them. `class` is in lower case.
pub(crate) fn body(entity: &Entity, class: &[u8]) -> usize {
    if class == b"npc_metropolice" && carries_manhack(entity) {
        return WITH_MANHACK;
    }
    if class == b"npc_poisonzombie" {
        return back(crabs_on_back(entity));
    }
    look(class).map_or(0, |look| look.body)
}

/// The skin where the map does not choose it: a soldier with a shotgun has his own
/// (`docs/behaviour/enemies.md`, 14.1), the second one of the file.
pub(crate) fn skin(entity: &Entity) -> i32 {
    let has_shotgun = text(entity, "additionalequipment") == "weapon_shotgun";
    i32::from(text(entity, "classname") == "npc_combine_s" && has_shotgun)
}

/// The parts of a policeman with a manhack on the belt.
const WITH_MANHACK: usize = 1;

fn carries_manhack(entity: &Entity) -> bool {
    text(entity, "manhacks").parse().is_ok_and(|n: i64| n > 0)
}

/// How many headcrabs a poison zombie of the map carries on the back.
pub fn crabs_on_back(entity: &Entity) -> usize {
    let count = text(entity, "crabcount").parse().ok();
    count.unwrap_or(ON_THE_BACK).min(BACKS.len() - 1)
}

/// Whether an entity is somebody who climbs walls, or makes one.
pub(crate) fn climbs(entity: &Entity) -> bool {
    let class = text(entity, "classname");
    class == "npc_fastzombie" || class == "npc_maker" && text(entity, "NPCType") == "npc_fastzombie"
}

/// Which headcrabs a canister brings, if any (`docs/behaviour/enemies.md`, 5.1).
pub fn crab_in_canister(entity: &Entity) -> Option<&'static str> {
    let is_one = entity.class().eq_ignore_ascii_case(CANISTER.as_bytes());
    let number = |key: &str| text(entity, key).trim().parse().unwrap_or(0);
    (is_one && number("headcrabcount") > 0).then(|| match number("headcrabtype") {
        1 => "npc_headcrab_fast",
        2 => "npc_headcrab_poison",
        _ => "npc_headcrab",
    })
}

/// The headcrab on somebody's head.
pub fn crab_of(class: &str) -> Option<&'static str> {
    Some(match class {
        "npc_zombie" | "npc_zombie_torso" => "npc_headcrab",
        "npc_fastzombie" => "npc_headcrab_fast",
        "npc_poisonzombie" => "npc_headcrab_poison",
        _ => return None,
    })
}

/// What is left of somebody who is cut through: the class, which part that is, the file, and the parts
/// of that model (`docs/behaviour/enemies.md`, 12.5).
const HALVES: [(&str, &str, &str, &str); 5] = [
    ("npc_zombie", LEGS, "models/zombie/classic_legs.mdl", "0"),
    ("npc_zombie", TORSO, "models/zombie/classic_torso.mdl", "1"),
    (
        "npc_zombie",
        BARE_TORSO,
        "models/zombie/classic_torso.mdl",
        "0",
    ),
    (
        "npc_fastzombie",
        LEGS,
        "models/gibs/fast_zombie_legs.mdl",
        "0",
    ),
    (
        "npc_fastzombie",
        TORSO,
        "models/gibs/fast_zombie_torso.mdl",
        "0",
    ),
];
pub const LEGS: &str = "legs";
pub const TORSO: &str = "torso";
/// Marks the text of the body that falls out of the window of a sniper.
pub const BODY_OF_SNIPER: &str = "body of a sniper";
/// Without the headcrab.
pub const BARE_TORSO: &str = "bare";

/// The number of the entity that shows a half of somebody of this class.
pub fn half_of(class: &str, which: &str, entities: &[Entity]) -> Option<usize> {
    let mark = format!("{which} of {class}");
    let mut entities = entities.iter();
    entities.position(|own| own.get(items::PATTERN) == Some(mark.as_bytes()))
}

/// Bit of `spawnflags`: somebody who is not in the map, only a pattern for makers
/// (`docs/behaviour/map-logic.md`, 3.9).
pub const IS_SAMPLE: u32 = 2048;
/// Bit of `spawnflags`: leaves a small bottle behind.
const LEAVES_VIAL: i64 = 8;

fn text(entity: &Entity, key: &str) -> String {
    let text = entity.get(key).unwrap_or_default();
    String::from_utf8_lossy(text).trim().to_ascii_lowercase()
}

fn has_flag(entity: &Entity, bit: i64) -> bool {
    let flags: i64 = text(entity, "spawnflags").parse().unwrap_or_default();
    flags & bit != 0
}

pub fn is_sample(entity: &Entity) -> bool {
    let class = text(entity, "classname");
    // Lamarr is no `npc_`, and three makers have her as their sample.
    (class.starts_with("npc_") && !class.ends_with("maker") || class == "generic_actor")
        && has_flag(entity, IS_SAMPLE.into())
}

/// See [`CONTAINER`].
pub fn is_container(entity: &Entity) -> bool {
    entity.get(items::PATTERN) == Some(CONTAINER.as_bytes())
}

/// Marks the text of somebody whom an `npc_maker` creates: this and the number of the maker.
const OF_MAKER: &str = "maker ";

/// What a soldier may let fall.
pub const GRENADE: &str = "weapon_frag";

/// Classes of things that enemies of this map can leave behind, and texts for those whom each
/// `npc_maker` creates, so that all of them are loaded with the map.
pub(crate) fn patterns(map: &Map) -> (BTreeSet<String>, Vec<Entity>) {
    let mut left = BTreeSet::new();
    let mut made = Vec::new();
    for (name, weapon) in weapons_given(map) {
        for (number, entity) in map.entities.iter().enumerate() {
            let mut armed = entity.clone();
            let mut set = |key: &str, value: String| {
                armed
                    .pairs
                    .retain(|(own, _)| !own.eq_ignore_ascii_case(key.as_bytes()));
                armed.pairs.push((key.into(), value.into()));
            };
            set("additionalequipment", weapon.clone());
            set(items::PATTERN, armed_mark(number, &weapon));
            if text(entity, "targetname") == name && fighter(&armed) == ARMED_CITIZEN {
                left.insert(weapon.clone());
                made.push(armed);
            }
        }
    }
    let mut halves = BTreeSet::new();
    let pattern = |pairs: [(&str, String); 4]| Entity {
        pairs: pairs.map(|(key, value)| (key.into(), value.into())).into(),
        model: None,
    };
    // Bit 4: they are in nobody's way.
    let piece = |model: &str| {
        pattern([
            ("classname", "prop_physics".to_owned()),
            ("model", model.to_owned()),
            ("spawnflags", "4".to_owned()),
            (items::PATTERN, model.to_owned()),
        ])
    };
    for (number, entity) in map.entities.iter().enumerate() {
        let class = text(entity, "classname");
        let who = if class == "npc_maker" {
            text(entity, "NPCType")
        } else {
            class.clone()
        };
        if who == "npc_helicopter" && halves.insert(BOMB.to_owned()) {
            made.push(pattern([
                ("classname", "prop_physics".to_owned()),
                (
                    "model",
                    "models/combine_helicopter/helicopter_bomb01.mdl".to_owned(),
                ),
                ("body", "0".to_owned()),
                (items::PATTERN, BOMB.to_owned()),
            ]));
            made.extend(HELICOPTER_PIECES.map(piece));
            made.push(pattern([
                ("classname", SENSOR.to_owned()),
                ("model", String::new()),
                ("body", "0".to_owned()),
                (items::PATTERN, SENSOR.to_owned()),
            ]));
        }
        if who == APC && halves.insert(who.clone()) {
            made.push(pattern([
                ("classname", items::ROCKET.to_owned()),
                ("model", "models/weapons/w_missile_launch.mdl".to_owned()),
                ("body", "0".to_owned()),
                (items::PATTERN, MISSILE.to_owned()),
            ]));
            made.push(pattern([
                ("classname", "prop_physics_override".to_owned()),
                ("model", "models/combine_apc_destroyed_gib01.mdl".to_owned()),
                ("body", "0".to_owned()),
                (items::PATTERN, APC_WRECK.to_owned()),
            ]));
            made.extend(APC_PIECES.map(piece));
        }
        // Ships that carry no soldiers can drop some.
        let drops_rollers = who == "npc_combinedropship" && text(entity, "CrateType") == "0";
        if drops_rollers {
            left.insert(ROLLER.to_owned());
        }
        if (who == ROLLER || drops_rollers) && halves.insert(SPIKES.to_owned()) {
            made.push(pattern([
                ("classname", "prop_dynamic".to_owned()),
                ("model", "models/roller_spikes.mdl".to_owned()),
                ("solid", "0".to_owned()),
                (items::PATTERN, SPIKES.to_owned()),
            ]));
        }
        if who == LAUNCHER && halves.insert(missile_of(entity)) {
            made.push(pattern([
                ("classname", items::ROCKET.to_owned()),
                ("model", text(entity, "missilemodel")),
                ("body", "0".to_owned()),
                (items::PATTERN, missile_of(entity)),
            ]));
        }
        left.extend(crab_in_canister(entity).map(str::to_owned));
        if who == "func_tankmortar" && halves.insert(MORTAR_SPOT.to_owned()) {
            made.push(pattern([
                ("classname", "env_sprite".to_owned()),
                ("model", "sprites/redglow1.vmt".to_owned()),
                ("scale", "0.1".to_owned()),
                (items::PATTERN, MORTAR_SPOT.to_owned()),
            ]));
        }
        // A scanner that carries one gets it by a signal of whoever makes it.
        let is_told = |(_, value): &(Vec<u8>, Vec<u8>)| {
            let input = value.split(|byte| *byte == b',').nth(1);
            input.is_some_and(|input| input.eq_ignore_ascii_case(b"EquipMine"))
        };
        let brings_hopper = entity.pairs.iter().any(is_told);
        if brings_hopper {
            left.insert(HOPPER.to_owned());
        }
        if (who == HOPPER || brings_hopper) && halves.insert(HOPPER.to_owned()) {
            let [glow, circle] = HOPPER_LAMP.map(str::to_owned);
            made.push(pattern([
                ("classname", "env_sprite".to_owned()),
                ("model", "sprites/glow01.vmt".to_owned()),
                ("rendermode", "9".to_owned()),
                (items::PATTERN, glow),
            ]));
            made.push(pattern([
                ("classname", "env_sprite".to_owned()),
                ("model", "sprites/white.vmt".to_owned()),
                (effects::CIRCLE, "4.2".to_owned()),
                (items::PATTERN, circle),
            ]));
        }
        if who == "npc_combinedropship" && halves.insert(who.clone()) {
            made.push(pattern([
                ("classname", "prop_physics_override".to_owned()),
                ("model", "models/combine_dropship_container.mdl".to_owned()),
                ("health", "100".to_owned()),
                (items::PATTERN, CONTAINER.to_owned()),
            ]));
        }
        if who == "npc_combinegunship" && halves.insert(who.clone()) {
            made.extend(GUNSHIP_PIECES.map(piece));
        }
        if who == "npc_antlion" && halves.insert(who.clone()) {
            made.extend(ANTLION_PIECES.map(piece));
        }
        if who == "npc_strider" && halves.insert(who.clone()) {
            made.push(pattern([
                ("classname", "prop_ragdoll".to_owned()),
                ("model", "models/combine_strider.mdl".to_owned()),
                ("body", "0".to_owned()),
                (items::PATTERN, STRIDER_BODY.to_owned()),
            ]));
        }
        if who == "npc_sniper" && halves.insert(BODY_OF_SNIPER.to_owned()) {
            made.push(pattern([
                ("classname", "prop_ragdoll".to_owned()),
                ("model", "models/combine_soldier.mdl".to_owned()),
                ("body", "0".to_owned()),
                (items::PATTERN, BODY_OF_SNIPER.to_owned()),
            ]));
        }
        if !is_person(who.as_bytes()) {
            continue;
        }
        if look(who.as_bytes()).is_some() {
            let weapon = text(entity, "additionalequipment");
            left.extend(USABLE.contains(&&*weapon).then_some(weapon));
        }
        if who == "npc_combine_s" {
            left.insert(GRENADE.to_owned());
        }
        if who == "npc_antlionguard" {
            // Those whom it calls.
            left.insert("npc_antlion".to_owned());
        }
        if class != "npc_maker" && has_flag(entity, LEAVES_VIAL) {
            left.insert("item_healthvial".to_owned());
        }
        left.extend(crab_of(&who).map(str::to_owned));
        if who == "npc_zombie" {
            // The upper half can go on alone.
            left.insert("npc_zombie_torso".to_owned());
        }
        for (_, which, file, body) in HALVES.iter().filter(|(own, ..)| *own == who) {
            let mark = format!("{which} of {who}");
            if halves.insert(mark.clone()) {
                let pairs = [
                    ("classname", "prop_ragdoll".to_owned()),
                    ("model", (*file).to_owned()),
                    ("body", (*body).to_owned()),
                    (items::PATTERN, mark),
                ];
                made.push(pattern(pairs));
            }
        }
        if who == "npc_metropolice" && carries_manhack(entity) {
            left.insert("npc_manhack".to_owned());
        }
        if class == "npc_maker" {
            let pairs = [
                ("classname", who),
                ("targetname", text(entity, "NPCTargetname")),
                ("squadname", text(entity, "NPCSquadName")),
                ("additionalequipment", text(entity, "additionalequipment")),
                (items::PATTERN, format!("{OF_MAKER}{number}")),
            ];
            made.push(Entity {
                pairs: pairs.map(|(key, value)| (key.into(), value.into())).into(),
                model: None,
            });
        }
    }
    (left, made)
}

/// The number of the entity that a maker copies. One without the bit of samples is none.
pub fn sample_of(maker: usize, entities: &[Entity]) -> Option<usize> {
    let name = text(&entities[maker], "TemplateName");
    let mark = format!("{OF_MAKER}{maker}");
    // Several makers can do this in the same step: no new text for every entity of the map.
    let is_it = |own: &[u8]| own.trim_ascii().eq_ignore_ascii_case(name.as_bytes());
    entities.iter().position(|entity| {
        if name.is_empty() {
            entity.get(items::PATTERN) == Some(mark.as_bytes())
        } else {
            entity.get("targetname").is_some_and(is_it) && is_sample(entity)
        }
    })
}

/// Bodies in place of those that the files lack: the boxes for blows, where the bones are.
pub(crate) fn bodies(boxes: &[HitBox], bones: &[(Vec<u8>, Affine3A)]) -> Vec<Vec<[f32; 3]>> {
    let bodies = boxes.iter().filter_map(|own| {
        let (_, place) = bones.get(own.bone)?;
        let corner = |n: usize| {
            let corner = [0, 1, 2].map(|axis| own.corners[n >> axis & 1][axis]);
            place.transform_point3(corner.into()).into()
        };
        Some((0..8).map(corner).collect())
    });
    bodies.collect()
}

/// Bones that the tongue of a barnacle follows, from the mouth to its end, are called like this and
/// numbered.
const TONGUE: &[u8] = b"barnacle.tongue";

/// Hangs the tongue straight down from where its first bone is, until its end is so far below the
/// place of the barnacle. `pose` comes from [`Motion::matrices`].
pub(crate) fn stretch_tongue(motion: &Motion, pose: &mut [Matrix], place: Vec3, length: f32) {
    let bones = motion.bones.iter().enumerate();
    let bones: Vec<_> = bones
        .filter(|(_, bone)| bone.name.starts_with(TONGUE))
        .map(|(number, _)| number)
        .collect();
    let Some(&first) = bones.first() else {
        return;
    };
    let from = Vec3::from(motion.bone(first, pose).translation);
    let to = place - Vec3::Z * length;
    let last = (bones.len() - 1).max(1) as f32;
    for (n, &bone) in bones.iter().enumerate() {
        let now = Vec3::from(motion.bone(bone, pose).translation);
        let shift = from.lerp(to, n as f32 / last) - now;
        for (row, shift) in pose[bone].iter_mut().zip(shift.to_array()) {
            row[3] += shift;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With these they follow the player and lead the way (`docs/behaviour/enemies.md`, 15.4).
    #[test]
    fn whoever_goes_with_the_player_can_run_and_walk() {
        for class in [ARMED_CITIZEN, ARMED_ALYX, ARMED_BARNEY, "npc_monk"] {
            let look = LOOKS.iter().find(|own| own.class == class).unwrap();
            for movement in ["run_holding_all", "walkholdall1"] {
                assert!(look.movements.contains(&movement), "{class}: {movement}");
            }
        }
    }
}
