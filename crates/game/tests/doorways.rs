//! People open doors that nobody has locked. `docs/behaviour/acting.md`, 5.4.

mod common;
#[path = "common/stage.rs"]
mod stage;

use glam::DVec3;
use headwater_formats::bsp::Map;
use headwater_world::placement;
use headwater_world::solid::EntityShape;

use common::{Boxes, IDLE, Play, assert_near, walk};
use stage::{Pairs, Stage, auto, citizen, script};

/// Number of the entity.
const DOOR: usize = 1;

type Keys<'a> = &'a [(&'static str, &'static str)];

/// A wall at x = 200 with a gap 48 wide, from y = -48 to 0.
fn walls() -> Boxes {
    vec![
        [[198.0, -900.0, 0.0], [202.0, -48.0, 200.0]],
        [[198.0, 0.0, 0.0], [202.0, 900.0, 200.0]],
    ]
}

/// A leaf that turns by 100 degrees in a second, with the hinge at y = 0.
fn leaf(keys: Keys) -> Pairs {
    let own = [
        ("classname", "prop_door_rotating"),
        ("model", "models/leaf.mdl"),
        ("targetname", "door"),
        ("origin", "200 0 0"),
        ("returndelay", "1"),
        ("OnOpen", "a,Open,,0,-1"),
        ("OnClose", "a,Shuts,,0,-1"),
        ("OnFullyClosed", "a,Shut,,0,-1"),
    ];
    // The first of two equal keys counts.
    [keys, &own].concat()
}

/// Ann walks 100 units in a second from (0, -24) to (400, -24).
fn play(
    feet: [f64; 3],
    walls: Boxes,
    door: Pairs,
    signals: &[&'static str],
    more: &[Pairs],
) -> Play {
    let ann = citizen("ann", "0 -24 0");
    let there = script("script", "ann", "400 -24 0", &[]);
    let entities = [&[door, auto(signals), ann, there][..], more].concat();
    play_of(feet, walls, &entities)
}

fn play_of(feet: [f64; 3], walls: Boxes, entities: &[Pairs]) -> Play {
    let stage = Stage {
        walls,
        models: vec![vec![[[-2.0, -48.0, 0.0], [2.0, 0.0, 100.0]]]],
        ..Stage::default()
    };
    let shapes = |map: &Map| {
        let doors = map.entities.iter().enumerate();
        let doors = doors.filter(|(_, own)| own.class() == b"prop_door_rotating");
        let corner = |n: usize| {
            let pick = |axis: usize, low, high| if n >> axis & 1 == 0 { low } else { high };
            DVec3::new(pick(0, -2.0, 2.0), pick(1, -48.0, 0.0), pick(2, 0.0, 100.0))
        };
        let doors = doors.map(|(entity, text)| EntityShape {
            entity,
            pieces: vec![(0..8).map(corner).collect()],
            place: placement::exact(text),
            is_solid: true,
            stands: false,
        });
        doors.chain(common::people(map)).collect()
    };
    let mut play = Play::with_map(stage.map(entities), feet, shapes, true);
    play.game.timing = stage.timing(entities);
    play
}

const GO: &str = "script,BeginSequence,,0.5,-1";
const NOWHERE: [f64; 3] = [-900.0, 900.0, 0.0];

fn x(play: &Play, entity: usize) -> f64 {
    play.seen(entity)[0].origin.x
}

/// She never stops, and the leaf swings away from her.
#[test]
fn whoever_comes_opens_the_door_without_a_stop() {
    let mut play = play(NOWHERE, walls(), leaf(&[]), &[GO], &[]);
    play.wait(1.0);
    let (mut slowest, mut widest) = (f64::INFINITY, 0f64);
    for _ in 0..300 {
        let before = x(&play, 3);
        play.step(IDLE, false);
        slowest = slowest.min(x(&play, 3) - before);
        widest = widest.max(play.yaw(DOOR));
    }
    assert!(slowest > 0.95, "{slowest}");
    assert_near(widest, 90.0, 1e-6);
    // It opens a little before she is there: 100 * (0.27 + 0.9) + 20 units.
    let [opened] = play.heard("a.open()")[..] else {
        panic!("not once");
    };
    assert!((0.9..1.3).contains(&opened), "{opened}");
    // It closes a second after that, but not before she is out of it.
    play.wait(4.0);
    assert_eq!(play.count("a.shut()"), 1);
    assert!(play.heard("a.shut()")[0] > 3.5);
}

#[test]
fn the_leaf_swings_away_from_both_sides() {
    let widest = |from: &'static str, to: &'static str| {
        let there = script("script", "ann", to, &[]);
        let entities = [leaf(&[]), auto(&[GO]), citizen("ann", from), there];
        let mut play = play_of(NOWHERE, walls(), &entities);
        let mut yaws = Vec::new();
        for _ in 0..40 {
            yaws.push(play.wait(0.1).yaw(DOOR));
        }
        yaws.into_iter().max_by(|a, b| a.abs().total_cmp(&b.abs()))
    };
    assert_near(widest("0 -24 0", "400 -24 0").unwrap(), 90.0, 1.0);
    assert_near(widest("400 -24 0", "0 -24 0").unwrap(), -90.0, 1.0);
}

#[test]
fn a_locked_door_is_a_wall_until_it_is_unlocked() {
    let door = leaf(&[("spawnflags", "2048")]);
    let mut play = play(NOWHERE, walls(), door, &[GO, "door,Unlock,,5,-1"], &[]);
    play.wait(4.9);
    assert_eq!(play.count("a.open()"), 0);
    assert!((150.0..192.0).contains(&x(&play, 3)), "{}", x(&play, 3));
    play.wait(5.0);
    assert_eq!(play.count("a.open()"), 1);
    assert_near(x(&play, 3), 400.0, 1.0);
}

/// Bit 256 is for hands, 512 keeps people out, and without either only the map opens it.
#[test]
fn sliding_doors_open_only_if_they_are_for_people() {
    let opens = |flags: &'static str| {
        let door = vec![
            ("classname", "func_door"),
            ("model", "*1"),
            ("targetname", "door"),
            ("origin", "200 0 0"),
            ("movedir", "0 90 0"),
            ("spawnflags", flags),
            ("wait", "-1"),
            ("OnOpen", "a,Open,,0,-1"),
        ];
        let mut play = play(NOWHERE, walls(), door, &[GO], &[]);
        play.wait(4.0);
        play.count("a.open()") == 1
    };
    assert_eq!(
        ["256", "1024", "0", "768"].map(opens),
        [true, true, false, false]
    );
}

#[test]
fn a_door_waits_for_whoever_stands_in_it() {
    let go = [GO, "door,Open,,0,-1"];
    let shut_after = |feet: [f64; 3]| {
        let mut play = play(feet, walls(), leaf(&[]), &go[1..], &[]);
        play.wait(4.0);
        play.heard("a.shut()").first().copied()
    };
    // Open for 0.9 seconds, a second long, and closed after 0.9 more.
    assert_near(shut_after(NOWHERE).unwrap(), 2.8, 0.1);
    assert_eq!(shut_after([200.0, -24.0, 0.0]), None, "in the opening");
    assert_near(shut_after([260.0, -24.0, 0.0]).unwrap(), 2.8, 0.1);
    assert_near(shut_after([150.0, -24.0, 0.0]).unwrap(), 2.8, 0.1);
    // Beside the opening, but in the arc.
    let mut play = play([300.0, -20.0, 0.0], walls(), leaf(&[]), &go[1..], &[]);
    play.wait(1.2);
    while play.player.feet().x > 252.0 {
        play.step(walk(180.0), false);
    }
    play.wait(4.0);
    let far = play.player.feet().x - 200.0;
    assert!((34.0..44.0).contains(&far), "not in the opening: {far}");
    assert_eq!(play.count("a.shuts()"), 0, "it does not even begin");
    // The rest of the second passes when the player has gone.
    let mut play = crate::play([200.0, -24.0, 0.0], walls(), leaf(&[]), &go[1..], &[]);
    play.wait(5.0).run(walk(0.0), 1.0).wait(3.0);
    assert!((6.5..8.5).contains(&play.heard("a.shut()")[0]));
}

#[test]
fn both_leaves_of_a_double_door_open_together() {
    let wide = vec![
        [[198.0, -900.0, 0.0], [202.0, -48.0, 200.0]],
        [[198.0, 48.0, 0.0], [202.0, 900.0, 200.0]],
    ];
    let second = |name: &'static str| {
        let mut second = leaf(&[("angles", "0 180 0")]);
        second
            .iter_mut()
            .filter(|own| own.0 == "targetname")
            .for_each(|own| own.1 = name);
        second
    };
    let yaws = |name: &'static str, by_hand: bool| {
        let feet = if by_hand {
            [150.0, -24.0, 0.0]
        } else {
            NOWHERE
        };
        let signals = [GO];
        let signals = &signals[usize::from(by_hand)..];
        let mut play = play(feet, wide.clone(), leaf(&[]), signals, &[second(name)]);
        if by_hand {
            play.wait(0.1).press(0.0, 0.0);
        }
        play.wait(if by_hand { 0.5 } else { 2.0 });
        [DOOR, 5].map(|door| play.yaw(door).abs())
    };
    for by_hand in [true, false] {
        let [first, second] = yaws("door", by_hand);
        assert!(first > 40.0 && second < 140.0, "{first} {second}");
        let [first, second] = yaws("other", by_hand);
        assert!(first > 40.0 && second > 179.0, "{first} {second}");
    }
}

/// Dog has no hands for that, and neither have zombies.
#[test]
fn whoever_knows_no_doors_waits() {
    let opens = |class: &'static str| {
        let mut ann = citizen("ann", "0 -24 0");
        ann[0].1 = class;
        let there = script("script", "ann", "400 -24 0", &[]);
        let entities = [leaf(&[]), auto(&[GO]), ann, there];
        let mut play = play_of(NOWHERE, walls(), &entities);
        play.wait(4.0);
        play.count("a.open()") == 1
    };
    assert!(opens("npc_alyx"));
    assert!(!opens("npc_dog"));
}
