//! Enemies on a small map: what they are made of here, and what becomes of them.

#![allow(dead_code)]

use std::collections::HashMap;
use std::rc::Rc;

use glam::{DVec3, dvec3};
use headwater_formats::bsp::Map;
use headwater_formats::sound::{Samples, Sentences, Sound};
use headwater_game::{Blow, Event, Id, PLAYER};
use headwater_movement::{Controls, Who};
use headwater_test_game::map_of_boxes;
use headwater_world::arms::{Arsenal, Movement, Script, Skill, Weapon};
use headwater_world::items::add_patterns;
use headwater_world::matter::{Matter, is_loose};
use headwater_world::models::Models;
use headwater_world::objects::{RUN, SWING};
use headwater_world::placement;
use headwater_world::radio::Radio;
use headwater_world::solid::{EntityShape, Solids};
use headwater_world::timing::{Build, Leg, Pace};

use crate::common::{Boxes, IDLE, Play, floor, text};

pub const PISTOL: &str = r#"WeaponData {
    "bucket" "1" "bucket_position" "0" "clip_size" "18" "primary_ammo" "Pistol" "weight" "2"
}"#;
pub const CROWBAR: &str = r#"WeaponData {
    "bucket" "0" "bucket_position" "0" "clip_size" "-1" "primary_ammo" "None" "weight" "0"
}"#;

pub type Pairs = Vec<(&'static str, &'static str)>;

pub fn thing(
    class: &'static str,
    origin: &'static str,
    more: &[(&'static str, &'static str)],
) -> Pairs {
    let mut pairs = vec![("classname", class), ("origin", origin)];
    pairs.extend(more);
    pairs
}

/// Bodies like those of the models: low, high corner, and whether it stands on the floor.
pub fn body_of(class: &str) -> ([[f64; 3]; 2], bool) {
    match class {
        "npc_antlionguard" => ([[-45.0, -50.0, 0.0], [45.0, 50.0, 130.0]], true),
        "npc_antlion" => ([[-40.0, -40.0, 0.0], [40.0, 40.0, 60.0]], true),
        "npc_helicopter" => ([[-250.0, -97.0, -97.0], [209.0, 97.0, 51.0]], false),
        "npc_barnacle" => ([[-10.0, -10.0, -36.0], [10.0, 10.0, 0.0]], false),
        "npc_manhack" => ([[-10.0, -6.0, -14.0], [10.0, 6.0, 14.0]], false),
        _ if class.starts_with("npc_headcrab") => ([[-8.0, -6.0, 0.0], [8.0, 6.0, 14.0]], true),
        "prop_physics" => ([[-10.0, -10.0, 0.0], [10.0, 10.0, 20.0]], false),
        // What lies there to be taken, and a grenade in the air.
        _ if !class.starts_with("npc_") => ([[-3.0, -2.0, -2.0], [3.0, 2.0, 2.0]], false),
        _ => ([[-6.0, -8.0, 0.0], [6.0, 8.0, 66.0]], true),
    }
}

pub fn crouched_police() -> Vec<DVec3> {
    let pick = |n: usize, axis: usize, low, high| if n >> axis & 1 == 0 { low } else { high };
    let corner = |n| {
        dvec3(
            pick(n, 0, -8.0, 8.0),
            pick(n, 1, -8.0, 8.0),
            pick(n, 2, 0.0, 40.0),
        )
    };
    (0..8).map(corner).collect()
}

pub fn shapes(map: &Map) -> Vec<EntityShape> {
    let all = map.entities.iter().enumerate();
    let shapes = all.filter_map(|(entity, own)| {
        let class = String::from_utf8(own.class().to_vec()).unwrap();
        // Of these nobody sees anything.
        let is_seen = !["npc_sniper", "npc_bullseye", "npc_launcher"].contains(&&class[..]);
        let is_seen = is_seen && !class.starts_with("npc_heli_") && class != "npc_helicoptersensor";
        let is_seen = is_seen && own.model.is_none();
        let is_person = class.starts_with("npc_") && !class.ends_with("maker") && is_seen;
        let is_thing = is_loose(own.class()) || own.class() == b"headwater_shell";
        let is_thing = is_thing && own.model.is_none();
        if !is_person && !is_thing {
            return None;
        }
        let ([min, max], stands) = body_of(&class);
        let corner = |n: usize| {
            DVec3::from([0, 1, 2].map(|axis| if n >> axis & 1 == 0 { min } else { max }[axis]))
        };
        let mut pieces = vec![(0..8).map(corner).collect::<Vec<_>>()];
        if class == "npc_metropolice" {
            // Only the head is higher than this.
            pieces[0].iter_mut().for_each(|own| own.z = own.z.min(54.0));
            let head = (0..8).map(|n| corner(n) * dvec3(0.5, 0.5, 0.16) + DVec3::Z * 55.0);
            pieces.push(head.collect());
        }
        Some(EntityShape {
            entity,
            pieces,
            place: placement::exact(own),
            is_solid: true,
            stands,
        })
    });
    shapes.collect()
}

pub const SMG: &str = r#"WeaponData {
    "bucket" "2" "bucket_position" "0" "clip_size" "45" "primary_ammo" "SMG1" "weight" "3"
    "secondary_ammo" "SMG1_Grenade" "default_clip" "45"
    SoundData { "single_shot" "Smg.Shot" "empty" "Smg.Click" "reload" "Smg.Reload" "double_shot" "Smg.Shell" }
}"#;
pub const FRAG: &str = r#"WeaponData {
    "bucket" "4" "bucket_position" "0" "clip_size" "-1" "primary_ammo" "grenade" "weight" "1"
    "secondary_ammo" "None" "default_clip" "1"
}"#;

pub const GRAVITY_GUN: &str = r#"WeaponData {
    "bucket" "0" "bucket_position" "1" "clip_size" "1" "primary_ammo" "None" "weight" "4" "autoswitchto" "0"
    SoundData {
        "single_shot" "Gun.Launch" "empty" "Gun.Nothing" "special1" "Gun.Takes" "special2" "Gun.Opens"
        "melee_hit" "Gun.Closes" "melee_miss" "Gun.Drops" "special3" "Gun.TooHeavy"
    }
}"#;

pub const SHOTGUN: &str = r#"WeaponData {
    "bucket" "3" "bucket_position" "0" "clip_size" "6" "primary_ammo" "Buckshot" "weight" "4"
    "secondary_ammo" "None"
    SoundData {
        "single_shot" "Shotgun.One" "double_shot" "Shotgun.Both" "empty" "Shotgun.Click"
        "reload" "Shotgun.Round" "special1" "Shotgun.Pump"
    }
}"#;
pub const REVOLVER: &str = r#"WeaponData {
    "bucket" "1" "bucket_position" "1" "clip_size" "6" "primary_ammo" "357" "weight" "7"
    "secondary_ammo" "None"
    SoundData { "single_shot" "Revolver.Shot" "empty" "Revolver.Click" }
}"#;
pub const AR2: &str = r#"WeaponData {
    "bucket" "2" "bucket_position" "1" "clip_size" "30" "primary_ammo" "AR2" "weight" "5"
    "secondary_ammo" "AR2AltFire"
    SoundData {
        "single_shot" "Ar2.Shot" "empty" "Ar2.Click" "reload" "Ar2.Reload" "special1" "Ar2.Charge"
        "double_shot" "Ar2.Ball"
    }
}"#;

pub const CROSSBOW: &str = r#"WeaponData {
    "bucket" "3" "bucket_position" "1" "clip_size" "1" "default_clip" "5" "primary_ammo" "XBowBolt"
    "secondary_ammo" "None" "weight" "6"
    SoundData { "single_shot" "Bow.Shot" "reload" "Bow.Reload" "special1" "Bow.Glows" }
}"#;

pub const BAIT: &str = r#"WeaponData {
    "bucket" "5" "bucket_position" "0" "clip_size" "0" "primary_ammo" "None" "weight" "0" "autoswitchto" "0"
    "secondary_ammo" "None"
}"#;

/// The movements of the hands with bait for antlions.
fn hands_with_bait() -> Vec<Movement> {
    let all = [
        ("act_vm_draw", 1.0),
        ("act_vm_idle", 2.0),
        ("act_vm_haulback", 0.2),
        ("act_vm_throw", 0.4),
        ("act_vm_secondaryattack", 0.6),
    ];
    let all = all.into_iter().map(|(name, seconds)| moving(name, seconds));
    let mut all: Vec<_> = all.collect();
    all[2].events = vec![(0.2, "3900".to_owned(), String::new())];
    all[3].events = vec![(0.05, "3005".to_owned(), String::new())];
    all
}

pub const RPG: &str = r#"WeaponData {
    "bucket" "4" "bucket_position" "1" "clip_size" "-1" "default_clip" "3" "primary_ammo" "RPG_Round"
    "secondary_ammo" "None" "weight" "0" "autoswitchto" "0"
    SoundData { "single_shot" "Rpg.Shot" "empty" "Rpg.Click" }
}"#;

/// The movements of the hands with a revolver. A sound in the middle of the long one, and the rounds
/// are in before it ends.
fn hands_with_revolver() -> Vec<Movement> {
    let all = [
        ("act_vm_idle", 2.0),
        ("act_vm_draw", 1.0),
        ("act_vm_reload", 3.0),
    ];
    let mut all: Vec<_> = all
        .into_iter()
        .map(|(name, seconds)| moving(name, seconds))
        .collect();
    all[2].events = vec![
        (
            1.0,
            "ae_cl_playsound".to_owned(),
            "Revolver.Opens".to_owned(),
        ),
        (1.5, "3015".to_owned(), String::new()),
    ];
    all
}

fn moving(activity: &str, seconds: f64) -> Movement {
    let mut movement = Movement::default();
    movement.name = activity.to_owned();
    movement.activity = activity.to_owned();
    movement.seconds = seconds;
    movement
}

/// The movements of the hands with a grenade: activity, seconds, and what happens when.
fn hands_with_grenade() -> Vec<Movement> {
    let all = [
        ("act_vm_draw", 1.0, None),
        ("act_vm_idle", 2.0, None),
        ("act_vm_pullback_high", 0.3, Some((0.25, "3900"))),
        ("act_vm_pullback_low", 0.3, Some((0.25, "3900"))),
        ("act_vm_throw", 0.5, Some((0.1, "3005"))),
        ("act_vm_haulback", 0.6, Some((0.1, "3016"))),
        ("act_vm_secondaryattack", 0.6, Some((0.1, "3013"))),
    ];
    let all = all.into_iter().map(|(activity, seconds, event)| {
        let mut movement = moving(activity, seconds);
        let event = event.map(|(second, name)| (second, name.to_owned(), String::new()));
        movement.events = event.into_iter().collect();
        movement
    });
    all.collect()
}

pub fn arsenal(map: &Map) -> Rc<Arsenal> {
    let weapon = |class: &str, text: &str| {
        let mut weapon = Weapon::default();
        weapon.class = class.to_owned();
        weapon.script = Script::read(text.as_bytes()).unwrap();
        weapon
    };
    let all = map.entities.iter().enumerate();
    let police =
        all.filter(|(_, own)| matches!(own.class(), b"npc_metropolice" | b"npc_combine_s"));
    Rc::new(Arsenal {
        // Other numbers than those that the engine has by itself: they come from the game.
        skill: Skill::read(
            b"sk_npc_dmg_helicopter \"6\"\nsk_npc_dmg_helicopter_to_plr \"3\"\nsk_helicopter_grenadedamage \"30\"\nsk_helicopter_grenaderadius \"275\"\nsk_helicopter_grenadeforce \"55000\"\nsk_zombie_health \"60\"\nsk_zombie_dmg_one_slash \"12\"\nsk_antlion_health \"30\"\n\
            sk_antlion_swipe_damage \"5\"\nsk_antlion_jump_damage \"6\"\n\
            sk_antlionguard_health \"500\"\nsk_antlionguard_dmg_charge \"20\"\nsk_antlionguard_dmg_shove \"10\"\n\
            sk_rollermine_shock \"7\"\nsk_rollermine_stun_delay \"2\"\n",
        ),
        weapons: vec![
            weapon("weapon_crowbar", CROWBAR),
            weapon("weapon_pistol", PISTOL),
            weapon("weapon_smg1", SMG),
            {
                let mut frag = weapon("weapon_frag", FRAG);
                frag.movements = hands_with_grenade();
                frag
            },
            weapon("weapon_physcannon", GRAVITY_GUN),
            weapon("weapon_shotgun", SHOTGUN),
            {
                let mut revolver = weapon("weapon_357", REVOLVER);
                revolver.movements = hands_with_revolver();
                revolver
            },
            weapon("weapon_ar2", AR2),
            {
                let mut bow = weapon("weapon_crossbow", CROSSBOW);
                bow.movements = vec![moving("act_vm_idle", 2.0)];
                bow
            },
            {
                let mut bait = weapon("weapon_bugbait", BAIT);
                bait.movements = hands_with_bait();
                bait
            },
            weapon("weapon_rpg", RPG),
        ],
        groups: police.map(|(number, _)| (number, vec![2, 1])).collect(),
        ..Arsenal::default()
    })
}

/// 60 units ahead and so far to the left, out of a canister.
fn crawl(left: f64) -> Pace {
    Pace {
        seconds: 1.5,
        path: vec![Leg {
            until: 1.0,
            speeds: [40.0; 2],
            place: DVec3::new(60.0, left, 0.0),
            turn: left,
        }],
        ..Pace::default()
    }
}

/// The movements that the rules know, with other times than those that the engine has by itself.
pub fn movements(class: &str) -> HashMap<String, Pace> {
    let pace = |seconds, loops, speed, events: &[(f64, &str)]| Pace {
        seconds,
        loops,
        speed,
        events: events
            .iter()
            .map(|(second, name)| (second / seconds, (*name).to_owned()))
            .collect(),
        ..Pace::default()
    };
    let cry = (0.2, "ae_zombie_attack_scream");
    let all = match class {
        "npc_antlion" => {
            let ahead = |mut own: Pace, far: f64| {
                own.path = vec![Leg {
                    until: 1.0,
                    speeds: [1.0; 2],
                    place: DVec3::X * far,
                    turn: 0.0,
                }];
                own
            };
            let strike = |seconds, hit| {
                let cry = (0.0, "ae_antlion_melee1_sound");
                pace(seconds, false, 0.0, &[cry, (hit, "ae_antlion_melee_hit1")])
            };
            vec![
                (
                    "run_all",
                    pace(0.3, true, 355.0, &[(0.1, "ae_antlion_walk_footstep")]),
                ),
                ("attack1", strike(1.5, 0.6)),
                ("attack2", strike(1.5, 0.6)),
                ("attack3", strike(1.5, 0.6)),
                ("attack4", strike(1.5, 0.6)),
                ("attack6", ahead(strike(1.7, 0.5), 68.0)),
                (
                    "pounce",
                    ahead(
                        pace(1.1, false, 0.0, &[(0.6, "ae_antlion_melee_pounce")]),
                        115.0,
                    ),
                ),
                (
                    "pounce2",
                    ahead(
                        pace(0.9, false, 0.0, &[(0.3, "ae_antlion_melee_pounce")]),
                        66.0,
                    ),
                ),
                (
                    "fly_in",
                    pace(1.1, false, 0.0, &[(0.5, "ae_antlion_start_jump")]),
                ),
                ("jump_glide", pace(0.5, true, 0.0, &[])),
                (
                    "jump_stop",
                    pace(0.7, false, 0.0, &[(0.3, "ae_antlion_close_wings")]),
                ),
                ("flip1", pace(3.8, false, 0.0, &[])),
                ("frustration", pace(2.0, false, 0.0, &[])),
                (
                    "digout",
                    pace(1.2, false, 0.0, &[(0.05, "ae_antlion_burrow_out")]),
                ),
                (
                    "digin",
                    pace(
                        1.6,
                        false,
                        0.0,
                        &[(0.4, "ae_antlion_burrow_in"), (1.0, "ae_antlion_vanish")],
                    ),
                ),
                ("drown", pace(0.5, true, 0.0, &[])),
                ("distract", pace(2.8, false, 0.0, &[])),
                ("distract_arrived", pace(1.5, false, 0.0, &[])),
            ]
        }
        "npc_antlionguard" => {
            let ahead = |mut own: Pace, far: f64| {
                own.path = vec![Leg {
                    until: 1.0,
                    speeds: [1.0; 2],
                    place: DVec3::X * far,
                    turn: 0.0,
                }];
                own
            };
            let plain = |seconds| pace(seconds, false, 0.0, &[]);
            vec![
                (
                    "uprun1",
                    pace(0.4, true, 332.0, &[(0.2, "ae_antlionguard_footstep_heavy")]),
                ),
                ("floor_break", ahead(plain(3.7), 86.0)),
                (
                    "roar",
                    pace(4.6, false, 0.0, &[(1.0, "ae_antlionguard_voice_roar")]),
                ),
                (
                    "shove",
                    pace(2.1, false, 0.0, &[(0.5, "ae_antlionguard_shove")]),
                ),
                (
                    "charge_startfast",
                    ahead(
                        pace(1.2, false, 0.0, &[(0.7, "ae_antlionguard_charge_earlyout")]),
                        150.0,
                    ),
                ),
                ("charge_loop", ahead(pace(0.5, true, 0.0, &[]), 235.0)),
                ("charge_cancel", plain(1.5)),
                ("charge_hit", plain(1.0)),
                ("charge_crash", plain(3.2)),
                ("charge_crash02", plain(3.3)),
                ("charge_crash03", plain(1.9)),
                ("charge_stop", ahead(plain(1.8), 224.0)),
                (
                    "physthrow",
                    pace(
                        1.4,
                        false,
                        0.0,
                        &[(0.5, "ae_antlionguard_shove_physobject")],
                    ),
                ),
                (
                    "bark",
                    pace(
                        2.5,
                        false,
                        0.0,
                        &[0.5, 1.0, 1.5].map(|at| (at, "ae_antlionguard_voice_bark")),
                    ),
                ),
                ("death01", pace(2.8, false, 0.0, &[(2.7, "ae_npc_ragdoll")])),
                ("physhit_fl", plain(2.4)),
                ("physhit_fr", plain(2.4)),
                ("physhit_rl", plain(2.4)),
                ("physhit_rr", plain(2.4)),
            ]
        }
        "prop_thumper" => vec![("idle", pace(2.8, true, 0.0, &[(2.7, "ae_thumper_thump")]))],
        "npc_barnacle" => vec![
            ("slurp", pace(0.6, true, 0.0, &[])),
            (
                "attack_player",
                pace(1.4, true, 0.0, &[(0.4, "ae_barnacle_bite")]),
            ),
            (
                "eat_humanoid",
                pace(2.0, false, 0.0, &[(0.7, "ae_barnacle_bite")]),
            ),
            (
                "taste_spit",
                pace(2.0, false, 0.0, &[(1.2, "ae_barnacle_spit")]),
            ),
        ],
        "npc_zombie" => {
            let mut one = pace(1.8, false, 0.0, &[cry, (0.9, "ae_zombie_attack_left")]);
            one.path = vec![Leg {
                until: 1.0,
                speeds: [1.0; 2],
                place: DVec3::X * 40.0,
                turn: 0.0,
            }];
            let both = pace(1.4, false, 0.0, &[cry, (0.9, "ae_zombie_attack_both")]);
            vec![
                ("walk", pace(2.0, true, 50.0, &[])),
                ("firewalk", pace(2.0, true, 25.0, &[])),
                ("attacka", one.clone()),
                ("attackb", one.clone()),
                ("attackc", one.clone()),
                ("attackd", one),
                ("attacke", both.clone()),
                ("attackf", both),
                ("physflinch1", pace(0.5, false, 0.0, &[])),
                (
                    "wallpound",
                    pace(
                        1.6,
                        true,
                        0.0,
                        &[(0.4, "ae_zombie_pound"), (1.2, "ae_zombie_pound")],
                    ),
                ),
            ]
        }
        "npc_headcrab" => vec![
            ("run1", pace(1.0, true, 60.0, &[])),
            (
                "jumpattack_broadcast",
                pace(1.2, false, 0.0, &[(0.2, "ae_headcrab_jumpattack")]),
            ),
            ("burrowout", pace(1.0, false, 0.0, &[])),
            ("cannisterdeploy_a", crawl(30.0)),
            ("cannisterdeploy_b", crawl(0.0)),
            ("cannisterdeploy_c", crawl(-30.0)),
        ],
        "npc_headcrab_fast" => vec![
            ("run1", pace(0.4, true, 188.0, &[])),
            (
                "attack",
                pace(1.2, false, 0.0, &[(0.0, "ae_headcrab_jumpattack")]),
            ),
        ],
        "npc_headcrab_black" | "npc_headcrab_poison" => vec![
            ("run1", pace(1.0, true, 25.0, &[])),
            ("scurry", pace(0.25, true, 108.0, &[])),
            (
                "threatdisplay",
                pace(1.6, false, 0.0, &[(0.2, "ae_poisonheadcrab_threat_sound")]),
            ),
            (
                "tele_attack_a",
                pace(
                    2.5,
                    false,
                    0.0,
                    &[
                        (0.5, "ae_headcrab_jump_telegraph"),
                        (1.5, "ae_headcrab_jumpattack"),
                    ],
                ),
            ),
        ],
        "npc_fastzombie" => {
            let path = |mut own: Pace, place: DVec3| {
                own.path = vec![Leg {
                    until: 1.0,
                    speeds: [1.0; 2],
                    place,
                    turn: 0.0,
                }];
                own
            };
            vec![
                (
                    "run",
                    pace(0.5, true, 217.0, &[(0.2, "ae_fastzombie_gallop_left")]),
                ),
                (
                    "leap",
                    pace(0.33, false, 0.0, &[(0.3, "ae_fastzombie_leap")]),
                ),
                ("landleft", pace(1.0, false, 0.0, &[])),
                ("landright", pace(1.0, false, 0.0, &[])),
                (
                    "melee",
                    pace(
                        0.5,
                        true,
                        0.0,
                        &[
                            (0.1, "ae_zombie_attack_right"),
                            (0.25, "ae_zombie_attack_left"),
                        ],
                    ),
                ),
                (
                    "br2_attack",
                    pace(1.0, false, 0.0, &[(0.6, "ae_zombie_attack_right")]),
                ),
                ("br2_roar", pace(1.5, false, 0.0, &[])),
                (
                    "climbmount",
                    path(pace(1.0, false, 0.0, &[]), DVec3::Z * 90.0),
                ),
                (
                    "climbloop",
                    path(pace(0.5, true, 0.0, &[]), DVec3::Z * 45.0),
                ),
                (
                    "climbdismount",
                    path(pace(1.5, false, 0.0, &[]), dvec3(53.0, 0.0, 106.0)),
                ),
            ]
        }
        "npc_poisonzombie" => vec![
            ("walk", pace(1.0, true, 56.0, &[])),
            (
                "melee_01",
                pace(1.5, false, 0.0, &[cry, (0.9, "ae_zombie_attack_right")]),
            ),
            (
                "throwwarning",
                pace(
                    1.3,
                    false,
                    0.0,
                    &[(0.1, "ae_zombie_poison_throw_warn_sound")],
                ),
            ),
            (
                "throw",
                pace(
                    2.6,
                    false,
                    0.0,
                    &[
                        (1.0, "ae_zombie_poison_throw_sound"),
                        (1.3, "ae_zombie_poison_throw_crab"),
                    ],
                ),
            ),
            (
                "headcrab2leap",
                pace(2.7, false, 0.0, &[(2.3, "ae_zombie_poison_throw_crab")]),
            ),
        ],
        "npc_manhack" => vec![
            ("deploy", pace(1.5, false, 0.0, &[])),
            ("fly", pace(0.3, true, 0.0, &[])),
        ],
        "npc_combine_s" => vec![
            ("combatidle1_smg1", pace(1.0, true, 0.0, &[(0.0, "4")])),
            ("runaimall1", pace(0.6, true, 215.0, &[(0.2, "6004")])),
            ("runaimall1_sg", pace(0.6, true, 215.0, &[(0.2, "6004")])),
            ("reload", pace(2.0, false, 0.0, &[(0.9, "2")])),
            ("grenthrow", pace(1.2, false, 0.0, &[(0.7, "7")])),
            ("grenplace", pace(1.3, false, 0.0, &[(0.6, "9")])),
            ("melee_gunhit", pace(1.0, false, 0.0, &[(0.5, "3")])),
            ("signal_advance", pace(1.2, false, 0.0, &[])),
        ],
        "npc_metropolice" => vec![
            ("wave", pace(1.5, false, 0.0, &[])),
            (
                "drawpistol",
                pace(1.0, false, 0.0, &[(0.4, "ae_metropolice_draw_pistol")]),
            ),
            ("pistolangryidle2", pace(0.5, false, 0.0, &[])),
            ("run_all", pace(0.6, true, 180.0, &[])),
            // Whoever has a stick runs and strikes with these.
            (RUN, pace(0.6, true, 200.0, &[])),
            (SWING, pace(0.8, false, 0.0, &[])),
            (
                "run_aiming_pistol_all",
                pace(0.6, true, 180.0, &[(0.2, "6004"), (0.5, "6005")]),
            ),
            ("gesture_shoot_pistol", pace(0.1, false, 0.0, &[])),
            (
                "reload_pistol",
                pace(1.2, false, 0.0, &[(0.0, "3017"), (1.0, "3018")]),
            ),
            (
                "crouch_reload_pistol",
                pace(1.6, false, 0.0, &[(0.0, "3017"), (1.4, "3018")]),
            ),
            ("crouch_idle_pistol", pace(2.0, true, 0.0, &[])),
            (
                "deploy",
                pace(1.5, false, 0.0, &[(1.0, "ae_metropolice_deploy_manhack")]),
            ),
        ],
        _ => Vec::new(),
    };
    let all = all.into_iter().map(|(name, pace)| (name.to_owned(), pace));
    all.collect()
}

/// A floor, walls and things. The player stands at `feet` in the suit, with full health.
pub fn play(feet: [f64; 3], walls: Boxes, models: &[Boxes], entities: &[Pairs]) -> Play {
    play_map(feet, map(walls, models, entities))
}

pub fn map(walls: Boxes, models: &[Boxes], entities: &[Pairs]) -> Map {
    let mut all = vec![walls];
    all[0].push(floor());
    all.extend(models.iter().cloned());
    let entities: Vec<_> = entities.iter().map(Vec::as_slice).collect();
    let mut map = Map::read(&map_of_boxes(&all, &text(&entities)).encode()).unwrap();
    add_patterns(&mut map);
    map
}

/// Models with their weight, on the floor at height 0.
pub fn weighed(feet: [f64; 3], walls: Boxes, models: &[(Boxes, f64)], entities: &[Pairs]) -> Play {
    let mut all = vec![walls];
    all[0].push(floor());
    all.extend(models.iter().map(|(boxes, _)| boxes.clone()));
    let entities: Vec<_> = entities.iter().map(Vec::as_slice).collect();
    let mut file = map_of_boxes(&all, &text(&entities));
    let weights = models.iter().zip(1..);
    let weights: Vec<_> = weights.map(|((_, mass), n)| (n, *mass, "wood")).collect();
    file.weigh(&weights);
    let mut map = Map::read(&file.encode()).unwrap();
    add_patterns(&mut map);
    play_map(feet, map)
}

pub fn play_map(feet: [f64; 3], map: Map) -> Play {
    play_changed(feet, map, |_| {})
}

pub fn play_changed(feet: [f64; 3], map: Map, change: impl FnOnce(&mut Solids)) -> Play {
    let arms = arsenal(&map);
    let known = map.entities.iter().enumerate();
    let known = known.map(|(number, own)| {
        let class = String::from_utf8(own.class().to_vec()).unwrap();
        (number, movements(&class))
    });
    let known = known.collect();
    let is_npc = |own: &headwater_formats::bsp::Entity| own.class().starts_with(b"npc_");
    let people = (0..).zip(&map.entities).filter(|(_, own)| is_npc(own));
    let people = people.map(|(number, own)| {
        let is_police = matches!(own.class(), b"npc_metropolice" | b"npc_combine_s");
        let build = Build {
            hidden: is_police.then(|| Rc::new(vec![crouched_police()])),
            ..Build::default()
        };
        (number, build)
    });
    let people = people.collect();
    let mut solids = Solids::new(&map, &Models::default());
    let shapes = shapes(&map);
    let loose = shapes.iter().map(|shape| shape.entity);
    let loose = loose.filter(|own| is_loose(map.entities[*own].class()));
    let matter = Matter {
        mass: 10.0,
        inertia: 1.0,
        damping: 0.0,
        spin_damping: 0.0,
        friction: 0.8,
        elasticity: 0.25,
        density: 2000.0,
    };
    solids.matter.extend(loose.map(|own| (own, matter)));
    solids.entities.extend(shapes);
    change(&mut solids);
    let mut play = Play::of_solids(map, solids, feet);
    play.game.arms = arms;
    play.game.timing.movements = known;
    play.game.timing.people = people;
    play.game.timing.radio = recordings(POLICE_SAYS);
    play.game.kit.has_suit = true;
    play
}

/// Something that happened: when, to whom, and what.
pub type Log = Vec<(f64, Id, Event)>;

/// Steps for so long and tells all that happened.
pub fn watch(play: &mut Play, controls: Controls, seconds: f64) -> Log {
    let mut log = Vec::new();
    for _ in 0..(seconds * 100.0).round() as usize {
        play.step(controls, false);
        let now = play.game.time(1.0);
        let events = play.game.events().iter();
        log.extend(events.map(|(id, event)| (now, *id, event.clone())));
    }
    log
}

/// What policemen say in most tests.
const POLICE_SAYS: &str = "
METROPOLICE_MONST_PLAYER0 vo/ alert
METROPOLICE_DEPLOY_MANHACK0 vo/ manhack
METROPOLICE_PAIN0 vo/ pain
METROPOLICE_DIE0 vo/ die
METROPOLICE_COVER_NO_AMMO0 vo/ empty
METROPOLICE_COVER_HEAVY_DAMAGE0 vo/ medic
";

/// Sentences, all of whose words but `gone` lie in `vo/`. `long` takes three seconds, all others a tenth of
/// one. The numbers are those of the game, `n0` and so on.
pub fn recordings(sentences: &str) -> Radio {
    let mut text = sentences.to_owned();
    let tens = [30, 40, 50, 60, 70, 80, 90, 100, 200, 300];
    for (place, number) in (0..=20).chain(tens).enumerate() {
        text += &format!("V_NUMBERSS{place} n{number}\nV_NUMBERSP{place} n{number}\n");
    }
    let (sentences, warnings) = Sentences::read(text.as_bytes());
    assert!(warnings.is_empty(), "{warnings:?}");
    let words = text.split(|sign: char| !sign.is_alphanumeric() && sign != '_');
    let words = words.filter(|word| !word.is_empty() && *word != "gone");
    let file = |word: &str| {
        let frames = if word == "long" { 300 } else { 10 };
        let sound = Sound {
            rate: 100,
            channels: 1,
            samples: Samples::Words(vec![0; frames]),
            loop_start: None,
            words: Vec::new(),
        };
        (format!("vo/{word}.wav"), sound)
    };
    Radio {
        files: words.chain(["_comma"]).map(file).collect(),
        sentences,
        place: 0,
    }
}

/// The times of a sound, or of a sentence of this group.
pub fn sounds(log: &Log, name: &str) -> Vec<f64> {
    let is_it = |event: &Event| match event {
        Event::Plays(own) => own == name,
        Event::Radios { group, .. } => group == name,
        _ => false,
    };
    let own = log.iter().filter(|(_, _, event)| is_it(event));
    own.map(|(time, ..)| *time).collect()
}

/// How often a policeman tells that he has noticed the player.
pub fn alerts(log: &Log) -> usize {
    sounds(log, "metropolice_monst_player").len()
}

/// When the player was hurt, and how much.
pub fn blows(log: &Log) -> Vec<(f64, f64)> {
    let blow = |(time, _, event): &(f64, Id, Event)| match event {
        Event::Hurt(blow) => Some((*time, blow.amount)),
        _ => None,
    };
    log.iter().filter_map(blow).collect()
}

pub fn only(play: &Play, class: &str) -> Id {
    let [id] = play.game.find(class)[..] else {
        panic!("not one {class}: {:?}", play.game.find(class));
    };
    id
}

/// Middle of the lower side of the body of the only one of a class.
pub fn feet(play: &Play, class: &str) -> DVec3 {
    let id = only(play, class);
    let [min, max] = play.game.whereabouts(id).unwrap().bounds;
    min.midpoint(max).with_z(min.z)
}

pub fn hit(play: &mut Play, id: Id, amount: f64, kind: u32) -> bool {
    let blow = Blow {
        amount,
        kind,
        from: Some(play.player.eyes()),
        at: None,
        by: PLAYER,
    };
    play.game.hurt(id, blow)
}

/// Nobody is in a wall or below the floor, and no number is broken.
#[track_caller]
pub fn assert_in_the_open(play: &mut Play) {
    let enemies: Vec<_> = play.game.enemies().collect();
    for (id, class, feet, body) in enemies {
        assert!(feet.is_finite(), "{class} {id} at {feet}");
        // The one hangs on a ceiling, and the other holds a container.
        if ["npc_barnacle", "npc_combinedropship"].contains(&class) {
            continue;
        }
        let is_free = play.game.without_people(|game| {
            // Walls that hold only some of them are none here.
            let before = game.world.set_who(Who::Thing);
            let is_free = game.world.is_free(body, feet);
            game.world.set_who(before);
            is_free
        });
        assert!(is_free && feet.z > -0.1, "{class} {id} at {feet}");
    }
}

pub const ZOMBIE: &str = "npc_zombie";
pub const POLICE: &str = "npc_metropolice";
pub const SOLDIER: &str = "npc_combine_s";
pub const CRAB: &str = "npc_headcrab";
pub const MANHACK: &str = "npc_manhack";
pub const BARNACLE: &str = "npc_barnacle";

pub const FOUND: [(&str, &str); 3] = [
    ("OnFoundPlayer", "log,Player,,0,-1"),
    ("OnFoundEnemy", "log,Enemy,,0,-1"),
    ("OnHearPlayer", "log,Heard,,0,-1"),
];

/// Keeps the player alive, whatever comes.
pub fn endure(play: &mut Play, seconds: f64) -> Log {
    let mut log = Vec::new();
    for _ in 0..(seconds * 10.0).round() as usize {
        play.game.kit.health = 100.0;
        log.extend(watch(play, IDLE, 0.1));
        assert_in_the_open(play);
    }
    log
}
