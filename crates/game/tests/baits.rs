//! Bait for antlions, the points that notice it, and the antlions of the player.
//! `docs/behaviour/enemies.md`, 13.5, and `docs/behaviour/weapons.md`, 4.8.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::DVec3;
use headwater_game::{Id, harm};
use headwater_movement::Controls;
use headwater_world::items::BAIT as THROWN;

use common::{Boxes, IDLE, Play, assert_near, look, walk};
use fights::*;

const LION: &str = "npc_antlion";
const BAIT: &str = "weapon_bugbait";
const FIRST: [bool; 2] = [true, false];
const SECOND: [bool; 2] = [false, true];
const NONE: [bool; 2] = [false; 2];

/// The player has bait in the hand. The sand is the first piece after the ground.
fn armed(walls: Boxes, entities: &[Pairs]) -> Play {
    let sand = [[-1900.0, -1900.0, -8.0], [1900.0, 1900.0, 1.0]];
    let walls = [vec![sand], walls].concat();
    let mut play = play_changed([0.0, 0.0, 1.0], map(walls, &[], entities), |solids| {
        solids.sand.insert(1);
    });
    play.game.kit.weapons.insert(BAIT.to_owned(), 0);
    play.game.kit.in_hands = Some(BAIT.to_owned());
    play.wait(1.2);
    assert_eq!(play.game.weapon().unwrap().0.class, BAIT);
    play
}

fn friends() -> Pairs {
    let own = [
        ("globalstate", "antlion_allied"),
        ("initialstate", "1"),
        ("spawnflags", "1"),
    ];
    thing("env_global", "0 0 0", &own)
}

fn hold(play: &mut Play, controls: Controls, keys: [bool; 2], seconds: f64) -> Log {
    let mut log = Vec::new();
    for _ in 0..(seconds * 100.0).round() as usize {
        [play.game.wants.attack, play.game.wants.attack2] = keys;
        play.game.kit.health = 100.0;
        log.extend(watch(play, controls, 0.01));
    }
    log
}

fn throw(play: &mut Play, controls: Controls) -> Log {
    let mut log = hold(play, controls, FIRST, 0.3);
    log.extend(hold(play, controls, NONE, 0.6));
    log
}

fn place(play: &Play, id: Id) -> DVec3 {
    let [min, max] = play.game.whereabouts(id).unwrap().bounds;
    min.midpoint(max).with_z(min.z)
}

fn lure(
    origin: &'static str,
    radius: &'static str,
    more: &[(&'static str, &'static str)],
) -> Pairs {
    let own = [("radius", radius), ("Enabled", "1")];
    thing("point_bugbait", origin, &[more, &own].concat())
}

/// It flies like a grenade, splashes where it falls, and there is always more of it.
#[test]
fn bait_flies_and_splashes() {
    let mut play = armed(Vec::new(), &[]);
    let log = hold(&mut play, IDLE, FIRST, 1.0);
    assert!(play.game.find(THROWN).is_empty() && log.is_empty());
    hold(&mut play, IDLE, NONE, 0.2);
    assert_eq!(play.game.find(THROWN).len(), 1);
    let log = hold(&mut play, IDLE, NONE, 2.0);
    let splash = "GrenadeBugBait.Splat";
    assert_eq!(sounds(&log, splash).len(), 1);
    hold(&mut play, IDLE, NONE, 2.0);
    assert!(play.game.find(THROWN).is_empty());
    for _ in 0..3 {
        let mut log = throw(&mut play, IDLE);
        log.extend(hold(&mut play, IDLE, NONE, 1.5));
        assert_eq!(sounds(&log, splash).len(), 1);
    }
    let log = hold(&mut play, IDLE, SECOND, 2.0);
    // It is pressed only once.
    assert_eq!(sounds(&log, "Weapon_Bugbait.Splat").len(), 1);
}

/// Bits of the points: 2 does not notice what was thrown, 4 not what is squeezed.
#[test]
fn points_tell_the_map_of_bait() {
    let entities = [
        lure(
            "900 0 0",
            "500",
            &[("spawnflags", "4"), ("OnBaited", "log,Pit,,0,-1")],
        ),
        lure(
            "0 0 0",
            "4096",
            &[("spawnflags", "2"), ("OnBaited", "log,Call,,0,-1")],
        ),
        lure(
            "900 0 0",
            "500",
            &[("Enabled", "0"), ("OnBaited", "log,Never,,0,-1")],
        ),
        lure("0 1500 0", "300", &[("OnBaited", "log,Far,,0,-1")]),
    ];
    let mut play = armed(Vec::new(), &entities);
    throw(&mut play, look(-20.0, 0.0, 0.0));
    hold(&mut play, IDLE, NONE, 2.0);
    let counts =
        |play: &Play| ["pit", "call", "never", "far"].map(|n| play.count(&format!("log.{n}()")));
    assert_eq!(counts(&play), [1, 0, 0, 0]);
    hold(&mut play, IDLE, SECOND, 0.8);
    assert_eq!(counts(&play), [1, 1, 0, 0]);
}

/// Friends leave the player alone, run to the bait, and come back when it is squeezed.
#[test]
fn antlions_obey_bait() {
    let lions = [
        thing(LION, "500 600 1", &[("targetname", "a")]),
        thing(LION, "-500 600 1", &[("targetname", "b")]),
        thing(
            LION,
            "-500 -600 1",
            &[("targetname", "deaf"), ("ignorebugbait", "1")],
        ),
    ];
    let mut entities = vec![friends()];
    entities.extend(lions);
    let mut play = armed(Vec::new(), &entities);
    let ids = ["a", "b", "deaf"].map(|name| play.game.find(name)[0]);
    let deaf = place(&play, ids[2]);
    let log = throw(&mut play, IDLE);
    assert!(blows(&log).is_empty());
    hold(&mut play, IDLE, NONE, 0.8);
    let bait = play.game.find(THROWN)[0];
    let there = place(&play, bait);
    assert!((500.0..1200.0).contains(&there.x), "{there}");
    let shown = |play: &Play, id: Id, name: &str| {
        let entity = play.game.whereabouts(id).unwrap().entity;
        play.seen(entity)[0].stance.as_ref().is_some_and(|stance| {
            let mut layers = stance.layers.iter();
            layers.any(|show| show.name == name)
        })
    };
    // They show once that they have arrived, and wait there until they hear something else.
    let mut arrivals = [0; 2];
    let mut before = [false; 2];
    for _ in 0..400 {
        hold(&mut play, IDLE, NONE, 0.1);
        for (number, id) in ids[..2].iter().enumerate() {
            let shows = shown(&play, *id, "distract_arrived");
            arrivals[number] += usize::from(shows && !before[number]);
            before[number] = shows;
        }
    }
    // One that showed it again and again would never look otherwise.
    assert_eq!((arrivals, before), ([1, 1], [false; 2]));
    for id in &ids[..2] {
        let own = place(&play, *id);
        assert!(own.distance(there) < 300.0, "{own}");
    }
    assert!(place(&play, ids[2]).distance(deaf) < 5.0);
    hold(&mut play, IDLE, SECOND, 0.6);
    let log = hold(&mut play, IDLE, NONE, 5.0);
    for id in &ids[..2] {
        let own = place(&play, *id);
        assert!((60.0..400.0).contains(&own.length()), "{own}");
    }
    assert!(blows(&log).is_empty());

    // They go along with the player.
    let mut runs = walk(90.0);
    runs.is_fast = true;
    hold(&mut play, runs, NONE, 4.0);
    hold(&mut play, IDLE, NONE, 3.0);
    let feet = play.player.feet();
    assert!(feet.y > 900.0);
    for id in &ids[..2] {
        let own = place(&play, *id);
        assert!(own.distance(feet) < 400.0, "{own} {feet}");
    }
}

/// "Упала ближе `eludedist` льва", through walls, and 2048 without that key.
#[test]
fn each_antlion_hears_as_far_as_it_feels() {
    let comes = |origin: &'static str, more: &[(&'static str, &'static str)]| {
        let lion = thing(LION, origin, &[&[("targetname", "a")], more].concat());
        let mut play = armed(Vec::new(), &[friends(), lion]);
        let id = play.game.find("a")[0];
        throw(&mut play, IDLE);
        hold(&mut play, IDLE, NONE, 0.8);
        let bait = play.game.find(THROWN)[0];
        let there = place(&play, bait);
        let before = place(&play, id).distance(there);
        hold(&mut play, IDLE, NONE, 2.0);
        (before, place(&play, id).distance(there) < before - 200.0)
    };
    let (far, is_moved) = comes("-600 0 1", &[("eludedist", "2000")]);
    assert!(is_moved && far < 2000.0, "{far}");
    let (far, is_moved) = comes("-600 0 1", &[("eludedist", "900")]);
    assert!(!is_moved && far > 900.0, "{far}");
    let (_, is_moved) = comes("-600 0 1", &[]);
    assert!(is_moved);
}

/// Where a point with bit 1 is, bait does nothing.
#[test]
fn a_point_can_keep_antlions_from_bait() {
    let entities = [
        friends(),
        thing(LION, "500 600 1", &[]),
        lure(
            "0 0 0",
            "4000",
            &[("spawnflags", "1"), ("targetname", "foil")],
        ),
    ];
    let mut play = armed(Vec::new(), &entities);
    let id = only(&play, LION);
    let before = place(&play, id);
    throw(&mut play, IDLE);
    hold(&mut play, IDLE, NONE, 3.0);
    hold(&mut play, IDLE, SECOND, 3.0);
    assert!(place(&play, id).distance(before) < 5.0);
    play.game.signal("foil", "disable");
    throw(&mut play, IDLE);
    hold(&mut play, IDLE, NONE, 3.0);
    assert!(place(&play, id).distance(before) > 100.0);
}

/// They fight whoever is where the bait falls, and leave alone who is far from there and from the player.
#[test]
fn bait_sends_them_to_fight() {
    let entities = [
        friends(),
        thing(LION, "0 500 1", &[]),
        // He fights nobody by himself.
        thing(
            ZOMBIE,
            "850 150 1",
            &[("relationship", "!player D_NU 1 npc_antlion D_NU 1")],
        ),
    ];
    let mut play = armed(Vec::new(), &entities);
    let [lion, zombie] = [LION, ZOMBIE].map(|class| only(&play, class));
    hold(&mut play, IDLE, SECOND, 0.7);
    hold(&mut play, IDLE, NONE, 4.5);
    // It knows of him, but he is too far from the player.
    assert_eq!(play.game.health_left(zombie), Some(60.0));
    assert!(place(&play, lion).length() < 400.0);
    throw(&mut play, IDLE);
    let mut least = f64::MAX;
    for _ in 0..60 {
        hold(&mut play, IDLE, NONE, 0.1);
        least = least.min(play.game.health_left(zombie).unwrap_or(0.0));
    }
    assert!(least < 60.0, "{least}");
}

/// Their maker sends them to the player, at whom there is nobody to fight, and later elsewhere.
#[test]
fn makers_give_them_to_the_player() {
    let maker = [
        ("targetname", "maker"),
        ("TemplateName", "sample"),
        ("spawnflags", "2080"),
        ("spawntarget", "!player"),
        ("spawnradius", "600"),
        ("MaxLiveChildren", "2"),
        ("SpawnFrequency", "1"),
        ("followtarget", "!player"),
        ("fighttarget", "!player"),
    ];
    let sample = [("targetname", "sample"), ("spawnflags", "2564")];
    let entities = [
        friends(),
        thing("npc_antlion_template_maker", "0 0 40", &maker),
        thing(LION, "0 0 100", &sample),
        thing("info_target", "1500 0 1", &[("targetname", "there")]),
    ];
    let mut play = armed(Vec::new(), &entities);
    let log = hold(&mut play, IDLE, NONE, 6.0);
    assert!(blows(&log).is_empty());
    let all = play.game.find(LION);
    assert_eq!(all.len(), 2);
    for id in &all {
        assert!(place(&play, *id).length() < 700.0);
    }
    // Their shells do not stop the bullets of a friend.
    let id = all[0];
    assert!(!hit(&mut play, id, 20.0, harm::BULLET));
    assert_near(play.game.health_left(id).unwrap(), 20.0, 0.01);
    assert!(hit(&mut play, id, 100.0, harm::BULLET));
}

/// A soldier whom it hits can do nothing for a moment.
#[test]
fn bait_stuns_a_soldier() {
    let soldier = [
        ("additionalequipment", "weapon_smg1"),
        ("angles", "0 180 0"),
    ];
    let mut play = armed(Vec::new(), &[thing(SOLDIER, "600 0 1", &soldier)]);
    let mut log = hold(&mut play, IDLE, FIRST, 0.3);
    log.extend(hold(&mut play, IDLE, NONE, 0.8));
    let id = only(&play, SOLDIER);
    let shots = |log: &Log| {
        let is_shot = |event: &headwater_game::Event| format!("{event:?}").contains("NPC_Single");
        log.iter()
            .filter(|(_, own, event)| *own == id && is_shot(event))
            .count()
    };
    let before = place(&play, id);
    let log = hold(&mut play, IDLE, NONE, 3.5);
    assert_eq!(shots(&log), 0);
    assert!(place(&play, id).distance(before) < 1.0);
    let log = hold(&mut play, IDLE, NONE, 6.0);
    assert!(shots(&log) > 0);
}

/// Lying there it is taken like any weapon, but not into the hand.
#[test]
fn bait_is_taken() {
    let mut play = play([0.0; 3], Vec::new(), &[], &[thing(BAIT, "100 0 5", &[])]);
    play.game.kit.weapons.insert("weapon_crowbar".to_owned(), 0);
    play.game.kit.in_hands = Some("weapon_crowbar".to_owned());
    play.wait(1.0);
    assert!(!play.game.kit.weapons.contains_key(BAIT));
    play.run(walk(0.0), 1.0);
    assert!(play.game.kit.weapons.contains_key(BAIT));
    assert_eq!(play.game.weapon().unwrap().0.class, "weapon_crowbar");
}
