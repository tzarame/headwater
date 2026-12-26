//! What is heard of things that hit something or slide over it: `docs/behaviour/sound.md`, 6.6.

mod common;

use common::{Boxes, IDLE, Play, assert_near, floor, look, text, walk};
use glam::DVec3;
use headwater_game::{Clatter, Touch};
use headwater_movement::PLACEHOLDERS;
use headwater_test_game::map_of_boxes;

type Keys = &'static [(&'static str, &'static str)];

const FAR: [f64; 3] = [-900.0, -900.0, 0.0];
const START: Keys = &[
    ("classname", "logic_auto"),
    ("OnMapSpawn", "thing,EnableMotion,,0.1,-1"),
    ("OnMapSpawn", "blast,Explode,,0.1,-1"),
];

/// How fast something is that has fallen so deep.
fn fallen(depth: f64) -> f64 {
    (2.0 * PLACEHOLDERS.gravity * depth).sqrt()
}

fn cube() -> Boxes {
    vec![[[-8.0; 3], [8.0; 3]]]
}

fn play(feet: [f64; 3], models: &[(Boxes, f64)], entities: &[Keys]) -> Play {
    let mut all = vec![vec![floor()]];
    all.extend(models.iter().map(|(boxes, _)| boxes.clone()));
    let mut file = map_of_boxes(&all, &text(entities));
    let weights = models.iter().zip(1..);
    let weights: Vec<_> = weights.map(|((_, mass), n)| (n, *mass, "wood")).collect();
    file.weigh(&weights);
    Play::of_map(&file, feet, |_| Vec::new(), true)
}

/// Every step of some seconds.
fn watch(play: &mut Play, seconds: f64) -> Vec<Clatter> {
    let steps = (seconds * 100.0) as usize;
    let steps = (0..steps).flat_map(|_| {
        play.step(IDLE, false);
        play.game.clatter.clone()
    });
    steps.collect()
}

fn hits(all: &[Clatter], entity: usize) -> Vec<Touch> {
    let own = all.iter().filter(|own| own.entity == entity);
    own.filter_map(|own| own.hit).collect()
}

fn slides(all: &[Clatter], entity: usize) -> Vec<Touch> {
    let own = all.iter().filter(|own| own.entity == entity);
    own.filter_map(|own| own.slide).collect()
}

#[test]
fn a_thing_is_heard_when_it_lands_and_not_while_it_lies() {
    let thing: Keys = &[
        ("classname", "func_physbox"),
        ("targetname", "thing"),
        ("model", "*1"),
        ("origin", "0 0 72"),
        ("spawnflags", "32768"),
    ];
    let mut play = play(FAR, &[(cube(), 30.0)], &[thing, START]);
    let all = watch(&mut play, 1.0);
    let hits = hits(&all, 1);
    let first = hits[0];
    assert_near(first.speed, fallen(64.0), 10.0);
    assert_eq!((first.other, first.mass), (None, 30.0));
    assert!(first.towards.distance(DVec3::NEG_Z) < 1e-6 && first.at.z.abs() < 3.0);
    // It hardly bounces.
    assert!(hits.len() < 5, "{hits:?}");
    let all = watch(&mut play, 3.0);
    assert!(all.is_empty(), "{all:?}");
}

/// It stands on an edge and never leaves the floor.
#[test]
fn what_falls_over_is_heard_where_it_strikes() {
    let thing: Keys = &[
        ("classname", "func_physbox"),
        ("targetname", "thing"),
        ("model", "*1"),
        ("origin", "0 0 41"),
        ("angles", "20 0 0"),
        ("spawnflags", "32768"),
    ];
    let tall = vec![[[-8.0, -8.0, -40.0], [8.0, 8.0, 40.0]]];
    let mut play = play(FAR, &[(tall, 30.0)], &[thing, START]);
    let all = watch(&mut play, 3.0);
    let hits = hits(&all, 1);
    let hardest = hits.iter().max_by(|a, b| a.speed.total_cmp(&b.speed));
    let hardest = hardest.expect("it has fallen over");
    // Its upper end comes down much faster than its middle.
    assert!(hardest.speed > 150.0, "{hits:?}");
    assert!(hardest.at.x.abs() > 40.0, "{hardest:?}");
}

#[test]
fn a_thing_scrapes_as_long_as_it_slides_and_nobody_holds_it() {
    let thing: Keys = &[
        ("classname", "func_physbox"),
        ("targetname", "thing"),
        ("model", "*1"),
        ("origin", "100 0 8"),
        ("spawnflags", "256"),
    ];
    let blast: Keys = &[
        ("classname", "env_physexplosion"),
        ("targetname", "blast"),
        ("targetentityname", "thing"),
        ("origin", "60 0 8"),
        ("magnitude", "40"),
        ("spawnflags", "1"),
    ];
    let mut play = play([0.0; 3], &[(cube(), 20.0)], &[thing, blast, START]);
    let all = watch(&mut play, 4.0);
    let slides = slides(&all, 1);
    assert!(slides.len() > 20, "{slides:?}");
    assert!(slides[1].speed > 100.0 && slides.last().unwrap().speed < 40.0);
    assert!(all.iter().all(|own| own.entity == 1 && !own.is_fallen));
    // Walking makes no such sound, and neither does something that hangs in the hands.
    let place = play.seen(1)[0].origin;
    play.player.teleport(
        DVec3::new(place.x - 40.0, 0.0, 0.05),
        DVec3::ZERO,
        &play.game.world,
    );
    play.press(50.0, 0.0);
    play.run(look(50.0, 0.0, 0.0), 0.5);
    assert!(play.game.is_holding(), "{place}");
    let mut held = Vec::new();
    for _ in 0..100 {
        play.step(walk(0.0), false);
        held.extend(play.game.clatter.clone());
    }
    assert!(held.iter().all(|own| own.slide.is_none()), "{held:?}");
}

#[test]
fn of_two_things_both_are_heard_with_the_weight_of_the_lighter_one() {
    let upper: Keys = &[
        ("classname", "func_physbox"),
        ("targetname", "thing"),
        ("model", "*1"),
        ("origin", "0 0 72"),
        ("spawnflags", "32768"),
    ];
    let lower: Keys = &[
        ("classname", "func_physbox"),
        ("model", "*2"),
        ("origin", "0 0 8"),
    ];
    let models = [(cube(), 3.0), (cube(), 50.0)];
    let mut play = play(FAR, &models, &[upper, lower, START]);
    let all = watch(&mut play, 1.0);
    let [upper, lower] = [1, 2].map(|entity| hits(&all, entity)[0]);
    assert_eq!((upper.other, lower.other), (Some(2), Some(1)));
    assert_eq!((upper.mass, lower.mass), (3.0, 3.0));
    assert_near(upper.speed, fallen(48.0), 10.0);
    assert_near(upper.speed, lower.speed, 1e-6);
    assert!(upper.towards.distance(-lower.towards) < 1e-6);
}
