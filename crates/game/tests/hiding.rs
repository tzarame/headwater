//! Friends who hide. `docs/behaviour/enemies.md`, 15.4, 1.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::DVec3;
use headwater_formats::graph::Graph;
use headwater_game::{Blow, Id, harm};
use headwater_world::timing::Pace;

use common::{Play, look};
use fights::*;

const GUN: (&str, &str) = ("additionalequipment", "weapon_smg1");
/// Behind the wall, 224 units from the player.
const BEHIND: DVec3 = DVec3::new(60.0, 200.0, 0.0);

/// A friend of the squad stands in the open, and a soldier far away sees him, who only stands there without a gun. The player and one node are behind a
/// wall.
fn start(gun: &'static str) -> (Play, Id, Id) {
    start_at([-120.0, 330.0, 0.0], gun, &[])
}

/// The player stands there, on a pillar if that is above the floor.
fn start_at(feet: [f64; 3], gun: &'static str, more: &[Pairs]) -> (Play, Id, Id) {
    let friend = [
        ("targetname", "friend"),
        ("squadname", "player_squad"),
        ("hintgroup", "home"),
        ("hintlimiting", "1"),
        GUN,
    ];
    let soldier = [
        ("targetname", "foe"),
        ("additionalequipment", gun),
        ("angles", "0 180 0"),
        ("NumGrenades", "0"),
    ];
    let mut things = vec![
        thing("npc_citizen", "0 0 1", &friend),
        thing(SOLDIER, "1100 0 1", &soldier),
        thing(
            "logic_auto",
            "0 0 0",
            &[("OnMapSpawn", "foe,SetHealth,100000,0,-1")],
        ),
    ];
    things.extend(more.iter().cloned());
    let [x, y, z] = feet;
    let mut walls = vec![[[100.0, 60.0, 0.0], [120.0, 500.0, 200.0]]];
    if z > 0.0 {
        walls.push([[x - 30.0, y - 30.0, 0.0], [x + 30.0, y + 30.0, z]]);
    }
    let mut play = play(feet, walls, &[], &things);
    for number in 0..things.len() * 3 {
        let known = play.game.timing.movements.entry(number).or_default();
        for name in ["run_holding_all", "run_aiming_all"] {
            let run = Pace {
                seconds: 0.6,
                loops: true,
                speed: 200.0,
                ..Pace::default()
            };
            known.insert(name.to_owned(), run);
        }
    }
    let nodes = [[0.0, 0.0], [60.0, 200.0], [-100.0, 0.0]];
    play.game.timing.graph = Some(Graph {
        nodes: nodes.map(|[x, y]| Some([x, y, 0.0])).to_vec(),
        links: vec![[0, 1], [0, 2]],
    });
    let [friend, foe] = ["friend", "foe"].map(|name| play.game.find(name)[0]);
    (play, friend, foe)
}

fn place(play: &Play, id: Id) -> DVec3 {
    let [min, max] = play.game.whereabouts(id).unwrap().bounds;
    min.midpoint(max).with_z(min.z)
}

fn shoot(play: &mut Play, friend: Id, foe: Id, (amount, kind): (f64, u32)) {
    let blow = Blow {
        amount,
        kind,
        from: Some(place(play, foe)),
        at: None,
        by: foe,
    };
    assert!(!play.game.hurt(friend, blow), "he lives");
}

/// The soldier takes more than half of his 40, and the last of it now: whoever loses much at once would not get far.
fn wound(play: &mut Play, friend: Id, foe: Id, kind: u32) {
    shoot(play, friend, foe, (21.0, kind));
    play.wait(1.1);
    shoot(play, friend, foe, (3.0, kind));
}

/// The soldier shall only be there, not end the trial.
fn disarm(play: &mut Play) {
    play.game.kit.health = 100.0;
}

fn hides(play: &mut Play, friend: Id, seconds: f64) -> bool {
    let mut has_hidden = false;
    for _ in 0..(seconds * 10.0) as usize {
        disarm(play);
        play.wait(0.1);
        has_hidden |= place(play, friend).distance(BEHIND) < 40.0;
    }
    has_hidden
}

#[test]
fn whoever_is_badly_hurt_hides_until_he_is_well() {
    let (mut play, friend, foe) = start("");
    play.wait(0.6);
    wound(&mut play, friend, foe, harm::BULLET);
    assert!(hides(&mut play, friend, 3.0));
    // He is still there: 5 seconds, and one for every five of what he has lost.
    assert!(place(&play, friend).distance(BEHIND) < 40.0);
    // Then he comes out again.
    let mut is_out = false;
    for _ in 0..150 {
        disarm(&mut play);
        play.wait(0.1);
        is_out |=
            play.game.find("friend").is_empty() || place(&play, friend).distance(BEHIND) > 60.0;
    }
    assert!(is_out);
}

/// The soldier has no gun and only stands there, until the magazine of the friend is empty. The way behind the wall
/// and back takes 1.6 seconds and more: that is worth it only if he loads for longer.
#[test]
fn whoever_loads_for_long_does_it_behind_something() {
    for (seconds, is_worth_it) in [(2.62, true), (1.5, false)] {
        let (mut play, friend, _) = start("");
        for known in play.game.timing.movements.values_mut() {
            let loads = Pace {
                seconds,
                ..Pace::default()
            };
            known.insert("reload_smg1".to_owned(), loads);
        }
        assert!(!hides(&mut play, friend, 3.0));
        assert_eq!(hides(&mut play, friend, 60.0), is_worth_it, "{seconds}");
    }
}

/// Whoever strikes with claws comes to him anyway.
#[test]
fn nobody_hides_from_claws() {
    let (mut play, friend, foe) = start("");
    play.wait(0.6);
    wound(&mut play, friend, foe, harm::CLAWS);
    assert!(!hides(&mut play, friend, 3.0));
}

/// Whom the player has sent somewhere he hides as well, but a new order counts at once.
#[test]
fn an_order_calls_him_out() {
    let (mut play, friend, foe) = start("");
    play.game.wants.command = true;
    // To the floor in the open, where the soldier sees him.
    play.run(look(10.3, -70.0, 0.0), 1.5);
    assert!(play.game.squad().stands);
    wound(&mut play, friend, foe, harm::BULLET);
    assert!(hides(&mut play, friend, 2.5));
    for _ in 0..2 {
        play.game.wants.command = true;
        play.run(look(10.3, -70.0, 0.0), 0.1);
    }
    play.wait(1.5);
    let own = place(&play, friend);
    assert!(own.distance(BEHIND) > 40.0, "{own}");
}

/// As on `d3_c17_10b`: Barney has somebody to fight, and the player runs on. He follows and does not stay alone.
#[test]
fn whoever_follows_does_not_stay_behind() {
    let follows = [
        ("actor", "friend"),
        ("StartActive", "1"),
        ("Formation", "0"),
    ];
    let barney = [
        ("targetname", "friend"),
        ("additionalequipment", "weapon_ar2"),
    ];
    let things = [
        thing("npc_barney", "0 0 1", &barney),
        thing("ai_goal_follow", "0 0 0", &follows),
        thing(SOLDIER, "1100 0 1", &[("angles", "0 180 0")]),
    ];
    let mut play = play([-120.0, 0.0, 0.0], Vec::new(), &[], &things);
    for known in play.game.timing.movements.values_mut() {
        let run = Pace {
            seconds: 0.6,
            loops: true,
            speed: 200.0,
            ..Pace::default()
        };
        known.insert("run_holding_all".to_owned(), run);
    }
    play.wait(1.0);
    let friend = play.game.find("friend")[0];
    assert!(place(&play, friend).x > -100.0);
    let far = DVec3::new(-1100.0, 0.0, 0.0);
    play.player.teleport(far, DVec3::ZERO, &play.game.world);
    play.wait(5.0);
    let own = place(&play, friend);
    assert!(own.distance(far) < 700.0, "{own}");
}

/// As on `d3_c17_10b`: the player has climbed a ladder, and no way leads up there. He hides near himself then, whether
/// the player is near or far.
#[test]
fn whoever_cannot_follow_hides_where_he_is() {
    for x in [-200.0, -700.0] {
        let (mut play, friend, foe) = start_at([x, 330.0, 200.0], "", &[]);
        play.wait(0.6);
        wound(&mut play, friend, foe, harm::BULLET);
        assert!(hides(&mut play, friend, 3.0), "{x}");
    }
}

/// He does not finish loading in the open first: that goes on while he runs.
#[test]
fn whoever_is_hurt_while_he_loads_runs_at_once() {
    let (mut play, friend, foe) = start("");
    for known in play.game.timing.movements.values_mut() {
        // Too short to hide for that alone.
        let loads = Pace {
            seconds: 1.5,
            ..Pace::default()
        };
        known.insert("reload_smg1".to_owned(), loads);
    }
    let loads = (0..600).any(|_| {
        disarm(&mut play);
        play.wait(0.1);
        format!("{:?}", play.seen(1)).contains("reload_smg1")
    });
    assert!(loads);
    let own = place(&play, friend);
    shoot(&mut play, friend, foe, (21.0, harm::BULLET));
    play.wait(1.0);
    assert!(place(&play, friend).distance(own) > 60.0);
}

/// As the points of `turrets_barneystay_assault` on `d3_c17_10b`: where the map holds him he stays, until it lets go.
#[test]
fn at_a_point_of_an_attack_he_does_not_hide() {
    let attack = [
        ("targetname", "attack"),
        ("actor", "friend"),
        ("rallypoint", "rally"),
    ];
    let rally = [("targetname", "rally"), ("assaultpoint", "point")];
    let point = [("targetname", "point"), ("nevertimeout", "1")];
    let attack = [
        thing("ai_goal_assault", "0 0 0", &attack),
        thing("assault_rallypoint", "0 0 1", &rally),
        thing("assault_assaultpoint", "0 0 1", &point),
    ];
    let (mut play, friend, foe) = start_at([-120.0, 330.0, 0.0], "", &attack);
    play.game.signal("attack", "Activate");
    play.game.signal("attack", "BeginAssault");
    play.wait(1.0);
    wound(&mut play, friend, foe, harm::BULLET);
    assert!(!hides(&mut play, friend, 3.0));
    play.game.signal("attack", "Deactivate");
    // By then he is well.
    play.wait(12.0);
    wound(&mut play, friend, foe, harm::BULLET);
    assert!(hides(&mut play, friend, 3.0));
}

/// As Alyx at the teleport of `d2_prison_08`: whoever is bound to some points hides only near one of them. All others
/// here have a group of which the map has no point: that does not count.
#[test]
fn whoever_is_bound_hides_near_his_points() {
    for (place, is_near) in [("60 150 0", true), ("-100 0 0", false)] {
        let hint = thing("info_node_hint", place, &[("group", "home")]);
        let (mut play, friend, foe) = start_at([-120.0, 330.0, 0.0], "", &[hint]);
        play.wait(0.6);
        wound(&mut play, friend, foe, harm::BULLET);
        assert_eq!(hides(&mut play, friend, 3.0), is_near, "{place}");
    }
}
