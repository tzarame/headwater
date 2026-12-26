//! The antlion guard. The rules are those of `docs/behaviour/enemies.md`, 13.4.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::DVec3;
use headwater_formats::graph::Graph;
use headwater_game::{Id, harm};

use common::{Boxes, IDLE, Play, assert_near, walk};
use fights::*;

const GUARD: &str = "npc_antlionguard";
const HITS: &str = "NPC_AntlionGuard.HitHard";
const SHOVES: &str = "NPC_AntlionGuard.Shove";

fn guard(origin: &'static str, more: &[(&'static str, &'static str)]) -> Pairs {
    let own = [
        ("targetname", "guard"),
        ("spawnflags", "65540"),
        ("OnDeath", "log,Dead,,0,-1"),
        ("OnSummon", "log,Summoned,,0,-1"),
    ];
    // The first of two equal keys counts.
    thing(GUARD, origin, &[more, &own].concat())
}

/// The sand is the first piece of the map after the ground, and lies a little higher than the stone.
fn arena(feet: [f64; 3], walls: Boxes, entities: &[Pairs]) -> Play {
    let sand = [[-1900.0, -1900.0, -8.0], [1900.0, 1900.0, 1.0]];
    let walls = [vec![sand], walls].concat();
    play_changed(feet, map(walls, &[], entities), |solids| {
        solids.sand.insert(1);
    })
}

fn run_until_roared(play: &mut Play) -> Log {
    let log = endure(play, 6.0);
    assert_eq!(sounds(&log, "NPC_AntlionGuard.Roar").len(), 1);
    log
}

#[test]
fn it_waits_below_until_the_map_calls() {
    let auto = vec![
        ("classname", "logic_auto"),
        ("OnMapSpawn", "guard,Unburrow,,2,-1"),
    ];
    let own = guard("900 0 1", &[("startburrowed", "1")]);
    let mut play = arena([0.0, 0.0, 1.0], Vec::new(), &[own, auto]);
    let id = only(&play, GUARD);
    play.wait(1.9);
    assert_eq!(play.game.enemies().count(), 0);
    hit(&mut play, id, 1000.0, harm::BULLET);
    play.wait(0.3);
    assert_eq!(play.game.enemies().count(), 1);
    assert_eq!(play.game.health_left(id), Some(500.0));
    // It comes out, roars and only then begins.
    let log = endure(&mut play, 8.3);
    assert_eq!(sounds(&log, "NPC_AntlionGuard.Roar").len(), 1);
    assert!(blows(&log).is_empty());
}

/// Whoever stands still far away is charged at: 20, and a push.
#[test]
fn it_charges_at_whoever_is_far_away() {
    let mut play = arena([0.0, 0.0, 1.0], Vec::new(), &[guard("-1100 0 1", &[])]);
    run_until_roared(&mut play);
    let mut fastest = 0.0_f64;
    let mut log = Vec::new();
    for _ in 0..500 {
        play.game.kit.health = 100.0;
        log.extend(watch(&mut play, IDLE, 0.01));
        fastest = fastest.max(play.player.velocity().x);
        if !blows(&log).is_empty() {
            break;
        }
    }
    assert_eq!(blows(&log)[0].1, 20.0);
    assert_eq!(sounds(&log, HITS).len(), 1);
    assert!(fastest > 300.0, "{fastest}");
}

/// It cannot turn fast: whoever steps aside is not hit.
#[test]
fn whoever_steps_aside_is_missed() {
    let mut play = arena([0.0, 0.0, 1.0], Vec::new(), &[guard("-1100 0 1", &[])]);
    run_until_roared(&mut play);
    let before = feet(&play, GUARD).x;
    let mut log = Vec::new();
    // It comes very near before the player runs.
    while feet(&play, GUARD).x < -330.0 {
        log.extend(watch(&mut play, IDLE, 0.01));
        assert!(log.len() < 5000);
    }
    assert!(feet(&play, GUARD).x > before + 300.0);
    let mut runs = walk(90.0);
    runs.is_fast = true;
    log.extend(watch(&mut play, runs, 1.2));
    assert!(blows(&log).is_empty(), "{:?}", blows(&log));
    // It has gone past.
    log.extend(watch(&mut play, runs, 1.0));
    assert!(feet(&play, GUARD).x > -100.0, "{}", feet(&play, GUARD));
}

/// A wall ends the charge, and then it can do nothing for a moment.
#[test]
fn it_runs_into_a_wall() {
    let wall = vec![[[60.0, -600.0, 0.0], [80.0, 600.0, 300.0]]];
    let mut play = arena([0.0, 0.0, 1.0], wall, &[guard("-1100 0 1", &[])]);
    run_until_roared(&mut play);
    while feet(&play, GUARD).x < -330.0 {
        play.wait(0.01);
    }
    let mut runs = walk(90.0);
    runs.is_fast = true;
    play.run(runs, 1.0);
    let log = endure(&mut play, 1.5);
    let own = feet(&play, GUARD);
    assert!(own.x < 40.0, "{own}");
    assert!(blows(&log).is_empty());
}

/// From near it shoves: 10, aside and up.
#[test]
fn it_shoves_whoever_is_near() {
    let mut play = arena([0.0, 0.0, 1.0], Vec::new(), &[guard("-90 0 1", &[])]);
    let mut highest = 0.0_f64;
    let mut log = Vec::new();
    for _ in 0..700 {
        play.game.kit.health = 100.0;
        log.extend(watch(&mut play, IDLE, 0.01));
        highest = highest.max(play.player.feet().z);
    }
    assert_eq!(blows(&log)[0].1, 10.0);
    assert_eq!(sounds(&log, SHOVES).len(), 1);
    assert!(highest > 15.0 && play.player.feet().x > 80.0, "{highest}");
}

/// The hall of `d2_prison_05`: it has to outlive five soldiers, so one shove or one charge is the end of each.
#[test]
fn a_soldier_does_not_outlive_its_blows() {
    let falls = |place, far: f64| {
        let soldier = thing("npc_combine_s", place, &[("OnDeath", "log,Fell,,0,-1")]);
        let guard = guard("0 0 1", &[]);
        let mut play = arena([-1500.0, 1500.0, 1.0], Vec::new(), &[guard, soldier]);
        let begin = play.game.find("guard").len();
        let mut log = Vec::new();
        while play.count("log.fell()") == 0 && log.len() < 100_000 {
            log.extend(endure(&mut play, 0.1));
            assert!(play.game.time(1.0) < 40.0, "{far}");
        }
        assert_eq!(play.game.find("guard").len(), begin);
        sounds(&log, SHOVES).len() + sounds(&log, HITS).len()
    };
    assert_eq!(falls("90 0 1", 90.0), 1);
    assert_eq!(falls("700 0 1", 700.0), 1);
}

/// Between the end of a charge and the next one there are four seconds, wherever the player is by then.
#[test]
fn it_rests_after_a_charge() {
    let mut play = arena([0.0, 0.0, 1.0], Vec::new(), &[guard("-1100 0 1", &[])]);
    run_until_roared(&mut play);
    let mut passed = 0.0;
    while sounds(&endure(&mut play, 0.1), HITS).is_empty() {
        passed += 0.1;
        assert!(passed < 10.0);
    }
    let away = DVec3::new(0.0, 1200.0, 1.0);
    let still = DVec3::ZERO;
    play.player.teleport(away, still, &play.game.world);
    let sets_out = |play: &Play| {
        let stance = play.seen(1)[0].stance.clone().unwrap();
        let mut layers = stance.layers.iter();
        layers.any(|show| show.name == "charge_startfast")
    };
    let mut rest = 0.0;
    while !sets_out(&play) {
        endure(&mut play, 0.1);
        rest += 0.1;
        assert!(rest < 12.0);
    }
    assert!((3.8..6.0).contains(&rest), "{rest}");
}

/// It goes on with whoever cannot get away, but not with the dead.
#[test]
fn it_leaves_the_dead_alone() {
    let wall = vec![[[40.0, -300.0, 0.0], [60.0, 300.0, 200.0]]];
    let mut play = arena([0.0, 0.0, 1.0], wall, &[guard("-90 0 1", &[])]);
    let shoves = |log: Log| sounds(&log, SHOVES).len();
    assert!(shoves(endure(&mut play, 14.0)) > 2);
    play.game.kit.health = 1.0;
    while !play.game.is_dead() {
        watch(&mut play, IDLE, 0.1);
        assert!(play.game.time(1.0) < 60.0);
    }
    // What it has begun it ends.
    watch(&mut play, IDLE, 0.2);
    assert_eq!(shoves(watch(&mut play, IDLE, 10.0)), 0);
}

/// Where a charge does not get it throws what lies there.
#[test]
fn it_throws_what_lies_around() {
    // A wall as high as a chest: one sees and throws over it, but nobody walks through.
    let wall = vec![[[-300.0, -1900.0, 0.0], [-280.0, 1900.0, 60.0]]];
    let barrel = [("targetname", "barrel")];
    let entities = [
        guard("-800 0 1", &[]),
        thing("prop_physics", "-760 90 1", &barrel),
    ];
    let mut play = {
        let sand = [[-1900.0, -1900.0, -8.0], [1900.0, 1900.0, 1.0]];
        let walls = [vec![sand], wall].concat();
        play_changed([0.0, 0.0, 1.0], map(walls, &[], &entities), |solids| {
            for own in solids.matter.values_mut() {
                own.mass = 80.0;
            }
        })
    };
    let barrel = |play: &Play| {
        let id = play.game.find("barrel")[0];
        play.game.whereabouts(id).unwrap().bounds[0]
    };
    let before = barrel(&play);
    let mut nearest = f64::MAX;
    let mut log = Vec::new();
    for _ in 0..140 {
        log.extend(endure(&mut play, 0.1));
        nearest = nearest.min(barrel(&play).distance(play.player.feet()));
    }
    assert!(before.length() > 700.0 && nearest < 150.0, "{nearest}");
    // It weighs 80 kg and flies 800 units in a second, but nobody dies of one.
    assert_eq!(blows(&log)[0].1, 40.0);
}

/// Whoever sits where no way leads keeps it busy all the same: it does not stand anywhere for five seconds.
#[test]
fn it_prowls_around_whoever_it_cannot_reach() {
    let cell = vec![
        [[-60.0, -60.0, 0.0], [-40.0, 60.0, 150.0]],
        [[40.0, -60.0, 0.0], [60.0, 60.0, 150.0]],
        [[-60.0, -60.0, 0.0], [60.0, -40.0, 150.0]],
        [[-60.0, 40.0, 0.0], [60.0, 60.0, 150.0]],
    ];
    let mut play = arena([0.0, 0.0, 1.0], cell, &[guard("-900 0 1", &[])]);
    let nodes = [[-300.0, 0.0], [0.0, 350.0], [400.0, 0.0], [0.0, -350.0]];
    play.game.timing.graph = Some(Graph {
        nodes: nodes.map(|[x, y]: [f32; 2]| Some([x, y, 0.0])).into(),
        links: vec![[0, 1], [1, 2], [2, 3], [3, 0]],
    });
    run_until_roared(&mut play);
    let (mut last, mut stands, mut longest) = (feet(&play, GUARD), 0.0_f64, 0.0_f64);
    for _ in 0..300 {
        assert!(blows(&endure(&mut play, 0.1)).is_empty());
        let now = feet(&play, GUARD);
        stands = if now.distance(last) < 1.0 {
            stands + 0.1
        } else {
            0.0
        };
        longest = longest.max(stands);
        last = now;
    }
    assert!(longest < 5.0, "{longest}");
    assert!(last.length() < 700.0, "{last}");
}

/// A blast or a thing that takes a tenth of its health makes it reel, but nothing weaker.
#[test]
fn blasts_make_it_reel() {
    let mut play = arena([0.0, 0.0, 1.0], Vec::new(), &[guard("-1100 0 1", &[])]);
    run_until_roared(&mut play);
    let id = only(&play, GUARD);
    let before = feet(&play, GUARD);
    hit(&mut play, id, 40.0, harm::BLAST);
    endure(&mut play, 1.0);
    assert!(feet(&play, GUARD).distance(before) > 50.0);
    let mut play = arena([0.0, 0.0, 1.0], Vec::new(), &[guard("-1100 0 1", &[])]);
    run_until_roared(&mut play);
    let id = only(&play, GUARD);
    hit(&mut play, id, 60.0, harm::BLAST);
    assert_eq!(play.game.health_left(id), Some(440.0));
    let before = feet(&play, GUARD);
    endure(&mut play, 2.2);
    assert!(feet(&play, GUARD).distance(before) < 5.0);
    endure(&mut play, 2.0);
    assert!(feet(&play, GUARD).distance(before) > 100.0);
}

/// Its body stays, and the map still finds it by its name.
#[test]
fn it_dies_slowly_and_keeps_its_name() {
    let mut play = arena([0.0, 0.0, 1.0], Vec::new(), &[guard("-1100 0 1", &[])]);
    let id = only(&play, GUARD);
    play.wait(1.0);
    assert!(hit(&mut play, id, 1000.0, harm::BULLET));
    let log = watch(&mut play, IDLE, 2.5);
    assert_eq!(sounds(&log, "NPC_AntlionGuard.Die").len(), 1);
    assert_eq!(play.count("log.dead()"), 0);
    // Nobody can kill it twice.
    assert!(!hit(&mut play, id, 1000.0, harm::BULLET));
    play.wait(0.5);
    assert_eq!(play.count("log.dead()"), 1);
    play.wait(30.0);
    assert_eq!(play.game.find("guard"), [id]);
    assert_eq!(play.game.enemies().count(), 0);
}

/// `allowbark`: after a charge it calls three antlions out of the sand around the player, and the next ones only
/// when all of these are dead and it has charged again.
#[test]
fn it_calls_antlions() {
    let entities = [
        guard("-1100 0 1", &[("allowbark", "1")]),
        thing("npc_antlion", "0 0 100", &[("spawnflags", "2048")]),
    ];
    let mut play = arena([0.0, 0.0, 1.0], Vec::new(), &entities);
    let lions = |play: &Play| play.game.find("npc_antlion");
    run_until_roared(&mut play);
    assert_eq!(lions(&play), []);
    let mut first = Vec::new();
    for _ in 0..150 {
        endure(&mut play, 0.1);
        for own in lions(&play)
            .into_iter()
            .filter(|own| !first.contains(own))
            .collect::<Vec<_>>()
        {
            let place = play.game.whereabouts(own).unwrap().bounds;
            let far = place[0].midpoint(place[1]).distance(play.player.feet());
            assert!((250.0..800.0).contains(&far), "{far}");
            first.push(own);
        }
    }
    assert_eq!((first.len(), play.count("log.summoned()")), (3, 3));
    endure(&mut play, 20.0);
    assert_eq!(play.count("log.summoned()"), 3);
    for own in first {
        hit(&mut play, own, 1000.0, harm::BULLET);
    }
    endure(&mut play, 25.0);
    assert_eq!(play.count("log.summoned()"), 6);

    let quiet = guard("-1100 0 1", &[]);
    let mut play = arena([0.0, 0.0, 1.0], Vec::new(), &[quiet, entities[1].clone()]);
    endure(&mut play, 20.0);
    assert_eq!(lions(&play), []);
}

/// Bait makes friends of antlions, but not of their guard.
#[test]
fn it_is_nobodys_friend() {
    let allied = [
        ("globalstate", "antlion_allied"),
        ("initialstate", "1"),
        ("spawnflags", "1"),
    ];
    let entities = [
        guard("-90 0 1", &[]),
        thing("npc_antlion", "300 200 1", &[]),
        thing("env_global", "0 0 0", &allied),
    ];
    let mut play = arena([0.0, 0.0, 1.0], Vec::new(), &entities);
    let id = only(&play, GUARD);
    let log = endure(&mut play, 9.0);
    let by_guard = log.iter().filter(|(_, _, event)| match event {
        headwater_game::Event::Hurt(blow) => blow.by == id,
        _ => false,
    });
    assert_eq!(by_guard.count(), blows(&log).len());
    assert!(!blows(&log).is_empty());
}

/// One leaf of a broken door is left in the gap, as on `d2_prison_03`.
#[test]
fn it_shoves_aside_what_makes_its_way_narrow() {
    let walls = vec![
        [[-420.0, -1900.0, 0.0], [-400.0, -65.0, 300.0]],
        [[-420.0, 65.0, 0.0], [-400.0, 1900.0, 300.0]],
    ];
    // Too heavy to be thrown.
    let leaf = (vec![[[-425.0, 25.0, 1.0], [-395.0, 62.0, 110.0]]], 400.0);
    let entities = [
        guard("-900 0 1", &[]),
        thing(
            "func_physbox",
            "0 0 0",
            &[("model", "*1"), ("targetname", "leaf")],
        ),
    ];
    // In line with what is left of the gap.
    let mut play = weighed([300.0, -15.0, 1.0], walls, &[leaf], &entities);
    let leaf = play.game.find("leaf")[0];
    let place = |play: &Play| play.game.whereabouts(leaf).unwrap().bounds[0];
    let before = place(&play);
    let mut farthest = f64::MIN;
    for _ in 0..250 {
        play.game.kit.health = 100.0;
        watch(&mut play, IDLE, 0.1);
        farthest = farthest.max(feet(&play, GUARD).x);
    }
    assert!(place(&play).distance(before) > 60.0, "{}", place(&play));
    assert!(farthest > -300.0, "{farthest}");
}

/// A gap that people get through is too narrow for it.
#[test]
fn it_does_not_follow_through_a_door() {
    let walls = vec![
        [[-420.0, -1900.0, 0.0], [-400.0, -35.0, 300.0]],
        [[-420.0, 35.0, 0.0], [-400.0, 1900.0, 300.0]],
    ];
    // Not in line with the gap.
    let mut play = arena([0.0, 300.0, 1.0], walls, &[guard("-900 -300 1", &[])]);
    let mut farthest = f64::MIN;
    for _ in 0..200 {
        endure(&mut play, 0.1);
        farthest = farthest.max(feet(&play, GUARD).x);
    }
    assert!(farthest < -400.0, "{farthest}");
    let id: Id = only(&play, GUARD);
    assert_near(play.game.health_left(id).unwrap(), 500.0, 0.0);
    assert_ne!(play.player.feet(), DVec3::ZERO);
}
