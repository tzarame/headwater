//! Antlions, the sand out of which they come, and thumpers. The scenarios are those of
//! `docs/behaviour/enemies.md`, 13.7, as far as they need no car, no bait and no guard.

mod common;
#[path = "common/fights.rs"]
mod fights;
#[path = "common/water.rs"]
mod pools;

use glam::{DVec2, DVec3};
use headwater_formats::graph::Graph;
use headwater_game::{Event, Id, PLAYER, harm};
use headwater_movement::Controls;

use common::{Boxes, IDLE, Play, assert_near, walk};
use fights::*;

const LION: &str = "npc_antlion";
const THUMPER: &str = "prop_thumper";

/// The sand lies a little higher than the stone around it, and is the first piece of the map.
fn beach(half: f64) -> [[f64; 3]; 2] {
    [[-half, -half, -8.0], [half, half, 1.0]]
}

fn on_sand(feet: [f64; 3], half: f64, walls: Boxes, entities: &[Pairs]) -> Play {
    let walls = [vec![beach(half)], walls].concat();
    play_changed(feet, map(walls, &[], entities), |solids| {
        // Before the pieces of the walls comes the ground, also if there is none.
        solids.sand.insert(1);
    })
}

/// As on `d2_coast_03`: it calls them a second after somebody has stepped on the sand.
fn trigger() -> Pairs {
    thing(
        "env_player_surface_trigger",
        "0 0 0",
        &[
            ("gamematerial", "78"),
            ("OnSurfaceChangedToTarget", "nest,Enable,,1,-1"),
            ("OnSurfaceChangedFromTarget", "nest,Disable,,0,-1"),
        ],
    )
}

fn sample() -> Pairs {
    let own = [("targetname", "sample"), ("spawnflags", "2564")];
    thing(LION, "0 0 100", &own)
}

fn nest(more: &[(&'static str, &'static str)]) -> Pairs {
    let own = [
        ("targetname", "nest"),
        ("TemplateName", "sample"),
        ("spawnflags", "2048"),
        ("spawntarget", "!player"),
        ("spawnradius", "600"),
        ("StartDisabled", "1"),
        ("MaxNPCCount", "1"),
        ("MaxLiveChildren", "5"),
        ("SpawnFrequency", "1"),
        ("pool_max", "5"),
        ("pool_start", "5"),
        ("pool_regen_amount", "1"),
        ("pool_regen_time", "1"),
        ("OnSpawnNPC", "log,Lion,,0,-1"),
    ];
    // The first of two equal keys counts.
    thing(
        "npc_antlion_template_maker",
        "0 0 40",
        &[more, &own].concat(),
    )
}

fn lions(play: &Play) -> Vec<DVec3> {
    let all = play.game.enemies().filter(|(_, class, ..)| *class == LION);
    all.map(|(_, _, feet, _)| feet).collect()
}

fn heard_of(log: &Log, id: Id, name: &str) -> usize {
    let is_it = |event: &Event| matches!(event, Event::Plays(own) if own == name);
    log.iter()
        .filter(|(_, own, event)| *own == id && is_it(event))
        .count()
}

/// One that stands there from the start, and does not dig itself in.
fn one(origin: &'static str, more: &[(&'static str, &'static str)]) -> Pairs {
    thing(LION, origin, more)
}

#[test]
fn sand_below_the_player_calls_them_and_stone_does_not() {
    let entities = [trigger(), nest(&[]), sample()];
    let mut play = on_sand([0.0, 0.0, 1.0], 900.0, Vec::new(), &entities);
    let log = watch(&mut play, IDLE, 0.95);
    assert!(lions(&play).is_empty());
    assert_eq!(sounds(&log, "NPC_Antlion.BurrowOut").len(), 0);
    let log = watch(&mut play, IDLE, 0.4);
    let out = lions(&play);
    assert_eq!(out.len(), 1);
    assert_eq!(sounds(&log, "NPC_Antlion.BurrowOut").len(), 1);
    // In the sand, and not on top of the player.
    let far = out[0].distance(play.player.feet());
    assert!((100.0..640.0).contains(&far) && out[0].truncate().abs().max_element() < 900.0);

    let mut most = 0;
    for _ in 0..120 {
        endure(&mut play, 0.1);
        most = most.max(lions(&play).len());
    }
    assert_eq!(most, 5, "no more than may live at once");

    // In the air one is not on the sand.
    let signals = |play: &Play| ["nest.enable()", "nest.disable()"].map(|own| play.count(own));
    assert_eq!(signals(&play), [1, 0]);
    let jump = Controls { jump: true, ..IDLE };
    play.game.kit.health = 100.0;
    play.run(jump, 0.02).wait(0.1);
    assert_eq!(signals(&play), [1, 1]);
    endure(&mut play, 2.0);
    assert_eq!(signals(&play), [2, 1]);

    // On the stone nobody calls any more.
    play.game.kit.health = 100.0;
    let mut runs = walk(0.0);
    runs.is_fast = true;
    for _ in 0..80 {
        play.game.kit.health = 100.0;
        play.run(runs, 0.1);
    }
    assert!(play.player.feet().x > 900.0, "{}", play.player.feet());
    assert_eq!(signals(&play), [2, 2]);
    for id in play.game.find(LION) {
        hit(&mut play, id, 1000.0, harm::BULLET);
    }
    endure(&mut play, 5.0);
    assert!(lions(&play).is_empty());

    // Nobody comes where there is no sand.
    let mut stone = play_map([0.0; 3], map(Vec::new(), &[], &entities));
    stone.wait(5.0);
    assert_eq!(stone.count("nest.enable()"), 0);
    let always = [nest(&[("StartDisabled", "0")]), sample()];
    let mut stone = play_map([0.0; 3], map(Vec::new(), &[], &always));
    stone.wait(5.0);
    assert!(lions(&stone).is_empty());
}

/// Each second one more may come, but never more than wait below.
#[test]
fn a_nest_is_empty_for_a_while() {
    let keys = [
        ("StartDisabled", "0"),
        ("pool_start", "2"),
        ("pool_max", "3"),
        ("pool_regen_time", "6"),
        ("SpawnFrequency", "0.2"),
        ("OnAllSpawned", "log,Empty,,0,-1"),
        ("OnAllSpawnedDead", "log,Dead,,0,-1"),
    ];
    let entities = [nest(&keys), sample()];
    let mut play = on_sand([0.0, 0.0, 1.0], 900.0, Vec::new(), &entities);
    endure(&mut play, 5.5);
    assert_eq!(play.count("log.lion()"), 2);
    assert_eq!(play.count("log.empty()"), 1);
    for id in play.game.find(LION) {
        hit(&mut play, id, 1000.0, harm::BULLET);
    }
    endure(&mut play, 0.2);
    assert_eq!(play.count("log.dead()"), 1);
    endure(&mut play, 1.0);
    assert_eq!(play.count("log.lion()"), 3);
    assert_eq!(play.count("log.empty()"), 2);
}

/// Where they come out if the map does not leave that to the sand: at the nearest point of a group.
#[test]
fn a_nest_with_a_group_lets_them_out_at_its_points() {
    let hole = |origin: &'static str, group: &'static str| {
        let own = [("hinttype", "400"), ("Group", group)];
        thing("info_node_hint", origin, &own)
    };
    let keys = [
        ("StartDisabled", "0"),
        ("spawnflags", "0"),
        ("spawngroup", "house"),
        ("MaxLiveChildren", "1"),
    ];
    let entities = [
        nest(&keys),
        sample(),
        hole("800 0 5", "house"),
        hole("0 700 5", "house"),
        hole("0 300 5", "yard"),
    ];
    let mut play = on_sand([0.0, 0.0, 1.0], 900.0, Vec::new(), &entities);
    play.wait(0.3);
    let out = lions(&play);
    assert_eq!(out.len(), 1);
    assert!(out[0].truncate().distance(DVec2::new(0.0, 700.0)) < 2.0);
}

/// "Что мешает выйти на точке": then the next one is taken. A wall does not count, but whoever stands there does, and
/// something that no antlion can throw aside.
#[test]
fn a_point_in_use_lets_them_out_at_the_next_one() {
    let hole = |origin: &'static str| {
        let own = [("hinttype", "400"), ("Group", "house")];
        thing("info_node_hint", origin, &own)
    };
    let keys = [
        ("spawnflags", "0"),
        ("spawngroup", "house"),
        ("MaxLiveChildren", "1"),
    ];
    let cube = |mass| (vec![[[-20.0, -20.0, 0.0], [20.0, 20.0, 40.0]]], mass);
    let comes_near = |feet: [f64; 3], walls: Boxes, mass: f64, more: &[Pairs]| {
        let entities = [
            &[nest(&keys), sample(), hole("0 300 5"), hole("0 -700 5")],
            more,
        ]
        .concat();
        let mut play = weighed(feet, walls, &[cube(mass)], &entities);
        play.wait(1.0).game.signal("nest", "Enable");
        play.wait(0.3);
        let out = lions(&play);
        assert_eq!(out.len(), 1);
        out[0].y > 0.0
    };
    let feet = [0.0; 3];
    let block = [thing("func_physbox", "0 300 1", &[("model", "*1")])];
    assert!(comes_near(feet, Vec::new(), 50.0, &[]));
    assert!(comes_near(feet, Vec::new(), 100.0, &block));
    assert!(!comes_near(feet, Vec::new(), 600.0, &block));
    let narrow: Boxes = [-60.0, 30.0]
        .map(|x| [[x, 200.0, 0.0], [x + 30.0, 400.0, 100.0]])
        .into();
    assert!(comes_near(feet, narrow, 50.0, &[]));
    assert!(!comes_near(
        feet,
        Vec::new(),
        50.0,
        &[thing("npc_citizen", "20 300 1", &[])]
    ));
    assert!(!comes_near([0.0, 190.0, 0.0], Vec::new(), 50.0, &[]));
    assert!(comes_near([0.0, 150.0, 0.0], Vec::new(), 50.0, &[]));
    let thumper = thing("prop_thumper", "0 600 1", &[("EffectRadius", "400")]);
    assert!(!comes_near(feet, Vec::new(), 50.0, &[thumper]));
}

/// Nobody takes a point that is off, from the start or by a signal, until the map switches it on.
#[test]
fn a_nest_takes_no_points_that_are_off() {
    let hole = |name: &'static str, origin: &'static str, is_off: &'static str| {
        let own = [
            ("targetname", name),
            ("hinttype", "400"),
            ("Group", "house"),
            ("StartHintDisabled", is_off),
        ];
        thing("info_node_hint", origin, &own)
    };
    let out = |signals: &[(&str, &str)]| {
        let keys = [
            ("StartDisabled", "1"),
            ("spawnflags", "0"),
            ("spawngroup", "house"),
            ("MaxLiveChildren", "1"),
        ];
        let entities = [
            nest(&keys),
            sample(),
            hole("near", "0 300 5", "1"),
            hole("far", "800 0 5", "0"),
        ];
        let mut play = on_sand([0.0, 0.0, 1.0], 900.0, Vec::new(), &entities);
        for (name, input) in signals {
            play.game.signal(name, input);
        }
        play.wait(0.1).game.signal("nest", "Enable");
        play.wait(0.3);
        lions(&play)
            .first()
            .map(|own| own.truncate().round().to_array())
    };
    assert_eq!(out(&[]), Some([800.0, 0.0]));
    assert_eq!(out(&[("near", "EnableHint")]), Some([0.0, 300.0]));
    assert_eq!(out(&[("far", "DisableHint")]), None);
}

/// As on `d2_coast_01`, where the car changes how many come, how often and from where.
#[test]
fn signals_change_a_nest() {
    let keys = [
        ("StartDisabled", "0"),
        ("spawnflags", "2048"),
        ("pool_start", "0"),
        ("pool_regen_amount", "0"),
        ("pool_regen_time", "1000"),
        ("SpawnFrequency", "1000"),
        ("spawnradius", "1500"),
        ("fighttarget", "west"),
    ];
    let calm = [("targetname", "sample"), ("relationship", "!player D_NU 1")];
    let told = |signals: &[&'static str]| {
        let signals: Vec<_> = signals.iter().map(|own| ("OnMapSpawn", *own)).collect();
        let entities = [
            nest(&keys),
            thing(
                LION,
                "0 0 100",
                &[&calm[..], &[("spawnflags", "2564")]].concat(),
            ),
            thing("info_target", "-1700 0 1", &[("targetname", "west")]),
            thing("info_target", "1700 0 1", &[("targetname", "east")]),
            thing("logic_auto", "0 0 0", &signals),
        ];
        on_sand([0.0, 0.0, 1.0], 1900.0, Vec::new(), &entities)
    };
    let amount = "nest,SetPoolRegenAmount,3,0.5,-1";
    let time = "nest,SetPoolRegenTime,1,0.5,-1";
    let often = "nest,SetSpawnFrequency,0.5,0.5,-1";
    let radius = "nest,SetSpawnRadius,200,0.5,-1";
    let target = "nest,SetFightTarget,East,0.5,-1";

    assert_eq!(told(&[]).wait(6.0).count("log.lion()"), 0);
    // Without one of the three hardly anybody comes.
    for some in [[amount, time], [amount, often], [time, often]] {
        let count = told(&some).wait(6.0).count("log.lion()");
        assert!(count <= 1, "{some:?}: {count}");
    }
    let mut play = told(&[amount, time, often, radius, target]);
    let mut first = None;
    for _ in 0..300 {
        play.wait(0.01);
        first = first.or(lions(&play).first().copied());
    }
    let first = first.expect("it comes").truncate().length();
    assert!((120.0..210.0).contains(&first), "{first}");
    play.wait(5.0);
    assert_eq!(play.count("log.lion()"), 5, "so many live at once");
    let all = lions(&play);
    assert!(all.iter().all(|own| own.x > 400.0), "{all:?}");
}

/// Damaged maps let a pool grow by more than any number can hold.
#[test]
fn a_pool_never_overflows() {
    let keys = [
        ("StartDisabled", "0"),
        ("pool_start", "1"),
        ("pool_regen_amount", "1e30"),
    ];
    let entities = [nest(&keys), sample()];
    let mut play = on_sand([0.0, 0.0, 1.0], 900.0, Vec::new(), &entities);
    play.wait(5.0);
    assert!(play.count("log.lion()") > 1);
}

/// Nobody comes out of the sand around a thumper that is on, or near a place that repels them.
#[test]
fn they_come_when_the_thumper_is_off() {
    let thumper = thing(
        THUMPER,
        "0 0 1",
        &[("targetname", "thumper"), ("dustscale", "Small Thumper")],
    );
    let auto = |second: &'static str| vec![("classname", "logic_auto"), ("OnMapSpawn", second)];
    let entities = [
        nest(&[("StartDisabled", "0")]),
        sample(),
        thumper,
        auto("thumper,Disable,,10,-1"),
    ];
    let mut play = on_sand([0.0, 0.0, 1.0], 1900.0, Vec::new(), &entities);
    let log = watch(&mut play, IDLE, 9.9);
    assert!(lions(&play).is_empty());
    // It hits the ground each 2.8 seconds.
    let hits = sounds(&log, "coast.thumper_hit");
    assert_eq!(hits.len(), 3);
    assert_near(hits[1] - hits[0], 2.8, 0.02);
    assert_eq!(sounds(&log, "coast.thumper_dust").len(), 3);
    let hums =
        |event: &Event| matches!(event, Event::Hums(name) if name == "coast.thumper_ambient");
    assert_eq!(log.iter().filter(|(.., event)| hums(event)).count(), 1);
    let mut log = watch(&mut play, IDLE, 0.5);
    log.extend(endure(&mut play, 3.0));
    assert_eq!(sounds(&log, "coast.thumper_shutdown").len(), 1);
    assert!(sounds(&log, "coast.thumper_hit").is_empty());
    assert!(!lions(&play).is_empty());

    let repels = thing(
        "point_antlion_repellant",
        "0 0 1",
        &[("repelradius", "700")],
    );
    let entities = [nest(&[("StartDisabled", "0")]), sample(), repels];
    let mut play = on_sand([0.0, 0.0, 1.0], 1900.0, Vec::new(), &entities);
    play.wait(5.0);
    assert!(lions(&play).is_empty());
}

/// They stay outside of its circle, rage there, and go on when it is off. Whoever is in it when it begins
/// runs out.
#[test]
fn a_thumper_keeps_them_away() {
    let thumper = |more: &[(&'static str, &'static str)]| {
        let own = [
            ("targetname", "thumper"),
            ("EffectRadius", "700"),
            ("dustscale", "256"),
        ];
        thing(THUMPER, "0 0 1", &[&own, more].concat())
    };
    let auto = vec![
        ("classname", "logic_auto"),
        ("OnMapSpawn", "thumper,Disable,,12,-1"),
        ("OnMapSpawn", "thumper,Enable,,17,-1"),
    ];
    let entities = [thumper(&[]), one("1000 0 1", &[]), auto];
    let mut play = on_sand([0.0, 0.0, 1.0], 1900.0, Vec::new(), &entities);
    let mut nearest = f64::MAX;
    let mut angles = Vec::new();
    for _ in 0..115 {
        endure(&mut play, 0.1);
        let own = feet(&play, LION);
        nearest = nearest.min(own.length());
        angles.push(own.y.atan2(own.x).to_degrees());
    }
    assert!((700.0..900.0).contains(&nearest), "{nearest}");
    assert_eq!(play.game.kit.health, 100.0);
    let spread = angles.iter().fold(0.0_f64, |most, own| most.max(own.abs()));
    assert!(spread > 5.0, "it walks to and fro: {spread}");
    let log = endure(&mut play, 5.0);
    assert!(!blows(&log).is_empty());
    let log = endure(&mut play, 1.0);
    assert!(feet(&play, LION).length() < 700.0);
    assert_eq!(sounds(&log, "coast.thumper_startup").len(), 1);
    // It may still strike whom it stands beside, but as soon as the player is gone it goes.
    play.player = {
        let mut player = play.player.clone();
        player.teleport(DVec3::new(-300.0, 0.0, 1.05), DVec3::ZERO, &play.game.world);
        player
    };
    endure(&mut play, 6.0);
    assert!(feet(&play, LION).length() > 700.0, "{}", feet(&play, LION));
}

/// Whoever has nothing to do in the circle leaves it too.
#[test]
fn nobody_stays_near_a_thumper() {
    let calm = one("300 0 1", &[("relationship", "!player D_NU 1")]);
    let thumper = thing(THUMPER, "0 0 1", &[("EffectRadius", "700")]);
    let mut play = on_sand([0.0, 0.0, 1.0], 1900.0, Vec::new(), &[calm, thumper]);
    play.wait(4.0);
    assert!(feet(&play, LION).length() > 700.0, "{}", feet(&play, LION));
}

/// It runs to the player, strikes from near, and each strike takes 5.
#[test]
fn it_runs_to_the_player_and_strikes() {
    let mut own = one("700 0 1", &[("OnFoundEnemy", "log,Enemy,,0,-1")]);
    own.push(("OnDamaged", "log,Hurt,,0,-1"));
    let auto = vec![
        ("classname", "logic_auto"),
        ("OnMapSpawn", "npc_antlion,DisableJump,,0,-1"),
    ];
    let mut play = on_sand([0.0, 0.0, 1.0], 900.0, Vec::new(), &[own, auto]);
    let log = endure(&mut play, 8.0);
    assert_eq!(play.count("log.enemy()"), 1);
    assert!(!sounds(&log, "NPC_Antlion.Footstep").is_empty());
    assert!(sounds(&log, "NPC_Antlion.JumpTouch").is_empty());
    let blows = blows(&log);
    assert!(blows.len() > 2, "{blows:?}");
    // 700 units, 355 a second, and then the movement.
    assert!((2.0..4.0).contains(&blows[0].0), "{blows:?}");
    assert!(blows.iter().all(|(_, amount)| *amount == 5.0));
    assert!(blows.windows(2).all(|two| two[1].0 - two[0].0 > 1.0));
    let strikes = sounds(&log, "NPC_Antlion.MeleeAttackSingle");
    // One after another, without a pause.
    assert!(
        strikes
            .windows(2)
            .all(|two| (1.4..1.7).contains(&(two[1] - two[0]))),
        "{strikes:?}"
    );

    let id = only(&play, LION);
    assert!(!hit(&mut play, id, 29.0, harm::BULLET));
    assert!(hit(&mut play, id, 2.0, harm::BULLET));
    play.wait(1.0);
    assert!(lions(&play).is_empty());
}

/// It feels the player behind a wall as far as `eludedist` says, also one who stands still.
#[test]
fn it_hears_through_walls() {
    let wall = vec![[[200.0, -1900.0, 0.0], [220.0, 1900.0, 300.0]]];
    let found = [("OnFoundEnemy", "log,Enemy,,0,-1")];
    let hears = |more: &[(&'static str, &'static str)]| {
        let own = one("1300 0 1", &[&found[..], more].concat());
        let mut play = on_sand([0.0, 0.0, 1.0], 1900.0, wall.clone(), &[own]);
        play.wait(1.5).count("log.enemy()")
    };
    assert_eq!(hears(&[]), 1);
    assert_eq!(hears(&[("eludedist", "1024")]), 0);
}

/// A thin wall is between them, and a way leads around it: it does not strike at the wall.
#[test]
fn it_goes_around_a_wall_and_does_not_strike_at_it() {
    let wall = vec![[[20.0, -150.0, 0.0], [28.0, 150.0, 200.0]]];
    let calm = [("spawnflags", "0")];
    let mut play = on_sand([0.0, 0.0, 1.0], 1900.0, wall, &[one("110 0 1", &calm)]);
    let node = |n: usize| {
        Some([
            (n % 17) as f32 * 100.0 - 800.0,
            (n / 17) as f32 * 100.0 - 800.0,
            1.0,
        ])
    };
    // No way leads through the wall.
    let is_wall = |n: usize| n % 17 == 8 && (7..10).contains(&(n / 17));
    let right = (0..17 * 17).filter(|n| n % 17 < 16 && !is_wall(*n));
    let right = right.map(|n| [n, n + 1]);
    let up = (0..17 * 16).map(|n| [n, n + 17]);
    play.game.timing.graph = Some(Graph {
        nodes: (0..17 * 17).map(node).collect(),
        links: right.chain(up).collect(),
    });
    let id = only(&play, LION);
    play.game.signal(LION, "DisableJump");
    let mut log = Vec::new();
    for _ in 0..15 {
        play.game.kit.health = 100.0;
        log.extend(watch(&mut play, IDLE, 1.0));
    }
    let hits = blows(&log).len();
    let strikes = heard_of(&log, id, "NPC_Antlion.MeleeAttackSingle");
    assert!(
        hits > 0 && strikes <= hits + 2,
        "{strikes} strikes, {hits} hits"
    );
}

/// The map can send it to the player as to any other thing.
#[test]
fn it_goes_to_the_player_when_the_map_wants_that() {
    let keys = [("targetname", "lion"), ("relationship", "!player D_NU 1")];
    let auto = thing(
        "logic_auto",
        "0 0 0",
        &[("OnMapSpawn", "lion,FightToPosition,!player,0,-1")],
    );
    let entities = [one("400 0 1", &keys), auto];
    let mut play = on_sand([900.0, 0.0, 1.0], 1900.0, Vec::new(), &entities);
    play.wait(4.0);
    let x = feet(&play, LION).x;
    assert!(x > 700.0, "{x}");
}

/// It jumps from afar, and comes down on the player: that hurts and pushes.
#[test]
fn it_jumps_at_the_player() {
    let mut play = on_sand([0.0, 0.0, 1.0], 1900.0, Vec::new(), &[one("800 0 1", &[])]);
    let id = only(&play, LION);
    let (mut highest, mut fastest) = (0.0_f64, 0.0_f64);
    let mut log = Vec::new();
    for _ in 0..350 {
        play.game.kit.health = 100.0;
        log.extend(watch(&mut play, IDLE, 0.01));
        highest = highest.max(feet(&play, LION).z);
        if heard_of(&log, id, "NPC_Antlion.JumpTouch") == 1 {
            fastest = fastest.max(play.player.velocity().truncate().length());
        }
    }
    assert!(highest > 80.0, "{highest}");
    assert_eq!(heard_of(&log, id, "NPC_Antlion.JumpTouch"), 1);
    assert_eq!(heard_of(&log, id, "NPC_Antlion.Land"), 1);
    assert_eq!(blows(&log)[0].1, 6.0);
    assert!(fastest > 100.0, "{fastest}");
    // It has its wings open only in the air.
    let wings = |event: &Event| matches!(event, Event::Hums(name) | Event::Quiet(name) if name == "NPC_Antlion.WingsOpen");
    assert_eq!(log.iter().filter(|(.., event)| wings(event)).count(), 2);

    // Not in a place without room above it.
    let roof = vec![[[-1900.0, -1900.0, 100.0], [1900.0, 1900.0, 120.0]]];
    let mut low = on_sand([0.0, 0.0, 1.0], 1900.0, roof, &[one("800 0 1", &[])]);
    for _ in 0..30 {
        endure(&mut low, 0.1);
        assert!(feet(&low, LION).z < 10.0);
    }
}

/// Where nothing else leads it jumps down, across or up, again and again.
#[test]
fn it_jumps_where_no_way_leads() {
    // The player stands on a block that is too high to climb.
    let block = vec![[[-150.0, -150.0, 0.0], [150.0, 150.0, 130.0]]];
    let mut play = on_sand([0.0, 0.0, 130.0], 1900.0, block, &[one("900 0 1", &[])]);
    let log = endure(&mut play, 10.0);
    assert!(feet(&play, LION).z > 120.0, "{}", feet(&play, LION));
    assert!(!blows(&log).is_empty());
}

/// The gravity gun throws it on its back without any harm. There it takes twice as much.
#[test]
fn on_its_back_it_is_soft() {
    let mut play = on_sand([0.0, 0.0, 1.0], 900.0, Vec::new(), &[one("700 0 1", &[])]);
    let id = only(&play, LION);
    play.wait(0.2);
    let before = feet(&play, LION);
    assert!(!hit(&mut play, id, 1.0, harm::PULSE));
    assert_eq!(play.game.health_left(id), Some(30.0));
    let log = endure(&mut play, 3.0);
    let after = feet(&play, LION);
    assert!(after.x - before.x > 40.0, "{before} {after}");
    assert!(sounds(&log, "NPC_Antlion.Footstep").is_empty());
    assert!(!hit(&mut play, id, 10.0, harm::BULLET));
    assert_eq!(play.game.health_left(id), Some(10.0));
    // Then it comes again.
    let log = endure(&mut play, 6.0);
    assert!(!blows(&log).is_empty());
    assert!(!hit(&mut play, id, 8.0, harm::BULLET));
    assert_eq!(play.game.health_left(id), Some(2.0));
}

/// Nobody hurts one that is still in the sand.
#[test]
fn one_that_waits_below_comes_when_the_map_calls() {
    let own = [("startburrowed", "1"), ("targetname", "lion")];
    let auto = vec![
        ("classname", "logic_auto"),
        ("OnMapSpawn", "lion,Unburrow,,2,-1"),
    ];
    let mut play = on_sand(
        [0.0, 0.0, 1.0],
        900.0,
        Vec::new(),
        &[one("600 0 -9", &own), auto],
    );
    let id = only(&play, LION);
    play.wait(1.9);
    assert!(lions(&play).is_empty());
    hit(&mut play, id, 1000.0, harm::BULLET);
    play.wait(0.4);
    assert_eq!(lions(&play).len(), 1);
    assert_near(feet(&play, LION).z, 1.0, 0.1);
    hit(&mut play, id, 1000.0, harm::BULLET);
    assert_eq!(play.game.health_left(id), Some(30.0));
    play.wait(0.6);
    assert!(hit(&mut play, id, 1000.0, harm::BULLET));
}

/// Bit 65536: whoever is too far away it leaves alone, but only on sand it can get away.
#[test]
fn it_digs_itself_in_when_its_foe_is_too_far() {
    let own = [("spawnflags", "65536"), ("eludedist", "500")];
    let mut play = on_sand([0.0, 0.0, 1.0], 900.0, Vec::new(), &[one("700 0 1", &own)]);
    let log = watch(&mut play, IDLE, 3.0);
    assert!(
        sounds(&log, "NPC_Antlion.BurrowIn").is_empty(),
        "it knows of nobody"
    );
    let id = only(&play, LION);
    hit(&mut play, id, 1.0, harm::BULLET);
    let log = watch(&mut play, IDLE, 3.0);
    assert_eq!(sounds(&log, "NPC_Antlion.BurrowIn").len(), 1);
    assert!(lions(&play).is_empty() && play.game.find(LION).is_empty());
    let mut stone = play_map([0.0; 3], map(Vec::new(), &[], &[one("700 0 1", &own)]));
    let id = only(&stone, LION);
    hit(&mut stone, id, 1.0, harm::BULLET);
    let log = watch(&mut stone, IDLE, 3.0);
    assert!(sounds(&log, "NPC_Antlion.BurrowIn").is_empty());
    assert_eq!(lions(&stone).len(), 1);
}

#[test]
fn it_drowns_in_deep_water() {
    let dies = |surface: f32| {
        let own = one("600 0 1", &[("OnDeath", "log,Dead,,0,-1")]);
        let mut map = map(vec![beach(900.0)], &[], &[own]);
        pools::flood(&mut map, surface);
        let mut play = play_map([0.0; 3], map);
        endure(&mut play, 2.5);
        play.count("log.dead()")
    };
    assert_eq!([dies(50.0), dies(20.0)], [1, 0]);
}

/// `antlion_allied`: they leave the player alone, and fight others as before.
#[test]
fn friends_of_the_player_only_fight_others() {
    let state = |value: &'static str| {
        let own = [
            ("globalstate", "antlion_allied"),
            ("initialstate", value),
            ("spawnflags", "1"),
        ];
        thing("env_global", "0 0 0", &own)
    };
    let zombie = thing(ZOMBIE, "0 900 1", &[]);
    let entities = |value| [state(value), one("300 0 1", &[]), zombie.clone()];
    let mut play = on_sand([0.0, 0.0, 1.0], 1900.0, Vec::new(), &entities("1"));
    let foe = only(&play, ZOMBIE);
    watch(&mut play, IDLE, 1.0);
    assert_eq!(play.game.foe_of(only(&play, LION)), Some(foe));
    let mut play = on_sand([0.0, 0.0, 1.0], 1900.0, Vec::new(), &entities("0"));
    watch(&mut play, IDLE, 1.0);
    assert_eq!(play.game.foe_of(only(&play, LION)), Some(PLAYER));
}

/// They do not all come from one side, even if they are all there at first.
#[test]
fn many_of_them_come_from_several_sides() {
    let auto = vec![
        ("classname", "logic_auto"),
        ("OnMapSpawn", "npc_antlion,DisableJump,,0,-1"),
    ];
    let places = ["900 0 1", "900 150 1", "900 -150 1"];
    let mut entities: Vec<_> = places.map(|origin| one(origin, &[])).into();
    entities.push(auto);
    let mut play = on_sand([0.0, 0.0, 1.0], 1900.0, Vec::new(), &entities);
    let mut angles = [0.0_f64; 2];
    for _ in 0..40 {
        endure(&mut play, 0.1);
        for own in lions(&play).iter().filter(|own| own.length() < 300.0) {
            let angle = own.y.atan2(own.x).to_degrees();
            angles = [angles[0].min(angle), angles[1].max(angle)];
        }
    }
    assert!(angles[0] < -80.0 && angles[1] > 80.0, "{angles:?}");
}

/// The others wait for their turn.
#[test]
fn only_three_strike_at_once() {
    let places = [
        "180 0 1",
        "90 156 1",
        "-90 156 1",
        "-180 0 1",
        "-90 -156 1",
        "90 -156 1",
    ];
    let entities: Vec<_> = places.map(|origin| one(origin, &[])).into();
    let mut play = on_sand([0.0, 0.0, 1.0], 1900.0, Vec::new(), &entities);
    let log = endure(&mut play, 12.0);
    let strikes = sounds(&log, "NPC_Antlion.MeleeAttackSingle");
    // Each takes 1.5 seconds.
    let at_once = strikes.iter().map(|own| {
        let same = strikes
            .iter()
            .filter(|other| (*own..*own + 1.45).contains(other));
        same.count()
    });
    assert_eq!(at_once.max(), Some(3), "{strikes:?}");
}

/// Its foe is too far away for one jump, and in between it cannot walk.
#[test]
fn it_jumps_twice_over_a_high_plain() {
    let plain = vec![[[600.0, -1900.0, 0.0], [1400.0, 1900.0, 130.0]]];
    let mut play = on_sand([0.0, 0.0, 1.0], 1900.0, plain, &[one("1700 0 1", &[])]);
    let mut highest = 0.0_f64;
    let mut log = Vec::new();
    for _ in 0..120 {
        log.extend(endure(&mut play, 0.1));
        let id = only(&play, LION);
        if heard_of(&log, id, "NPC_Antlion.Land") == 1 {
            highest = highest.max(feet(&play, LION).z);
        }
    }
    assert!(highest > 129.0 && !blows(&log).is_empty(), "{highest}");
}

/// What carries it ahead knows nothing of the ground, and it has to stay on top of that.
#[test]
fn a_lunge_does_not_end_in_the_ground() {
    let block = vec![[[-100.0, -100.0, 0.0], [100.0, 100.0, 13.0]]];
    let auto = vec![
        ("classname", "logic_auto"),
        ("OnMapSpawn", "npc_antlion,DisableJump,,0,-1"),
    ];
    let entities = [one("700 0 1", &[]), auto];
    let mut play = on_sand([0.0, 0.0, 13.0], 900.0, block, &entities);
    let mut climbs = 0;
    for _ in 0..60 {
        endure(&mut play, 0.1);
        let own = feet(&play, LION);
        if own.x < 90.0 {
            assert_near(own.z, 13.0, 0.5);
            climbs += 1;
        }
    }
    assert!(climbs > 10, "{climbs}");
}

/// Nobody stays on the back of another one.
#[test]
fn whoever_falls_on_another_one_slides_off() {
    let calm = [("relationship", "!player D_NU 1")];
    let entities = [one("600 0 1", &calm), one("610 0 300", &calm)];
    let mut play = on_sand([0.0, 0.0, 1.0], 900.0, Vec::new(), &entities);
    play.wait(3.0);
    let all = play.game.find(LION);
    let feet = all
        .iter()
        .map(|id| play.game.whereabouts(*id).unwrap().bounds[0].z);
    let feet: Vec<_> = feet.collect();
    assert!(
        feet.len() == 2 && feet.iter().all(|own| *own < 3.0),
        "{feet:?}"
    );
}

/// Nor does it stay on the head of the player.
#[test]
fn whoever_falls_on_the_player_slides_off() {
    let calm = [("relationship", "!player D_NU 1")];
    let mut play = on_sand([0.0, 0.0, 1.0], 900.0, Vec::new(), &[one("0 0 300", &calm)]);
    play.wait(3.0);
    let end = feet(&play, LION).z;
    assert!(end < 3.0, "{end}");
}

/// The hammer does not stop at once and does not go at full speed at once, but its circle changes at once.
/// What the map switches off at its start has never run.
#[test]
fn a_thumper_sets_out_and_comes_to_rest() {
    let own = [
        ("targetname", "thumper"),
        ("OnThumped", "log,Thumped,,0,-1"),
    ];
    let auto = vec![
        ("classname", "logic_auto"),
        ("OnMapSpawn", "thumper,Disable,,6,-1"),
        ("OnMapSpawn", "thumper,Disable,,7,-1"),
        ("OnMapSpawn", "thumper,Enable,,12,-1"),
        ("OnMapSpawn", "thumper,Enable,,13,-1"),
    ];
    let mut play = on_sand(
        [0.0; 3],
        900.0,
        Vec::new(),
        &[thing(THUMPER, "0 300 1", &own), auto],
    );
    let log = watch(&mut play, IDLE, 22.0);
    let hits = play.heard("log.thumped()");
    let (first, later) = hits.split_at(hits.partition_point(|time| *time < 6.0));
    assert!(first.len() == 2 && later.len() > 1, "{hits:?}");
    assert!((14.8..18.0).contains(&later[0]), "{hits:?}");
    assert_eq!(sounds(&log, "coast.thumper_shutdown").len(), 1);
    assert_eq!(sounds(&log, "coast.thumper_startup").len(), 1);
    let hum = |own: &str| {
        let is_it = |event: &Event| match event {
            Event::Hums(name) => own == "on" && name == "coast.thumper_ambient",
            Event::Quiet(name) => own == "off" && name == "coast.thumper_ambient",
            _ => false,
        };
        let all = log.iter().filter(|(.., event)| is_it(event));
        all.map(|(time, ..)| *time).collect::<Vec<_>>()
    };
    assert_eq!([hum("on").len(), hum("off").len()], [2, 1]);
    assert_near(hum("off")[0], 6.0, 0.05);
    assert_near(hum("on")[1], 14.8, 0.05);
    // Each blow shakes the ground, from this distance with 1.4 units at most.
    let far = (0..300).map(|_| {
        play.step(IDLE, false);
        play.game.shaken(1.0).truncate().abs().max_element()
    });
    let far = far.fold(0.0, f64::max);
    assert!(far > 0.3 && far < 1.41, "{far}");

    let auto = vec![
        ("classname", "logic_auto"),
        ("OnMapSpawn", "thumper,Disable,,0,-1"),
    ];
    let mut quiet = on_sand(
        [0.0; 3],
        900.0,
        Vec::new(),
        &[thing(THUMPER, "0 300 1", &own), auto],
    );
    let log = watch(&mut quiet, IDLE, 8.0);
    assert!(sounds(&log, "coast.thumper_shutdown").is_empty());
    assert_eq!(quiet.count("log.thumped()"), 0);
}

/// Two that are in the same place part.
#[test]
fn nobody_stands_in_another_one() {
    let calm = [("relationship", "!player D_NU 1")];
    let entities = [one("600 0 1", &calm), one("600 0 1", &calm)];
    let mut play = on_sand([0.0, 0.0, 1.0], 900.0, Vec::new(), &entities);
    play.wait(1.5);
    let out = lions(&play);
    assert!(out.len() == 2 && out[0].distance(out[1]) > 55.0, "{out:?}");
}

/// The second one wants to come from the left behind the player, but there it would have to stand on a
/// block that is too high for a step.
#[test]
fn whoever_cannot_come_from_a_side_comes_straight() {
    let pillar = vec![[[-225.0, 116.0, 0.0], [-25.0, 316.0, 40.0]]];
    let auto = vec![
        ("classname", "logic_auto"),
        ("OnMapSpawn", "npc_antlion,DisableJump,,0,-1"),
    ];
    let entities = [one("900 0 1", &[]), one("900 150 1", &[]), auto];
    let mut play = on_sand([0.0, 0.0, 1.0], 1900.0, pillar, &entities);
    endure(&mut play, 4.0);
    let out = lions(&play);
    assert!(out.iter().all(|own| own.length() < 160.0), "{out:?}");
}

/// Bullets leave it whole.
#[test]
fn an_explosion_tears_it_to_pieces() {
    let killed = |kind| {
        let mut play = on_sand([600.0, 0.0, 1.0], 900.0, Vec::new(), &[one("0 0 1", &[])]);
        play.wait(0.1);
        let id = play.game.find(LION)[0];
        hit(&mut play, id, 1000.0, kind);
        let mut has_burst = false;
        for _ in 0..3 {
            let mut events = play.game.events().iter();
            has_burst |= events.any(|(_, event)| matches!(event, Event::Sprays { .. }));
            play.wait(0.01);
        }
        assert!(lions(&play).is_empty());
        let pieces = play.game.find("prop_physics").len();
        play.wait(10.5);
        assert!(play.game.find("prop_physics").is_empty());
        (has_burst, pieces)
    };
    assert_eq!(killed(harm::BLAST), (true, 9));
    assert_eq!(killed(harm::BULLET), (false, 0));
}
