//! What raises dust: `docs/behaviour/enemies.md`, 13.9, and `docs/behaviour/map-logic.md`, 3.15.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::{DVec3, Vec3};
use headwater_game::{Dust, Event, harm};
use headwater_world::particles::{BAIT_FALLS, GUARD_COMES, LION_COMES, LION_GOES, PUFFS, THUMPS};

use common::{IDLE, Play};
use fights::*;

/// The sand lies a little higher than the ground.
fn on_sand(entities: &[Pairs]) -> Play {
    let sand = vec![[[-1900.0, -1900.0, -8.0], [1900.0, 1900.0, 1.0]]];
    play_changed([0.0, 0.0, 1.0], map(sand, &[], entities), |solids| {
        solids.sand.insert(1);
    })
}

fn auto(signal: &'static str) -> Pairs {
    vec![("classname", "logic_auto"), ("OnMapSpawn", signal)]
}

fn dusts(log: &Log, effect: &str) -> Vec<(f64, Dust)> {
    let all = log.iter().filter_map(|(when, _, event)| match event {
        Event::Dusts(dust) if dust.effect == effect => Some((*when, *dust)),
        _ => None,
    });
    all.collect()
}

fn assert_on_floor(dust: &Dust, x: f64) {
    let place = dust.place.translation;
    assert!(
        (place - DVec3::new(x, 0.0, 1.0)).length() < 100.0,
        "{place}"
    );
    assert!((place.z - 1.0).abs() < 1.5, "{place}");
    let floor = dust.floor.expect("it has the color of a floor");
    assert!(floor.thing.is_none() && floor.normal.z > 0.9);
}

#[test]
fn whoever_comes_out_of_the_ground_raises_dust() {
    let buried = |class, name: &'static str, place| {
        let own = [
            ("targetname", name),
            ("startburrowed", "1"),
            ("spawnflags", "65536"),
            ("eludedist", "300"),
        ];
        thing(class, place, &own)
    };
    let entities = [
        buried("npc_antlion", "lion", "700 0 1"),
        buried("npc_antlionguard", "guard", "-1500 0 1"),
        auto("*,Unburrow,,1,-1"),
    ];
    let mut play = on_sand(&entities);
    let log = watch(&mut play, IDLE, 1.5);
    let [(_, lion)] = dusts(&log, LION_COMES)[..] else {
        panic!("{log:?}");
    };
    assert_on_floor(&lion, 700.0);
    let [(_, guard)] = dusts(&log, GUARD_COMES)[..] else {
        panic!("{log:?}");
    };
    assert_on_floor(&guard, -1500.0);
    assert_eq!((guard.size, guard.color), (1.0, Vec3::ONE));
    // Whoever hits it is farther away than it follows, so it goes again.
    // Nothing hurts it before it is out.
    play.wait(1.5);
    let id = only(&play, "npc_antlion");
    hit(&mut play, id, 1.0, harm::BULLET);
    let log = watch(&mut play, IDLE, 4.0);
    let goes = dusts(&log, LION_GOES);
    assert_eq!(goes.len(), 1);
    assert!(goes[0].1.floor.is_some());
}

/// Thirty-two clouds in all directions, and a small one has smaller clouds.
#[test]
fn each_blow_of_a_thumper_raises_a_ring() {
    let ring = |scale: &'static str| {
        let own = [("targetname", "thumper"), ("dustscale", scale)];
        let mut play = on_sand(&[thing("prop_thumper", "500 0 1", &own)]);
        let log = watch(&mut play, IDLE, 12.0);
        let blows = sounds(&log, "coast.thumper_dust");
        let all = dusts(&log, THUMPS);
        assert!(!blows.is_empty() && all.len() == 32 * blows.len());
        let ways = all[..32].iter().map(|(_, dust)| {
            assert_on_floor(dust, 500.0);
            dust.place.transform_vector3(DVec3::X)
        });
        let ways: Vec<_> = ways.collect();
        for pair in ways.windows(2) {
            assert!((pair[0].angle_between(pair[1]).to_degrees() - 11.25).abs() < 0.01);
        }
        assert!(ways.iter().sum::<DVec3>().length() < 1e-9);
        all[0].1.size
    };
    assert_eq!((ring("256"), ring("Small Thumper")), (1.0, 0.5));
}

#[test]
fn bait_leaves_its_spores_where_it_falls() {
    let mut play = on_sand(&[]);
    play.game.kit.weapons.insert("weapon_bugbait".to_owned(), 0);
    play.game.kit.in_hands = Some("weapon_bugbait".to_owned());
    play.wait(1.2);
    let mut log = Vec::new();
    for step in 0..30 {
        play.game.wants.attack = step < 3;
        log.extend(watch(&mut play, IDLE, 0.1));
    }
    let [(when, spores)] = dusts(&log, BAIT_FALLS)[..] else {
        panic!("{log:?}");
    };
    assert_eq!(sounds(&log, "GrenadeBugBait.Splat"), [when]);
    // It has a color of its own, wherever that is.
    assert!(spores.floor.is_none() && spores.color.x > spores.color.z);
}

/// `env_dustpuff` as on `d1_eli_02` and `d2_prison_03`.
#[test]
fn a_map_can_ask_for_dust() {
    let puff = |name: &'static str, scale, speed, color| {
        let own = [
            ("targetname", name),
            ("scale", scale),
            ("speed", speed),
            ("color", color),
        ];
        thing("env_dustpuff", "300 0 90", &own)
    };
    let entities = [
        puff("slow", "120", "20", "128 128 128"),
        puff("fast", "32", "64", "255 0 51"),
        auto("*,SpawnDust,,1,-1"),
    ];
    let mut play = on_sand(&entities);
    let log = watch(&mut play, IDLE, 2.0);
    let [(when, slow)] = dusts(&log, PUFFS[0])[..] else {
        panic!("{log:?}");
    };
    assert!((when - 1.0).abs() < 0.03, "{when}");
    assert!((slow.size - 1.2).abs() < 1e-6);
    // It hangs where the map wants it.
    assert_eq!(slow.place.translation, DVec3::new(300.0, 0.0, 90.0));
    let [(_, fast)] = dusts(&log, PUFFS[1])[..] else {
        panic!("{log:?}");
    };
    assert_eq!((fast.size, fast.color), (0.32, Vec3::new(1.0, 0.0, 0.2)));
    assert!(play.notes_with("does nothing yet").is_empty());
}
