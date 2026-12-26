//! The ball of the AR2 and the crossbow. The rules and numbers are those of `docs/behaviour/weapons.md`,
//! sections 4.9 and 4.11.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::DVec3;
use headwater_game::{Event, Wants};
use headwater_movement::Controls;

use common::{Boxes, IDLE, Play, assert_near, look};
use fights::*;

const FIRST: [bool; 2] = [true, false];
const OTHER: [bool; 2] = [false, true];
const NONE: [bool; 2] = [false; 2];
const BALL_OUT: &str = "Ar2.Ball";
const BOUNCES: &str = "NPC_CombineBall.Impact";
const EXPLODES: &str = "NPC_CombineBall.Explosion";
const SCREAMS: &str = "NPC_CombineS.DissolveScream";

fn armed(class: &str, ammo: (&str, u32), walls: Boxes, models: &[Boxes], things: &[Pairs]) -> Play {
    let mut play = play([0.0; 3], walls, models, things);
    let kit = &mut play.game.kit;
    kit.weapons = [("weapon_crowbar", 0), (class, 1)]
        .map(|(name, rounds)| (name.to_owned(), rounds))
        .into();
    kit.ammo = [(ammo.0.to_owned(), ammo.1)].into();
    kit.in_hands = Some(class.to_owned());
    play.wait(1.2);
    play
}

fn hold(play: &mut Play, keys: [bool; 2], controls: Controls, seconds: f64) -> Log {
    let mut log = Vec::new();
    for _ in 0..(seconds * 100.0).round() as usize {
        [play.game.wants.attack, play.game.wants.attack2] = keys;
        log.extend(watch(play, controls, 0.01));
    }
    log
}

/// Shoots the ball and waits until it is out.
fn shoot(play: &mut Play, controls: Controls) -> Log {
    let mut log = hold(play, OTHER, controls, 0.02);
    log.extend(hold(play, NONE, controls, 0.55));
    log
}

fn ball(play: &Play) -> (DVec3, DVec3) {
    let all: Vec<_> = play.game.balls().collect();
    assert_eq!(all.len(), 1, "{all:?}");
    all[0]
}

/// "Шар при запасе 0 щёлкает; два нажатия подряд за время заряда дают один шар". It leaves after 0.53 s
/// whatever the player does meanwhile.
#[test]
fn a_ball_is_charged_first() {
    let mut play = armed("weapon_ar2", ("ar2altfire", 2), Vec::new(), &[], &[]);
    let mut log = hold(&mut play, OTHER, IDLE, 0.02);
    log.extend(hold(&mut play, NONE, IDLE, 0.1));
    log.extend(hold(&mut play, OTHER, IDLE, 0.1));
    // Another weapon is wanted: first the ball, and then that one.
    play.game.wants = Wants {
        slot: Some(0),
        ..Wants::default()
    };
    log.extend(watch(&mut play, IDLE, 0.05));
    log.extend(hold(&mut play, FIRST, IDLE, 0.02));
    assert!(play.game.balls().next().is_none());
    log.extend(hold(&mut play, NONE, IDLE, 1.5));
    let [begins, ends] = ["Ar2.Charge", BALL_OUT].map(|name| sounds(&log, name));
    assert_eq!((begins.len(), ends.len()), (1, 1));
    assert_near(ends[0] - begins[0], 0.53, 0.011);
    assert_eq!(play.game.kit.ammo("ar2altfire"), 1);
    assert_eq!(play.game.weapon().unwrap().0.class, "weapon_crowbar");

    // Whoever holds the key gets the next one when the hands are free again.
    let mut play = armed("weapon_ar2", ("ar2altfire", 3), Vec::new(), &[], &[]);
    let log = hold(&mut play, OTHER, IDLE, 2.0);
    let balls = sounds(&log, BALL_OUT);
    assert_eq!(balls.len(), 2);
    assert_near(balls[1] - balls[0], 0.7 + 0.53, 0.021);

    let mut play = armed("weapon_ar2", ("ar2altfire", 0), Vec::new(), &[], &[]);
    let log = hold(&mut play, OTHER, IDLE, 1.0);
    assert!(!sounds(&log, "Ar2.Click").is_empty());
    assert!(sounds(&log, BALL_OUT).is_empty());
}

/// 800 units a second, level and without a loss at walls, for three seconds.
#[test]
fn a_ball_flies_and_bounces_and_is_over() {
    let wall: Boxes = vec![[[600.0, -900.0, 0.0], [616.0, 900.0, 900.0]]];
    let mut play = armed("weapon_ar2", ("ar2altfire", 1), wall, &[], &[]);
    let mut log = shoot(&mut play, look(0.0, 30.0, 0.0));
    let (from, velocity) = ball(&play);
    assert_near(velocity.length(), 800.0, 1e-3);
    log.extend(watch(&mut play, IDLE, 0.2));
    let (to, _) = ball(&play);
    assert_near(to.distance(from), 160.0, 0.1);
    assert_near(to.z, play.player.eyes().z, 0.01);
    log.extend(watch(&mut play, IDLE, 0.8));
    let (_, after) = ball(&play);
    assert_near(after.x, -velocity.x, 1e-6);
    assert_near(after.y, velocity.y, 1e-6);
    assert_eq!(sounds(&log, BOUNCES).len(), 1);
    log.extend(watch(&mut play, IDLE, 2.2));
    let ends = sounds(&log, EXPLODES);
    assert_near(ends[0] - sounds(&log, BALL_OUT)[0], 3.0, 0.02);
    assert!(play.game.balls().next().is_none());
}

/// Whoever it touches is gone but for the weapon, and it goes on to the next one.
#[test]
fn whoever_a_ball_touches_is_gone() {
    let own = [
        ("additionalequipment", "weapon_smg1"),
        ("angles", "0 180 0"),
        ("OnDeath", "log,Dead,,0,-1"),
    ];
    let things = [
        thing(SOLDIER, "300 0 1", &own),
        thing(ZOMBIE, "500 0 1", &[("OnDeath", "log,Dead,,0,-1")]),
        // Who has no gun is a wall for it.
        thing("npc_citizen", "700 0 1", &[]),
    ];
    let mut play = armed("weapon_ar2", ("ar2altfire", 1), Vec::new(), &[], &things);
    play.game.kit.health = 1000.0;
    let mut log = shoot(&mut play, IDLE);
    log.extend(watch(&mut play, IDLE, 1.2));
    assert_eq!(play.count("log.dead()"), 2);
    assert_eq!(play.game.enemies().count(), 0);
    assert_eq!(play.game.fallen(), [0, 0]);
    assert!(play.game.find("corpse").is_empty());
    assert_eq!(play.game.find("weapon_smg1").len(), 1);
    assert_eq!(sounds(&log, SCREAMS).len(), 1);
    assert_eq!(play.game.find("npc_citizen").len(), 1);
    assert!(ball(&play).1.x < 0.0);
}

/// After a wall it turns to an enemy within 15 degrees of its way, and to nobody else.
#[test]
fn a_ball_seeks_after_a_wall() {
    let wall: Boxes = vec![[[600.0, -900.0, 0.0], [616.0, 900.0, 900.0]]];
    let meets = |place| {
        let zombie = thing(ZOMBIE, place, &[]);
        let mut play = armed(
            "weapon_ar2",
            ("ar2altfire", 1),
            wall.clone(),
            &[],
            &[zombie],
        );
        // It stays there.
        play.game.kit.health = 1000.0;
        shoot(&mut play, IDLE);
        watch(&mut play, IDLE, 1.5);
        play.game.enemies().count() == 0
    };
    assert!(meets("100 80 1"));
    assert!(!meets("300 200 1"));
}

/// The gravity gun catches it, holds it as long as the player wants, and its time begins anew.
#[test]
fn the_gravity_gun_catches_a_ball() {
    let wall: Boxes = vec![[[600.0, -900.0, 0.0], [616.0, 900.0, 900.0]]];
    let mut play = armed("weapon_ar2", ("ar2altfire", 1), wall, &[], &[]);
    play.game
        .kit
        .weapons
        .insert("weapon_physcannon".to_owned(), 0);
    shoot(&mut play, IDLE);
    play.game.wants.swap = true;
    let mut log = hold(&mut play, OTHER, IDLE, 1.3);
    let held = |name: &str, log: &Log| {
        let is_it = |event: &Event| matches!(event, Event::Hums(own) if own == name);
        log.iter().filter(|own| is_it(&own.2)).count()
    };
    assert_eq!(held("NPC_CombineBall.HoldingInPhysCannon", &log), 1);
    log.extend(hold(&mut play, NONE, IDLE, 5.0));
    let (place, _) = ball(&play);
    assert_near(place.distance(play.player.eyes()), 40.0, 0.1);
    assert!(sounds(&log, EXPLODES).is_empty());
    hold(&mut play, FIRST, IDLE, 0.02);
    let (_, velocity) = ball(&play);
    assert!(velocity.x > 1000.0, "{velocity}");
    let log = hold(&mut play, NONE, IDLE, 2.9);
    assert!(sounds(&log, EXPLODES).is_empty());
    let log = hold(&mut play, NONE, IDLE, 0.2);
    assert_eq!(sounds(&log, EXPLODES).len(), 1);
}

/// One bolt after the other, 2.5 seconds apart, straight and fast: a hundred for whoever it meets.
#[test]
fn a_crossbow_shoots_straight() {
    let things = [thing(ZOMBIE, "2900 0 1", &[("OnDeath", "log,Dead,,0,-1")])];
    let mut play = armed("weapon_crossbow", ("xbowbolt", 2), Vec::new(), &[], &things);
    // The first one passes over the head of nobody: it goes where the player looks.
    let zombie = only(&play, ZOMBIE);
    let there = feet(&play, ZOMBIE) + DVec3::Z * 40.0 - play.player.eyes();
    let pitch = -there.z.atan2(there.x).to_degrees() as f32;
    let yaw = there.y.atan2(there.x).to_degrees() as f32;
    let begin = hold(&mut play, FIRST, look(pitch, yaw, 0.0), 0.02);
    let shot = sounds(&begin, "Bow.Shot")[0];
    let mut died = None;
    while died.is_none() {
        play.step(IDLE, false);
        if !play.game.enemies().any(|own| own.0 == zombie) {
            died = Some(play.game.time(1.0));
        }
        assert!(play.game.time(1.0) < shot + 2.0, "it misses");
    }
    assert_near(died.unwrap() - shot, 0.96, 0.03);

    let mut play = armed("weapon_crossbow", ("xbowbolt", 2), Vec::new(), &[], &[]);
    let log = hold(&mut play, FIRST, IDLE, 9.0);
    let shots = sounds(&log, "Bow.Shot");
    assert_eq!(shots.len(), 3);
    let pauses = shots.windows(2).map(|pair| pair[1] - pair[0]);
    pauses.for_each(|pause| assert_near(pause, 2.5, 0.03));
    assert_eq!(sounds(&log, "Bow.Reload").len(), 2);
}

/// Five bolts come with it, one of them in the magazine.
#[test]
fn a_crossbow_that_lies_there_brings_bolts() {
    let bow = [thing("weapon_crossbow", "0 0 20", &[])];
    let mut play = play([0.0; 3], Vec::new(), &[], &bow);
    play.wait(0.5);
    assert_eq!(play.game.kit.weapons.get("weapon_crossbow"), Some(&1));
    assert_eq!(play.game.kit.ammo("xbowbolt"), 4);
}

/// No more than three balls and ten bolts fit into the pockets, one ball and six bolts are in a box.
#[test]
fn there_are_boxes_with_balls_and_bolts() {
    let boxes = |class, count: usize| {
        let mut play = play(
            [0.0; 3],
            Vec::new(),
            &[],
            &vec![thing(class, "0 0 20", &[]); count],
        );
        play.wait(0.5);
        ["ar2altfire", "xbowbolt"].map(|kind| play.game.kit.ammo(kind))
    };
    assert_eq!(boxes("item_ammo_ar2_altfire", 1), [1, 0]);
    assert_eq!(boxes("item_ammo_ar2_altfire", 5), [3, 0]);
    assert_eq!(boxes("item_ammo_crossbow", 1), [0, 6]);
    assert_eq!(boxes("item_ammo_crossbow", 2), [0, 10]);
}

/// It sticks in a wall for twenty seconds, bounces off once at a flat angle, and goes through what breaks.
#[test]
fn a_bolt_sticks_bounces_and_breaks_things() {
    let hits = |log: &Log| sounds(log, "Weapon_Crossbow.BoltHitWorld");
    let wall: Boxes = vec![
        [[600.0, -900.0, 0.0], [616.0, 900.0, 900.0]],
        [[-50.0, 100.0, 0.0], [2000.0, 116.0, 900.0]],
    ];
    let mut play = armed("weapon_crossbow", ("xbowbolt", 0), wall.clone(), &[], &[]);
    let log = hold(&mut play, FIRST, IDLE, 1.0);
    assert_eq!(hits(&log).len(), 1);
    assert_eq!(play.game.find("headwater_bolt").len(), 1);
    play.wait(18.0);
    assert_eq!(play.game.find("headwater_bolt").len(), 1);
    play.wait(2.0);
    assert!(play.game.find("headwater_bolt").is_empty());

    // Ten degrees to the wall beside: from there to the one ahead.
    let mut play = armed("weapon_crossbow", ("xbowbolt", 0), wall, &[], &[]);
    let log = hold(&mut play, FIRST, look(0.0, 10.0, 0.0), 1.0);
    assert_eq!(hits(&log).len(), 1);
    let bolt = play.game.find("headwater_bolt")[0];
    let place = play.game.way_of(bolt, 1.0).unwrap().translation;
    assert_near(place.x, 600.0, 0.2);
    assert_near(
        place.y,
        100.0 - (600.0 * 10.0_f64.to_radians().tan() - 100.0),
        6.0,
    );

    let pane: Boxes = vec![[[200.0, -50.0, 0.0], [204.0, 50.0, 120.0]]];
    let pane_of_map = thing(
        "func_breakable",
        "0 0 0",
        &[
            ("model", "*1"),
            ("health", "20"),
            ("OnBreak", "log,Broken,,0,-1"),
        ],
    );
    let zombie = thing(ZOMBIE, "400 0 1", &[("OnDeath", "log,Dead,,0,-1")]);
    let mut play = armed(
        "weapon_crossbow",
        ("xbowbolt", 0),
        Vec::new(),
        &[pane],
        &[pane_of_map, zombie],
    );
    let there = feet(&play, ZOMBIE) + DVec3::Z * 40.0 - play.player.eyes();
    let yaw = there.y.atan2(there.x).to_degrees() as f32;
    hold(&mut play, FIRST, look(0.0, yaw, 0.0), 0.5);
    assert_eq!(
        (play.count("log.broken()"), play.count("log.dead()")),
        (1, 1)
    );
}

/// The other key looks through the sight, and it, a reload and another weapon end that.
#[test]
fn the_sight_of_the_crossbow_opens_and_closes() {
    let mut play = armed("weapon_crossbow", ("xbowbolt", 3), Vec::new(), &[], &[]);
    let press = |play: &mut Play| {
        hold(play, OTHER, IDLE, 0.05);
        hold(play, NONE, IDLE, 0.15);
        play.game.zoom(1.0).share
    };
    assert_eq!(press(&mut play), 1.0);
    assert!(play.game.in_hands(1.0).is_none());
    // It is stronger than the glasses of the suit, whose key does nothing now.
    play.game.kit.has_suit = true;
    let sight = play.game.zoom(1.0);
    play.game.wants.zooms = true;
    play.step(IDLE, false);
    assert_eq!(play.game.zoom(1.0), sight);
    assert!(!play.game.is_zooming());
    assert_eq!(press(&mut play), 0.0);
    assert!(play.game.in_hands(1.0).is_some());
    press(&mut play);
    hold(&mut play, FIRST, IDLE, 0.02);
    hold(&mut play, NONE, IDLE, 1.0);
    assert_eq!(play.game.zoom(1.0).share, 0.0, "it takes a new bolt");
    hold(&mut play, NONE, IDLE, 2.0);
    press(&mut play);
    play.game.wants.scroll = 1;
    hold(&mut play, NONE, IDLE, 0.05);
    hold(&mut play, FIRST, IDLE, 0.02);
    hold(&mut play, NONE, IDLE, 0.3);
    assert_eq!(play.game.zoom(1.0).share, 0.0);
}

/// The gun lets go of it when the player leaves the map or dies, and then its time runs again.
#[test]
fn no_ball_stays_between_the_claws() {
    // It comes back from there.
    let wall: Boxes = vec![[[600.0, -900.0, 0.0], [616.0, 900.0, 900.0]]];
    let holding = || {
        let mark = thing("info_landmark", "0 0 0", &[("targetname", "mark")]);
        let mut play = armed(
            "weapon_ar2",
            ("ar2altfire", 1),
            wall.clone(),
            &[],
            std::slice::from_ref(&mark),
        );
        let gun = "weapon_physcannon".to_owned();
        play.game.kit.weapons.insert(gun, 0);
        shoot(&mut play, IDLE);
        play.game.wants.swap = true;
        hold(&mut play, OTHER, IDLE, 1.3);
        hold(&mut play, NONE, IDLE, 5.0);
        ball(&play);
        (play, map(Vec::new(), &[], &[mark]))
    };
    let (mut left, mut next) = holding();
    let exit = headwater_game::Exit {
        map: "next".to_owned(),
        landmark: "mark".to_owned(),
    };
    let luggage = left.game.pack(&exit, &mut next).unwrap();
    left.game.leave_behind(&luggage).unwrap();
    let (mut dead, _) = holding();
    let own = headwater_game::PLAYER;
    hit(&mut dead, own, 1000.0, headwater_game::harm::CRUSH);
    for mut play in [left, dead] {
        play.wait(3.5);
        assert_eq!(play.game.balls().count(), 0);
    }
}
