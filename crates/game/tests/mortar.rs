//! The great mortar and the eyes that serve it. `docs/behaviour/helicopter.md`, section 15, and
//! `docs/behaviour/enemies.md`, 2.4.

mod common;
#[path = "common/fights.rs"]
mod fights;

use headwater_game::Event;

use common::{Boxes, IDLE, Play, walk};
use fights::*;

const SHOOTS: &str = "Weapon_Mortar.Single";
const COMES: &str = "Weapon_Mortar.Incomming";

fn mortar(more: &[(&'static str, &'static str)]) -> Pairs {
    let own = [
        ("targetname", "mortar"),
        ("model", "*1"),
        ("firerate", "0.5"),
        ("firedelay", "1.5"),
        ("warningtime", "1"),
        ("firevariance", "0"),
        ("minrange", "500"),
        ("maxrange", "5000"),
        ("barrel", "96"),
        ("barrelz", "64"),
    ];
    thing(
        "func_tankmortar",
        "-1500 0 1000",
        &[more, &own[..]].concat(),
    )
}

fn auto(signals: &[&'static str]) -> Pairs {
    let pairs: Vec<_> = signals.iter().map(|own| ("OnMapSpawn", *own)).collect();
    thing("logic_auto", "0 0 0", &pairs)
}

fn start(feet: [f64; 3], walls: Boxes, things: &[Pairs]) -> Play {
    let model = vec![[[-20.0, -20.0, 0.0], [20.0, 20.0, 40.0]]];
    play(feet, walls, &[model], things)
}

fn booms(log: &Log) -> Vec<f64> {
    let booms = log
        .iter()
        .filter(|(_, _, event)| matches!(event, Event::Exploded { .. }));
    booms.map(|(now, ..)| *now).collect()
}

/// It is heard, a second before the shell lands that is heard as well, and it kills whoever stands there. Whoever
/// runs on gets away, and so does whoever stands below a roof.
#[test]
fn it_hits_who_stands_still() {
    let told = auto(&[
        "mortar,SetTargetEntityName,!player,0,-1",
        "mortar,FireAtWill,,0.5,-1",
    ]);
    let things = [mortar(&[]), told];
    let mut play = start([500.0, 0.0, 0.0], Vec::new(), &things);
    let log = endure(&mut play, 2.4);
    let [shot, comes, boom] =
        [sounds(&log, SHOOTS), sounds(&log, COMES), booms(&log)].map(|own| own[0]);
    assert!(
        (comes - shot - 0.5).abs() < 0.03 && (boom - shot - 1.5).abs() < 0.03,
        "{log:?}"
    );
    assert!(blows(&log)[0].1 > 97.0, "{:?}", blows(&log));

    let mut play = start([500.0, -1900.0, 0.0], Vec::new(), &things);
    let mut log = Vec::new();
    for _ in 0..80 {
        play.game.kit.health = 100.0;
        log.extend(watch(&mut play, walk(90.0), 0.1));
    }
    assert!(booms(&log).len() >= 3);
    assert!(
        blows(&log).iter().all(|blow| blow.1 < 50.0),
        "{:?}",
        blows(&log)
    );

    let roof = vec![[[300.0, -200.0, 300.0], [700.0, 200.0, 320.0]]];
    let log = endure(&mut start([500.0, 0.0, 0.0], roof, &things), 4.0);
    assert!(!booms(&log).is_empty() && blows(&log).is_empty());
}

/// As `firstmortar1_bullseye` of `d3_c17_10a`, which hangs far above the ground: the shell goes off right there.
#[test]
fn it_hits_a_bullseye_in_the_air() {
    let told = auto(&[
        "mortar,SetTargetEntityName,hangs,0,-1",
        "mortar,FireAtWill,,0.5,-1",
    ]);
    let hangs = [
        ("targetname", "hangs"),
        ("health", "1"),
        ("damagefilter", "shells"),
        ("OnDeath", "log,Dead,,0,-1"),
    ];
    let shells = [("targetname", "shells"), ("filterclass", "mortarshell")];
    let shells = thing("filter_activator_class", "0 0 0", &shells);
    let hangs = thing("npc_bullseye", "500 0 350", &hangs);
    let mut play = start(
        [500.0, 0.0, 0.0],
        Vec::new(),
        &[mortar(&[]), told, hangs, shells],
    );
    let log = watch(&mut play, IDLE, 2.4);
    assert_eq!(play.count("log.dead()"), 1);
    assert!(blows(&log).is_empty(), "{:?}", blows(&log));
    let [comes, boom] = [sounds(&log, COMES), booms(&log)].map(|own| own[0]);
    assert!((boom - comes - 1.0).abs() < 0.03);
}

/// It rests as long as its rate says, also if that changes between two shots, and near targets it leaves alone.
#[test]
fn its_shots_come_one_at_a_time() {
    let target = "mortar,SetTargetEntityName,mark,0,-1";
    let mark = |place| thing("info_target", place, &[("targetname", "mark")]);
    let shots = |place, signals: &[&'static str]| {
        let mut play = start(
            [-1500.0, 1500.0, 0.0],
            Vec::new(),
            &[mortar(&[]), mark(place), auto(signals)],
        );
        sounds(&endure(&mut play, 6.0), SHOOTS).len()
    };
    let begins = "mortar,FireAtWill,,0.5,-1";
    assert_eq!(shots("500 0 1", &[target]), 0);
    assert_eq!(shots("500 0 1", &[target, begins]), 3);
    let wakes = "mortar,Activate,,0.4,-1";
    assert_eq!(shots("500 0 1", &[target, wakes, begins]), 3);
    assert_eq!(shots("500 0 1", &[target, wakes]), 2);
    let slower = "mortar,SetFireRate,0.1,1,-1";
    let faster = "mortar,SetFireRate,0.5,1.5,-1";
    assert_eq!(shots("500 0 1", &[target, begins, slower, faster]), 3);
    assert_eq!(shots("500 0 1", &[target, begins, slower]), 2);
    assert_eq!(shots("-1500 0 900", &[target, begins]), 0);
    assert_eq!(
        shots(
            "500 0 1",
            &[target, begins, "mortar,ClearTargetEntity,,1,-1"]
        ),
        1
    );
}

/// Whoever hides for two seconds comes out for a second before the eyes find him again.
#[test]
fn eyes_let_somebody_pass_who_has_hidden() {
    let eyes = [
        ("starton", "1"),
        ("fieldofview", "-1"),
        ("spawnflags", "65536"),
        ("freepass_timetotrigger", "2"),
        ("freepass_duration", "1"),
        ("freepass_movetolerance", "200"),
        ("OnFoundEnemy", "log,Found,,0,-1"),
        ("OnLostEnemyLOS", "log,Hidden,,0,-1"),
        ("OnLostEnemy", "log,Lost,,0,-1"),
    ];
    // The player comes out from behind it at y = 100.
    let wall = vec![[[300.0, -400.0, 0.0], [310.0, 100.0, 200.0]]];
    let eyes = |more: &[(&'static str, &'static str)]| {
        thing("npc_enemyfinder", "0 0 60", &[more, &eyes[..]].concat())
    };
    let found_after = |more: &[(&'static str, &'static str)]| {
        let mut play = start([600.0, 250.0, 0.0], wall.clone(), &[eyes(more)]);
        endure(&mut play, 1.0);
        assert_eq!(play.count("log.found()"), 1);
        play.run(walk(-90.0), 0.6);
        // As long as it takes to be forgotten.
        endure(&mut play, 11.0);
        assert_eq!(
            (play.count("log.hidden()"), play.count("log.lost()")),
            (1, 1)
        );
        play.run(walk(90.0), 0.6);
        let from = play.game.time(1.0);
        while play.count("log.found()") < 2 {
            play.step(IDLE, false);
            assert!(play.game.time(1.0) < from + 3.0);
        }
        play.game.time(1.0) - from
    };
    let (passes, none) = (found_after(&[]), found_after(&[("freepass_duration", "0")]));
    assert!(passes > none + 0.7, "{passes} {none}");
}

/// As on `d3_c17_10a`: of those whom it sees it names the one with the highest rank, however far away that is. When
/// that changes nobody is lost, only when nobody is left.
#[test]
fn eyes_name_whom_the_map_ranks_highest() {
    let start = |found: &'static str| {
        let finder = [
            ("targetname", "eyes"),
            ("StartOn", "1"),
            ("OnFoundEnemy", "log,Found,,0,-1"),
            ("OnFoundEnemy", found),
            ("OnLostEnemy", "log,Lost,,0,-1"),
        ];
        let target = |name, place| thing("npc_bullseye", place, &[("targetname", name)]);
        let tell = |name, relation| {
            let own = [("targetname", name), ("OnTrigger", relation)];
            thing("logic_relay", "0 0 0", &own)
        };
        let things = [
            thing("npc_enemyfinder", "0 0 100", &finder),
            target("near", "200 0 100"),
            target("far", "900 0 100"),
            tell("low", "eyes,SetRelationship,near D_HT 8,0,-1"),
            tell("high", "eyes,SetRelationship,far D_HT 20,0,-1"),
        ];
        // It is too far away for the player.
        play([-1990.0, 1990.0, 0.0], Vec::new(), &[], &things)
    };
    let said = |play: &Play| (play.count("log.found()"), play.count("log.lost()"));
    // Whom it names dies.
    let mut play = start("!activator,Kill,,0,1");
    play.game.signal("low", "Trigger");
    play.game.signal("high", "Trigger");
    play.wait(1.0);
    assert!(play.game.find("far").is_empty() && !play.game.find("near").is_empty());

    let mut play = start("log,Other,,0,-1");
    play.game.signal("low", "Trigger");
    play.wait(1.0);
    assert_eq!(said(&play), (1, 0));
    play.game.signal("high", "Trigger");
    play.wait(1.0);
    assert_eq!(said(&play), (2, 0));
    play.game.signal("far", "Kill");
    play.wait(1.0);
    assert_eq!(said(&play), (3, 0));
    play.game.signal("near", "Kill");
    play.wait(1.0);
    assert_eq!(said(&play), (3, 1));
}
