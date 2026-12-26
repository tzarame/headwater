//! Water: `docs/behaviour/movement.md`, section 13, and the scenarios of
//! `openspec/changes/living-map/specs/swimming/spec.md`. How one gets out of it is tested in
//! `headwater-movement`.

mod common;
#[path = "common/water.rs"]
mod pools;

use glam::dvec3;
use headwater_formats::bsp::Map;
use headwater_game::Event;
use headwater_movement::{Controls, PLACEHOLDERS};
use headwater_test_game::map_of_boxes;
use headwater_world::models::Models;
use headwater_world::solid::Solids;

use common::{Boxes, IDLE, Play, assert_near, floor, look, text};
use pools::{cut, flood, wet_leaf};

type Pairs<'a> = &'a [(&'a str, &'a str)];

/// The floor is at 0 and the surface of the water there, `None` without any. The first model can be
/// water too: a box in its own space.
fn play(
    feet: [f64; 3],
    surface: Option<f32>,
    pool: Option<[[f32; 3]; 2]>,
    models: &[Boxes],
    entities: &[Pairs],
) -> Play {
    let mut all = vec![vec![floor()]];
    all.extend(models.iter().cloned());
    let mut map = Map::read(&map_of_boxes(&all, &text(entities)).encode()).unwrap();
    if let Some(surface) = surface {
        flood(&mut map, surface);
    }
    let name = map.entities.iter().find_map(|own| own.get("map"));
    map.name = String::from_utf8_lossy(name.unwrap_or_default()).into_owned();
    if map.entities.iter().any(|own| own.get("poison").is_some()) {
        let wet = map
            .leaves
            .iter_mut()
            .filter(|leaf| leaf.contents & 0x20 != 0);
        wet.for_each(|leaf| leaf.contents = 0x10);
    }
    if let Some([min, max]) = pool {
        let mut child = wet_leaf(&mut map);
        for axis in 0..3 {
            let mut normal = [0.0; 3];
            normal[axis] = 1.0;
            child = cut(&mut map, normal, max[axis], child);
            normal[axis] = -1.0;
            child = cut(&mut map, normal, -min[axis], child);
        }
        map.models[1].root = child;
    }
    // Tests have no table of materials.
    let mut solids = Solids::new(&map, &Models::default());
    for (number, entity) in map.entities.iter().enumerate() {
        if let Some([density]) = entity.numbers::<1>("density") {
            solids.matter.get_mut(&number).unwrap().density = density.into();
        }
    }
    Play::of_solids(map, solids, feet)
}

fn up() -> Controls {
    Controls { up: 1.0, ..IDLE }
}

fn events(play: &mut Play, controls: Controls, seconds: f64) -> Vec<String> {
    let mut names = Vec::new();
    for _ in 0..(seconds * 100.0) as usize {
        play.step(controls, false);
        names.extend(
            play.game
                .events()
                .iter()
                .filter_map(|(_, event)| match event {
                    Event::Plays(name) => Some(name.clone()),
                    Event::Hums(name) => Some(format!("+{name}")),
                    Event::Quiet(name) => Some(format!("-{name}")),
                    _ => None,
                }),
        );
    }
    names
}

/// Scenario "Труба под водой": the way to the air pocket of `d1_canals_03` is 711 long.
#[test]
fn the_air_lasts_for_the_longest_dive() {
    let mut play = play([0.0, 0.0, 100.0], Some(400.0), None, &[], &[]);
    play.game.kit.has_suit = true;
    let mut steps = 0;
    while play.player.feet().x < 711.0 {
        play.step(look(0.0, 0.0, 1.0), false);
        steps += 1;
        assert!(steps < 700, "it takes too long");
    }
    assert!(play.player.is_swimming());
    assert_eq!(play.game.kit.health, 100.0);
    assert!(play.game.air() > 0.3, "{}", play.game.air());
    // As much again, and it is over.
    play.run(look(0.0, 0.0, 1.0), 6.0);
    assert!(play.game.kit.health < 100.0 && play.game.air() == 0.0);
}

#[test]
fn one_sinks_slowly_and_comes_up_again() {
    let mut play = play([0.0, 0.0, 300.0], Some(320.0), None, &[], &[]);
    let feet = play.player.feet().z;
    play.wait(5.0);
    let sunk = feet - play.player.feet().z;
    // The first bit goes faster: nobody starts at rest in the air above it.
    assert_near(sunk, 5.0 * PLACEHOLDERS.sinking_speed, 45.0);
    play.run(up(), 3.0);
    assert_near(play.player.eyes().z, 320.0 + PLACEHOLDERS.dry_eyes, 0.5);
    assert!(play.game.air() > 0.0);
}

/// The water of the pit of `d1_canals_03` rises and takes the player along.
#[test]
fn water_can_move() {
    let entities: [Pairs; 2] = [
        &[
            ("classname", "func_water_analog"),
            ("model", "*1"),
            ("origin", "0 0 0"),
            ("movedir", "-90 0 0"),
            ("movedistance", "200"),
            ("speed", "20"),
            ("OnFullyOpen", "a,Full,,0,-1"),
        ],
        &[
            ("classname", "logic_auto"),
            ("OnMapSpawn", "pool,Open,,2,-1"),
        ],
    ];
    let mut named = entities[0].to_vec();
    named.push(("targetname", "pool"));
    let nothing: Boxes = vec![[[900.0, 900.0, -8.0], [910.0, 910.0, -2.0]]];
    let pool = [[-300.0, -300.0, -500.0], [300.0, 300.0, 20.0]];
    let mut play = play(
        [0.0; 3],
        None,
        Some(pool),
        &[nothing],
        &[&named, entities[1]],
    );
    play.wait(1.5);
    // Up to the knees.
    assert!(play.player.is_on_floor() && play.game.is_wet([0.0, 0.0, 19.0].into()));
    assert!(!play.game.is_wet([0.0, 0.0, 21.0].into()));
    assert!(!play.game.is_wet([310.0, 0.0, 5.0].into()));
    play.run(up(), 5.0);
    // Whoever does nothing sinks as fast as it rises.
    play.wait(0.5);
    let before = play.player.feet().z;
    play.wait(1.0);
    assert_near(play.player.feet().z, before, 1.0);
    play.run(up(), 3.5);
    assert_eq!(play.count("a.full()"), 0);
    // It has risen for 9.5 seconds, and the player with it.
    let surface = play.player.water.unwrap().surface;
    assert_near(surface, 20.0 + 190.0, 1.0);
    assert_near(play.player.eyes().z, surface + PLACEHOLDERS.dry_eyes, 0.5);
    play.run(up(), 3.0);
    assert_eq!(play.count("a.full()"), 1);
    assert_near(play.player.water.unwrap().surface, 220.0, 0.1);
    assert_eq!(play.player.water.unwrap().flow, glam::DVec3::ZERO);
}

#[test]
fn a_current_takes_along_whoever_swims() {
    let volume: Boxes = vec![[[-500.0, -100.0, 0.0], [500.0, 100.0, 400.0]]];
    let push: Pairs = &[
        ("classname", "trigger_push"),
        ("model", "*1"),
        ("spawnflags", "1"),
        ("pushdir", "0 180 0"),
        ("speed", "100"),
    ];
    let way = |surface: Option<f32>, controls: Controls| {
        let feet = [0.0, 0.0, if surface.is_some() { 200.0 } else { 0.0 }];
        let mut play = play(feet, surface, None, std::slice::from_ref(&volume), &[push]);
        play.run(controls, 1.0);
        let before = play.player.feet().x;
        play.run(controls, 1.0);
        play.player.feet().x - before
    };
    assert_near(way(Some(300.0), IDLE), -100.0, 1.0);
    // One gets on against it.
    assert_near(way(Some(300.0), look(0.0, 0.0, 1.0)), 50.0, 2.0);
    // How strong it is on land nobody knows. The same rule serves there: see `Action::Push`.
    assert_near(way(None, IDLE), -100.0, 1.0);
}

#[test]
fn water_breaks_a_fall_with_a_splash() {
    let mut deep = play([0.0, 0.0, 1200.0], Some(300.0), None, &[], &[]);
    let names = events(&mut deep, IDLE, 3.0);
    assert_eq!(names, ["Physics.WaterSplash", "+Player.AmbientUnderWater"]);
    assert_eq!(deep.game.kit.health, 100.0);
    assert_eq!(events(&mut deep, up(), 2.0), ["-Player.AmbientUnderWater"]);
    // Whoever goes in slowly makes none.
    let mut slow = play([0.0, 0.0, 285.0], Some(300.0), None, &[], &[]);
    assert_eq!(
        events(&mut slow, look(80.0, 0.0, 1.0), 2.0),
        ["+Player.AmbientUnderWater"]
    );
}

// Things in the water: `docs/behaviour/map-physics.md`, 2.3 and 4.4.

/// 40 by 40, 30 high, the origin in the middle. A slender one would lie down in the water.
fn drum() -> Boxes {
    vec![[[-20.0, -20.0, -15.0], [20.0, 20.0, 15.0]]]
}

/// `density`: of what it is made of. Its weight is that of something twice as heavy as water.
fn thing<'a>(model: &'a str, origin: &'a str, density: &'a str) -> Vec<(&'a str, &'a str)> {
    vec![
        ("classname", "func_physbox"),
        ("model", model),
        ("origin", origin),
        ("density", density),
    ]
}

fn at(play: &Play, entity: usize) -> glam::DVec3 {
    play.seen(entity)[0].origin
}

const AWAY: [f64; 3] = [-1500.0, 0.0, 0.0];

#[test]
fn things_swim_as_deep_as_their_material_tells() {
    let things = [
        // They are put on the water by the map.
        thing("*1", "0 0 201", "200"),
        thing("*1", "200 0 201", "400"),
        // One comes up from the floor and one falls from above.
        thing("*1", "400 0 20", "200"),
        thing("*1", "600 0 500", "200"),
        thing("*1", "800 0 201", "1200"),
        // The lightest of the game, and that does not look at the weight.
        thing("*1", "1000 0 201", "150"),
    ];
    let mut things: Vec<_> = things.into_iter().collect();
    things[5].push(("massscale", "10"));
    for late in &mut things[2..4] {
        late.extend([("spawnflags", "32768"), ("targetname", "late")]);
    }
    things.push(vec![
        ("classname", "logic_auto"),
        ("OnMapSpawn", "late,EnableMotion,,0.5,-1"),
    ]);
    let pairs: Vec<_> = things.iter().map(Vec::as_slice).collect();
    let mut play = play(AWAY, Some(200.0), None, &[drum()], &pairs);
    // A fifth of the first one is below the surface, and nobody sees how it settles.
    assert_near(at(&play, 1).z, 200.0 - 6.0 + 15.0, 1.5);
    let mut highest = 0.0_f64;
    for _ in 0..1000 {
        play.wait(0.01);
        highest = highest.max(at(&play, 3).z);
    }
    let height = |n| at(&play, n).z;
    assert_near(height(1), 209.0, 0.5);
    assert_near(height(2), 200.0 - 12.0 + 15.0, 1.0);
    assert_near(height(3), 209.0, 0.5);
    assert_near(height(4), 209.0, 0.5);
    assert_near(height(5), 15.0, 0.5);
    assert_near(height(6), 200.0 - 4.5 + 15.0, 0.5);
    assert!((210.0..300.0).contains(&highest), "{highest}");
    // They stand upright and come to rest where they were put.
    for n in [1, 2, 6] {
        let own = &play.seen(n)[0];
        assert!((own.turn * glam::DVec3::Z).z > 0.9, "{n}");
        assert_near(own.origin.x, 200.0 * (n - 1) as f64, 5.0);
    }
    assert_eq!(play.game.loose_things(), [6, 0]);
}

/// Only what falls makes one, and only one.
#[test]
fn things_that_fall_into_water_make_a_splash() {
    let things = [
        thing("*1", "0 0 201", "200"),
        thing("*1", "200 0 500", "1200"),
    ];
    let mut things: Vec<_> = things.into_iter().collect();
    things[1].extend([
        ("spawnflags", "32768"),
        ("targetname", "late"),
        ("poison", "1"),
    ]);
    things.push(vec![
        ("classname", "logic_auto"),
        ("OnMapSpawn", "late,EnableMotion,,0.5,-1"),
    ]);
    let pairs: Vec<_> = things.iter().map(Vec::as_slice).collect();
    let mut play = play(AWAY, Some(200.0), None, &[drum()], &pairs);
    let mut splashes = Vec::new();
    for _ in 0..500 {
        play.wait(0.01);
        let events = play.game.events().iter();
        splashes.extend(events.filter_map(|(_, event)| match event {
            Event::Splashed(splash) => Some(*splash),
            _ => None,
        }));
    }
    let [splash] = splashes[..] else {
        panic!("{splashes:?}");
    };
    assert!(splash.is_slime && !splash.is_bullet);
    assert_near(splash.place.x, 200.0, 5.0);
    assert_near(splash.place.z, 200.0, 0.1);
    assert_near(splash.size.into(), 1.0, 0.01);
}

/// Poison is twice as dense.
#[test]
fn poison_carries_more() {
    let mut own = thing("*1", "0 0 201", "1200");
    own.push(("poison", "1"));
    let mut play = play(AWAY, Some(200.0), None, &[drum()], &[&own]);
    play.wait(5.0);
    assert_near(at(&play, 1).z, 200.0 - 18.0 + 15.0, 0.5);
}

/// What neither sinks nor comes up loses half of its speed in half a second, and a bit more while it is fast.
#[test]
fn water_slows_things_down() {
    let mut own = thing("*1", "0 0 600", "1000");
    own.extend([("spawnflags", "32768"), ("targetname", "late")]);
    let auto: Vec<_> = vec![
        ("classname", "logic_auto"),
        ("OnMapSpawn", "late,EnableMotion,,0.5,-1"),
    ];
    let mut play = play(AWAY, Some(500.0), None, &[drum()], &[&own, &auto]);
    play.wait(2.0);
    let mut way = || {
        let from = at(&play, 1).z;
        from - at(play.wait(0.5), 1).z
    };
    let [first, second] = [way(), way()];
    assert!(first > 2.0, "{first}");
    assert_near(second / first, 0.42, 0.08);
}

#[test]
fn a_raft_carries_the_player_and_a_small_board_does_not() {
    let small = thing("*1", "0 0 204", "900");
    let mut raft = thing("*2", "0 500 215", "100");
    raft.push(("massscale", "0.05"));
    let models = [
        vec![[[-10.0, -10.0, -4.0], [10.0, 10.0, 4.0]]],
        vec![[[-100.0, -100.0, -10.0], [100.0, 100.0, 10.0]]],
    ];
    let mut play = play(AWAY, Some(200.0), None, &models, &[&small, &raft]);
    let before = [1, 2].map(|n| at(&play, n).z);
    let stand = |play: &mut Play, y: f64| {
        let top = dvec3(0.0, y, 240.0);
        play.player
            .teleport(top, glam::DVec3::ZERO, &play.game.world);
        play.wait(2.0);
        play.player.feet().z
    };
    // It weighs 105 kg, and the water carries a ninth of that besides.
    assert!(stand(&mut play, 0.0) < 190.0);
    let feet = stand(&mut play, 500.0);
    assert!(play.player.is_on_floor() && feet > 200.0, "{feet}");
    // 80 kg on 200 by 200.
    let deeper = before[1] - at(&play, 2).z;
    assert_near(deeper, 0.12, 0.08);
    // The board has come up again, slowly.
    play.wait(6.0);
    assert_near(at(&play, 1).z, before[0], 1.0);
}

/// The plank of `d1_canals_06`: its far end lies too low until a barrel comes up below it. As soon as that
/// has lifted it nearly to where it is drawn, it goes there and stays.
#[test]
fn a_barrel_lifts_the_plank() {
    let tilts = |map: &str| {
        let mut plank = thing("*1", "0 0 230", "2000");
        plank.extend([
            ("targetname", "canals_physbox_teeterbridge01"),
            ("map", map),
        ]);
        let hinge: Vec<_> = vec![
            ("classname", "phys_hinge"),
            ("origin", "0 0 230"),
            ("hingeaxis", "0 10 230"),
            ("attach1", "canals_physbox_teeterbridge01"),
        ];
        let mut barrel = thing("*2", "150 0 100", "150");
        barrel.extend([("spawnflags", "32768"), ("targetname", "barrel")]);
        let stop: Vec<_> = vec![("classname", "func_brush"), ("model", "*3")];
        let models = [
            vec![[[-160.0, -20.0, -2.0], [200.0, 20.0, 2.0]]],
            vec![[[-14.0, -14.0, -20.0], [14.0, 14.0, 20.0]]],
            vec![[[185.0, -20.0, 180.0], [199.0, 20.0, 200.0]]],
        ];
        let entities: [Pairs; 4] = [&plank, &hinge, &barrel, &stop];
        let mut play = play(AWAY, Some(200.0), None, &models, &entities);
        let tilt = |play: &Play| {
            let along = play.seen(1)[0].turn * glam::DVec3::X;
            along.z.asin().to_degrees()
        };
        play.wait(3.0);
        let before = tilt(&play);
        play.game.signal("barrel", "EnableMotion");
        play.wait(5.0);
        let notes = play.notes_with("stays up").len();
        (before, tilt(&play), notes)
    };
    let (before, after, notes) = tilts("d1_canals_06");
    assert_near(before, -8.0, 1.0);
    assert_eq!((after, notes), (0.0, 1));
    let (before, after, notes) = tilts("another");
    assert_near(before, -8.0, 1.0);
    // The barrel lies on its side, 28 thick, and is a fifth below the water.
    assert_near(after, -2.0, 0.7);
    assert_eq!(notes, 0);
}

#[test]
fn what_is_tipped_over_rights_itself_and_light_things_come_up_gently() {
    let mut tipped = thing("*1", "0 0 209", "400");
    tipped.extend([("angles", "50 0 0"), ("spawnflags", "32768")]);
    let mut light = thing("*1", "300 0 50", "150");
    light.push(("spawnflags", "32768"));
    let lid = thing("*2", "600 0 200", "500");
    for own in [&mut tipped, &mut light] {
        own.push(("targetname", "held"));
    }
    let auto: Vec<_> = vec![
        ("classname", "logic_auto"),
        ("OnMapSpawn", "held,EnableMotion,,0.5,-1"),
    ];
    let flat = vec![
        [[-10.0, -10.0, -1.0], [10.0, 10.0, 0.6]],
        [[-4.0, -4.0, 0.6], [4.0, 4.0, 1.0]],
    ];
    let entities: [Pairs; 4] = [&tipped, &light, &lid, &auto];
    let mut play = play(AWAY, Some(200.0), None, &[drum(), flat], &entities);
    let up = |play: &Play| (play.seen(1)[0].turn * glam::DVec3::Z).z;
    assert!(up(play.wait(0.5)) < 0.7);
    // Below water its material pulls it up with 5.7 times its weight, and at last the water holds it back.
    let start = at(&play, 2).z;
    let way = at(play.wait(0.05), 2).z - start;
    assert!((2.0..5.0).contains(&way), "{way}");
    let mut highest = 0.0_f64;
    for _ in 0..200 {
        highest = highest.max(at(play.wait(0.01), 2).z);
    }
    assert!(highest < 260.0, "{highest}");
    play.wait(4.0);
    assert!(up(&play) > 0.98, "{}", up(&play));
    assert_near(at(&play, 2).z, 210.5, 0.5);
    // Nothing rocks for ever.
    play.wait(11.0);
    assert_eq!(play.game.loose_things(), [3, 0]);
}

/// Water that rises takes along what swims in it, also what has fallen asleep.
#[test]
fn rising_water_lifts_what_swims_in_it() {
    let pool: Vec<_> = vec![
        ("classname", "func_water_analog"),
        ("model", "*1"),
        ("origin", "0 0 0"),
        ("movedir", "-90 0 0"),
        ("movedistance", "200"),
        ("speed", "20"),
        ("targetname", "pool"),
    ];
    let auto: Vec<_> = vec![
        ("classname", "logic_auto"),
        ("OnMapSpawn", "pool,Open,,5,-1"),
    ];
    let nothing: Boxes = vec![[[900.0, 900.0, -8.0], [910.0, 910.0, -2.0]]];
    let around = [[-300.0, -300.0, -500.0], [300.0, 300.0, 100.0]];
    let own = thing("*2", "0 0 110", "200");
    let entities: [Pairs; 3] = [&pool, &own, &auto];
    let mut play = play(AWAY, None, Some(around), &[nothing, drum()], &entities);
    play.wait(4.9);
    assert_eq!(play.game.loose_things(), [1, 0]);
    assert_near(at(&play, 2).z, 109.0, 1.5);
    play.wait(5.1);
    let half = at(&play, 2).z;
    assert_near(half, 209.0, 6.0);
    play.wait(9.0);
    assert_near(at(&play, 2).z, 309.0, 1.5);
}
