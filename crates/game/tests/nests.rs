//! Boxes with balls of the Combine, which hold the fields of the maps. `docs/behaviour/map-logic.md`, 3.9.2.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::DVec3;
use headwater_game::harm;

use common::{IDLE, Play, assert_near, look};
use fights::*;

const NEST: &str = "func_combine_ball_spawner";
const GUN: &str = "weapon_physcannon";

type Keys<'a> = &'a [(&'static str, &'static str)];

/// A box of 200 units around (400, 0, 150), and the player with the gravity gun before it.
fn start(keys: Keys) -> Play {
    let own = [
        ("model", "*1"),
        ("targetname", "nest"),
        ("ballcount", "1"),
        ("minspeed", "75"),
        ("maxspeed", "75"),
        ("ballradius", "20"),
        ("ballrespawntime", "-1"),
        ("spawnflags", "8192"),
        ("OnBallGrabbed", "log,Grabbed,,0,-1"),
        ("OnLastBallGrabbed", "log,Last,,0,-1"),
        ("OnBallReinserted", "log,Again,,0,-1"),
    ];
    // The first of two equal keys counts.
    let nest = thing(NEST, "400 0 150", &[keys, &own].concat());
    let cube = vec![[[-100.0; 3], [100.0; 3]]];
    let mut play = play([0.0; 3], Vec::new(), &[cube], &[nest]);
    play.game.kit.weapons.insert(GUN.to_owned(), 0);
    play.game.kit.in_hands = Some(GUN.to_owned());
    play.wait(1.0);
    play
}

fn balls(play: &Play) -> Vec<(DVec3, DVec3)> {
    play.game.balls().collect()
}

/// Looks at the first ball for a step, with these keys of the gun.
fn at_ball(play: &mut Play, keys: [bool; 2]) {
    let place = balls(play)[0].0;
    let way = place - play.player.eyes();
    let pitch = -way.z.atan2(way.truncate().length()).to_degrees();
    let yaw = way.y.atan2(way.x).to_degrees();
    [play.game.wants.attack, play.game.wants.attack2] = keys;
    play.step(look(pitch as f32, yaw as f32, 0.0), false);
}

/// It never leaves the box, never gets slower, and harms nobody.
#[test]
fn a_ball_flies_in_its_box() {
    for (flags, is_free) in [("8192", true), ("0", false)] {
        let mut play = start(&[("spawnflags", flags)]);
        let middle = DVec3::new(400.0, 0.0, 150.0);
        let mut seen = [DVec3::INFINITY, DVec3::NEG_INFINITY];
        for _ in 0..400 {
            play.wait(0.05);
            let [(place, velocity)] = balls(&play)[..] else {
                panic!("{:?}", balls(&play));
            };
            assert_near(velocity.length(), 75.0, 0.01);
            let off = place - middle;
            assert!(off.abs().max_element() <= 80.01, "{off}");
            seen = [seen[0].min(off), seen[1].max(off)];
        }
        let far = seen[1] - seen[0];
        assert!(far.max_element() > 100.0, "{far}");
        assert_eq!(far.truncate().length() > 1.0, is_free, "{far}");
    }
    assert!(balls(&start(&[("spawnflags", "12288")])).is_empty());
}

/// The gun takes it out once, the map hears of that, and no other one comes. Thrown it is a ball like all others.
#[test]
fn the_gravity_gun_takes_it_out() {
    let mut play = start(&[]);
    // Whatever else happens does not take it out.
    let id = only(&play, NEST);
    hit(&mut play, id, 1000.0, harm::BLAST);
    play.wait(0.1);
    assert_eq!(play.count("log.grabbed()"), 0);
    at_ball(&mut play, [false, true]);
    let log = watch(&mut play, IDLE, 5.0);
    assert_eq!(blows(&log), []);
    assert_eq!(play.count("log.grabbed()"), 1);
    assert_eq!(play.count("log.last()"), 1);
    // It is in the gun, and stays there.
    let [(place, _)] = balls(&play)[..] else {
        panic!("{:?}", balls(&play));
    };
    assert!(place.distance(play.player.eyes()) < 80.0, "{place}");
    play.game.wants.attack = true;
    watch(&mut play, look(0.0, 90.0, 0.0), 0.1);
    assert!(balls(&play)[0].1.y > 1000.0);
    play.wait(5.0);
    assert!(balls(&play).is_empty());
    assert_eq!(play.count("log.grabbed()"), 1);

    // Without taking it first.
    let mut play = start(&[]);
    let near = DVec3::new(250.0, 0.0, 0.0);
    play.player.teleport(near, DVec3::ZERO, &play.game.world);
    at_ball(&mut play, [true, false]);
    play.wait(0.2);
    assert_eq!(play.count("log.grabbed()"), 1);
}

/// Where the map wants that, another one comes when the first has exploded, and one that flies in stays.
#[test]
fn others_come_and_come_back() {
    let mut play = start(&[("ballrespawntime", "4")]);
    at_ball(&mut play, [false, true]);
    play.wait(6.0);
    assert_eq!(balls(&play).len(), 1, "the gun holds it");
    play.game.wants.attack = true;
    watch(&mut play, look(-20.0, 0.0, 0.0), 0.05);
    play.wait(2.0);
    assert_eq!(play.count("log.again()"), 1);
    let [(_, velocity)] = balls(&play)[..] else {
        panic!("{:?}", balls(&play));
    };
    assert_near(velocity.length(), 75.0, 0.01);

    at_ball(&mut play, [false, true]);
    play.wait(1.0);
    play.game.wants.attack = true;
    watch(&mut play, look(0.0, 90.0, 0.0), 0.05);
    play.wait(4.0);
    assert!(balls(&play).is_empty());
    play.wait(4.0);
    assert_eq!(balls(&play).len(), 1);
    assert_eq!(play.count("log.grabbed()"), 2);
}
