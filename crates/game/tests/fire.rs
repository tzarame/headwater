//! Fire: `docs/behaviour/weapons.md`, section 6.8, and the scenario "Решётка на каналах" of
//! `openspec/changes/living-map/specs/map-physics/spec.md`.

mod common;

use glam::{DVec3, dvec3};
use headwater_formats::bsp::Map;
use headwater_formats::model::Fuel;
use headwater_game::{Blow, Event, PLAYER, harm};
use headwater_test_game::map_of_boxes;
use headwater_world::arms::Arsenal;
use headwater_world::toughness::Toughness;

use common::{Boxes, IDLE, Play, assert_near, floor, text};

type Pairs = Vec<(&'static str, &'static str)>;

/// The red barrel of the game.
const BARREL: Toughness = Toughness {
    is_brittle: false,
    chunks: None,
    health: 20.0,
    club: 1.0,
    bullet: 1.0,
    blast: 1.0,
    bursts: [120.0, 256.0],
    fuel: Fuel {
        burns: true,
        resists_blasts: true,
        ignites_at_half: true,
    },
};

fn barrel(
    name: &'static str,
    origin: &'static str,
    more: &[(&'static str, &'static str)],
) -> Pairs {
    let mut pairs = vec![
        ("classname", "func_physbox"),
        ("model", "*1"),
        ("massscale", "0.1"),
        ("targetname", name),
        ("origin", origin),
        ("OnBreak", "log,Broken,,0,-1"),
        ("OnIgnite", "log,Ignited,,0,-1"),
    ];
    pairs.extend(more);
    pairs
}

fn auto(signals: &[&'static str]) -> Pairs {
    let mut pairs = vec![("classname", "logic_auto")];
    pairs.extend(signals.iter().map(|signal| ("OnMapSpawn", *signal)));
    pairs
}

fn play(entities: &[Pairs], walls: Boxes, is_wet: bool) -> Play {
    play_on("made", entities, walls, is_wet)
}

/// All loose things are barrels. The player stands far away.
fn play_on(name: &str, entities: &[Pairs], walls: Boxes, is_wet: bool) -> Play {
    let small: Boxes = vec![[[-10.0, -10.0, 0.0], [10.0, 10.0, 40.0]]];
    let mut all = vec![walls, small];
    all[0].push(floor());
    let entities: Vec<_> = entities.iter().map(Vec::as_slice).collect();
    let mut map = Map::read(&map_of_boxes(&all, &text(&entities)).encode()).unwrap();
    map.name = name.to_owned();
    if is_wet {
        map.leaves.iter_mut().for_each(|leaf| leaf.contents |= 0x20);
    }
    let loose = map.entities.iter().enumerate();
    let loose = loose.filter(|(_, own)| own.class() == b"func_physbox");
    let arms = Arsenal {
        toughness: loose.map(|(number, _)| (number, BARREL)).collect(),
        ..Arsenal::default()
    };
    let mut play = Play::with_map(map, [-1500.0, 0.0, 0.0], |_| Vec::new(), true);
    play.game.arms = arms.into();
    play
}

fn stand(play: &mut Play, at: DVec3) {
    play.player.teleport(at, DVec3::ZERO, &play.game.world);
}

/// When something exploded, and where.
fn blasts(play: &mut Play, seconds: f64) -> Vec<(f64, DVec3)> {
    let mut found = Vec::new();
    for _ in 0..(seconds * 100.0).round() as usize {
        play.step(IDLE, false);
        let now = play.game.time(1.0);
        let events = play.game.events().iter();
        found.extend(events.filter_map(|(_, event)| match event {
            Event::Exploded { place, sound, .. } => {
                assert_eq!(*sound, Some("BaseExplosionEffect.Sound"));
                Some((now, *place))
            }
            _ => None,
        }));
    }
    found
}

fn hit(play: &mut Play, name: &str, amount: f64, kind: u32) {
    let id = play.game.find(name)[0];
    let blow = Blow {
        amount,
        kind,
        from: None,
        at: None,
        by: PLAYER,
    };
    play.game.hurt(id, blow);
}

#[test]
fn a_burning_barrel_explodes_and_lights_the_next_one() {
    let entities = [
        barrel("a", "0 0 0", &[]),
        barrel("b", "150 0 0", &[]),
        barrel("far", "600 0 0", &[]),
        auto(&["a,Ignite,,1,-1", "a,Ignite,,2,-1"]),
    ];
    let mut play = play(&entities, Vec::new(), false);
    stand(&mut play, dvec3(0.0, 200.0, 0.0));
    let found = blasts(&mut play, 11.0);
    let times: Vec<_> = found.iter().map(|(time, _)| *time).collect();
    // Four seconds each. The second one stood in the explosion of the first one.
    assert_eq!(times.len(), 2, "{times:?}");
    assert_near(times[0], 5.0, 0.05);
    assert_near(times[1], 9.0, 0.1);
    assert_near(found[0].1.distance(dvec3(0.0, 0.0, 20.0)), 0.0, 2.0);
    assert_eq!(
        [play.count("log.broken()"), play.count("log.ignited()")],
        [2, 2]
    );
    assert_eq!(play.game.find("far").len(), 1);
    // 120 in the middle, less farther away, and nothing beyond 256.
    let harm = 100.0 - play.game.kit.health;
    assert!((20.0..60.0).contains(&harm), "{harm}");
}

#[test]
fn a_barrel_that_was_hit_hard_enough_burns_by_itself() {
    let mut play = play(&[barrel("a", "0 0 0", &[])], Vec::new(), false);
    hit(&mut play, "a", 9.0, harm::BULLET);
    assert!(blasts(&mut play, 5.0).is_empty());
    assert_eq!(play.count("log.ignited()"), 0);
    // Now half of it is gone: two seconds are left.
    hit(&mut play, "a", 1.0, harm::CLUB);
    let found = blasts(&mut play, 5.0);
    assert_eq!((found.len(), play.count("log.ignited()")), (1, 1));
    assert_near(found[0].0 - 5.0, 2.0, 0.05);

    let mut play = self::play(&[barrel("a", "0 0 0", &[])], Vec::new(), false);
    hit(&mut play, "a", 20.0, harm::BULLET);
    assert_near(blasts(&mut play, 1.0)[0].0, 0.0, 0.03);
    assert_eq!(play.count("log.ignited()"), 0);
}

/// Water does not put it out, and a filter protects it from fire as from everything else.
#[test]
fn barrels_burn_in_water_and_wait_for_their_filter() {
    let filter = vec![
        ("classname", "filter_activator_name"),
        ("targetname", "filter"),
        ("filtername", "null"),
    ];
    let entities = [
        barrel("a", "0 0 0", &[("damagefilter", "filter")]),
        filter,
        auto(&["a,Ignite,,1,-1", "filter,Kill,,6.5,-1"]),
    ];
    let mut play = play(&entities, Vec::new(), true);
    let found = blasts(&mut play, 12.0);
    assert_eq!(found.len(), 1);
    // It hurts for the first time at 7 seconds.
    assert_near(found[0].0, 10.0, 0.05);
}

#[test]
fn fire_hurts_whoever_touches_it_and_leaves_the_neighbors_alone() {
    let entities = [
        barrel("a", "0 0 0", &[("damagefilter", "filter")]),
        barrel("b", "24 0 0", &[]),
        vec![
            ("classname", "filter_activator_name"),
            ("targetname", "filter"),
            ("filtername", "null"),
        ],
        auto(&["a,IgniteLifetime,5.5,0,-1"]),
    ];
    let harm = |y: f64| {
        let mut play = play(&entities, Vec::new(), false);
        stand(&mut play, dvec3(0.0, y, 0.0));
        play.wait(9.0);
        assert_eq!(play.count("log.ignited()"), 1, "only one of them burns");
        assert!(play.game.flames(1.0).next().is_none());
        100.0 - play.game.kit.health
    };
    // Bodies are 15 and 10 wide on each side.
    assert_eq!(harm(35.0), 25.0);
    assert_eq!(harm(45.0), 0.0);
}

/// Of two equal keys the first one counts.
fn fire(origin: &'static str, more: &[(&'static str, &'static str)]) -> Pairs {
    let mut pairs = more.to_vec();
    pairs.extend([
        ("classname", "env_fire"),
        ("origin", origin),
        ("health", "30"),
        ("firesize", "64"),
        ("fireattack", "0"),
        ("ignitionpoint", "16"),
        ("damagescale", "3"),
        ("OnIgnited", "log,Lit,,0,-1"),
        ("OnExtinguished", "log,Out,,0,-1"),
    ]);
    pairs
}

#[test]
fn fires_light_each_other_as_far_as_they_reach() {
    let first = |more| fire("0 0 0", more);
    let row = |step: [&'static str; 3], bits: &'static str| {
        let mut entities = vec![first(&[("targetname", "first"), ("spawnflags", "1")])];
        entities.extend(step.map(|origin| fire(origin, &[("spawnflags", bits)])));
        entities.push(auto(&["first,StartFire,,1,-1"]));
        let mut play = play(&entities, Vec::new(), false);
        play.wait(10.0);
        (play.count("log.lit()"), play.game.flames(1.0).count())
    };
    assert_eq!(row(["60 0 0", "120 0 0", "180 0 0"], "1"), (4, 4));
    assert_eq!(row(["70 0 0", "140 0 0", "210 0 0"], "1"), (1, 1));
    // With bit 8 nothing but a signal lights them.
    assert_eq!(row(["60 0 0", "120 0 0", "180 0 0"], "9"), (1, 1));
}

#[test]
fn a_fire_burns_for_its_time_and_harms_what_stands_in_it() {
    let mut entities = vec![
        // It hangs above the floor and falls there.
        fire(
            "0 0 60",
            &[("health", "4"), ("spawnflags", "4"), ("targetname", "fire")],
        ),
        auto(&["fire,StartFire,,20,-1", "fire,Extinguish,,21.5,-1"]),
    ];
    let mut near = play(&entities, Vec::new(), false);
    stand(&mut near, dvec3(-30.0, 0.0, 0.0));
    near.wait(0.1);
    let own = near.game.flames(1.0).next().unwrap();
    assert_near(own.place.translation.z, 0.0, 0.1);
    assert_eq!((own.effect, own.strength), ("env_fire_small_smoke", 1.0));
    near.wait(3.7);
    // Once in a second, from the start on.
    assert_eq!(near.game.kit.health, 100.0 - 4.0 * 3.0);
    near.wait(1.0);
    assert_eq!([near.count("log.out()"), near.count("log.lit()")], [1, 0]);
    let mut far = play(&entities, Vec::new(), false);
    stand(&mut far, dvec3(-60.0, 0.0, 0.0));
    far.wait(3.8);
    assert_eq!(far.game.kit.health, 100.0);
    far.wait(18.0);
    assert_eq!([far.count("log.lit()"), far.count("log.out()")], [1, 2]);
    entities.extend([barrel("in", "25 0 0", &[]), barrel("out", "60 0 0", &[])]);
    let mut barrels = self::play(&entities, Vec::new(), false);
    barrels.wait(1.5);
    assert_eq!(barrels.count("log.ignited()"), 1);
}

#[test]
fn a_fire_grows_and_can_be_switched_off_or_gone_for_good() {
    let entities = [
        fire("0 0 0", &[("fireattack", "4"), ("targetname", "slow")]),
        fire(
            "400 0 0",
            &[
                ("spawnflags", "128"),
                ("health", "3"),
                ("targetname", "once"),
            ],
        ),
        fire("800 0 0", &[("targetname", "off")]),
        auto(&[
            "slow,StartFire,,1,-1",
            "once,StartFire,,1,-1",
            "off,Disable,,1,-1",
            "off,StartFire,,2,-1",
            "off,Enable,,3,-1",
            "off,StartFire,,5,-1",
        ]),
    ];
    let mut play = play(&entities, Vec::new(), false);
    play.wait(3.0);
    let strengths = |play: &Play| -> Vec<f32> {
        let flames = play.game.flames(1.0);
        flames.map(|own| own.strength).collect()
    };
    let there = strengths(&play);
    assert_near(there[0].into(), 0.5, 0.02);
    assert_eq!(there.len(), 2);
    assert_eq!(play.game.find("once").len(), 1);
    play.wait(1.5);
    assert!(play.game.find("once").is_empty());
    assert_eq!(play.game.flames(1.0).count(), 1);
    play.wait(1.0);
    assert_eq!(strengths(&play), [1.0; 2]);
}

/// A fire next to it does not light one that is switched off.
#[test]
fn no_heat_lights_a_fire_that_is_switched_off() {
    let entities = [
        fire("0 0 0", &[("spawnflags", "5")]),
        fire("50 0 0", &[("spawnflags", "1"), ("StartDisabled", "1")]),
    ];
    let mut play = play(&entities, Vec::new(), false);
    play.wait(6.0);
    assert_eq!(play.game.flames(1.0).count(), 1);
}

#[test]
fn every_explosion_without_a_radius_reaches_250_units() {
    let hurt = |amount: &'static str, x: f64| {
        let mine = vec![
            ("classname", "env_explosion"),
            ("targetname", "mine"),
            ("origin", "0 0 30"),
            ("iMagnitude", amount),
        ];
        let entities = [mine, auto(&["mine,Explode,,1,-1"])];
        let mut play = play(&entities, Vec::new(), false);
        stand(&mut play, dvec3(x, 0.0, 0.0));
        play.wait(2.0);
        play.game.kit.health < 100.0
    };
    for amount in ["40", "300"] {
        assert!(hurt(amount, 200.0) && !hurt(amount, 280.0), "{amount}");
    }
}

#[test]
fn explosions_of_the_map_obey_their_bits() {
    let explosion = |bits: &'static str| {
        let mine = vec![
            ("classname", "env_explosion"),
            ("targetname", "mine"),
            ("origin", "0 0 30"),
            ("iMagnitude", "100"),
            ("spawnflags", bits),
        ];
        let entities = [mine, auto(&["mine,Explode,,1,-1", "mine,Explode,,2,-1"])];
        let mut play = play(&entities, Vec::new(), false);
        stand(&mut play, dvec3(100.0, 0.0, 0.0));
        let mut told = Vec::new();
        let mut balls = 0;
        for _ in 0..300 {
            play.step(IDLE, false);
            balls = balls.max(play.game.blasts().count());
            told.extend(
                play.game
                    .events()
                    .iter()
                    .filter_map(|(_, event)| match event {
                        Event::Exploded { floor, sound, .. } => {
                            Some((floor.is_some(), sound.is_some()))
                        }
                        _ => None,
                    }),
            );
        }
        (told, balls, 100.0 - play.game.kit.health)
    };
    // Without a radius of its own 250: 60 of 100 are left at this distance.
    let (told, balls, harm) = explosion("0");
    assert_eq!((told, balls), (vec![(true, true)], 1));
    assert_near(harm, 60.0, 1.0);
    let (told, _, harm) = explosion("3");
    assert_eq!((told.len(), harm), (2, 0.0));
    let (told, balls, _) = explosion("84");
    assert_eq!((told, balls), (vec![(false, false)], 0));
}

/// The grate of `d1_canals_01a` in small: five barrels fall into the water, one is lit, each lights
/// others when it breaks, and four broken ones open the way.
#[test]
fn burning_barrels_open_the_grate() {
    let drop = ("damagefilter", "shield");
    let mut entities = vec![
        barrel("b1", "0 0 60", &[drop]),
        barrel("b2", "60 0 60", &[drop]),
        barrel("b3", "120 0 60", &[drop]),
        barrel(
            "b4",
            "180 0 60",
            &[
                drop,
                ("OnBreak", "b2,Ignite,,0,-1"),
                ("OnBreak", "b1,Ignite,,1,-1"),
            ],
        ),
        barrel(
            "b5",
            "240 0 60",
            &[
                drop,
                ("OnBreak", "b4,Ignite,,0,-1"),
                ("OnBreak", "b3,Ignite,,1,-1"),
            ],
        ),
        vec![
            ("classname", "filter_activator_name"),
            ("targetname", "shield"),
            ("filtername", "null"),
        ],
        vec![
            ("classname", "math_counter"),
            ("targetname", "count"),
            ("max", "4"),
            ("OnHitMax", "gate,Kill,,0,-1"),
            ("OnHitMax", "log,Open,,0,-1"),
        ],
        vec![
            ("classname", "func_brush"),
            ("model", "*1"),
            ("targetname", "gate"),
            ("origin", "0 900 0"),
        ],
        auto(&["b5,Ignite,,9,-1", "shield,Kill,,12,-1"]),
    ];
    for barrel in &mut entities[..5] {
        barrel.push(("OnBreak", "count,Add,1,0,-1"));
    }
    let mut play = play(&entities, Vec::new(), true);
    play.wait(12.5);
    assert_eq!(play.game.find("b5").len(), 1);
    play.wait(27.5);
    let [open] = play.heard("log.open()")[..] else {
        panic!("it stays closed");
    };
    assert!((16.0..24.1).contains(&open), "{open}");
    assert!(play.game.find("gate").is_empty());
}

/// If something goes wrong with the barrels, the way must not stay closed for ever.
#[test]
fn the_grate_of_the_game_opens_in_any_case() {
    let gate = |name: &'static str| {
        vec![
            ("classname", "func_brush"),
            ("model", "*1"),
            ("targetname", name),
        ]
    };
    let entities = [
        gate("sewerbarrels_gate_intact"),
        vec![
            ("classname", "logic_relay"),
            ("targetname", "start"),
            ("OnTrigger", "sewerbarrels_5,Ignite,,0,-1"),
        ],
        auto(&["start,Trigger,,2,-1"]),
    ];
    let is_open_after = |map: &str| {
        let mut play = play_on(map, &entities, Vec::new(), false);
        play.wait(41.5);
        assert_eq!(play.game.find("sewerbarrels_gate_intact").len(), 1);
        play.wait(1.0);
        play.game.find("sewerbarrels_gate_intact").is_empty()
    };
    assert!(is_open_after("d1_canals_01a"));
    assert!(!is_open_after("another"));
}
