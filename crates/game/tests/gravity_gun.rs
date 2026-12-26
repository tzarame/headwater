//! The gravity gun. Rules and numbers: `docs/behaviour/weapons.md`, 4.6, the scenarios those of
//! `openspec/changes/eli-ravenholm/specs/gravity-gun/spec.md`.

mod common;
#[path = "common/fights.rs"]
mod fights;

use std::rc::Rc;

use glam::DVec3;
use headwater_formats::model::Handling;
use headwater_game::Event;
use headwater_movement::{Controls, PLACEHOLDERS};
use headwater_world::toughness::Toughness;

use common::{Boxes, IDLE, Play, assert_near, look, walk};
use fights::*;

const GUN: &str = "weapon_physcannon";
const HUM: &str = "Weapon_PhysCannon.HoldSound";
const BOX: &str = "func_physbox";
/// From the eyes to the nearest side of what it holds.
const AHEAD: f64 = 40.0;

type Keys<'a> = &'a [(&'static str, &'static str)];

fn cube() -> Boxes {
    vec![[[-8.0; 3], [8.0; 3]]]
}

/// A cube that hangs in the air until the gun tears it off.
fn hanging(origin: &'static str, keys: Keys) -> Pairs {
    let own = [
        ("model", "*1"),
        ("spawnflags", "163840"),
        ("OnMotionEnabled", "log,Free,,0,-1"),
        ("OnPhysGunPickup", "log,Taken,,0,-1"),
        ("OnPhysGunDrop", "log,Left,,0,-1"),
    ];
    // The first of two equal keys counts.
    thing(BOX, origin, &[keys, &own].concat())
}

/// The player has the gun in the hands and looks along x.
fn armed(mut play: Play) -> Play {
    play.game.kit.weapons.insert(GUN.to_owned(), 0);
    play.game.kit.in_hands = Some(GUN.to_owned());
    play.wait(1.0);
    assert_eq!(play.game.weapon().unwrap().0.class, GUN);
    play
}

/// The cube is the first entity.
fn with_cube(origin: &'static str, mass: f64, keys: Keys) -> Play {
    let own = hanging(origin, keys);
    armed(weighed(
        [0.0; 3],
        Vec::new(),
        &[(cube(), mass)],
        &[own, relay()],
    ))
}

fn relay() -> Pairs {
    thing("logic_relay", "0 0 0", &[("targetname", "none")])
}

/// Holds one of the keys down for so long: the first one throws, the second one takes.
fn hold(play: &mut Play, keys: [bool; 2], controls: Controls, seconds: f64) -> Log {
    let mut log = Vec::new();
    for _ in 0..(seconds * 100.0).round() as usize {
        [play.game.wants.attack, play.game.wants.attack2] = keys;
        log.extend(watch(play, controls, 0.01));
    }
    log
}
const THROWS: [bool; 2] = [true, false];
const PULLS: [bool; 2] = [false, true];

fn heard(log: &Log) -> Vec<String> {
    let names = log.iter().filter_map(|(_, _, event)| match event {
        Event::Plays(name) => Some(name.clone()),
        Event::Hums(name) => Some(format!("+{name}")),
        Event::Quiet(name) => Some(format!("-{name}")),
        _ => None,
    });
    let is_own = |name: &String| name.contains("Gun.") || name.contains(HUM);
    names.filter(is_own).collect()
}

fn place(play: &Play) -> DVec3 {
    play.seen(1)[0].origin
}

/// How fast the cube is in the next step.
fn velocity(play: &mut Play, controls: Controls) -> DVec3 {
    let from = place(play);
    play.step(controls, false);
    (place(play) - from) / 0.01
}

/// Looks at the cube, or whatever comes first.
fn at_it(play: &Play) -> Controls {
    let way = place(play) - play.player.eyes();
    let pitch = -way.z.atan2(way.truncate().length()).to_degrees();
    look(pitch as f32, way.y.atan2(way.x).to_degrees() as f32, 0.0)
}

/// Where the middle of a cube is when it is held.
fn before_the_eyes(play: &Play, yaw: f64) -> DVec3 {
    let yaw = yaw.to_radians();
    play.player.eyes() + DVec3::new(yaw.cos(), yaw.sin(), 0.0) * (AHEAD + 8.0)
}

/// Scenario "Тяжёлый шкаф", and what lighter things do in the hands.
#[test]
fn it_takes_what_is_light_enough() {
    for mass in [5.0, 250.0] {
        let mut play = with_cube("100 0 60", mass, &[]);
        assert_eq!(heard(&watch(&mut play, IDLE, 0.1)), [""; 0]);
        let log = hold(&mut play, PULLS, IDLE, 0.5);
        assert_eq!(heard(&log), ["Gun.Takes".to_owned(), format!("+{HUM}")]);
        assert_eq!(
            (play.count("log.free()"), play.count("log.taken()")),
            (1, 1)
        );
        assert!(place(&play).distance(before_the_eyes(&play, 0.0)) < 2.0);
        // It comes along when the player turns and walks.
        play.run(look(0.0, 60.0, 1.0), 1.0);
        let missing = place(&play).distance(before_the_eyes(&play, 60.0));
        assert!(missing < 6.0, "{mass} kg: {missing}");
        // The second key again puts it down where it is.
        let log = hold(&mut play, PULLS, IDLE, 0.01);
        assert_eq!(heard(&log)[1..], ["Gun.Drops"]);
        play.wait(1.0);
        assert!(!play.game.is_holding());
        assert_eq!(play.count("log.left()"), 1);
        assert_near(place(&play).z, 8.0, 0.5);
    }
    let mut play = with_cube("100 0 60", 251.0, &[("spawnflags", "0")]);
    let before = place(&play);
    // It refuses once, however long the key is held.
    let eyes = at_it(&play);
    let log = hold(&mut play, PULLS, eyes, 2.0);
    assert_eq!(heard(&log), ["Gun.TooHeavy"]);
    assert!(!play.game.is_holding() && place(&play).distance(before) < 0.1);
}

#[test]
fn it_pulls_from_afar_what_it_sees() {
    let comes = |origin: &'static str, walls: Boxes, mass: f64| {
        let own = hanging(origin, &[]);
        let mut play = armed(weighed([0.0; 3], walls, &[(cube(), mass)], &[own, relay()]));
        let time = (0..400).find(|_| {
            hold(&mut play, PULLS, IDLE, 0.01);
            play.game.is_holding()
        });
        // What it does not reach goes on hanging there.
        assert_eq!(play.count("log.free()"), usize::from(time.is_some()));
        time.map(|steps| f64::from(steps) / 100.0)
    };
    // 240 units until it is near enough with 400 in a second, which it reaches after 0.3 seconds.
    let light = comes("408 0 64", Vec::new(), 20.0).unwrap();
    assert_near(light, 240.0 / 400.0 + 0.15, 0.05);
    let heavy = comes("408 0 64", Vec::new(), 250.0).unwrap();
    assert_near(heavy, 240.0 / 150.0 + 0.15, 0.1);
    assert_eq!(comes("600 0 64", Vec::new(), 20.0), None);
    let wall: Boxes = vec![[[200.0, -50.0, 0.0], [210.0, 50.0, 200.0]]];
    assert_eq!(comes("408 0 64", wall, 20.0), None);
    // Beside the look, but not far.
    assert!(comes("300 14 64", Vec::new(), 20.0).is_some());
    assert_eq!(comes("300 30 64", Vec::new(), 20.0), None);
}

#[test]
fn it_throws_the_faster_the_lighter() {
    for (mass, speed) in [(10.0, 1200.0), (250.0, 600.0), (142.5, 900.0)] {
        let mut play = with_cube("100 0 60", mass, &[]);
        hold(&mut play, PULLS, IDLE, 0.6);
        assert!(play.game.is_holding());
        let log = hold(&mut play, THROWS, IDLE, 0.02);
        assert_eq!(heard(&log), ["Gun.Launch".to_owned(), format!("-{HUM}")]);
        let own = velocity(&mut play, IDLE);
        assert_near(own.x, speed, speed * 0.02);
        assert_eq!(play.count("log.left()"), 1);
        // Nothing is there any more, and only after a pause.
        let log = hold(&mut play, THROWS, IDLE, 0.3);
        assert_eq!(heard(&log), [""; 0]);
        play.wait(0.4);
        assert_eq!(heard(&hold(&mut play, THROWS, IDLE, 0.3)), ["Gun.Nothing"]);
    }
    // The own speed counts too.
    let mut play = with_cube("100 0 60", 10.0, &[]);
    hold(&mut play, PULLS, IDLE, 0.6);
    let mut running = walk(0.0);
    running.is_fast = true;
    play.run(running, 0.5);
    hold(&mut play, THROWS, running, 0.02);
    assert!(velocity(&mut play, running).x > 1200.0 + PLACEHOLDERS.run_speed * 0.8);
}

/// What stands near is pushed away, also if it is too heavy to be taken.
#[test]
fn it_pushes_what_is_near() {
    let pushed = |origin: &'static str, mass: f64| {
        let mut play = with_cube(origin, mass, &[]);
        let log = hold(&mut play, THROWS, IDLE, 0.01);
        let speed = velocity(&mut play, IDLE).x;
        (
            heard(&log).pop().unwrap(),
            speed.round(),
            play.count("log.free()"),
        )
    };
    let (sound, speed, freed) = pushed("150 0 64", 20.0);
    assert_eq!((&sound[..], freed), ("Gun.Launch", 1));
    assert_near(speed, 1200.0, 24.0);
    assert_near(pushed("150 0 64", 500.0).1, 300.0, 6.0);
    let (sound, speed, freed) = pushed("260 0 64", 20.0);
    assert_eq!((&sound[..], speed, freed), ("Gun.Nothing", 0.0, 0));
}

/// In the hands it weighs less, but not any more when it lies on the table again.
#[test]
fn what_it_puts_down_is_as_heavy_as_before() {
    // The cube on it is as high as the eyes.
    let table: Boxes = vec![[[30.0, -50.0, 0.0], [220.0, 50.0, 56.0]]];
    let own = hanging("100 0 66", &[]);
    let models = [(cube(), 250.0)];
    let mut play = armed(weighed([0.0; 3], table, &models, &[own, relay()]));
    hold(&mut play, PULLS, IDLE, 0.6);
    assert!(play.game.is_holding());
    play.wait(0.1);
    hold(&mut play, PULLS, IDLE, 0.01);
    play.wait(1.0);
    assert!(!play.game.is_holding());
    assert_near(place(&play).z, PLACEHOLDERS.standing_eyes, 0.5);
    hold(&mut play, THROWS, IDLE, 0.01);
    assert_near(velocity(&mut play, IDLE).x, 600.0, 30.0);
}

/// What the flags of the map allow: taken by the gun, pushed by it.
#[test]
fn the_map_says_what_moves() {
    let tries = |class: &'static str, flags: &'static str| {
        let play = |keys: [bool; 2]| {
            let mut play = if class == BOX {
                with_cube("100 0 60", 20.0, &[("spawnflags", flags)])
            } else {
                let own = thing(class, "100 0 50", &[("spawnflags", flags)]);
                armed(play([0.0; 3], Vec::new(), &[], &[own]))
            };
            let eyes = look(
                if flags == "8192" || flags == "512" {
                    28.0
                } else {
                    0.0
                },
                0.0,
                0.0,
            );
            let before = place(&play);
            hold(&mut play, keys, eyes, 0.2);
            let is_far = place(&play).distance(before) > 60.0;
            (play.game.is_holding(), is_far)
        };
        (play(PULLS).0, play(THROWS).1)
    };
    assert_eq!(tries(BOX, "32768"), (false, false));
    assert_eq!(tries(BOX, "163840"), (true, true));
    // Hands do not take this one, the gun does.
    assert_eq!(tries(BOX, "8192"), (true, true));
    assert_eq!(tries("prop_physics", "8"), (false, false));
    assert_eq!(tries("prop_physics", "72"), (true, true));
    assert_eq!(tries("prop_physics", "512"), (false, true));
}

/// Scenario "Предмет в стене".
#[test]
fn what_it_holds_stays_before_the_wall() {
    let walls: Boxes = vec![[[200.0, -200.0, 0.0], [220.0, 200.0, 300.0]]];
    let own = hanging("100 0 60", &[]);
    let models = [(cube(), 100.0)];
    let mut play = armed(weighed([0.0; 3], walls, &models, &[own, relay()]));
    hold(&mut play, PULLS, IDLE, 0.6);
    let mut feet = play.player.feet();
    for _ in 0..200 {
        play.run(walk(0.0), 0.01);
        let now = play.player.feet();
        assert!(now.x > feet.x - 1e-6, "pushed back at {now}");
        assert!(place(&play).x < 192.5, "{}", place(&play));
        feet = now;
    }
    assert_near(feet.x, 200.0 - PLACEHOLDERS.width / 2.0, 0.5);
    // Let go, it holds nobody there.
    hold(&mut play, PULLS, IDLE, 0.01);
    play.wait(0.5).run(walk(180.0), 1.0);
    assert!(play.player.feet().x < 100.0);
}

fn handle(play: &mut Play, entity: usize, handling: Handling) {
    let arms = Rc::get_mut(&mut play.game.arms).unwrap();
    arms.handling.insert(entity, handling);
}

/// Scenario "Пила в зомби": it cuts the zombie, flies on and stays in the wall. From there it can be taken
/// again.
#[test]
fn a_saw_goes_through_a_zombie_into_the_wall() {
    let blade: Boxes = vec![[[-20.0, -20.0, -2.0], [20.0, 20.0, 2.0]]];
    let walls: Boxes = vec![[[400.0, -200.0, 0.0], [420.0, 200.0, 300.0]]];
    let flies = |sticks: bool| {
        let own = hanging("110 0 60", &[("targetname", "saw")]);
        let zombie = thing(ZOMBIE, "250 0 1", &[("OnDeath", "log,Dead,,0,-1")]);
        let models = [(blade.clone(), 50.0)];
        let things = [own, zombie];
        let mut play = armed(weighed([0.0; 3], walls.clone(), &models, &things));
        let handling = Handling {
            spins: true,
            sticks,
            ..Handling::default()
        };
        handle(&mut play, 1, handling);
        hold(&mut play, PULLS, IDLE, 0.6);
        let log = hold(&mut play, THROWS, IDLE, 1.5);
        assert_eq!(play.count("log.dead()"), 1);
        assert!(blows(&log).is_empty());
        play
    };
    let mut play = flies(true);
    // Four units of it are in the wall.
    let there = place(&play);
    let id = play.game.find("saw")[0];
    assert_near(play.game.whereabouts(id).unwrap().bounds[1].x, 404.0, 0.1);
    play.wait(1.0);
    assert_eq!(place(&play), there);
    let feet = DVec3::new(250.0, there.y, 0.0);
    play.player.teleport(feet, DVec3::ZERO, &play.game.world);
    let eyes = at_it(&play);
    hold(&mut play, PULLS, eyes, 0.5);
    assert!(play.game.is_holding());
    assert_eq!(play.count("log.taken()"), 2);
    // Others only bounce off.
    assert!(place(&flies(false)).z < 10.0);
}

/// It turns around its own axis while it flies, and others do not turn.
#[test]
fn only_blades_spin() {
    let turn = |spins: bool| {
        let mut play = with_cube("100 0 60", 50.0, &[]);
        let handling = Handling {
            spins,
            ..Handling::default()
        };
        handle(&mut play, 1, handling);
        hold(&mut play, PULLS, IDLE, 0.6);
        hold(&mut play, THROWS, IDLE, 0.02);
        let before = play.seen(1)[0].turn;
        play.wait(0.05);
        let turn = play.seen(1)[0].turn * before.inverse();
        turn.to_scaled_axis().z.abs().to_degrees()
    };
    assert_near(turn(true), 60.0, 3.0);
    assert!(turn(false) < 1.0);
}

/// Nobody who lives is taken. A push hurts some a little, and small ones fly.
#[test]
fn it_only_pushes_enemies() {
    let pushes = |class: &'static str, origin: &'static str, walls: Boxes| {
        let own = [
            ("OnDamaged", "log,Hurt,,0,-1"),
            ("OnDeath", "log,Dead,,0,-1"),
            ("angles", "0 180 0"),
            // It does not care for the player.
            ("relationship", "!player D_NU 1"),
        ];
        let own = thing(class, origin, &own);
        armed(play([0.0; 3], walls, &[], &[own]))
    };
    let mut zombie = pushes(ZOMBIE, "120 0 1", Vec::new());
    hold(&mut zombie, PULLS, IDLE, 0.3);
    assert!(!zombie.game.is_holding());
    let before = feet(&zombie, ZOMBIE);
    let log = hold(&mut zombie, THROWS, IDLE, 0.05);
    assert_eq!(heard(&log), ["Gun.Launch"]);
    assert_eq!(zombie.game.sparks().count(), 1);
    hold(&mut zombie, THROWS, IDLE, 0.3);
    assert_eq!(zombie.count("log.hurt()"), 1);
    assert!(feet(&zombie, ZOMBIE).distance(before) < 20.0);
    // 60 points of health: 59 more are the end.
    let id = only(&zombie, ZOMBIE);
    assert!(!hit(&mut zombie, id, 58.5, 2) && hit(&mut zombie, id, 0.6, 2));

    // A headcrab stands three of them at most.
    let mut crab = pushes(CRAB, "120 0 1", Vec::new());
    let down = look(25.0, 0.0, 0.0);
    crab.wait(0.3);
    let before = feet(&crab, CRAB);
    hold(&mut crab, THROWS, down, 0.3);
    let way = feet(&crab, CRAB) - before;
    assert!(way.x > 60.0, "{way}");
    assert_eq!(crab.count("log.hurt()"), 1);
    let id = only(&crab, CRAB);
    assert!(!hit(&mut crab, id, 6.0, 2) && hit(&mut crab, id, 1.0, 2));

    // A manhack flies against the wall and breaks there, if that is near: it gets slower on its way.
    let wall: Boxes = vec![[[240.0, -200.0, 0.0], [260.0, 200.0, 300.0]]];
    let mut against = pushes(MANHACK, "120 0 64", wall);
    hold(&mut against, THROWS, IDLE, 0.05);
    assert_eq!(
        (against.count("log.hurt()"), against.count("log.dead()")),
        (1, 0)
    );
    against.wait(0.8);
    assert_eq!(against.count("log.dead()"), 1);
    let mut free = pushes(MANHACK, "120 0 64", Vec::new());
    hold(&mut free, THROWS, IDLE, 0.6);
    assert_eq!(free.count("log.dead()"), 0);
}

/// A map gives it with a command for the console, and nothing else of the console counts. It does not go
/// into the hands by itself, but with its key, and back.
#[test]
fn the_map_gives_it_and_a_key_draws_it() {
    let gives = [
        (
            "OnMapSpawn",
            "console,Command,give weapon_physcannon,0.1,-1",
        ),
        ("OnMapSpawn", "console,Command,quit,0.1,-1"),
        ("OnMapSpawn", "console,Command,give npc_zombie,0.1,-1"),
    ];
    let things = [
        thing("logic_auto", "0 0 0", &gives),
        thing("point_clientcommand", "0 0 0", &[("targetname", "console")]),
    ];
    let mut play = play([0.0; 3], Vec::new(), &[], &things);
    let class = |play: &Play| play.game.weapon().map(|(weapon, _)| weapon.class.clone());
    for own in ["weapon_crowbar", "weapon_pistol"] {
        play.game.kit.weapons.insert(own.to_owned(), 0);
    }
    play.game.kit.in_hands = Some("weapon_pistol".to_owned());
    play.wait(2.0);
    assert!(play.game.kit.weapons.contains_key(GUN));
    assert_eq!(class(&play).as_deref(), Some("weapon_pistol"));
    let ignored = play.notes_with("tells the console");
    assert_eq!(ignored.len(), 2, "{ignored:?}");
    assert_eq!(play.game.enemies().count(), 0);
    for wanted in [GUN, "weapon_pistol", GUN] {
        play.game.wants.swap = true;
        play.wait(1.5);
        assert_eq!(class(&play).as_deref(), Some(wanted));
    }
    // It has no magazine that could be empty.
    assert_eq!(play.game.weapon().unwrap().1, None);
}

/// Whatever ends it, nothing stays in the air.
#[test]
fn it_lets_go_when_it_leaves_the_hands() {
    let ends = |end: &dyn Fn(&mut Play)| {
        let mut play = with_cube("100 0 60", 30.0, &[("targetname", "cube")]);
        play.game.kit.weapons.insert("weapon_crowbar".to_owned(), 0);
        hold(&mut play, PULLS, IDLE, 0.6);
        assert!(play.game.is_holding());
        end(&mut play);
        let log = watch(&mut play, IDLE, 3.0);
        assert!(!play.game.is_holding());
        assert_near(place(&play).z, 8.0, 0.5);
        assert_eq!(play.count("log.left()"), 1);
        heard(&log)
    };
    let quiet = format!("-{HUM}");
    assert!(ends(&|play| play.game.wants.swap = true).contains(&quiet));
    assert!(ends(&|play| play.game.signal("cube", "ForceDrop")).contains(&quiet));
    // The use key puts it down too.
    ends(&|play| {
        play.press(0.0, 0.0);
    });
    ends(&|play| {
        let blow = headwater_game::Blow {
            amount: 1000.0,
            kind: 1,
            from: None,
            at: None,
            by: 0,
        };
        play.game.hurt(0, blow);
    });
    // Two fifths of a second are too short to fall behind, but whoever is far away is without it.
    ends(&|play| {
        let far = DVec3::new(-900.0, 0.0, 0.0);
        play.player.teleport(far, DVec3::ZERO, &play.game.world);
    });
}

/// What the models say about the first thing that a thrown one meets.
#[test]
fn cans_leave_paint_or_set_on_fire() {
    let throws = |handling: Handling, tough: Option<Toughness>| {
        let own = hanging("100 0 60", &[]);
        let models = [(cube(), 7.0)];
        let things = [own, thing(ZOMBIE, "300 0 1", &[])];
        let mut play = armed(weighed([0.0; 3], Vec::new(), &models, &things));
        handle(&mut play, 1, handling);
        if let Some(tough) = tough {
            let arms = Rc::get_mut(&mut play.game.arms).unwrap();
            arms.toughness.insert(1, tough);
        }
        hold(&mut play, PULLS, IDLE, 0.6);
        let log = hold(&mut play, THROWS, IDLE, 1.5);
        let marks = log.iter().filter_map(|(_, _, event)| match event {
            Event::Struck(strike) => strike.leaves.map(|own| (own, strike.thing.is_some())),
            _ => None,
        });
        let marks: Vec<_> = marks.collect();
        let burns = log.iter().any(
            |(_, _, event)| matches!(event, Event::Hums(name) if name == "General.BurningFlesh"),
        );
        (marks, burns, play.seen(1).is_empty())
    };
    let paint = Handling {
        splashes: true,
        ..Handling::default()
    };
    let (marks, burns, is_gone) = throws(paint, None);
    let [(color, true)] = marks[..] else {
        panic!("{marks:?}");
    };
    assert!(color.starts_with("paintsplat") && !burns && !is_gone);

    let can = |ignites: bool| Handling {
        is_brittle: true,
        ignites,
        ..Handling::default()
    };
    let bursts = Toughness {
        health: 20.0,
        bursts: [10.0, 200.0],
        ..Toughness::default()
    };
    assert_eq!(throws(can(true), Some(bursts)), (Vec::new(), true, true));
    assert_eq!(throws(can(false), Some(bursts)), (Vec::new(), false, true));
}

/// Batteries and weapons come too, and whoever touches them has them.
#[test]
fn it_pulls_what_the_player_can_take() {
    let own = thing("item_battery", "300 0 60", &[]);
    let mut play = armed(play([0.0; 3], Vec::new(), &[], &[own]));
    play.game.kit.armor = 0.0;
    for _ in 0..200 {
        if play.seen(1).is_empty() {
            break;
        }
        let eyes = at_it(&play);
        hold(&mut play, PULLS, eyes, 0.01);
    }
    assert!(play.game.kit.armor > 0.0);
}

/// Thrown against a near wall it bounces off, but the player is not hit by the own throw at once.
#[test]
fn what_it_throws_passes_the_player_at_first() {
    let wall: Boxes = vec![[[80.0, -200.0, 0.0], [100.0, 200.0, 300.0]]];
    let own = hanging("60 0 60", &[]);
    let models = [(cube(), 30.0)];
    let mut play = armed(weighed([0.0; 3], wall, &models, &[own, relay()]));
    hold(&mut play, PULLS, IDLE, 0.6);
    assert!(play.game.is_holding());
    let mut log = hold(&mut play, THROWS, IDLE, 0.02);
    let mut nearest = f64::INFINITY;
    for _ in 0..25 {
        log.extend(watch(&mut play, IDLE, 0.01));
        nearest = nearest.min(place(&play).x);
    }
    assert!(nearest < 20.0, "it has not come back: {nearest}");
    assert_eq!(blows(&log), []);
    // Afterwards it is in the way like everything else.
    play.wait(1.0);
    let mover = play.game.find("func_physbox")[0];
    let bounds = play.game.whereabouts(mover).unwrap().bounds;
    let middle = bounds[0].midpoint(bounds[1]);
    let body = headwater_movement::Body {
        width: 1.0,
        height: 1.0,
    };
    assert!(!play.game.world.is_free(body, middle));
}
