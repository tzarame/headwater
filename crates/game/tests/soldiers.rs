//! Soldiers: what they do that policemen do not. The rules and numbers are those of
//! `docs/behaviour/enemies.md`, 14.3 and 14.5.

mod common;
#[path = "common/fights.rs"]
mod fights;

use std::collections::{BTreeMap, BTreeSet};

use glam::{DVec3, dvec3};
use headwater_formats::graph::Graph;
use headwater_game::{Event, Id, harm};

use headwater_movement::Controls;

use common::{Boxes, IDLE, Play, assert_near, walk};
use fights::*;

const SMG_SHOT: &str = "Weapon_SMG1.NPC_Single";
const AR2_SHOT: &str = "Weapon_AR2.NPC_Single";
const SHOTGUN_SHOT: &str = "Weapon_Shotgun.NPC_Single";
const BASHES: &str = "NPC_Combine.WeaponBash";
const THROWS: &str = "WeaponFrag.Throw";
const LOOKS: (&str, &str) = ("angles", "0 180 0");
const SQUAD: (&str, &str) = ("squadname", "red");

fn soldier(
    place: &'static str,
    weapon: &'static str,
    more: &[(&'static str, &'static str)],
) -> Pairs {
    let own = [LOOKS, ("additionalequipment", weapon)];
    thing(SOLDIER, place, &[&own[..], more].concat())
}

/// When somebody shot, and who.
fn shots(log: &Log) -> Vec<(f64, Id)> {
    let own = log.iter().filter(|(_, _, event)| {
        matches!(event, Event::Plays(own) if [SMG_SHOT, AR2_SHOT, SHOTGUN_SHOT].contains(&&own[..]))
    });
    own.map(|(time, id, _)| (*time, *id)).collect()
}

/// Points everywhere on the floor, 100 apart, and all ways between them.
fn everywhere() -> Graph {
    let side = 17;
    let node = |n: usize| {
        let at = [n % side, n / side].map(|n| n as f32 * 100.0 - 800.0);
        Some([at[0], at[1], 0.0])
    };
    let links = (0..side * side).flat_map(|n| {
        let right = (n % side < side - 1).then_some([n, n + 1]);
        let up = (n / side < side - 1).then_some([n, n + side]);
        [right, up]
    });
    Graph {
        nodes: (0..side * side).map(node).collect(),
        links: links.flatten().collect(),
    }
}

fn place(play: &Play, id: Id) -> DVec3 {
    let [min, max] = play.game.whereabouts(id).unwrap().bounds;
    min.midpoint(max).with_z(min.z)
}

/// "Отряд из семерых: в любой миг стреляют не больше двух". The others go around the player.
#[test]
fn two_shoot_and_the_others_go_around() {
    let places = [
        "600 -180 1",
        "600 -120 1",
        "600 -60 1",
        "600 0 1",
        "600 60 1",
        "600 120 1",
        "600 180 1",
    ];
    let squad = places.map(|place| soldier(place, "weapon_smg1", &[SQUAD]));
    let mut play = play([0.0; 3], Vec::new(), &[], &squad);
    play.game.timing.graph = Some(everywhere());
    let ids = play.game.find(SOLDIER);
    let mut log = Vec::new();
    let mut sides = BTreeSet::new();
    for _ in 0..60 {
        log.extend(endure(&mut play, 0.25));
        for id in &ids {
            let place = place(&play, *id);
            if place.x.abs() < place.y.abs() {
                sides.insert((*id, place.y > 0.0));
            }
        }
    }
    let shots = shots(&log);
    // A burst does not last a second, and between two of them there is a pause of one.
    for (n, (time, _)) in shots.iter().enumerate() {
        let near = shots[n..].iter().take_while(|own| own.0 < time + 0.5);
        let who: BTreeSet<_> = near.map(|own| own.1).collect();
        assert!(who.len() <= 2, "{who:?} at {time}");
    }
    let who: BTreeSet<_> = shots.iter().map(|own| own.1).collect();
    assert!(who.len() >= 4, "{who:?}");
    // From both sides.
    let left = sides.iter().filter(|own| own.1).count();
    assert!(left > 0 && left < sides.len(), "{sides:?}");
    assert!(sides.len() >= 4, "{sides:?}");
    // Alone he does not wait for anybody, and a turn is over after six seconds.
    let first = shots[0].1;
    let last = shots.iter().take_while(|own| own.0 < shots[0].0 + 8.0);
    let last = last.filter(|own| own.1 == first).last().unwrap();
    assert!(last.0 < shots[0].0 + 7.0, "{last:?}");
}

/// How many seconds after the first bullet of each soldier one of his has met the wall behind the player, and
/// how many degrees to the side.
fn misses(play: &mut Play, seconds: f64) -> Vec<(f64, f64)> {
    let mut first = BTreeMap::new();
    let mut misses = Vec::new();
    for _ in 0..(seconds * 100.0) as usize {
        // Whoever has shot last: the bullet is there at once.
        let mut shooter = None;
        for (time, id, event) in endure_step(play) {
            match event {
                Event::Plays(own) if [SMG_SHOT, AR2_SHOT, SHOTGUN_SHOT].contains(&&own[..]) => {
                    first.entry(id).or_insert(time);
                    shooter = Some(id);
                }
                Event::Struck(strike) if strike.is_bullet && strike.place.x < 0.0 => {
                    let id = shooter.unwrap();
                    let from = place(play, id);
                    let ways = [play.player.feet(), strike.place];
                    let [there, own] = ways.map(|to| (to - from).truncate());
                    let aside = there.angle_to(own).to_degrees().abs();
                    misses.push((time - first[&id], aside));
                }
                _ => {}
            }
        }
    }
    misses
}

fn endure_step(play: &mut Play) -> Log {
    play.game.kit.health = 100.0;
    watch(play, IDLE, 0.01)
}

/// "5°, первая очередь 8°, вся".
#[test]
fn rifles_miss_by_as_much_as_those_of_the_maps() {
    let places = [
        "500 -400 1",
        "500 -300 1",
        "500 -200 1",
        "500 -100 1",
        "500 0 1",
        "500 100 1",
        "500 200 1",
        "500 300 1",
        "500 400 1",
    ];
    for gun in ["weapon_smg1", "weapon_ar2", "weapon_shotgun"] {
        let wall: Boxes = vec![[[-60.0, -900.0, 0.0], [-40.0, 900.0, 400.0]]];
        let all = places.map(|place| soldier(place, gun, &[]));
        let mut play = play([0.0; 3], wall, &[], &all);
        let misses = misses(&mut play, 8.0);
        // No burst takes a second, and none begins less than one after the last.
        let (first, later): (Vec<_>, Vec<_>) = misses.iter().partition(|own| own.0 < 1.0);
        let most = |own: &[(f64, f64)]| own.iter().map(|own| own.1).fold(0.0, f64::max);
        assert!((5.8..8.5).contains(&most(&first)), "{gun} {first:?}");
        assert!((3.0..5.5).contains(&most(&later)), "{gun} {later:?}");
    }
}

/// A rifle fires from where he stands, a shotgun from near by, seven pellets at once.
#[test]
fn a_shotgun_comes_near() {
    let run = |weapon, sound| {
        // Whatever misses the player meets this wall.
        let mut play = play(
            [0.0; 3],
            vec![[[-120.0, -500.0, 0.0], [-100.0, 500.0, 500.0]]],
            &[],
            &[soldier("900 0 1", weapon, &[])],
        );
        play.game.timing.graph = Some(everywhere());
        let id = only(&play, SOLDIER);
        let log = endure(&mut play, 6.0);
        let shots = sounds(&log, sound);
        assert!(shots.len() > 1, "{weapon}");
        let struck = log.iter();
        let struck = struck.filter(|own| matches!(own.2, Event::Struck(_) | Event::Hurt(_)));
        let struck = struck.filter(|own| own.0 == shots[0]).count();
        (place(&play, id).x, struck, shots)
    };
    let (far, struck, shots) = run("weapon_ar2", AR2_SHOT);
    assert_near(far, 800.0, 10.0);
    assert_eq!(struck, 1);
    let quick = shots.windows(2).map(|pair| pair[1] - pair[0]);
    assert_near(quick.fold(9.0, f64::min), 0.13, 1e-6);
    let (far, struck, shots) = run("weapon_shotgun", SHOTGUN_SHOT);
    assert_near(far, 350.0, 45.0);
    assert_eq!(struck, 7);
    assert!(shots.windows(2).all(|pair| pair[1] - pair[0] > 1.49));
}

/// The player disappears: one of the two who shoot fires once more at that place, and nobody else does.
#[test]
fn he_fires_on_at_who_has_hidden() {
    let wall: Boxes = vec![[[-60.0, 200.0, 0.0], [300.0, 220.0, 300.0]]];
    let squad = ["700 0 1", "700 60 1"].map(|place| soldier(place, "weapon_ar2", &[SQUAD]));
    // At eight moments of the fight: with some of them both are in a pause.
    let fired_on = (0..8).filter(|n| {
        let mut play = play([0.0; 3], wall.clone(), &[], &squad);
        let mut who = BTreeSet::new();
        while who.len() < 2 {
            who.extend(shots(&endure(&mut play, 0.1)).iter().map(|own| own.1));
        }
        endure(&mut play, 0.3 * f64::from(*n));
        let hidden = dvec3(0.0, 300.0, 0.0);
        play.player.teleport(hidden, DVec3::ZERO, &play.game.world);
        let log = watch(&mut play, IDLE, 2.5);
        let late = shots(&log).into_iter();
        let late: Vec<_> = late.filter(|own| own.0 > log[0].0 + 0.25).collect();
        let who: BTreeSet<_> = late.iter().map(|own| own.1).collect();
        assert!(who.len() <= 1 && late.len() <= 7, "{late:?}");
        !who.is_empty()
    });
    assert!(fired_on.count() >= 4);
}

/// The player sits in a pit, and the soldiers know that. A fence keeps them away from it.
fn pit(roof: bool, squad: &[Pairs]) -> Play {
    let mut walls: Boxes = vec![
        [[400.0, -900.0, 0.0], [410.0, 900.0, 40.0]],
        [[-80.0, -80.0, 0.0], [-64.0, 80.0, 96.0]],
        [[64.0, -80.0, 0.0], [80.0, 80.0, 96.0]],
        [[-80.0, -80.0, 0.0], [80.0, -64.0, 96.0]],
        [[-80.0, 64.0, 0.0], [80.0, 80.0, 96.0]],
    ];
    if roof {
        walls.push([[-80.0, -80.0, 96.0], [80.0, 80.0, 144.0]]);
    }
    play([0.0; 3], walls, &[], squad)
}

/// Goes on while the soldiers know where the player is. Tells when grenades flew.
fn throws(play: &mut Play, seconds: f64) -> (Vec<f64>, Log) {
    let mut log = Vec::new();
    for _ in 0..seconds as usize {
        for id in play.game.find(SOLDIER) {
            if play.game.foe_of(id).is_none() {
                hit(play, id, 1.0, harm::BULLET);
            }
        }
        log.extend(endure(play, 1.0));
    }
    (sounds(&log, THROWS), log)
}

/// "`numgrenades` 0: ни одной гранаты; 999999: не чаще раза в 9 с на отряд; 5: после пятой нет".
#[test]
fn a_squad_drives_the_player_out_with_grenades() {
    let squad = |count: &'static str| {
        ["500 -60 1", "500 60 1"]
            .map(|place| soldier(place, "weapon_smg1", &[SQUAD, ("numgrenades", count)]))
    };
    let mut play = pit(false, &squad("999999"));
    let (flew, log) = throws(&mut play, 50.0);
    // Not before nobody has seen the player for three seconds.
    assert!((3.5..5.5).contains(&flew[0]), "{flew:?}");
    assert!((4..=6).contains(&flew.len()), "{flew:?}");
    assert!(
        flew.windows(2).all(|pair| pair[1] - pair[0] > 8.9),
        "{flew:?}"
    );
    // They fall into the pit, and hurt.
    assert!(blows(&log).len() >= 3, "{:?}", blows(&log));
    assert!(blows(&log).iter().all(|own| own.1 <= 75.0));

    assert!(throws(&mut pit(false, &squad("0")), 12.0).0.is_empty());
    let (flew, _) = throws(&mut pit(false, &squad("1")), 40.0);
    assert_eq!(flew.len(), 2, "one each");
    // Not against a roof, not to a friend, and not from too near.
    assert!(throws(&mut pit(true, &squad("5")), 12.0).0.is_empty());
    let [one, two] = squad("5");
    let friend = soldier("0 150 1", "weapon_smg1", &[("numgrenades", "0")]);
    assert!(
        throws(&mut pit(false, &[one, two, friend]), 12.0)
            .0
            .is_empty()
    );
    let near = soldier("200 0 1", "weapon_smg1", &[("numgrenades", "5")]);
    assert!(throws(&mut pit(false, &[near]), 12.0).0.is_empty());
}

/// He hides behind something, the player comes running: he puts a grenade down there and goes away.
#[test]
fn he_leaves_a_grenade_behind_his_cover() {
    let cover: Boxes = vec![[[380.0, -80.0, 0.0], [400.0, 80.0, 60.0]]];
    let hint = thing("info_node_hint", "430 0 5", &[("hinttype", "101")]);
    let own = soldier("430 110 1", "weapon_smg1", &[("numgrenades", "1")]);
    let auto = [("OnMapSpawn", "npc_combine_s,SetHealth,1000,0,-1")];
    let auto = thing("logic_auto", "0 0 0", &auto);
    let mut play = play([200.0, 0.0, 0.0], cover, &[], &[own, hint, auto]);
    let id = only(&play, SOLDIER);
    let is_low = |play: &Play| {
        let [min, max] = play.game.whereabouts(id).unwrap().bounds;
        max.z - min.z < 50.0
    };
    let mut blows = 0;
    while !is_low(&play) {
        hit(&mut play, id, 1.0, harm::BULLET);
        endure(&mut play, 0.5);
        blows += 1;
        assert!(blows < 80, "he never hides");
    }
    // As long as the player waits he sits there.
    assert!(sounds(&endure(&mut play, 0.3), THROWS).is_empty());
    let runs = Controls {
        is_fast: true,
        ..walk(0.0)
    };
    let log = watch(&mut play, runs, 1.5);
    assert_eq!(sounds(&log, THROWS).len(), 1);
    let from = place(&play, id);
    endure(&mut play, 1.5);
    assert!(place(&play, id).distance(from) > 60.0);
}

/// "Приклад: отойти за 0,4 с после начала, урона нет".
#[test]
fn he_strikes_who_comes_near() {
    let start = || {
        let own = soldier("45 0 1", "weapon_smg1", &[]);
        play([0.0; 3], Vec::new(), &[], &[own])
    };
    let mut play = start();
    let log = watch(&mut play, IDLE, 2.0);
    let hits = sounds(&log, BASHES);
    assert_eq!(hits.len(), 1, "{hits:?}");
    let blow = blows(&log).into_iter().find(|own| own.0 == hits[0]);
    assert_eq!(blow.map(|own| own.1), Some(10.0));
    assert!(play.player.feet().x < -10.0, "{}", play.player.feet());
    // It lands half a second after it begins.
    let mut play = start();
    watch(&mut play, IDLE, hits[0] - 0.5);
    let mut log = watch(&mut play, walk(180.0), 0.4);
    log.extend(watch(&mut play, IDLE, 0.3));
    assert!(sounds(&log, BASHES).is_empty());
    // Nor does it go through a wall that comes up meanwhile.
    let wall = vec![[[22.0, -150.0, 0.0], [24.0, 150.0, 150.0]]];
    let brush = [
        ("model", "*1"),
        ("targetname", "wall"),
        ("StartDisabled", "1"),
    ];
    let own = [
        soldier("45 0 1", "weapon_smg1", &[]),
        thing("func_brush", "0 0 0", &brush),
    ];
    let mut play = fights::play([0.0; 3], Vec::new(), &[wall], &own);
    watch(&mut play, IDLE, hits[0] - 0.3);
    play.game.signal("wall", "Enable");
    let log = watch(&mut play, IDLE, 1.0);
    assert!(sounds(&log, BASHES).is_empty(), "{:?}", blows(&log));
}

/// Six bullets of the AR2 in the chest leave him alive, the seventh does not, and three in the head are
/// enough. What he leaves: his gun, and in one of three cases a grenade.
#[test]
fn he_dies_like_in_the_table() {
    let mut play = play(
        [0.0; 3],
        Vec::new(),
        &[],
        &[soldier("300 0 1", "weapon_ar2", &[])],
    );
    let id = only(&play, SOLDIER);
    assert!((0..6).all(|_| !hit(&mut play, id, 8.0, harm::BULLET)));
    assert!(hit(&mut play, id, 8.0, harm::BULLET));
    assert_eq!(play.game.find("weapon_ar2").len(), 1);

    let grenades = |flags: &'static str, by_player: bool| {
        let own = soldier("300 0 1", "weapon_ar2", &[("spawnflags", flags)]);
        let mut play = fights::play([0.0; 3], Vec::new(), &[], &vec![own; 60]);
        for id in play.game.find(SOLDIER) {
            let blow = headwater_game::Blow {
                amount: 100.0,
                kind: harm::BULLET,
                from: Some(DVec3::ZERO),
                at: None,
                by: if by_player {
                    headwater_game::PLAYER
                } else {
                    id
                },
            };
            assert!(play.game.hurt(id, blow));
        }
        play.game.find("weapon_frag").len()
    };
    assert!((11..=29).contains(&grenades("0", true)));
    assert_eq!(grenades("0", false), 0);
    assert_eq!(grenades("131072", true), 0);
}

/// He runs from a grenade, but not while a signal tells him not to.
#[test]
fn he_runs_from_grenades() {
    let far = |signal| {
        let own = soldier("400 0 1", "weapon_smg1", &[]);
        let auto = thing("logic_auto", "0 0 0", &[("OnMapSpawn", signal)]);
        // The grenade does not fly past him.
        let wall = vec![[[500.0, -500.0, 0.0], [520.0, 500.0, 300.0]]];
        let mut play = play([0.0; 3], wall, &[], &[own, auto]);
        play.game.kit.weapons = [("weapon_frag".to_owned(), 0)].into();
        play.game.kit.in_hands = Some("weapon_frag".to_owned());
        play.game.kit.ammo.insert("grenade".to_owned(), 1);
        let id = only(&play, SOLDIER);
        endure(&mut play, 1.2);
        play.game.wants.attack = true;
        endure(&mut play, 0.4);
        play.game.wants.attack = false;
        let from = place(&play, id);
        let mut far = 0.0_f64;
        for _ in 0..25 {
            endure(&mut play, 0.1);
            far = far.max(place(&play, id).distance(from));
        }
        far
    };
    assert!(far("npc_combine_s,IgnoreDangerSounds,0.1,0,-1") > 100.0);
    assert!(far("npc_combine_s,IgnoreDangerSounds,9,0,-1") < 40.0);
}

/// A citizen with a gun fights on the side of the player, and nobody fights those without one.
#[test]
fn citizens_with_a_gun_fight_soldiers() {
    const CITIZEN: &str = "npc_citizen";
    let citizen = |more| thing(CITIZEN, "0 200 1", more);
    let enemy = || soldier("250 200 1", "weapon_ar2", &[("OnDeath", "log,Dead,,0,-1")]);
    let mut play = play(
        [0.0, -900.0, 0.0],
        Vec::new(),
        &[],
        &[citizen(&[("additionalequipment", "weapon_smg1")]), enemy()],
    );
    let friend = only(&play, CITIZEN);
    let foe = only(&play, SOLDIER);
    // Nothing that the player does hurts him.
    assert!(!hit(&mut play, friend, 1000.0, harm::BULLET));
    let log = endure(&mut play, 3.0);
    let who: BTreeSet<_> = shots(&log).into_iter().map(|own| own.1).collect();
    assert_eq!(who, [friend, foe].into());
    assert_eq!(play.game.foe_of(foe), Some(friend));
    assert!(play.game.health_left(foe).unwrap() < 50.0);
    assert!(play.game.health_left(friend).unwrap() < 40.0);

    let mut play = fights::play(
        [0.0, -900.0, 0.0],
        Vec::new(),
        &[],
        &[citizen(&[("additionalequipment", "0")]), enemy()],
    );
    let foe = only(&play, SOLDIER);
    assert_eq!(shots(&endure(&mut play, 0.8)).len(), 0);
    assert_ne!(play.game.foe_of(foe), Some(only(&play, CITIZEN)));
}

/// The way out of `d1_town_05` waits for four dead soldiers. If they do not all die in two minutes the rest
/// of them does, but not if the counter has got there and is gone.
#[test]
fn the_standoff_at_the_warehouse_ends_in_any_case() {
    let dead = |origin| {
        let own = [
            ("targetname", "warehouse_soldier"),
            ("spawnflags", "16"),
            ("OnDeath", "warehouse_deadcombine_counter,Add,1,0,-1"),
        ];
        soldier(origin, "weapon_smg1", &own)
    };
    let counter = [
        ("targetname", "warehouse_deadcombine_counter"),
        ("max", "2"),
        ("OnHitMax", "log,Open,,0,-1"),
    ];
    let start = [
        ("targetname", "start"),
        ("OnTrigger", "warehouse_standoff_template,ForceSpawn,,0,-1"),
    ];
    let things = [
        dead("3000 0 1"),
        dead("3000 200 1"),
        thing("math_counter", "0 0 0", &counter),
        thing("logic_relay", "0 0 0", &start),
        thing(
            "logic_auto",
            "0 0 0",
            &[("OnMapSpawn", "start,Trigger,,1,-1")],
        ),
    ];
    let left = |name: &str, is_gone: bool| {
        let mut map = map(Vec::new(), &[], &things);
        map.name = name.into();
        let mut play = play_map([0.0; 3], map);
        play.game.kit.has_suit = true;
        if is_gone {
            play.game.signal("warehouse_deadcombine_counter", "Kill");
        }
        play.wait(119.0);
        assert_eq!(play.game.find(SOLDIER).len(), 2);
        play.wait(3.0);
        (play.game.find(SOLDIER).len(), play.count("log.open()"))
    };
    assert_eq!(left("d1_town_05", false), (0, 1));
    assert_eq!(left("d1_town_05", true), (2, 0));
    assert_eq!(left("another", false), (2, 0));
}

/// Citizens fire once more at where somebody has hidden, too, and all of them: they have no turns.
#[test]
fn citizens_fire_on_at_who_has_hidden() {
    let citizen = |place| {
        let own = [("additionalequipment", "weapon_smg1"), SQUAD];
        thing("npc_citizen", place, &own)
    };
    let foe = thing(
        SOLDIER,
        "700 0 1",
        &[LOOKS, ("targetname", "foe"), ("spawnflags", "16")],
    );
    let things = [citizen("0 -60 1"), citizen("0 0 1"), citizen("0 60 1"), foe];
    let mut most = 0;
    for n in 0..8 {
        // It is there all at once.
        let wall: Boxes = vec![[[340.0, -400.0, 0.0], [360.0, 400.0, 300.0]]];
        let brush = thing(
            "func_brush",
            "0 0 0",
            &[
                ("model", "*1"),
                ("targetname", "wall"),
                ("StartDisabled", "1"),
            ],
        );
        let mut play = play(
            [-900.0, -900.0, 0.0],
            Vec::new(),
            &[wall],
            &[&things[..], &[brush]].concat(),
        );
        let id = only(&play, SOLDIER);
        endure(&mut play, 1.5 + 0.2 * f64::from(n));
        // Blows do not count here: nobody shall die of them.
        if !play.game.enemies().any(|own| own.0 == id) {
            continue;
        }
        play.game.signal("wall", "Enable");
        let log = watch(&mut play, IDLE, 3.0);
        let late = shots(&log).into_iter();
        let late: Vec<_> = late.filter(|own| own.0 > log[0].0 + 0.3).collect();
        let who: BTreeSet<_> = late.iter().map(|own| own.1).collect();
        for one in &who {
            let count = late.iter().filter(|own| own.1 == *one).count();
            assert!(count <= 7, "{count} by {one}");
        }
        most = most.max(who.len());
    }
    assert!(most >= 2, "{most}");
}

/// One signal for all whose name begins so: a soldier, and the gun that is gone from his hand by then.
#[test]
fn a_signal_does_not_reach_what_is_gone_by_then() {
    let more = [("targetname", "guard"), ("OnDeath", "log,Dead,,0,-1")];
    let signal = [("OnMapSpawn", "guard*,SetHealth,0,0.5,-1")];
    let all = [
        soldier("400 0 1", "weapon_smg1", &more),
        thing("logic_auto", "0 0 0", &signal),
    ];
    let mut play = play([0.0; 3], Vec::new(), &[], &all);
    assert_eq!(play.game.find("guard*").len(), 2);
    play.wait(1.0);
    assert_eq!(play.count("log.dead()"), 1);
    assert!(play.game.find("guard*").is_empty());
}

/// `docs/behaviour/menu-saves.md`, section 5, rule 8: whoever was on the way because of the player stays where
/// he is.
#[test]
fn he_does_not_go_on_when_the_player_has_left() {
    let mark = thing("info_landmark", "0 0 0", &[("targetname", "mark")]);
    let all = [soldier("400 0 1", "weapon_smg1", &[]), mark.clone()];
    // The grenade does not fly past him.
    let wall = vec![[[500.0, -500.0, 0.0], [520.0, 500.0, 300.0]]];
    let mut play = play([0.0; 3], wall, &[], &all);
    play.game.kit.weapons = [("weapon_frag".to_owned(), 0)].into();
    play.game.kit.in_hands = Some("weapon_frag".to_owned());
    play.game.kit.ammo.insert("grenade".to_owned(), 1);
    let id = only(&play, SOLDIER);
    endure(&mut play, 1.2);
    play.game.wants.attack = true;
    endure(&mut play, 0.4);
    play.game.wants.attack = false;
    // He runs from the grenade, and then it is gone.
    let from = place(&play, id);
    while place(&play, id).distance(from) < 40.0 {
        endure(&mut play, 0.1);
        assert!(play.game.time(1.0) < 6.0, "he only stands there");
    }
    play.game.signal("headwater_grenade", "Kill");
    endure(&mut play, 0.1);
    let exit = headwater_game::Exit {
        map: "next".to_owned(),
        landmark: "mark".to_owned(),
    };
    let mut next = map(Vec::new(), &[], &[mark]);
    let luggage = play.game.pack(&exit, &mut next).unwrap();
    play.game.leave_behind(&luggage).unwrap();
    // Nobody is there who could be seen.
    play.player.start_flying();
    let from = place(&play, id);
    play.wait(0.5);
    let far = place(&play, id).distance(from);
    assert!(far < 10.0, "{far}");
}
