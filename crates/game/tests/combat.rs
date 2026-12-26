//! Health, things for the player, dangers and weapons. The scenarios are those of
//! `openspec/changes/combat/specs/`.

mod common;
#[path = "common/water.rs"]
mod pools;
#[path = "common/stage.rs"]
mod stage;

use std::rc::Rc;

use glam::{DVec3, dvec3};
use headwater_formats::bsp::{Child, Map, Node, Plane};
use headwater_game::{Blow, Difficulty, Event, PLAYER, Strike, Wants, harm};
use headwater_movement::Controls;
use headwater_test_game::map_of_boxes;
use headwater_test_game::scenes::{HOLDS, SIGNAL, SPEAK, WALK, event, play as scene};
use headwater_world::arms::{Arsenal, Script, Skill, Weapon};
use headwater_world::items::add_patterns;
use headwater_world::toughness::Toughness;

use common::{Boxes, IDLE, Play, assert_near, floor, look, people, text, walk};
use stage::{Stage, auto, citizen, scene_entity};

const CROWBAR: &str = r#"WeaponData {
    "bucket" "0" "bucket_position" "0" "clip_size" "-1" "primary_ammo" "None" "weight" "0"
    SoundData { "single_shot" "Club.Swing" "melee_hit" "Club.Flesh" "melee_hit_world" "Club.Wall" }
}"#;
const PISTOL: &str = r#"WeaponData {
    "bucket" "1" "bucket_position" "0" "clip_size" "18" "primary_ammo" "Pistol" "weight" "2"
    SoundData { "single_shot" "Gun.Shot" "empty" "Gun.Click" "reload" "Gun.Reload" }
}"#;
/// Other numbers than those that the engine has by itself.
const SKILL: &[u8] =
    b"sk_healthkit \"25\" // more\nsk_max_pistol\t\"150\"\nsk_suitcharger \"30\"\n";

type Pairs = &'static [(&'static str, &'static str)];
const MODEL: (&str, &str) = ("model", "*1");

fn arsenal(toughness: &[(usize, f64)]) -> Rc<Arsenal> {
    let weapon = |class: &str, text: &str| {
        let mut weapon = Weapon::default();
        weapon.class = class.to_owned();
        weapon.script = Script::read(text.as_bytes()).unwrap();
        weapon
    };
    let tough = |(entity, health): &(usize, f64)| {
        let toughness = Toughness {
            health: *health,
            club: 2.0,
            bullet: 0.75,
            blast: 1.5,
            ..Toughness::default()
        };
        (*entity, toughness)
    };
    Rc::new(Arsenal {
        skill: Skill::read(SKILL),
        weapons: vec![
            weapon("weapon_crowbar", CROWBAR),
            weapon("weapon_pistol", PISTOL),
        ],
        toughness: toughness.iter().map(tough).collect(),
        ..Arsenal::default()
    })
}

/// The player with a pistol and a crowbar stands at 0 0 0.
fn play(walls: Boxes, models: &[Boxes], entities: &[Pairs], toughness: &[(usize, f64)]) -> Play {
    let mut play = unarmed(walls, models, entities, toughness, |_| {});
    let kit = &mut play.game.kit;
    kit.has_suit = true;
    kit.weapons = [
        ("weapon_crowbar".to_owned(), 0),
        ("weapon_pistol".to_owned(), 18),
    ]
    .into();
    kit.ammo = [("pistol".to_owned(), 30)].into();
    play
}

fn unarmed(
    mut walls: Boxes,
    models: &[Boxes],
    entities: &[Pairs],
    toughness: &[(usize, f64)],
    change: impl FnOnce(&mut Map),
) -> Play {
    walls.push(floor());
    let mut all = vec![walls];
    all.extend(models.iter().cloned());
    let mut map = Map::read(&map_of_boxes(&all, &text(entities)).encode()).unwrap();
    add_patterns(&mut map);
    change(&mut map);
    let mut play = Play::with_map(map, [0.0; 3], people, true);
    play.game.arms = arsenal(toughness);
    play
}

/// Steps with the attack key and tells what happened.
fn attack(play: &mut Play, controls: Controls, seconds: f64) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..(seconds * 100.0).round() as usize {
        play.game.wants.attack = true;
        play.step(controls, false);
        events.extend(play.game.events().iter().map(|(_, event)| event.clone()));
    }
    events
}

/// One short press, and `seconds` without it.
fn press(play: &mut Play, controls: Controls, seconds: f64) -> Vec<Event> {
    let mut events = attack(play, controls, 0.01);
    for _ in 0..(seconds * 100.0).round() as usize {
        play.step(controls, false);
        events.extend(play.game.events().iter().map(|(_, event)| event.clone()));
    }
    events
}

fn count(events: &[Event], sound: &str) -> usize {
    let is_it = |event: &&Event| matches!(event, Event::Plays(name) if name == sound);
    events.iter().filter(is_it).count()
}

fn strikes(events: &[Event]) -> Vec<Strike> {
    let strike = |event: &Event| match event {
        Event::Struck(strike) => Some(*strike),
        _ => None,
    };
    events.iter().filter_map(strike).collect()
}

/// Takes a weapon into the hands and waits until it is there.
fn hold(play: &mut Play, class: &str) {
    play.game.kit.in_hands = Some(class.to_owned());
    play.wait(1.0);
    assert_eq!(play.game.weapon().unwrap().0.class, class);
}

/// How many of a class are in the map.
fn lying(play: &Play, class: &str) -> usize {
    play.game.find(class).len()
}

const KIT: Pairs = &[
    ("classname", "item_healthkit"),
    ("origin", "60 0 30"),
    ("OnPlayerTouch", "a,Taken,,0,-1"),
];

/// Scenarios "Аптечка" and "Здоровье полное".
#[test]
fn a_health_kit_heals_the_wounded_and_waits_for_the_others() {
    let go = |health: f64| {
        let mut play = play(Vec::new(), &[], &[KIT], &[]);
        play.game.kit.health = health;
        let mut sounds = 0;
        for _ in 0..100 {
            play.step(walk(0.0), false);
            let events = play.game.events().iter().map(|(_, e)| e.clone());
            sounds += count(&events.collect::<Vec<_>>(), "HealthKit.Touch");
        }
        play.wait(0.1);
        let left = lying(&play, "item_healthkit");
        assert_eq!(play.count("a.taken()"), 1 - left);
        assert_eq!(sounds, 1 - left);
        (play.game.kit.health, left)
    };
    assert_eq!(go(40.0), (65.0, 0));
    assert_eq!(go(90.0), (100.0, 0));
    assert_eq!(go(100.0), (100.0, 1));
}

#[test]
fn things_fall_to_the_floor_and_are_not_taken_through_walls() {
    // Above a table and above the floor behind a wall, both near enough.
    let walls: Boxes = vec![
        [[20.0, 40.0, 0.0], [40.0, 60.0, 30.0]],
        [[-40.0, -20.0, 0.0], [40.0, -17.0, 100.0]],
    ];
    let small = vec![[[-3.0, -3.0, 0.0], [3.0, 3.0, 5.0]]];
    let mut play = play(
        walls,
        &[small],
        &[
            &[("classname", "item_battery"), MODEL, ("origin", "24 50 50")],
            &[("classname", "item_battery"), MODEL, ("origin", "0 -24 50")],
            // Bit 1: it stays.
            &[
                ("classname", "item_healthkit"),
                MODEL,
                ("origin", "300 0 50"),
                ("spawnflags", "1"),
            ],
        ],
        &[],
    );
    let height = |play: &Play, class: &str| {
        let ids = play.game.find(class).into_iter();
        let heights = ids.map(|id| play.game.whereabouts(id).unwrap().bounds[0].z);
        heights.collect::<Vec<_>>()
    };
    let batteries = height(&play, "item_battery");
    assert_near(batteries[0], 30.0, 0.3);
    assert_near(batteries[1], 0.0, 0.3);
    assert_near(height(&play, "item_healthkit")[0], 50.0, 1e-9);
    play.wait(0.5);
    assert_eq!(
        lying(&play, "item_battery"),
        2,
        "one is too far, one behind a wall"
    );
    play.run(look(0.0, 90.0, 1.0), 0.3);
    assert_eq!(lying(&play, "item_battery"), 1);
    assert_eq!(play.game.kit.armor, 15.0);
}

#[test]
fn without_a_suit_there_is_no_charge() {
    let suit: Pairs = &[("classname", "item_suit"), ("origin", "200 0 0")];
    let battery: Pairs = &[("classname", "item_battery"), ("origin", "20 0 0")];
    let mut play = unarmed(Vec::new(), &[], &[suit, battery], &[], |_| {});
    play.wait(0.2);
    assert_eq!(
        (play.game.kit.has_suit, lying(&play, "item_battery")),
        (false, 1)
    );
    play.run(walk(0.0), 1.5);
    assert!(play.game.kit.has_suit);
    play.run(walk(180.0), 1.5);
    assert_eq!(
        (play.game.kit.armor, lying(&play, "item_battery")),
        (15.0, 0)
    );
}

/// The suit has no body, only a place, and `d1_town_01` puts that 3.57 below the floor. A wall still hides it.
#[test]
fn a_suit_sunk_into_the_floor_is_taken() {
    const UNDER: Pairs = &[("classname", "item_suit"), ("origin", "3 -11 -3.57")];
    const BEFORE: Pairs = &[("classname", "item_suit"), ("origin", "24 0 -3.57")];
    let wall: Boxes = vec![[[12.0, -50.0, 0.0], [16.0, 50.0, 100.0]]];
    for (walls, suit, is_taken) in [
        (Vec::new(), UNDER, true),
        (Vec::new(), BEFORE, true),
        (wall, BEFORE, false),
    ] {
        let mut play = unarmed(walls, &[], &[suit], &[], |_| {});
        play.wait(0.2);
        assert_eq!(play.game.kit.has_suit, is_taken, "{suit:?}");
    }
}

#[test]
fn ammunition_is_taken_up_to_its_limit() {
    let near: Pairs = &[("classname", "item_ammo_pistol"), ("origin", "10 0 0")];
    let gun: Pairs = &[("classname", "weapon_pistol"), ("origin", "0 10 0")];
    let mut few = play(Vec::new(), &[], &[near, gun], &[]);
    few.wait(0.1);
    // A second pistol is worth its magazine.
    assert_eq!(few.game.kit.ammo("pistol"), 30 + 20 + 18);
    let mut full = play(Vec::new(), &[], &[near, gun], &[]);
    full.game.kit.ammo.insert("pistol".to_owned(), 150);
    full.wait(0.1);
    assert_eq!(
        lying(&full, "item_ammo_pistol") + lying(&full, "weapon_pistol"),
        2
    );
    // The first one comes with a full magazine and is drawn at once.
    let mut first = unarmed(Vec::new(), &[], &[gun], &[], |_| {});
    first.wait(1.0);
    assert_eq!(first.game.kit.weapons["weapon_pistol"], 18);
    assert_eq!(first.game.weapon().unwrap().1, Some(18));
}

/// Some maps lay out three of each weapon for whoever begins there.
#[test]
fn only_the_first_of_several_weapons_is_new() {
    let gun: Pairs = &[("classname", "weapon_pistol"), ("origin", "0 10 0")];
    let mut play = unarmed(Vec::new(), &[], &[gun, gun, gun], &[], |_| {});
    let mut taken = Vec::new();
    for _ in 0..10 {
        play.wait(0.01);
        for (_, event) in play.game.events() {
            if let Event::Took { ammo, amount, .. } = event {
                taken.push((ammo.clone(), *amount));
            }
        }
    }
    let rounds = (Some("pistol".to_owned()), 18);
    assert_eq!(taken, [(None, 1), rounds.clone(), rounds]);
}

fn hurting(keys: &[(&'static str, &'static str)]) -> Play {
    let mut pairs = vec![("classname", "trigger_hurt"), MODEL, ("spawnflags", "1")];
    pairs.extend(keys);
    let pairs: Pairs = pairs.leak();
    let area = vec![[[-100.0, -100.0, 0.0], [100.0, 100.0, 40.0]]];
    play(Vec::new(), &[area], &[pairs], &[])
}

/// Scenario "Ядовитая вода".
#[test]
fn poisoned_water_hurts_until_the_player_leaves_it() {
    let mut play = hurting(&[("damage", "10"), ("damagetype", "262144")]);
    play.game.kit.armor = 50.0;
    play.wait(3.0);
    // Ten in a second, and the suit does not help.
    assert_near(play.game.kit.health, 70.0, 5.0);
    assert_eq!(play.game.kit.armor, 50.0);
    play.run(walk(0.0), 1.5);
    let outside = play.game.kit.health;
    play.wait(2.0);
    assert_eq!(play.game.kit.health, outside);
}

/// Where the map wants the player dead, the easy level does not help.
#[test]
fn deadly_places_are_deadly_at_every_level() {
    for difficulty in [Difficulty::Easy, Difficulty::Usual, Difficulty::Hard] {
        let mut play = hurting(&[("damage", "200")]);
        play.game.difficulty = difficulty;
        play.wait(0.6);
        assert!(play.game.is_dead(), "{difficulty:?}");
    }
}

#[test]
fn harm_that_doubles_has_a_limit_and_starts_anew_after_a_rest() {
    let keys = [("damage", "2"), ("damagemodel", "1"), ("damagecap", "8")];
    let mut play = hurting(&keys);
    let mut lost = Vec::new();
    for _ in 0..5 {
        let before = play.game.kit.health;
        play.wait(0.5);
        lost.push(before - play.game.kit.health);
    }
    assert_eq!(lost, [1.0, 2.0, 4.0, 4.0, 4.0]);
    // Out, and back in after less than 2 seconds or more.
    let mut again = |wait: f64| {
        play.run(walk(0.0), 1.0).wait(wait);
        play.game.kit.health = 100.0;
        for _ in 0..100 {
            if play.game.kit.health == 100.0 {
                play.step(walk(180.0), false);
            }
        }
        let lost = 100.0 - play.game.kit.health;
        play.run(walk(180.0), 0.3);
        lost
    };
    assert_eq!([again(0.2), again(2.0)], [4.0, 1.0]);
}

#[test]
fn the_suit_takes_half_of_a_blow_while_it_has_a_charge() {
    let mut play = play(Vec::new(), &[], &[], &[]);
    let blow = |kind| Blow {
        amount: 20.0,
        kind,
        from: None,
        at: None,
        by: PLAYER,
    };
    play.game.kit.armor = 14.0;
    play.game.hurt(PLAYER, blow(harm::CLAWS));
    assert_eq!((play.game.kit.health, play.game.kit.armor), (90.0, 4.0));
    play.game.hurt(PLAYER, blow(harm::BULLET));
    assert_eq!((play.game.kit.health, play.game.kit.armor), (74.0, 0.0));
    play.game.kit.armor = 50.0;
    play.game.hurt(PLAYER, blow(harm::FALL));
    assert_eq!((play.game.kit.health, play.game.kit.armor), (54.0, 50.0));
    for amount in [f64::NAN, f64::INFINITY, -5.0, 0.0] {
        let blow = Blow {
            amount,
            ..blow(harm::CLUB)
        };
        assert!(!play.game.hurt(PLAYER, blow));
    }
    assert_eq!(play.game.kit.health, 54.0);
}

#[test]
fn a_fall_hurts_by_its_height() {
    let fall = |height: f64, change: fn(&mut Map)| {
        let mut play = unarmed(Vec::new(), &[], &[], &[], change);
        play.wait(0.2);
        play.player
            .teleport(DVec3::new(0.0, 0.0, height), DVec3::ZERO, &play.game.world);
        play.wait(2.0);
        play.game.kit.health
    };
    assert_eq!(fall(195.0, |_| {}), 100.0);
    assert_near(fall(400.0, |_| {}), 50.0, 3.0);
    assert_near(fall(500.0, |_| {}), 25.0, 3.0);
    assert_eq!(fall(700.0, |_| {}), 0.0);
}

/// `d1_town_04` drops the player 780 deep into a well and says so five seconds long.
#[test]
fn a_map_can_make_falls_harmless_for_a_while() {
    let auto: &[(&str, &str)] = &[
        ("classname", "logic_auto"),
        ("OnMapSpawn", "!player,IgnoreFallDamage,5,0,1"),
    ];
    let mut play = unarmed(Vec::new(), &[], &[auto], &[], |_| {});
    let mut fall = |waits: f64| {
        play.wait(waits);
        play.player
            .teleport(DVec3::new(0.0, 0.0, 700.0), DVec3::ZERO, &play.game.world);
        play.wait(2.0);
        play.game.kit.health
    };
    assert_eq!(fall(0.2), 100.0);
    assert_eq!(fall(3.0), 0.0);
}

/// Everything that is not solid is water.
fn flood(map: &mut Map) {
    for leaf in &mut map.leaves {
        leaf.contents |= 0x20;
    }
}

/// Water only as high as the knees.
fn flood_a_little(map: &mut Map) {
    map.planes.push(Plane {
        normal: [0.0, 0.0, 1.0],
        distance: 40.0,
    });
    map.leaves[0].contents = 0x20;
    map.nodes.push(Node {
        plane: map.planes.len() - 1,
        children: [map.models[0].root, Child::Leaf(0)],
        bounds: None,
        faces: 0..0,
        area: -1,
    });
    map.models[0].root = Child::Node(map.nodes.len() - 1);
}

#[test]
fn air_ends_below_water_and_health_comes_back_above_it() {
    let mut play = unarmed(Vec::new(), &[], &[], &[], flood);
    play.wait(9.5);
    assert_eq!(play.game.kit.health, 100.0);
    assert_near(play.game.air(), 0.05, 0.01);
    play.wait(3.0);
    // At 10, 11 and 12 seconds.
    assert_eq!(play.game.kit.health, 70.0);
    assert_eq!(play.game.air(), 0.0);
    // Flying is like being above it.
    play.player.start_flying();
    play.wait(3.5);
    assert_eq!(play.game.kit.health, 100.0);
    // The air takes ten seconds too.
    assert_near(play.game.air(), 0.35, 0.01);
    play.wait(6.6);
    assert_eq!((play.game.kit.health, play.game.air()), (100.0, 1.0));
}

#[test]
fn deep_water_breaks_a_fall() {
    let mut play = unarmed(Vec::new(), &[], &[], &[], flood_a_little);
    play.player
        .teleport(DVec3::new(0.0, 0.0, 700.0), DVec3::ZERO, &play.game.world);
    play.wait(2.0);
    assert!(play.player.is_on_floor());
    assert_eq!(play.game.kit.health, 100.0);
}

#[test]
fn the_dead_do_nothing_but_wait() {
    let mut play = hurting(&[("damage", "1000")]);
    play.game.kit.weapons.clear();
    play.wait(0.1);
    assert!(play.game.is_dead() && !play.game.is_over());
    assert_eq!(play.game.kit.health, 0.0);
    let feet = play.player.feet();
    let events = attack(&mut play, walk(0.0), 1.0);
    assert_eq!(play.player.feet(), feet);
    assert!(strikes(&events).is_empty());
    assert_eq!(play.game.collapse(1.0), 1.0);
    play.wait(1.5);
    assert!(play.game.is_over());
}

/// The state of the map in which the game itself lets nothing happen to the player.
#[test]
fn some_scenes_harm_nobody() {
    let state: Pairs = &[
        ("classname", "env_global"),
        ("globalstate", "gordon_invulnerable"),
        ("spawnflags", "1"),
        ("initialstate", "1"),
    ];
    let mut pairs = vec![("classname", "trigger_hurt"), MODEL, ("spawnflags", "1")];
    pairs.push(("damage", "50"));
    let area = vec![[[-100.0, -100.0, 0.0], [100.0, 100.0, 40.0]]];
    let mut play = play(Vec::new(), &[area], &[pairs.leak(), state], &[]);
    play.wait(2.0);
    assert_eq!(play.game.kit.health, 100.0);
}

const PLANK: Pairs = &[
    ("classname", "func_breakable"),
    MODEL,
    ("health", "1"),
    ("OnBreak", "a,Broken,,0,-1"),
    ("OnHealthChanged", "a,Changed,,0,-1"),
];

fn plank(x: f64) -> Vec<Boxes> {
    vec![vec![[[x, -50.0, 0.0], [x + 4.0, 50.0, 100.0]]]]
}

/// How many blows break a plank of a health.
fn blows(class: &str, health: f64) -> usize {
    let mut play = play(Vec::new(), &plank(40.0), &[PLANK], &[(1, health)]);
    hold(&mut play, class);
    (1..100)
        .find(|_| {
            press(&mut play, IDLE, 0.6);
            play.count("a.broken()") > 0
        })
        .unwrap()
}

/// Scenario "Ломик", and the table in section 6.1 of the description.
#[test]
fn wood_breaks_after_as_many_blows_as_the_game_tells() {
    let expected = [(20.0, 1, 6), (30.0, 2, 8), (50.0, 3, 14)];
    for (health, by_crowbar, by_pistol) in expected {
        assert_eq!(blows("weapon_crowbar", health), by_crowbar, "{health}");
        assert_eq!(blows("weapon_pistol", health), by_pistol, "{health}");
    }
}

#[test]
fn the_crowbar_reaches_as_far_as_it_is_long() {
    let swing = |x: f64| {
        let mut play = play(Vec::new(), &plank(x), &[PLANK], &[(1, 500.0)]);
        hold(&mut play, "weapon_crowbar");
        let events = attack(&mut play, IDLE, 2.0);
        assert_eq!(count(&events, "Club.Wall"), strikes(&events).len());
        (count(&events, "Club.Swing"), strikes(&events).len())
    };
    // Each half second after a hit, each 0.67 after a miss.
    assert_eq!(swing(40.0), (4, 4));
    assert_eq!(swing(54.0), (4, 4));
    // The box around the end of the crowbar reaches 8 farther than its middle.
    assert_eq!(swing(63.0), (4, 4));
    assert_eq!(swing(65.0), (3, 0));
}

/// The player stands on a grate at the bottom of a shaft, 64 by 40, and can only get on down through it.
#[test]
fn the_crowbar_breaks_what_the_player_stands_on() {
    let shaft = vec![
        [[-60.0, -60.0, 100.0], [-32.0, 60.0, 182.0]],
        [[32.0, -60.0, 100.0], [60.0, 60.0, 182.0]],
        [[-32.0, -60.0, 100.0], [32.0, -20.0, 182.0]],
        [[-32.0, 20.0, 100.0], [32.0, 60.0, 182.0]],
    ];
    let grate = vec![[[-32.0, -20.0, 99.0], [32.0, 20.0, 100.0]]];
    // As near as that the blow would reach it, were the grate not there.
    let below = vec![[[-32.0, -20.0, 90.0], [32.0, 20.0, 94.0]]];
    const BELOW: Pairs = &[
        ("classname", "func_breakable"),
        ("model", "*2"),
        ("OnBreak", "a,Below,,0,-1"),
    ];
    let models = [grate, below];
    for (crouch, yaw, pitch) in [false, true]
        .into_iter()
        .flat_map(|crouch| [0.0, 90.0, 180.0, 270.0].map(|yaw| (crouch, yaw)))
        .flat_map(|(crouch, yaw)| [75.0, 89.0].map(|pitch| (crouch, yaw, pitch)))
    {
        let mut play = play(
            shaft.clone(),
            &models,
            &[PLANK, BELOW],
            &[(1, 1.0), (2, 1.0)],
        );
        let top = DVec3::Z * 100.1;
        play.player.teleport(top, DVec3::ZERO, &play.game.world);
        hold(&mut play, "weapon_crowbar");
        let controls = Controls {
            crouch,
            ..look(pitch, yaw, 0.0)
        };
        play.run(controls, 1.0);
        assert!(play.player.feet().z > 99.0);
        press(&mut play, controls, 0.5);
        let what = format!("{crouch} {yaw} {pitch}");
        assert_eq!(play.count("a.broken()"), 1, "{what}");
        assert_eq!(play.count("a.below()"), 0, "{what}");
        assert!(play.player.feet().z < 95.0, "{what}");
    }
}

#[test]
fn a_blow_reaches_no_farther_ahead_when_one_looks_down() {
    // The box around the end would reach a wall at 64, and nothing behind that.
    for pitch in [0.0, 15.0, 30.0, 45.0, 60.0] {
        let wall = vec![vec![[[64.5, -50.0, -60.0], [70.0, 50.0, 100.0]]]];
        let mut play = play(Vec::new(), &wall, &[PLANK], &[(1, 500.0)]);
        hold(&mut play, "weapon_crowbar");
        let events = press(&mut play, look(pitch, 0.0, 0.0), 0.5);
        let own = strikes(&events);
        assert!(own.iter().all(|strike| strike.thing.is_none()), "{pitch}");
    }
}

#[test]
fn a_ceiling_over_the_head_takes_no_blow() {
    let low = vec![[[-50.0, -50.0, 72.0], [50.0, 50.0, 80.0]]];
    let mut play = play(low, &plank(60.0), &[PLANK], &[(1, 500.0)]);
    hold(&mut play, "weapon_crowbar");
    // Only the box gets to the plank.
    let events = press(&mut play, IDLE, 0.5);
    let things = strikes(&events)
        .into_iter()
        .map(|strike| strike.thing.is_some());
    assert_eq!(things.collect::<Vec<_>>(), [true]);
}

#[test]
fn a_grate_stops_a_blow_and_no_bullet_and_a_barrier_for_the_player_stops_neither() {
    const GRATE: u32 = 0x8;
    const PLAYERCLIP: u32 = 0x10000;
    let meets = |contents: u32, class: &str| {
        let wall = vec![[[30.0, -50.0, 0.0], [32.0, 50.0, 100.0]]];
        let mut play = unarmed(wall, &plank(40.0), &[PLANK], &[(1, 500.0)], |map| {
            // The first one is the lid over everything.
            map.brushes[1].contents = contents;
        });
        play.game.kit.weapons = [(class.to_owned(), 18)].into();
        hold(&mut play, class);
        let own = strikes(&press(&mut play, IDLE, 0.5))[0];
        (own.place.x.round(), own.thing.is_some())
    };
    assert_eq!(meets(GRATE, "weapon_crowbar"), (30.0, false));
    assert_eq!(meets(GRATE, "weapon_pistol"), (40.0, true));
    assert_eq!(meets(PLAYERCLIP, "weapon_crowbar"), (40.0, true));
    assert_eq!(meets(PLAYERCLIP, "weapon_pistol"), (40.0, true));
}

#[test]
fn the_use_key_breaks_nothing_any_more() {
    let mut play = play(Vec::new(), &plank(30.0), &[PLANK], &[(1, 5.0)]);
    play.press(0.0, 0.0).wait(0.2);
    assert_eq!(play.count("a.broken()"), 0);
}

#[test]
fn signals_change_health_and_some_things_only_listen_to_them() {
    let auto: Pairs = &[
        ("classname", "logic_auto"),
        ("OnMapSpawn", "plank,SetHealth,8,0,-1"),
        ("OnMapSpawn", "other,Break,,0.5,-1"),
    ];
    let first: Pairs = &[
        ("classname", "prop_physics"),
        MODEL,
        ("targetname", "plank"),
        ("OnBreak", "a,Broken,,0,-1"),
    ];
    let second: Pairs = &[
        ("classname", "func_breakable"),
        ("model", "*2"),
        ("targetname", "other"),
        ("health", "1"),
        ("spawnflags", "1"),
        ("OnBreak", "b,Broken,,0,-1"),
    ];
    let models = [plank(30.0), plank(300.0)].concat();
    let entities = [first, second, auto];
    let mut play = play(Vec::new(), &models, &entities, &[(1, 100.0), (2, 1.0)]);
    let second = play.game.find("other")[0];
    let blow = Blow {
        amount: 50.0,
        kind: harm::CLUB,
        from: None,
        at: None,
        by: PLAYER,
    };
    assert!(!play.game.hurt(second, blow));
    play.wait(0.2);
    hold(&mut play, "weapon_crowbar");
    assert_eq!(play.count("b.broken()"), 1);
    press(&mut play, IDLE, 0.2);
    assert_eq!(play.count("a.broken()"), 1);
}

/// Scenario "Стрельба по стене".
#[test]
fn a_shot_takes_a_round_and_meets_the_first_thing_on_its_way() {
    let wall: Boxes = vec![[[2000.0, -500.0, 0.0], [2016.0, 500.0, 500.0]]];
    let mut play = play(wall, &plank(1000.0), &[PLANK], &[(1, 1.0)]);
    hold(&mut play, "weapon_pistol");
    let events = press(&mut play, IDLE, 1.0);
    let [strike] = strikes(&events)[..] else {
        panic!("{events:?}");
    };
    assert!(matches!(strike.thing, Some((_, 1))));
    assert_near(strike.place.x, 1000.0, 0.1);
    assert_near(strike.normal.x, -1.0, 1e-6);
    // Never farther from the aim than one degree.
    let aside = strike.place - play.player.eyes().with_x(1000.0);
    assert!(aside.length() < 1000.0 * 1_f64.to_radians().tan() + 0.2);
    assert_eq!(count(&events, "Gun.Shot"), 1);
    assert_eq!(play.game.weapon().unwrap().1, Some(17));
    // The plank is gone.
    let events = press(&mut play, IDLE, 1.0);
    let [strike] = strikes(&events)[..] else {
        panic!("{events:?}");
    };
    assert_eq!(strike.thing, None);
    assert_near(strike.place.x, 2000.0, 0.1);
}

#[test]
fn a_bullet_goes_through_the_surface_of_water() {
    let mut play = unarmed(Vec::new(), &[], &[], &[], |map| pools::flood(map, 40.0));
    play.game.kit.weapons = [("weapon_pistol".to_owned(), 18)].into();
    hold(&mut play, "weapon_pistol");
    let down = look(45.0, 0.0, 0.0);
    play.run(down, 0.5);
    let events = press(&mut play, down, 0.5);
    let splashes = events.iter().filter_map(|event| match event {
        Event::Splashed(splash) => Some(*splash),
        _ => None,
    });
    let splashes: Vec<_> = splashes.collect();
    let [splash] = splashes[..] else {
        panic!("{events:?}");
    };
    assert!(splash.is_bullet && !splash.is_slime);
    assert_near(splash.place.z, 40.0, 0.01);
    assert_near(splash.place.x, play.player.eyes().z - 40.0, 2.0);
    // The floor is struck too, and what flies up there flies back to the player.
    let back = strikes(&events)[0].back();
    let eyes = play.player.eyes() - back.translation;
    assert_near((back.matrix3.x_axis - eyes.normalize()).length(), 0.0, 0.01);
}

/// Through the glasses of the suit nobody shoots.
#[test]
fn glasses_put_the_hands_down() {
    let mut play = play(Vec::new(), &[], &[], &[]);
    hold(&mut play, "weapon_pistol");
    let mut shots = |zooms: bool| {
        let mut shots = 0;
        for _ in 0..100 {
            play.game.wants.zooms = zooms;
            shots += count(&attack(&mut play, IDLE, 0.01), "Gun.Shot");
        }
        shots
    };
    assert!(shots(false) > 0);
    // The key comes one step before the glasses.
    assert!(shots(true) <= 1);
    assert_eq!(shots(true), 0);
    assert!(shots(false) > 0);
}

/// In the test map there is a grate at x = 200, a pane at x = 260 and an invisible barrier for the
/// player at x = 320.
#[test]
fn bullets_pass_grates_and_barriers_that_stop_the_player() {
    let mut map = Map::read(&headwater_test_game::map().encode()).unwrap();
    // Their files are not read here.
    map.static_props = Default::default();
    let mut play = Play::with_map(map, [230.0, 250.0, 0.0], |_| Vec::new(), true);
    play.game.arms = arsenal(&[]);
    play.game.kit.weapons = [("weapon_pistol".to_owned(), 18)].into();
    hold(&mut play, "weapon_pistol");
    let mut hit = |x: f64, yaw: f32| {
        let feet = DVec3::new(x, 250.0, 0.1);
        play.player.teleport(feet, DVec3::ZERO, &play.game.world);
        let events = press(&mut play, look(0.0, yaw, 0.0), 1.0);
        strikes(&events)[0].place.x
    };
    assert_near(hit(230.0, 180.0), 0.0, 0.1);
    assert_near(hit(230.0, 0.0), 260.0, 0.1);
    assert_near(hit(300.0, 0.0), 512.0, 0.1);
}

#[test]
fn quick_shots_miss_more_and_the_same_keys_give_the_same_shots() {
    let wall = || -> Boxes { vec![[[1000.0, -900.0, 0.0], [1016.0, 900.0, 900.0]]] };
    let shoot = |pause: f64| {
        let mut play = play(wall(), &[], &[], &[]);
        hold(&mut play, "weapon_pistol");
        let up = look(-10.0, 0.0, 0.0);
        let events = (0..12).flat_map(|_| press(&mut play, up, pause));
        let places: Vec<_> = strikes(&events.collect::<Vec<_>>())
            .iter()
            .map(|strike| strike.place)
            .collect();
        assert_eq!(places.len(), 12);
        let aim = play.player.eyes() + DVec3::new(1000.0, 0.0, 1000.0 * 10_f64.to_radians().tan());
        let widest = places
            .iter()
            .map(|place| place.distance(aim))
            .fold(0.0, f64::max);
        (places, widest)
    };
    let (calm, narrow) = shoot(0.6);
    let (quick, wide) = shoot(0.13);
    assert!(narrow < 19.0, "{narrow}");
    assert!(wide > 25.0 && wide < 95.0, "{wide}");
    assert_eq!(shoot(0.6).0, calm);
    assert_eq!(shoot(0.13).0, quick);
}

/// Scenario "Пустая обойма".
#[test]
fn an_empty_magazine_clicks_and_is_filled() {
    let mut play = play(Vec::new(), &[], &[], &[]);
    hold(&mut play, "weapon_pistol");
    let mut shots = 0;
    for _ in 0..18 {
        shots += count(&press(&mut play, IDLE, 0.2), "Gun.Shot");
    }
    assert_eq!((shots, play.game.weapon().unwrap().1), (18, Some(0)));
    let events = press(&mut play, IDLE, 0.5);
    let heard = ["Gun.Shot", "Gun.Click", "Gun.Reload"].map(|sound| count(&events, sound));
    assert_eq!(heard, [0, 1, 1]);
    // It does not shoot meanwhile.
    assert_eq!(count(&press(&mut play, IDLE, 0.2), "Gun.Shot"), 0);
    play.wait(2.0);
    assert_eq!(play.game.weapon().unwrap().1, Some(18));
    assert_eq!(play.game.kit.ammo("pistol"), 12);
    // The key held down shoots by itself, but more slowly.
    let events = attack(&mut play, IDLE, 2.0);
    assert_eq!(count(&events, "Gun.Shot"), 5);
    // Not enough for a whole one.
    for _ in 0..13 {
        press(&mut play, IDLE, 0.2);
    }
    press(&mut play, IDLE, 3.0);
    assert_eq!(play.game.weapon().unwrap().1, Some(12));
    assert_eq!(play.game.kit.ammo("pistol"), 0);
    // Nothing is left to be taken.
    for _ in 0..12 {
        press(&mut play, IDLE, 0.2);
    }
    let events = press(&mut play, IDLE, 1.0);
    let heard = ["Gun.Click", "Gun.Reload"].map(|sound| count(&events, sound));
    assert_eq!(heard, [1, 0]);
}

/// Scenario "Смена".
#[test]
fn changing_the_weapon_ends_a_reload_without_a_loss() {
    let mut play = play(Vec::new(), &[], &[], &[]);
    hold(&mut play, "weapon_pistol");
    press(&mut play, IDLE, 0.5);
    play.game.wants.reload = true;
    play.wait(0.5);
    // Key 1 opens the list, and the attack key takes what it shows without a blow.
    play.game.wants.slot = Some(0);
    play.wait(0.2);
    assert_eq!(play.game.choice().unwrap().weapon, 0);
    assert_eq!(play.game.weapon().unwrap().0.class, "weapon_pistol");
    // Not even if it is held on.
    let events = attack(&mut play, IDLE, 2.0);
    assert_eq!(count(&events, "Player.WeaponSelected"), 1);
    assert_eq!(count(&events, "Club.Swing"), 0);
    assert_eq!(play.game.weapon().unwrap().0.class, "weapon_crowbar");
    let kit = &play.game.kit;
    assert_eq!((kit.weapons["weapon_pistol"], kit.ammo("pistol")), (17, 30));
}

#[test]
fn wheel_and_keys_lead_through_the_weapons_and_the_list_closes_by_itself() {
    let mut play = play(Vec::new(), &[], &[], &[]);
    hold(&mut play, "weapon_crowbar");
    let mut turn = |wants: Wants, wait: f64| {
        play.game.wants = wants;
        play.wait(wait);
        play.game.choice().map(|choice| choice.weapon)
    };
    let scroll = |scroll| Wants {
        scroll,
        ..Wants::default()
    };
    let slot = |slot| Wants {
        slot: Some(slot),
        ..Wants::default()
    };
    assert_eq!(turn(scroll(1), 0.1), Some(1));
    assert_eq!(turn(scroll(1), 0.1), Some(0));
    assert_eq!(turn(scroll(-1), 0.1), Some(1));
    // Nothing is in this column.
    assert_eq!(turn(slot(4), 0.1), Some(1));
    assert_eq!(turn(slot(1), 2.9), Some(1));
    assert_eq!(turn(Wants::default(), 0.2), None);
    assert_eq!(play.game.weapon().unwrap().0.class, "weapon_crowbar");
}

const CHARGER: Pairs = &[
    ("classname", "item_healthcharger"),
    MODEL,
    ("OutRemainingHealth", "a,Rest,,0,-1"),
];

#[test]
fn a_charger_gives_as_long_as_the_key_is_held_and_has_an_end() {
    let mut play = play(Vec::new(), &plank(40.0), &[CHARGER], &[]);
    play.game.kit.health = 10.0;
    let hold = |play: &mut Play, seconds: f64| {
        (0..(seconds * 100.0) as usize).for_each(|_| play.step(IDLE, true));
        play.wait(0.05);
        play.game.kit.health
    };
    assert_near(hold(&mut play, 2.0), 50.0, 1.0);
    play.wait(1.0);
    assert_near(play.game.kit.health, 50.0, 1.0);
    // 50 are in it.
    assert_near(hold(&mut play, 6.0), 60.0, 1e-9);
    assert_eq!(play.count("a.rest(0)"), 1);

    let suit: Pairs = &[("classname", "item_suitcharger"), MODEL];
    let mut play = self::play(Vec::new(), &plank(40.0), &[suit], &[]);
    // As the file says, and not as usual.
    hold(&mut play, 6.0);
    assert_near(play.game.kit.armor, 30.0, 1e-9);
}

fn crate_with(class: &'static str, count: &'static str) -> Pairs {
    vec![
        ("classname", "item_item_crate"),
        MODEL,
        ("ItemClass", class),
        ("ItemCount", count),
        ("OnCacheInteraction", "a,Found,,0,-1"),
    ]
    .leak()
}

#[test]
fn a_crate_leaves_what_is_in_it() {
    let boxes = [vec![[[40.0, -16.0, 0.0], [72.0, 16.0, 32.0]]]];
    let open = |class, count, ready: fn(&mut Play)| {
        let mut play = play(
            Vec::new(),
            &boxes,
            &[crate_with(class, count)],
            &[(1, 20.0)],
        );
        ready(&mut play);
        hold(&mut play, "weapon_crowbar");
        press(&mut play, look(50.0, 0.0, 0.0), 0.3);
        assert_eq!(play.count("a.found()"), 1);
        let kinds = [
            "item_healthkit",
            "item_healthvial",
            "item_battery",
            "item_ammo_pistol",
        ];
        kinds.map(|class| lying(&play, class))
    };
    assert_eq!(open("item_healthkit", "2", |_| {}), [2, 0, 0, 0]);
    // Whatever is needed most. The first one has to give something, and the second one sees that.
    const SUPPLY: &str = "item_dynamic_resupply";
    let full = |play: &mut Play| {
        play.game.kit.armor = 100.0;
        play.game.kit.ammo = [("pistol".to_owned(), 150), ("grenade".to_owned(), 5)].into();
    };
    assert_eq!(open(SUPPLY, "2", full), [0, 1, 0, 0]);
    let wounded = |play: &mut Play| {
        play.game.kit.health = 50.0;
        play.game.kit.armor = 100.0;
    };
    assert_eq!(open(SUPPLY, "1", wounded), [1, 0, 0, 0]);
    assert_eq!(open(SUPPLY, "3", wounded), [2, 0, 0, 1]);
    let scratched = |play: &mut Play| {
        play.game.kit.health = 95.0;
        play.game.kit.armor = 100.0;
        play.game.kit.ammo = [("pistol".to_owned(), 150), ("grenade".to_owned(), 5)].into();
    };
    assert_eq!(open(SUPPLY, "2", scratched), [0, 1, 0, 0]);
}

/// Crates are loose, and so is what they leave.
#[test]
fn a_crate_that_has_fallen_opens_where_it_lies() {
    let boxes = [
        vec![[[-16.0, -16.0, 0.0], [16.0, 16.0, 32.0]]],
        vec![[[-3.0, -3.0, 0.0], [3.0, 3.0, 5.0]]],
    ];
    let mut entity = crate_with("item_battery", "1").to_vec();
    entity.push(("origin", "56 0 60"));
    let battery: Pairs = &[
        ("classname", "item_battery"),
        ("model", "*2"),
        ("origin", "40 30 40"),
    ];
    let mut play = play(Vec::new(), &boxes, &[entity.leak(), battery], &[(1, 20.0)]);
    let height = |play: &Play, class: &str| {
        let id = play.game.find(class)[0];
        play.game.whereabouts(id).unwrap().bounds[0].z
    };
    assert_near(height(&play, "item_item_crate"), 0.0, 0.3);
    let lies = play.game.find("item_item_crate")[0];
    let [min, max] = play.game.whereabouts(lies).unwrap().bounds;
    // Full, the player leaves the battery alone, goes through it and can lift it.
    play.game.kit.armor = 100.0;
    assert_near(height(&play, "item_battery"), 0.0, 0.3);
    hold(&mut play, "weapon_crowbar");
    press(&mut play, look(50.0, 0.0, 0.0), 0.3);
    assert!(play.game.find("item_item_crate").is_empty());
    assert_eq!(lying(&play, "item_battery"), 2);
    let made = *play.game.find("item_battery").last().unwrap();
    let place = play.game.whereabouts(made).unwrap().bounds[0];
    assert_near(place.distance(min.midpoint(max)), 0.0, 0.1);
    let way = dvec3(40.0, 30.0, 2.5) - play.player.eyes();
    let [pitch, yaw] = [(-way.z).atan2(way.truncate().length()), way.y.atan2(way.x)]
        .map(|angle| angle.to_degrees() as f32);
    play.press(pitch, yaw);
    assert!(play.game.is_holding());
}

/// One button does both: full hands throw, and only the next press strikes.
#[test]
fn full_hands_throw_and_empty_ones_strike() {
    let cube = vec![[[-8.0; 3], [8.0; 3]]];
    let thing: Pairs = &[
        ("classname", "func_physbox"),
        MODEL,
        ("origin", "50 0 8"),
        ("massscale", "0.02"),
    ];
    let mut play = play(Vec::new(), &[cube], &[thing], &[]);
    hold(&mut play, "weapon_crowbar");
    play.press(46.0, 0.0);
    assert!(play.game.is_holding());
    play.wait(0.5);
    let events = attack(&mut play, IDLE, 1.5);
    assert!(!play.game.is_holding());
    assert_eq!(count(&events, "Club.Swing"), 0);
    assert!(play.seen(1)[0].origin.x > 150.0);
    play.wait(0.1);
    assert_eq!(count(&attack(&mut play, IDLE, 0.1), "Club.Swing"), 1);
}

#[test]
fn the_dead_hold_nothing() {
    let thing: Pairs = &[
        ("classname", "func_physbox"),
        MODEL,
        ("origin", "50 0 8"),
        ("massscale", "0.02"),
    ];
    let mut play = play(Vec::new(), &[vec![[[-8.0; 3], [8.0; 3]]]], &[thing], &[]);
    play.press(46.0, 0.0);
    assert!(play.game.is_holding());
    let blow = Blow {
        amount: 1000.0,
        kind: harm::BLAST,
        from: None,
        at: None,
        by: PLAYER,
    };
    play.game.hurt(PLAYER, blow);
    assert!(play.game.is_dead() && !play.game.is_holding());
}

/// What supplies have turned into: health kit, bottle, battery, and rounds for the pistol, the .357 and the shotgun.
fn given(play: &Play) -> [usize; 6] {
    let kinds = [
        "item_healthkit",
        "item_healthvial",
        "item_battery",
        "item_ammo_pistol",
        "item_ammo_357",
        "item_box_buckshot",
    ];
    kinds.map(|class| lying(play, class))
}

const RESUPPLY: (&str, &str) = ("classname", "item_dynamic_resupply");

/// The shares of the master on `d1_trainstation_01a` (`docs/behaviour/weapons.md`, 3.4).
#[test]
fn a_supply_is_what_the_player_lacks_most() {
    let give = |health: f64, armor: f64, rounds: u32| {
        const MASTER: Pairs = &[
            RESUPPLY,
            ("spawnflags", "2"),
            ("DesiredHealth", "0.85"),
            ("DesiredArmor", "0.4"),
            ("DesiredAmmoPistol", "0.7"),
        ];
        const OTHER: Pairs = &[
            RESUPPLY,
            ("spawnflags", "1"),
            ("origin", "500 0 20"),
            ("DesiredHealth", "0"),
        ];
        let mut play = play(Vec::new(), &[], &[OTHER, MASTER], &[]);
        (play.game.kit.health, play.game.kit.armor) = (health, armor);
        play.game.kit.ammo.insert("pistol".to_owned(), rounds);
        play.wait(0.5);
        assert!((1..3).contains(&lying(&play, "item_dynamic_resupply")));
        given(&play)
    };
    assert_eq!(give(100.0, 40.0, 150), [0; 6]);
    assert_eq!(give(50.0, 40.0, 150), [1, 0, 0, 0, 0, 0]);
    assert_eq!(give(80.0, 40.0, 150), [0, 1, 0, 0, 0, 0]);
    assert_eq!(give(85.0, 40.0, 0), [0, 0, 0, 1, 0, 0]);
    assert_eq!(give(100.0, 0.0, 100), [0, 0, 1, 0, 0, 0]);
}

/// Each sees what those before it have given, and none gives rounds for a weapon that the player does not have.
#[test]
fn many_supplies_give_different_things() {
    const ONE: Pairs = &[
        RESUPPLY,
        ("origin", "500 0 20"),
        ("DesiredHealth", "0.9"),
        ("DesiredArmor", "0.1"),
        ("DesiredAmmoPistol", "0.2"),
        ("DesiredAmmo357", "1"),
        ("DesiredAmmoBuckshot", "1"),
    ];
    let mut play = play(Vec::new(), &[], &[ONE; 8], &[]);
    play.game.kit.health = 50.0;
    play.game.kit.ammo.clear();
    play.wait(0.1);
    // 50 + 25 + 25, a battery of 15 and 40 rounds of 150.
    assert_eq!(given(&play), [2, 0, 1, 2, 0, 0]);
    // What still waits has rounds as soon as there is a weapon for them, but not where the player looks.
    play.game.kit.weapons.insert("weapon_357".to_owned(), 0);
    play.wait(1.5);
    assert_eq!(given(&play)[4], 0);
    play.run(look(0.0, 180.0, 0.0), 1.1);
    assert_eq!(given(&play), [2, 0, 1, 2, 2, 0]);
}

#[test]
fn a_supply_waits_until_the_player_is_near() {
    const FAR: Pairs = &[RESUPPLY, ("origin", "2200 0 20"), ("DesiredHealth", "1")];
    let mut play = play(Vec::new(), &[], &[FAR], &[]);
    play.game.kit.health = 50.0;
    play.wait(1.5);
    assert_eq!(given(&play), [0; 6]);
    while given(&play) == [0; 6] {
        play.step(walk(0.0), false);
        assert!(play.game.time(1.0) < 5.0);
    }
    // It comes from afar, not before the eyes.
    assert!(
        play.player.feet().x < 2200.0 - 2048.0 + 10.0,
        "{}",
        play.player.feet()
    );
}

/// Maps call another master on the way, and gifts of a template wait for the weapon that comes with them.
#[test]
fn signals_make_masters_and_gifts() {
    const FIRST: Pairs = &[RESUPPLY, ("spawnflags", "2"), ("DesiredHealth", "1")];
    const SECOND: Pairs = &[
        RESUPPLY,
        ("spawnflags", "2"),
        ("targetname", "second"),
        ("DesiredAmmo357", "1"),
    ];
    const GIFT: Pairs = &[
        RESUPPLY,
        ("spawnflags", "1"),
        ("targetname", "gift"),
        ("origin", "300 0 20"),
    ];
    const TEMPLATE: Pairs = &[
        ("classname", "point_template"),
        ("targetname", "gifts"),
        ("Template01", "gift"),
    ];
    let give = |calls: bool| {
        let mut play = play(Vec::new(), &[], &[FIRST, SECOND, GIFT, TEMPLATE], &[]);
        play.game.kit.health = 50.0;
        play.wait(0.5);
        if calls {
            play.game.signal("second", "BecomeMaster");
        }
        play.game.signal("gifts", "ForceSpawn");
        play.wait(0.1);
        play.game.kit.weapons.insert("weapon_357".to_owned(), 0);
        assert_eq!(given(&play), [0; 6]);
        play.wait(0.2);
        given(&play)
    };
    assert_eq!(give(false), [1, 0, 0, 0, 0, 0]);
    assert_eq!(give(true), [0, 0, 0, 0, 1, 0]);
}

#[test]
fn an_ammunition_crate_fills_one_kind_when_its_lid_is_up() {
    let chest: Pairs = &[
        ("classname", "item_ammo_crate"),
        MODEL,
        ("AmmoType", "0"),
        ("OnUsed", "a,Used,,0,-1"),
    ];
    let mut play = play(Vec::new(), &plank(40.0), &[chest], &[]);
    play.press(0.0, 0.0).wait(0.8);
    assert_eq!(play.game.kit.ammo("pistol"), 30);
    play.wait(0.5);
    assert_eq!(play.game.kit.ammo("pistol"), 150);
    assert_eq!(play.count("a.used()"), 1);
    // The crowbar opens it too.
    hold(&mut play, "weapon_crowbar");
    press(&mut play, IDLE, 0.1);
    assert_eq!(play.count("a.used()"), 2);
}

#[test]
fn people_feel_blows_and_bullets() {
    let person: Pairs = &[
        ("classname", "npc_citizen"),
        ("origin", "40 0 0"),
        ("OnDamaged", "a,Hurt,,0,-1"),
        ("OnDamagedByPlayer", "a,Blamed,,0,-1"),
    ];
    let mut play = play(Vec::new(), &[], &[person], &[]);
    hold(&mut play, "weapon_crowbar");
    let events = press(&mut play, IDLE, 0.2);
    assert_eq!(
        (count(&events, "Club.Flesh"), count(&events, "Club.Wall")),
        (1, 0)
    );
    assert_eq!((play.count("a.hurt()"), play.count("a.blamed()")), (1, 1));
    assert_eq!(play.seen(1).len(), 1);
}

/// Ann walks 300 units and speaks in the scene, which tells when it is over.
fn acting(name: &'static str, models: &[Boxes], feet: [f64; 3]) -> Stage {
    let mut events = vec![
        event("Ann", WALK, 0.2, 1.0, "mark"),
        event("Ann", SPEAK, 0.5, 2.0, "Ann.Hello"),
        event("", SIGNAL, 2.5, 2.5, "1"),
    ];
    events[0].flags = HOLDS;
    Stage {
        name,
        feet,
        models: models.to_vec(),
        scene: scene("scenes\\a.vcd", 4000, &events),
        can_act: true,
        ..Stage::default()
    }
}

/// People feel a blow and never die of it. Whoever plays in a scene goes on with it, or the scene would
/// wait for ever.
#[test]
fn whoever_acts_goes_on_after_a_shot() {
    let run = |shoots: bool| {
        let mut ann = citizen("ann", "0 0 0");
        ann.push(("OnDamagedByPlayer", "log,Blamed,,0,-1"));
        let entities = [
            auto(&["scene,Start,,1,-1"]),
            scene_entity(&[
                ("OnTrigger1", "log,One,,0,-1"),
                ("OnCompletion", "log,Done,,0,-1"),
            ]),
            ann,
            vec![
                ("classname", "info_target"),
                ("targetname", "mark"),
                ("origin", "300 0 0"),
            ],
        ];
        let mut play = acting("", &[], [-300.0, 0.0, 0.0]).play(&entities);
        play.game.arms = arsenal(&[]);
        play.game.kit.weapons = [("weapon_pistol".to_owned(), 18)].into();
        hold(&mut play, "weapon_pistol");
        let mut ways = Vec::new();
        let mut events = Vec::new();
        for _ in 0..450 {
            play.game.wants.attack = shoots;
            play.step(look(2.0, 0.0, 0.0), false);
            ways.push(play.seen(3)[0].origin);
            events.extend(play.game.events().iter().map(|(_, event)| event.clone()));
        }
        let is_cut = |event: &Event| matches!(event, Event::Hushes);
        assert!(!events.iter().any(is_cut));
        let speaks = |event: &&Event| matches!(event, Event::Speaks { .. });
        assert_eq!(events.iter().filter(speaks).count(), 1);
        let times = ["log.one()", "log.done()"].map(|signal| play.heard(signal));
        (play.count("log.blamed()"), ways, times)
    };
    let (none, calm, times) = run(false);
    let (hits, shot, same) = run(true);
    assert_eq!((none, times[1].len()), (0, 1));
    assert!(hits >= 5, "{hits}");
    assert!((calm[449].x - 300.0).abs() < 0.05);
    assert_eq!((calm, times), (shot, same));
}

/// The check at the end of `docs/behaviour/acting.md`, 7.9, on a map with the same signals as
/// `d1_trainstation_06`.
#[test]
fn barney_waits_for_a_look_and_leaves_one_crowbar() {
    let scene_keys = [
        ("OnTrigger1", "scene,Pause,,0,-1"),
        ("OnTrigger1", "sees,Enable,,0,-1"),
        ("OnTrigger1", "shouts,Enable,,0,-1"),
        ("OnTrigger2", "picture,Kill,,0.5,-1"),
        ("OnTrigger2", "spawner_crowbar,ForceSpawn,,0.5,-1"),
        ("OnCompletion", "barney,Kill,,0,-1"),
    ];
    let named = |class, name, origin: &'static str, more: &[_]| -> stage::Pairs {
        let own = [
            ("classname", class),
            ("targetname", name),
            ("origin", origin),
        ];
        [&own[..], more].concat()
    };
    let entities = [
        auto(&[
            "spawner_crowbar,SetParentAttachment,Anim_attachment_RH,0,-1",
            "busy,ForceNPCToActBusy,barney railing,0.5,-1",
        ]),
        scene_entity(&scene_keys),
        citizen("barney", "-300 0 0"),
        named(
            "info_node_hint",
            "railing",
            "-200 0 8",
            &[("hinttype", "12"), ("hintactivity", "sit")],
        ),
        named(
            "ai_goal_actbusy",
            "busy",
            "0 0 0",
            &[
                ("actor", "barney"),
                ("OnNPCStartedBusy", "scene,Start,,0,-1"),
            ],
        ),
        named(
            "ai_script_conditions",
            "sees",
            "0 0 0",
            &[
                ("Actor", "barney"),
                ("StartDisabled", "1"),
                ("PlayerActorLOS", "1"),
                ("PlayerActorFOV", "45"),
                ("PlayerActorFOVTrueCone", "1"),
                ("RequiredTime", ".1"),
                ("OnConditionsSatisfied", "scene,Resume,,0.5,-1"),
                ("OnConditionsSatisfied", "shouts,Kill,,0,-1"),
            ],
        ),
        named(
            "logic_timer",
            "shouts",
            "0 0 0",
            &[
                ("StartDisabled", "1"),
                ("RefireTime", "5"),
                ("OnTimer", "log,Hey,,0,-1"),
            ],
        ),
        named(
            "env_entity_maker",
            "spawner_crowbar",
            "300 300 300",
            &[
                ("parentname", "barney"),
                ("EntityTemplate", "template_crowbar"),
            ],
        ),
        named(
            "point_template",
            "template_crowbar",
            "500 10 40",
            &[("Template01", "crowbar_weapon")],
        ),
        named("weapon_crowbar", "crowbar_weapon", "500 10 40", &[]),
        named(
            "prop_dynamic",
            "picture",
            "0 0 0",
            &[("parentname", "barney")],
        ),
    ];
    let mut stage = acting("", &[], [0.0; 3]);
    let signals = [(1.0, 1), (3.0, 2)];
    stage.scene = headwater_test_game::scenes::scene("scenes\\a.vcd", 6000, &signals, None);
    let mut play = stage.play(&entities);
    play.game.arms = arsenal(&[]);
    // A minute with the back to him.
    play.run(IDLE, 60.0);
    assert!(play.count("log.hey()") >= 10);
    assert_eq!(play.count("spawner_crowbar.forcespawn()"), 0);
    assert_eq!(play.game.find("crowbar_weapon").len(), 0);
    let shouts = play.count("log.hey()");
    play.run(look(0.0, 180.0, 0.0), 6.0);
    // He stands 200 units behind the player, and it falls down there.
    let [crowbar] = play.game.find("weapon_crowbar")[..] else {
        panic!("not one crowbar");
    };
    let place = |play: &Play| {
        let [min, max] = play.game.whereabouts(crowbar).unwrap().bounds;
        min.midpoint(max)
    };
    let there = place(&play);
    assert!(
        there.truncate().distance(glam::dvec2(-200.0, 0.0)) < 20.0,
        "{there}"
    );
    assert!(there.z < 10.0 && play.game.find("picture").is_empty());
    // He goes away, and it lies there until the player takes it.
    play.run(IDLE, 10.0);
    assert!(play.game.find("barney").is_empty() && place(&play) == there);
    assert_eq!(play.count("log.hey()"), shouts);
    play.player.teleport(there, DVec3::ZERO, &play.game.world);
    play.wait(0.2);
    assert!(play.game.kit.weapons.contains_key("weapon_crowbar"));
}

/// The player leaves in the middle of a scene, and another one begins in the next map.
#[test]
fn health_and_weapons_cross_and_scenes_do_not() {
    let entities = [
        auto(&["scene,Start,,0.1,-1"]),
        scene_entity(&[("OnTrigger1", "log,One,,0,-1")]),
        citizen("ann", "0 300 0"),
        vec![
            ("classname", "info_target"),
            ("targetname", "mark"),
            ("origin", "300 300 0"),
        ],
        vec![("classname", "info_landmark"), ("targetname", "between")],
        vec![
            ("classname", "trigger_changelevel"),
            ("model", "*1"),
            ("map", "second"),
            ("landmark", "between"),
        ],
    ];
    let exit = [vec![[[100.0, -50.0, 0.0], [200.0, 50.0, 100.0]]]];
    let mut play = acting("first", &exit, [-50.0, 0.0, 0.0]).play(&entities);
    play.game.arms = arsenal(&[]);
    let kit = &mut play.game.kit;
    (kit.health, kit.has_suit, kit.armor) = (60.0, true, 20.0);
    kit.weapons = [
        ("weapon_crowbar".to_owned(), 0),
        ("weapon_pistol".to_owned(), 11),
    ]
    .into();
    kit.ammo = [("pistol".to_owned(), 30)].into();
    hold(&mut play, "weapon_pistol");
    while play.game.exit.is_none() {
        play.step(walk(0.0), false);
    }
    let kit = play.game.kit.clone();
    assert!(play.seen(3)[0].origin.x > 50.0 && play.count("log.one()") == 0);

    // There nobody leaves, and the scene begins by itself.
    let there = &entities[..5];
    let stage = acting("second", &[], [0.0; 3]);
    play.go_on(stage.map(there)).unwrap();
    play.game.timing = stage.timing(there);
    play.game.arms = arsenal(&[]);
    assert_eq!(play.game.kit, kit);
    assert_eq!(play.seen(3)[0].origin.x, 0.0);
    play.wait(4.5);
    assert_eq!(
        (play.game.kit.clone(), play.game.weapon().unwrap().1),
        (kit, Some(11))
    );
    assert_near(play.heard("log.one()")[0], 2.6, 0.02);
    assert!((play.seen(3)[0].origin.x - 300.0).abs() < 0.05);
}

/// Whatever a damaged map says about these things, and whatever keys are pressed.
#[test]
fn fights_that_make_no_sense_do_no_harm() {
    const CLASSES: [&str; 14] = [
        "item_healthkit",
        "item_battery",
        "item_suit",
        "item_ammo_pistol",
        "item_item_crate",
        "item_item_crate",
        "item_dynamic_resupply",
        "item_healthcharger",
        "item_suitcharger",
        "item_ammo_crate",
        "weapon_pistol",
        "weapon_none",
        "trigger_hurt",
        "func_breakable",
    ];
    const NUMBERS: [&str; 10] = [
        "0",
        "1",
        "-5",
        "3",
        "16384",
        "1e30",
        "nan",
        "",
        "x",
        "99999999999",
    ];
    const KEYS: [&str; 12] = [
        "health",
        "damage",
        "damagecap",
        "damagetype",
        "damagemodel",
        "ItemCount",
        "AmmoType",
        "DesiredHealth",
        "DesiredArmor",
        "DesiredAmmoPistol",
        "spawnflags",
        "propdata",
    ];
    const HELD: [&str; 4] = [
        "item_dynamic_resupply",
        "item_item_crate",
        "weapon_pistol",
        "",
    ];
    const PLACES: [&str; 4] = ["0 0 20", "60 0 0", "-1e6 0 1e6", "0 80 200"];
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut random = move |limit: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 16) as usize % limit
    };
    let (mut hurt, mut struck, mut took) = (0, 0, 0);
    for _ in 0..40 {
        let entities: Vec<Pairs> = (0..25)
            .map(|_| {
                let mut pairs = vec![
                    ("classname", CLASSES[random(CLASSES.len())]),
                    ("origin", PLACES[random(4)]),
                    ("ItemClass", HELD[random(4)]),
                    ("OnBreak", "!self,Break,,0,-1"),
                    ("OnHealthChanged", "!self,SetHealth,5,0,-1"),
                ];
                if random(3) > 0 {
                    pairs.push(("model", ["*1", "*2", "*3"][random(3)]));
                }
                for _ in 0..random(5) {
                    pairs.push((KEYS[random(KEYS.len())], NUMBERS[random(NUMBERS.len())]));
                }
                // For those that got no other ones.
                pairs.extend([("spawnflags", "1"), ("damage", "7")]);
                &*pairs.leak()
            })
            .collect();
        let around = vec![[[-90.0, -90.0, 0.0], [90.0, 90.0, 90.0]]];
        let models = [plank(40.0), plank(-60.0), vec![around]].concat();
        let tough: Vec<_> = (1..26).map(|n| (n, [1.0, 30.0][n % 2])).collect();
        let mut play = play(Vec::new(), &models, &entities, &tough);
        play.game.is_traced = false;
        for step in 0..300 {
            play.game.wants = Wants {
                attack: random(3) == 0,
                attack2: random(5) == 0,
                reload: random(20) == 0,
                slot: (random(30) == 0).then(|| random(8) as u32),
                scroll: random(400) as i32 / 398 * i32::MAX,
                swap: random(40) == 0,
                light: random(10) == 0,
                command: step % 30 == 0,
                zooms: random(100) < 10,
            };
            let yaw = (step / 60 * 90) as f32;
            play.step(
                look(10.0, yaw, f32::from(u8::from(random(2) == 0))),
                random(2) == 0,
            );
            for (_, event) in play.game.events() {
                match event {
                    Event::Hurt(blow) => hurt += usize::from(blow.amount > 0.0),
                    Event::Struck(_) => struck += 1,
                    Event::Took { .. } => took += 1,
                    _ => {}
                }
            }
            let kit = &play.game.kit;
            assert!((0.0..=100.0).contains(&kit.health), "{}", kit.health);
            assert!((0.0..=200.0).contains(&kit.armor), "{}", kit.armor);
            assert!(kit.ammo.values().all(|count| *count <= 225));
            assert!(kit.weapons.values().all(|rounds| *rounds <= 18));
        }
        assert!(play.game.counts()[0] < 2000);
    }
    assert!(
        hurt > 5 && struck > 50 && took > 20,
        "{hurt} {struck} {took}"
    );
}
