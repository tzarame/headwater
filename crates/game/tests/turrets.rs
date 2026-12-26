//! Turrets on three legs. `docs/behaviour/helicopter.md`, section 14.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::DVec3;
use headwater_formats::graph::Graph;
use headwater_game::{Id, PLAYER, harm};
use headwater_world::matter::Matter;
use headwater_world::timing::Pace;

use common::{IDLE, Play, assert_near, look};
use fights::*;

const TURRET: &str = "npc_turret_floor";
const LION: &str = "npc_antlion";
const SHOTS: &str = "NPC_FloorTurret.ShotSounds";
const SIGNALS: [(&str, &str); 4] = [
    ("OnTipped", "log,Tipped,,0,-1"),
    ("OnDeploy", "log,Deployed,,0,-1"),
    ("OnPhysGunPickup", "log,Taken,,0,-1"),
    ("OnPhysGunDrop", "!activator,Enable,,0,-1"),
];

fn turret(origin: &'static str, more: &[(&'static str, &'static str)]) -> Pairs {
    thing(TURRET, origin, &[more, &SIGNALS].concat())
}

/// All turrets are boxes that stand on the floor and weigh 100 kilograms.
fn start(feet: [f64; 3], things: &[Pairs]) -> Play {
    start_with(Vec::new(), feet, things)
}

fn start_with(walls: Vec<[[f64; 3]; 2]>, feet: [f64; 3], things: &[Pairs]) -> Play {
    let map = map(walls, &[], things);
    let all = map.entities.iter().enumerate();
    let turrets = all.filter(|(_, own)| own.class() == TURRET.as_bytes());
    let turrets: Vec<_> = turrets.map(|(n, _)| n).collect();
    play_changed(feet, map, |solids| {
        for shape in &mut solids.entities {
            if turrets.contains(&shape.entity) {
                let ends = [[-14.0, -14.0, 0.0], [14.0, 14.0, 60.0]];
                let corner =
                    |n: usize| DVec3::from([0, 1, 2].map(|axis| ends[n >> axis & 1][axis]));
                shape.pieces = vec![(0..8).map(corner).collect()];
            }
        }
        for own in turrets {
            let matter = Matter {
                mass: 100.0,
                inertia: 1.0,
                damping: 0.0,
                spin_damping: 0.0,
                friction: 0.8,
                elasticity: 0.25,
                density: 2000.0,
            };
            solids.matter.insert(own, matter);
        }
    })
}

/// How far it leans, in degrees.
fn leans(play: &Play) -> f64 {
    let up = play.seen(1)[0].turn * DVec3::Z;
    up.angle_between(DVec3::Z).to_degrees()
}

fn blast(play: &mut Play, id: Id, from: DVec3) {
    let blow = headwater_game::Blow {
        amount: 50.0,
        kind: harm::BLAST,
        from: Some(from),
        at: None,
        by: PLAYER,
    };
    play.game.hurt(id, blow);
}

/// It shoots at whoever is before it and near enough, until it has seen nobody for three seconds.
#[test]
fn it_shoots_at_whom_it_sees() {
    let mut play = start([800.0, 200.0, 0.0], &[turret("0 0 0", &[])]);
    let log = endure(&mut play, 4.0);
    let shots = sounds(&log, SHOTS);
    assert!((0.7..1.3).contains(&shots[0]), "{}", shots[0]);
    let rate = (shots.len() - 1) as f64 / (shots[shots.len() - 1] - shots[0]);
    assert_near(rate, 15.0, 0.5);
    let hits = blows(&log);
    assert!(hits.len() > 5 && hits.iter().all(|blow| blow.1 == 3.0));
    assert_eq!(sounds(&log, "NPC_FloorTurret.Alert").len(), 1);
    assert_eq!(play.count("log.deployed()"), 1);
    assert!(leans(&play) < 1.0);

    let world = &play.game.world;
    play.player
        .teleport(DVec3::new(-300.0, 0.0, 0.0), DVec3::ZERO, world);
    let from = play.game.time(1.0);
    let log = endure(&mut play, 4.0);
    assert!(sounds(&log, SHOTS).iter().all(|shot| *shot < from + 0.5));
    let [closes] = sounds(&log, "NPC_FloorTurret.Retire")[..] else {
        panic!("{:?}", sounds(&log, "NPC_FloorTurret.Retire"));
    };
    assert_near(closes - from, 3.0, 0.3);

    for feet in [[1500.0, 0.0, 0.0], [100.0, 300.0, 0.0]] {
        let mut play = start(feet, &[turret("0 0 0", &[])]);
        let log = endure(&mut play, 2.0);
        assert_eq!(sounds(&log, SHOTS), [], "{feet:?}");
    }
    let off = turret("0 0 0", &[("spawnflags", "64")]);
    let log = endure(&mut start([800.0, 0.0, 0.0], &[off]), 2.0);
    assert_eq!(sounds(&log, SHOTS), []);
}

/// The map can take whom it shoots at away in any step.
#[test]
fn it_forgets_whoever_is_gone() {
    let zombie = thing("npc_zombie", "600 0 0", &[]);
    let mut play = start(
        [-800.0, 0.0, 0.0],
        &[turret("0 0 0", &[("spawnflags", "512")]), zombie],
    );
    while sounds(&endure(&mut play, 0.05), SHOTS).is_empty() {
        assert!(play.game.time(1.0) < 5.0);
    }
    play.game.signal("npc_zombie", "Kill");
    let from = play.game.time(1.0);
    let log = endure(&mut play, 1.0);
    assert!(sounds(&log, SHOTS).iter().all(|shot| *shot < from + 0.05));
}

/// Bullets do nothing to it, an explosion throws it over. Set up again it goes on.
#[test]
fn it_falls_and_is_set_up_again() {
    let mut play = start([-60.0, 0.0, 0.0], &[turret("0 0 0", &[])]);
    play.wait(0.5);
    let id = only(&play, TURRET);
    for _ in 0..50 {
        hit(&mut play, id, 100.0, harm::BULLET);
    }
    endure(&mut play, 1.0);
    assert!(leans(&play) < 1.0);
    blast(&mut play, id, DVec3::new(-80.0, 0.0, 30.0));
    let log = endure(&mut play, 3.0);
    assert!(leans(&play) > 60.0, "{}", leans(&play));
    assert_eq!(play.count("log.tipped()"), 1);
    let [alarm] = sounds(&log, "NPC_FloorTurret.Alarm")[..] else {
        panic!("no alarm");
    };
    let [dies] = sounds(&log, "NPC_FloorTurret.Die")[..] else {
        panic!("it lives");
    };
    assert_near(dies - alarm, 1.5, 0.02);
    let last = sounds(&log, SHOTS).last().copied();
    assert!(last.is_some_and(|last| last < dies));

    // With the use key it gets into the hands, however heavy it is, and stands before the player.
    let place = play.game.whereabouts(id).unwrap().bounds;
    let way = place[0].midpoint(place[1]) - play.player.eyes();
    let pitch = -way.z.atan2(way.truncate().length()).to_degrees();
    let yaw = way.y.atan2(way.x).to_degrees();
    play.press(pitch as f32, yaw as f32);
    assert_eq!(play.count("log.taken()"), 1);
    let log = watch(&mut play, look(0.0, 90.0, 0.0), 1.5);
    assert_eq!(sounds(&log, SHOTS), []);
    assert!(leans(&play) < 5.0, "{}", leans(&play));
    assert_eq!(play.count("log.deployed()"), 0);
    play.press(0.0, 90.0);
    play.wait(0.7);
    assert!(!play.game.is_holding() && leans(&play) < 1.0);
    let [min, _] = play.game.whereabouts(id).unwrap().bounds;
    assert!(min.z.abs() < 1.0, "{min}");
    assert_eq!(play.count("log.deployed()"), 1);
    let ahead = play.seen(1)[0].turn * DVec3::X;
    assert!(ahead.y > 0.99, "{ahead}");
}

/// Relations of the map make it a friend of the player. Its bullets spare the player, and it stops soldiers.
#[test]
fn a_friend_shoots_at_soldiers() {
    let relation = |subject, target, how| {
        let own = [
            ("subject", subject),
            ("target", target),
            ("disposition", how),
            ("StartActive", "1"),
            ("rank", "99"),
        ];
        thing("ai_relationship", "0 0 0", &own)
    };
    let friend = |more: &[(&'static str, &'static str)]| {
        turret("0 0 0", &[&[("targetname", "buddy")], more].concat())
    };
    let gun = ("additionalequipment", "weapon_smg1");
    let relations = [
        relation("buddy", "!player", "3"),
        relation("buddy", SOLDIER, "1"),
        relation(SOLDIER, "buddy", "1"),
    ];
    let soldier = thing(SOLDIER, "600 0 0", &[gun, ("angles", "0 180 0")]);
    let mut play = start(
        [-1900.0, 0.0, 0.0],
        &[&[friend(&[]), soldier], &relations[..]].concat(),
    );
    let log = endure(&mut play, 4.0);
    assert!(sounds(&log, SHOTS).len() > 10);
    assert!(play.game.enemies().all(|own| own.1 != SOLDIER));
    assert_eq!(blows(&log), []);

    // The player before it: it holds its fire, and has nobody to shoot at anyway.
    let mut play = start(
        [300.0, 0.0, 0.0],
        &[&[friend(&[])], &relations[..]].concat(),
    );
    let log = endure(&mut play, 2.0);
    assert_eq!(sounds(&log, SHOTS), []);

    // From behind he pushes it over.
    let soldier = thing(SOLDIER, "-500 0 0", &[gun]);
    let mut play = start(
        [-1900.0, 1800.0, 0.0],
        &[&[friend(&[]), soldier], &relations[..]].concat(),
    );
    endure(&mut play, 8.0);
    assert_eq!(play.count("log.tipped()"), 1);
}

/// The player is north of a wall and in the sight of a turret, a friend of the squad south of it. The way leads around the
/// western end. He goes no farther than nobody sees him, until the turret lies. Whoever stands in its sight warns of
/// it and runs behind the wall.
#[test]
fn friends_leave_it_to_the_player() {
    let run = |friend: &'static str| {
        let keys = [
            ("targetname", "friend"),
            ("squadname", "player_squad"),
            ("additionalequipment", "weapon_smg1"),
        ];
        let things = [
            turret("600 100 0", &[("angles", "0 180 0")]),
            thing("npc_citizen", friend, &keys),
        ];
        let wall = vec![[[-100.0, -100.0, 0.0], [500.0, -80.0, 200.0]]];
        let mut play = start_with(wall, [0.0, 60.0, 0.0], &things);
        let run = Pace {
            seconds: 0.6,
            loops: true,
            speed: 200.0,
            ..Pace::default()
        };
        for number in 0..things.len() * 3 {
            let known = play.game.timing.movements.entry(number).or_default();
            for name in ["run_holding_all", "run_aiming_all"] {
                known.insert(name.to_owned(), run.clone());
            }
        }
        let nodes = [
            [0.0, -200.0],
            [-150.0, -200.0],
            [-150.0, 100.0],
            [0.0, 150.0],
        ];
        play.game.timing.graph = Some(Graph {
            nodes: nodes.map(|[x, y]| Some([x, y, 0.0])).to_vec(),
            links: vec![[0, 1], [1, 2], [2, 3]],
        });
        let id = play.game.find("friend")[0];
        let log = endure(&mut play, 5.0);
        (play, id, log)
    };
    let place = |play: &Play, id: Id| {
        let [min, max] = play.game.whereabouts(id).unwrap().bounds;
        min.midpoint(max)
    };
    let warns = "npc_citizen.turret";
    for (friend, is_seen) in [("0 -200 1", false), ("-140 60 1", true)] {
        let (mut play, id, log) = run(friend);
        let own = place(&play, id);
        assert!(own.y < -100.0, "{own}");
        assert_eq!(sounds(&log, warns).len(), usize::from(is_seen));
        let turret = only(&play, TURRET);
        blast(&mut play, turret, DVec3::new(700.0, 100.0, 30.0));
        endure(&mut play, 5.0);
        let own = place(&play, id);
        assert!(own.distance(play.player.feet()) < 200.0, "{own}");
    }
}

/// It looks for foes ten times in a second. The map or an explosion can take one away in between, and once the
/// game ended then. How others do it: `vanishing.rs`.
#[test]
fn a_foe_can_vanish_between_two_looks() {
    let ground = [("targetname", "turret"), ("parentname", "lift")];
    let lift = [
        ("targetname", "lift"),
        ("model", "*1"),
        ("speed", "200"),
        ("movedir", "-90 0 0"),
        ("lip", "0"),
        ("wait", "-1"),
    ];
    let ceiling = [("targetname", "turret"), ("spawnflags", "192")];
    let turrets = [
        vec![turret("0 0 0", &[])],
        vec![
            thing("npc_turret_ground", "0 0 -2", &ground),
            thing("func_door", "0 0 -60", &lift),
            auto(&["lift,Open,,0,-1"]),
        ],
        vec![thing("npc_turret_ceiling", "0 0 300", &ceiling)],
    ];
    let lion = thing(LION, "700 0 1", &[("targetname", "lion")]);
    let cube = vec![[[-20.0, -20.0, -20.0], [20.0, 20.0, 20.0]]];
    for (number, own) in turrets.iter().enumerate() {
        for later in [0, 3, 6, 9] {
            for is_blown_up in [false, true] {
                let things = [own.as_slice(), std::slice::from_ref(&lion)].concat();
                // Only the first one has a weight.
                let mut play = if number == 0 {
                    start([-1900.0, 0.0, 0.0], &things)
                } else {
                    let cube = std::slice::from_ref(&cube);
                    fights::play([-1900.0, 0.0, 0.0], Vec::new(), cube, &things)
                };
                play.game.signal("turret", "Enable");
                let shoots = |play: &mut Play| !sounds(&watch(play, IDLE, 0.01), SHOTS).is_empty();
                assert!((0..500).any(|_| shoots(&mut play)), "{number} is asleep");
                play.wait(f64::from(later) * 0.01);
                if is_blown_up {
                    let id = play.game.find("lion")[0];
                    hit(&mut play, id, 1000.0, harm::BLAST);
                } else {
                    play.game.signal("lion", "Kill");
                }
                let log = watch(&mut play, IDLE, 1.0);
                assert!(play.game.find(LION).is_empty());
                assert!(sounds(&log, SHOTS).len() <= 1, "{number} shoots at nothing");
            }
        }
    }
}

/// One after the other they run into it.
#[test]
fn antlions_die_before_it() {
    let lion = |place| thing(LION, place, &[]);
    let things = [turret("0 0 0", &[]), lion("900 0 0")];
    let mut play = start([-1900.0, 0.0, 0.0], &things);
    let log = watch(&mut play, IDLE, 5.0);
    assert!(sounds(&log, SHOTS).len() > 5);
    assert!(play.game.enemies().all(|own| own.1 != LION));
}

fn auto(signals: &[&'static str]) -> Pairs {
    let signals: Vec<_> = signals.iter().map(|own| ("OnMapSpawn", *own)).collect();
    thing("logic_auto", "0 0 0", &signals)
}

/// A lift brings one up from the floor. It sees nobody before, tells when nobody is there, and dies from the front.
#[test]
fn one_of_the_floor_works_when_it_is_up() {
    let ground = [
        ("targetname", "ground"),
        ("parentname", "lift"),
        ("OnAreaClear", "log,Clear,,0,-1"),
        ("OnDeath", "log,Dead,,0,-1"),
    ];
    // 40 high, so it goes up by that without its lip, in 0.8 seconds as those of the map.
    let begin = |lip: &'static str| {
        let lift = [
            ("targetname", "lift"),
            ("model", "*1"),
            ("speed", "40"),
            ("movedir", "-90 0 0"),
            ("lip", lip),
            ("wait", "-1"),
        ];
        let things = [
            thing("npc_turret_ground", "0 0 -2", &ground),
            thing("func_door", "0 0 -60", &lift),
            auto(&["lift,Open,,2,-1"]),
        ];
        let cube = vec![[[-20.0, -20.0, -20.0], [20.0, 20.0, 20.0]]];
        fights::play([500.0, 0.0, 0.0], Vec::new(), &[cube], &things)
    };
    let mut play = begin("8");
    let id = only(&play, "npc_turret_ground");
    // In its hole nothing hurts it.
    for _ in 0..2 {
        hit(&mut play, id, 60.0, harm::BULLET);
    }
    let log = endure(&mut play, 5.0);
    let shots = sounds(&log, SHOTS);
    // At 28 of its 32 units, after it has seen somebody.
    assert!((2.7..3.8).contains(&shots[0]), "{}", shots[0]);
    assert!(shots.len() > 10 && !blows(&log).is_empty());
    // It is silent before it is down again.
    play.game.signal("lift", "Close");
    let from = play.game.time(1.0);
    let shots = sounds(&endure(&mut play, 2.0), SHOTS);
    assert!(
        shots.iter().all(|shot| *shot < from + 0.2),
        "{shots:?} {from}"
    );
    play.game.signal("lift", "Open");
    endure(&mut play, 3.0);

    // One that stops halfway sees only the wall of its hole.
    let log = endure(&mut begin("20"), 6.0);
    assert_eq!(sounds(&log, SHOTS), []);

    // Out of its sight: four seconds later it tells that once.
    play.player
        .teleport(DVec3::new(-500.0, 0.0, 0.0), DVec3::ZERO, &play.game.world);
    play.wait(3.5);
    assert_eq!(play.count("log.clear()"), 0);
    play.wait(8.0);
    assert_eq!(play.count("log.clear()"), 1);

    hit(&mut play, id, 60.0, harm::BULLET);
    assert_eq!(play.wait(0.05).count("log.dead()"), 0);
    hit(&mut play, id, 60.0, harm::BULLET);
    assert_eq!(play.wait(0.05).count("log.dead()"), 1);
}

/// A grenade in its hole ends it, and nothing else that gets there: the map has a target on the ground.
#[test]
fn only_an_explosion_ends_one_in_its_hole() {
    let target = [
        ("targetname", "target"),
        ("health", "5"),
        ("damagefilter", "blasts"),
        ("OnDeath", "ground,SetHealth,0,0,-1"),
    ];
    let filter = [("targetname", "blasts"), ("damagetype", "64")];
    let ground = [("targetname", "ground"), ("OnDeath", "log,Dead,,0,-1")];
    let blast = [("targetname", "blast"), ("iMagnitude", "50")];
    let things = [
        thing("npc_turret_ground", "0 0 0", &ground),
        thing("npc_bullseye", "0 0 40", &target),
        thing("filter_damage_type", "0 0 0", &filter),
        thing("env_explosion", "60 0 40", &blast),
        auto(&["blast,Explode,,2,-1"]),
    ];
    let mut play = fights::play([-1900.0, 0.0, 0.0], Vec::new(), &[], &things);
    play.wait(0.1);
    let id = play.game.find("target")[0];
    hit(&mut play, id, 100.0, harm::BULLET);
    play.wait(1.0);
    assert_eq!(play.count("log.dead()"), 0);
    play.wait(1.5);
    assert_eq!(play.count("log.dead()"), 1);
}

/// Those of the ceiling shoot all around when a beam has felt somebody, and nothing ends them.
#[test]
fn a_beam_wakes_those_of_the_ceiling() {
    let ceiling = [("targetname", "ceiling"), ("spawnflags", "192")];
    let beam = [
        ("targetname", "beam"),
        ("TouchType", "1"),
        ("LightningStart", "beam"),
        ("LightningEnd", "end"),
        ("spawnflags", "1"),
        ("OnTouchedByEntity", "ceiling,Enable,,0,-1"),
        ("OnTouchedByEntity", "log,Felt,,0,-1"),
    ];
    let things = [
        thing("npc_turret_ceiling", "0 0 300", &ceiling),
        thing("env_beam", "-300 -200 40", &beam),
        thing("info_target", "-300 200 40", &[("targetname", "end")]),
        thing(CRAB, "-300 100 0", &[("spawnflags", "16")]),
    ];
    let mut play = start([-500.0, 0.0, 0.0], &things);
    let log = endure(&mut play, 2.0);
    assert_eq!((play.count("log.felt()"), sounds(&log, SHOTS)), (0, vec![]));
    // Into it and through it.
    let log = watch(&mut play, look(0.0, 0.0, 1.0), 1.6);
    assert_eq!(play.count("log.felt()"), 1);
    let shots = sounds(&log, SHOTS).len();
    let id = only(&play, "npc_turret_ceiling");
    blast(&mut play, id, DVec3::new(0.0, 0.0, 200.0));
    let log = endure(&mut play, 4.0);
    assert!(shots + sounds(&log, SHOTS).len() > 20);
    assert_eq!(play.count("log.felt()"), 1);
}

/// It tells once that it has found the player, and again after the player was away.
#[test]
fn a_camera_finds_the_player() {
    let camera = [
        ("innerradius", "700"),
        ("OnFoundPlayer", "log,Player,,0,-1"),
        ("OnFoundEnemy", "log,Enemy,,0,-1"),
    ];
    let camera = thing("npc_combine_camera", "0 0 200", &camera);
    let mut play = start([900.0, 0.0, 0.0], &[camera]);
    play.wait(1.0);
    assert_eq!(play.count("log.player()"), 0);
    let near = DVec3::new(0.0, 500.0, 0.0);
    play.player.teleport(near, DVec3::ZERO, &play.game.world);
    play.wait(0.4);
    assert_eq!(play.count("log.player()"), 0);
    play.wait(5.0);
    assert_eq!(
        [play.count("log.player()"), play.count("log.enemy()")],
        [1, 1]
    );
    let own = play.seen(1).remove(0);
    let yaw = own.dials.iter().find(|own| own.0 == "aim_yaw").unwrap().1;
    assert_near(yaw, 90.0, 1.0);
    let far = DVec3::new(900.0, 0.0, 0.0);
    play.player.teleport(far, DVec3::ZERO, &play.game.world);
    play.wait(4.0);
    play.player.teleport(near, DVec3::ZERO, &play.game.world);
    play.wait(1.0);
    assert_eq!(play.count("log.player()"), 2);
}
