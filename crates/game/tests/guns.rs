//! The shotgun, the .357 and the AR2. The rules and numbers are those of `docs/behaviour/weapons.md`,
//! sections 4.4, 4.7 and 4.9.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::DVec3;
use headwater_game::{Difficulty, Event, Strike};

use common::{Boxes, IDLE, Play, assert_near, look};
use fights::*;

const NONE: [bool; 2] = [false; 2];
const ONE: [bool; 2] = [true, false];
const BOTH: [bool; 2] = [false, true];

/// The player at 0 0 0 with this weapon in the hands.
fn armed(
    class: &str,
    rounds: u32,
    ammo: (&str, u32),
    walls: Boxes,
    models: &[Boxes],
    entities: &[Pairs],
) -> Play {
    let mut play = play([0.0; 3], walls, models, entities);
    let kit = &mut play.game.kit;
    kit.weapons = [("weapon_crowbar".to_owned(), 0), (class.to_owned(), rounds)].into();
    kit.ammo = [(ammo.0.to_owned(), ammo.1)].into();
    kit.in_hands = Some(class.to_owned());
    play.wait(1.2);
    assert_eq!(play.game.weapon().unwrap().0.class, class);
    play
}

fn shotgun(rounds: u32, ammo: u32, walls: Boxes) -> Play {
    armed(
        "weapon_shotgun",
        rounds,
        ("buckshot", ammo),
        walls,
        &[],
        &[],
    )
}

/// Steps with the keys like this and tells what happened.
fn hold(play: &mut Play, keys: [bool; 2], seconds: f64) -> Log {
    let mut log = Vec::new();
    for _ in 0..(seconds * 100.0).round() as usize {
        [play.game.wants.attack, play.game.wants.attack2] = keys;
        log.extend(watch(play, IDLE, 0.01));
    }
    log
}

fn strikes(log: &Log) -> Vec<Strike> {
    let strike = |(_, _, event): &(_, _, Event)| match event {
        Event::Struck(strike) => Some(*strike),
        _ => None,
    };
    log.iter().filter_map(strike).collect()
}

fn rounds(play: &Play, kind: &str) -> (u32, u32) {
    (
        play.game.weapon().unwrap().1.unwrap(),
        play.game.kit.ammo(kind),
    )
}

/// How long it takes from one of them to the next.
fn pauses(times: &[f64]) -> Vec<f64> {
    times.windows(2).map(|pair| pair[1] - pair[0]).collect()
}

/// Seven pellets for the first key, fourteen and two rounds for the other one, and a pump after each shot.
#[test]
fn each_key_of_the_shotgun_has_its_pellets_its_rounds_and_its_time() {
    let wall = || -> Boxes { vec![[[500.0, -900.0, 0.0], [516.0, 900.0, 900.0]]] };
    for (keys, sound, count, cost, degrees, pause) in [
        (ONE, "Shotgun.One", 7, 1, 5_f64, 0.86),
        (BOTH, "Shotgun.Both", 14, 2, 7.0, 1.03),
    ] {
        let mut play = shotgun(6, 0, wall());
        let log = hold(&mut play, keys, pause + 0.1);
        let shots = sounds(&log, sound);
        assert_eq!(shots.len(), 2);
        assert_near(pauses(&shots)[0], pause, 0.011);
        assert_eq!(sounds(&log, "Shotgun.Pump").len(), 1);
        assert_eq!(rounds(&play, "buckshot"), (6 - 2 * cost, 0));
        let marks = strikes(&log);
        assert_eq!(marks.len(), 2 * count);
        let aim = play.player.eyes().with_x(500.0);
        let far = marks.iter().map(|mark| mark.place.distance(aim));
        let farthest = far.fold(0.0, f64::max);
        let edge = 500.0 * degrees.to_radians().tan();
        assert!(farthest < edge + 0.2 && farthest > edge / 2.0, "{farthest}");
    }
    // One round is left: it leaves by one barrel, whichever key it was.
    let mut play = shotgun(1, 0, wall());
    let log = hold(&mut play, BOTH, 0.01);
    assert_eq!(sounds(&log, "Shotgun.One").len(), 1);
    assert_eq!((strikes(&log).len(), rounds(&play, "buckshot").0), (7, 0));
}

/// The sixth is the last one. The seventh clicks and opens it, and then one round after the other goes in.
#[test]
fn an_empty_shotgun_takes_one_round_after_the_other() {
    let mut play = shotgun(6, 8, Vec::new());
    let log = hold(&mut play, ONE, 6.0 * 0.86 - 0.01);
    assert_eq!(sounds(&log, "Shotgun.One").len(), 6);
    assert_eq!(rounds(&play, "buckshot"), (0, 8));
    let mut log = hold(&mut play, ONE, 0.02);
    log.extend(hold(&mut play, NONE, 5.0));
    assert_eq!(sounds(&log, "Shotgun.One").len(), 0);
    let click = sounds(&log, "Shotgun.Click");
    let goes_in = sounds(&log, "Shotgun.Round");
    assert_eq!((click.len(), goes_in.len()), (1, 6));
    assert_near(goes_in[0] - click[0], 0.37 + 0.5, 0.011);
    for pause in pauses(&goes_in) {
        assert_near(pause, 0.4, 0.011);
    }
    // It was empty, so it is pumped at the end.
    let pump = sounds(&log, "Shotgun.Pump");
    assert_near(pump[0] - goes_in[5], 0.4 + 0.43, 0.011);
    assert_eq!(rounds(&play, "buckshot"), (6, 2));
    // With rounds left it is not pumped, and it stops when there are no more of them.
    let mut log = hold(&mut play, BOTH, 0.01);
    log.extend(hold(&mut play, BOTH, 1.03));
    log.extend(hold(&mut play, NONE, 1.5));
    assert_eq!(rounds(&play, "buckshot"), (2, 2));
    play.game.wants.reload = true;
    let log = hold(&mut play, NONE, 3.0);
    assert_eq!(sounds(&log, "Shotgun.Round").len(), 2);
    assert_eq!(sounds(&log, "Shotgun.Pump").len(), 0);
    assert_eq!(rounds(&play, "buckshot"), (4, 0));
    // There is nothing left to be taken.
    play.game.wants.reload = true;
    assert_eq!(
        sounds(&hold(&mut play, NONE, 1.0), "Shotgun.Round").len(),
        0
    );
}

/// Who presses the key again does not wait for all of them, but for the one that goes in now.
#[test]
fn a_shot_ends_the_reload_of_a_shotgun() {
    for (left, pumps) in [(0, 1), (2, 0)] {
        let mut play = shotgun(left, 20, Vec::new());
        play.game.wants.reload = true;
        // The third goes in.
        let log = hold(&mut play, NONE, 0.5 + 2.5 * 0.4);
        assert_eq!(sounds(&log, "Shotgun.Round").len(), 3);
        assert_eq!(rounds(&play, "buckshot"), (left + 2, 18));
        let asked = play.game.time(1.0);
        let mut log = hold(&mut play, ONE, 0.01);
        log.extend(hold(&mut play, NONE, 1.0));
        let shot = sounds(&log, "Shotgun.One");
        assert_eq!(shot.len(), 1);
        assert_near(shot[0] - asked, 0.2 + 0.53 * f64::from(pumps), 0.03);
        assert_eq!(sounds(&log, "Shotgun.Round").len(), 0);
        assert_eq!(rounds(&play, "buckshot"), (left + 2, 17));
    }
    // A key that is held since before does not count.
    let mut play = shotgun(0, 6, Vec::new());
    let log = hold(&mut play, ONE, 0.37 + 0.5 + 6.0 * 0.4 + 0.1);
    assert_eq!(sounds(&log, "Shotgun.Round").len(), 6);
    assert_eq!(sounds(&log, "Shotgun.One").len(), 0);
    // Another weapon ends it too, and nothing is lost.
    let mut play = shotgun(0, 20, Vec::new());
    play.game.wants.reload = true;
    hold(&mut play, NONE, 0.5 + 2.5 * 0.4);
    play.game.wants.slot = Some(0);
    hold(&mut play, NONE, 0.1);
    hold(&mut play, ONE, 0.01);
    hold(&mut play, NONE, 2.0);
    assert_eq!(play.game.weapon().unwrap().0.class, "weapon_crowbar");
    assert_eq!(play.game.kit.weapons["weapon_shotgun"], 2);
    assert_eq!(play.game.kit.ammo("buckshot"), 18);
}

/// Near, all pellets meet and count together; far away only some do, and behind their range none.
#[test]
fn pellets_count_together_and_do_not_fly_far() {
    let target = |x: f64| -> Boxes { vec![[[x, -20.0, 0.0], [x + 8.0, 20.0, 100.0]]] };
    let blow = |health: &'static str, x: f64| {
        let thing = vec![
            ("classname", "func_breakable"),
            ("model", "*1"),
            ("health", health),
            ("OnHealthChanged", "a,Hurt,,0,-1"),
            ("OnBreak", "a,Broken,,0,-1"),
        ];
        let mut play = armed(
            "weapon_shotgun",
            6,
            ("buckshot", 0),
            Vec::new(),
            &[target(x)],
            &[thing],
        );
        let log = hold(&mut play, ONE, 0.01);
        play.wait(0.1);
        (
            play.notes_with("a.hurt(").len(),
            play.count("a.broken()"),
            strikes(&log).len(),
        )
    };
    // 7 x 8 = 56, in one blow.
    assert_eq!(blow("56", 60.0), (1, 1, 7));
    assert_eq!(blow("57", 60.0), (1, 0, 7));
    let (_, broken, met) = blow("56", 700.0);
    assert!(broken == 0 && met < 7, "{met}");
    assert_eq!(blow("1", 1040.0), (0, 0, 0));
}

/// He has 40, and dies once.
#[test]
fn one_shot_from_near_is_enough_for_a_policeman() {
    let police = vec![
        ("classname", "npc_metropolice"),
        ("origin", "50 0 0"),
        ("angles", "0 180 0"),
        ("OnDeath", "a,Dead,,0,-1"),
        ("OnDamaged", "a,Hurt,,0,-1"),
    ];
    let mut play = armed(
        "weapon_shotgun",
        6,
        ("buckshot", 0),
        Vec::new(),
        &[],
        &[police],
    );
    // At his chest.
    play.game.wants.attack = true;
    let log = watch(&mut play, look(10.0, 0.0, 0.0), 0.01);
    play.wait(0.1);
    assert_eq!(play.count("a.dead()"), 1, "{log:?}");
    assert_eq!(
        strikes(&log)
            .iter()
            .filter(|strike| strike.thing.is_some())
            .count(),
        7
    );
}

/// On the easy level a shot that just misses an enemy hits (2.2), but not through a wall, and not far beside.
#[test]
fn the_easy_level_helps_to_aim() {
    let hits = |difficulty, beside: f64, walls: Boxes| {
        let zombie = thing(ZOMBIE, "400 0 1", &[]);
        let mut play = armed("weapon_357", 6, ("357", 12), walls, &[], &[zombie]);
        play.game.difficulty = difficulty;
        let id = only(&play, ZOMBIE);
        let [_, max] = play.game.whereabouts(id).unwrap().bounds;
        let feet = DVec3::new(0.0, max.y + beside, 0.05);
        play.player.teleport(feet, DVec3::ZERO, &play.game.world);
        let log = hold(&mut play, ONE, 0.05);
        strikes(&log)
            .iter()
            .any(|own| own.thing.is_some_and(|(thing, _)| thing == id))
    };
    let easy = Difficulty::Easy;
    assert!(hits(easy, 10.0, Vec::new()) && !hits(easy, 20.0, Vec::new()));
    assert!(!hits(Difficulty::Usual, 10.0, Vec::new()));
    assert!(!hits(Difficulty::Hard, 10.0, Vec::new()));
    // It reaches as far as the body of the enemy does, and the shot goes along beside it.
    let wall = vec![[[200.0, -100.0, 0.0], [210.0, 12.0, 200.0]]];
    assert!(!hits(easy, 10.0, wall));
}

/// 0.8 seconds from shot to shot, the first one where it is aimed and each other one less so, and the rounds are
/// in before the hands are done.
#[test]
fn the_revolver_is_slow_and_exact() {
    let wall: Boxes = vec![[[2000.0, -900.0, 0.0], [2016.0, 900.0, 900.0]]];
    let mut play = armed("weapon_357", 6, ("357", 12), wall, &[], &[]);
    let log = hold(&mut play, ONE, 6.0 * 0.8 - 0.01);
    let shots = sounds(&log, "Revolver.Shot");
    assert_eq!(shots.len(), 6);
    assert!(
        pauses(&shots)
            .iter()
            .all(|pause| (pause - 0.8).abs() < 0.011)
    );
    let aim = play.player.eyes().with_x(2000.0);
    let eyes = play.player.eyes();
    let far = |mark: &Strike| (mark.place - eyes).angle_between(aim - eyes).to_degrees();
    let marks: Vec<_> = strikes(&log).iter().map(far).collect();
    assert!(marks[0] < 0.01, "{marks:?}");
    let is_right = |(n, own): (usize, &f64)| *own <= n as f64 + 0.01;
    assert!(marks.iter().enumerate().all(is_right), "{marks:?}");
    assert!(marks.iter().any(|own| *own > 1.0), "{marks:?}");
    hold(&mut play, NONE, 1.0);
    play.game.wants.reload = true;
    let begun = play.game.time(1.0);
    let log = hold(&mut play, NONE, 1.4);
    assert_near(sounds(&log, "Revolver.Opens")[0] - begun, 1.0, 0.03);
    assert_eq!(rounds(&play, "357"), (0, 12));
    hold(&mut play, NONE, 0.2);
    assert_eq!(rounds(&play, "357"), (6, 6));
    hold(&mut play, NONE, 2.0);
    assert_eq!(rounds(&play, "357"), (6, 6));
    assert!(
        play.game
            .sound_names()
            .contains(&"Revolver.Opens".to_owned())
    );
}

/// Thirty shots in three seconds, no less exact while the key is held.
#[test]
fn the_ar2_empties_its_magazine_in_three_seconds() {
    let wall: Boxes = vec![[[1000.0, -900.0, 0.0], [1016.0, 900.0, 900.0]]];
    let mut play = armed("weapon_ar2", 30, ("ar2", 60), wall, &[], &[]);
    let log = hold(&mut play, ONE, 3.0);
    assert_eq!(sounds(&log, "Ar2.Shot").len(), 30);
    let aim = play.player.eyes().with_x(1000.0);
    let far = |marks: &[Strike]| {
        let all = marks.iter().map(|mark| mark.place.distance(aim));
        (all.fold(0.0, f64::max) / 1000.0).atan().to_degrees()
    };
    let marks = strikes(&log);
    assert!(far(&marks) > 2.0 && far(&marks) < 3.02, "{}", far(&marks));
}

/// What lies in the town for them: boxes up to the limit, and things that turn into what is missing.
#[test]
fn ammunition_of_the_new_weapons_is_found() {
    let boxes = ["item_box_buckshot", "item_ammo_357", "item_ammo_ar2"];
    let entities = boxes.map(|class| vec![("classname", class), ("origin", "20 0 10")]);
    let mut play = play([0.0; 3], Vec::new(), &[], &entities);
    play.game.kit.ammo = [("buckshot".to_owned(), 15)].into();
    play.wait(0.5);
    let found = ["buckshot", "357", "ar2"].map(|kind| play.game.kit.ammo(kind));
    assert_eq!(found, [30, 6, 20]);

    for (weapon, key, class) in [
        ("weapon_shotgun", "DesiredAmmoBuckshot", "item_box_buckshot"),
        ("weapon_357", "DesiredAmmo357", "item_ammo_357"),
        ("weapon_ar2", "DesiredAmmoAR2", "item_ammo_ar2"),
    ] {
        let supply = vec![
            ("classname", "item_dynamic_resupply"),
            ("origin", "500 0 20"),
            (key, "1"),
        ];
        let mut play = armed(weapon, 6, ("pistol", 0), Vec::new(), &[], &[supply]);
        play.run(look(0.0, 0.0, 0.0), 0.1);
        assert_eq!(play.game.find(class).len(), 1, "{class}");
    }
}

/// Pellets push a thing with the sum of their harm.
#[test]
fn pellets_push_what_they_meet() {
    let speed = |keys: [bool; 2]| {
        let mut play = weighed(
            [0.0; 3],
            Vec::new(),
            &[(vec![[[40.0, -40.0, 0.0], [80.0, 40.0, 100.0]]], 30.0)],
            &[vec![("classname", "func_physbox"), ("model", "*1")]],
        );
        let kit = &mut play.game.kit;
        kit.weapons = [("weapon_shotgun".to_owned(), 6)].into();
        kit.in_hands = Some("weapon_shotgun".to_owned());
        play.wait(1.2);
        let before = play.shift(1);
        hold(&mut play, keys, 0.01);
        hold(&mut play, NONE, 0.2);
        let way: DVec3 = play.shift(1) - before;
        way.x
    };
    let [one, both] = [speed(ONE), speed(BOTH)];
    assert!(one > 1.0 && both > one * 1.3, "{one} {both}");
}
