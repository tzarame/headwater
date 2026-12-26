//! Soundscapes and steps: scenario "Бетон и металл" of
//! `openspec/changes/living-map/specs/map-sound/spec.md`, and `docs/behaviour/sound.md`, sections 2 and 5.

mod common;

use common::{FULL, IDLE, Keys, Play, assert_near, entity, steady, walk};
use glam::Vec3;
use headwater_formats::bsp::Map;
use headwater_movement::{Controls, Numbers, PLACEHOLDERS};
use headwater_test_game::{CRATE, MapFile, Prop, map, map_of_boxes, static_props};

fn scape(name: &str, origin: &str, radius: &str, more: Keys) -> String {
    let mut pairs = vec![
        ("classname", "env_soundscape"),
        ("soundscape", name),
        ("origin", origin),
        ("radius", radius),
    ];
    pairs.extend(more);
    entity(&pairs)
}

/// The usual game with soundscapes.
fn play(feet: [f64; 3], walls: &[[[f64; 3]; 2]], entities: &str) -> Play {
    play_with(feet, walls, &[], entities)
}

fn play_with(
    feet: [f64; 3],
    walls: &[[[f64; 3]; 2]],
    models: &[[[f64; 3]; 2]],
    entities: &str,
) -> Play {
    let scapes = br#"
"hall" { "playlooping" { "wave" "loop.wav" "volume" "1" } }
"yard" { "playlooping" { "wave" "yard.wav" "volume" "0.5" } }
"echo" { "playlooping" { "wave" "loop.wav" "volume" "0.25" } }
"drops" { "playrandom" { "time" "0.5" "volume" "1" "position" "random" "rndwave" { "wave" "step.wav" } } }
"fan" { "playlooping" { "wave" "loop.wav" "position" "0" "soundlevel" "SNDLVL_70dB" }
        "playlooping" { "wave" "yard.wav" "position" "1" } }
"#;
    let extra = [
        ("scripts/scapes.txt", scapes.to_vec()),
        ("sound/yard.wav", steady(1.0, true)),
    ];
    Play::new(feet, walls, models, entities, &extra)
}

#[test]
fn the_nearest_soundscape_in_sight_counts_and_stays_when_nobody_is_near() {
    let map = scape("hall", "0 0 60", "500", &[]) + &scape("yard", "300 0 60", "500", &[]);
    let wall = [[200.0, -100.0, 0.0], [210.0, 100.0, 200.0]];
    let mut open = play([0.0, 40.0, 0.0], &[], &map);
    assert_eq!(open.wait(0.1).sounds.scape(), Some("hall"));
    assert_eq!(
        open.go([170.0, 0.0, 0.0]).wait(0.3).sounds.scape(),
        Some("yard")
    );
    // Far away from both.
    assert_eq!(
        open.go([-2000.0, 0.0, 0.0]).wait(0.5).sounds.scape(),
        Some("yard")
    );

    let mut walled = play([0.0, 40.0, 0.0], &[wall], &map);
    walled.wait(0.1).go([170.0, 0.0, 0.0]).wait(0.3);
    assert_eq!(walled.sounds.scape(), Some("hall"));

    // A door is as good as a wall until it opens.
    let door = entity(&[
        ("classname", "func_door"),
        ("targetname", "door"),
        ("model", "*1"),
        ("origin", "0 0 0"),
        ("movedir", "-90 0 0"),
        ("speed", "1000"),
        ("wait", "-1"),
        ("spawnflags", "4096"),
    ]) + &entity(&[
        ("classname", "logic_auto"),
        ("OnMapSpawn", "door,Open,,1,-1"),
    ]);
    let mut closed = play_with([0.0, 40.0, 0.0], &[], &[wall], &(map.clone() + &door));
    closed.wait(0.1).go([170.0, 0.0, 0.0]).wait(0.6);
    assert_eq!(closed.sounds.scape(), Some("hall"));
    assert_eq!(closed.wait(0.9).sounds.scape(), Some("yard"));

    let mut nowhere = play([-2000.0, 0.0, 0.0], &[], &map);
    assert_eq!(nowhere.wait(0.5).sounds.scape(), None);
    assert_eq!(nowhere.loudness(), [0.0; 2]);
}

#[test]
fn soundscapes_can_be_switched_and_some_are_not_described() {
    let map = scape(
        "yard",
        "0 0 60",
        "-1",
        &[("targetname", "one"), ("StartDisabled", "1")],
    ) + &scape("nowhere", "0 0 60", "-1", &[])
        + &entity(&[
            ("classname", "logic_auto"),
            ("OnMapSpawn", "one,Enable,,0.5,-1"),
        ]);
    let mut play = play([0.0; 3], &[], &map);
    assert_eq!(play.wait(0.4).sounds.scape(), None);
    assert_eq!(play.wait(0.4).sounds.scape(), Some("yard"));
    let warnings = &play.sounds.warnings;
    assert_eq!(warnings.iter().filter(|w| w.contains("nowhere")).count(), 1);
}

#[test]
fn one_soundscape_turns_into_another_within_two_seconds() {
    let map = scape("hall", "0 0 60", "100", &[]) + &scape("yard", "500 0 60", "100", &[]);
    let mut play = play([0.0; 3], &[], &map);
    assert_near(play.wait(0.3).loudness()[0] / FULL, 1.0, 0.01);
    play.go([500.0, 0.0, 0.0]).wait(0.25);
    let mut last = 1.0;
    for _ in 0..8 {
        let now = play.wait(0.2).loudness()[0] / FULL;
        assert!((now - last).abs() < 0.25, "{now} after {last}");
        last = now;
    }
    assert_near(play.wait(0.6).loudness()[0] / FULL, 0.5, 0.01);
    assert_eq!(play.mixer.counts()[0], 1);
}

/// The same file in the same place only changes its loudness.
#[test]
fn what_two_soundscapes_share_goes_on() {
    let map = scape("hall", "0 0 60", "100", &[]) + &scape("echo", "500 0 60", "100", &[]);
    let mut play = play([0.0; 3], &[], &map);
    play.wait(0.3).go([500.0, 0.0, 0.0]).wait(1.25);
    let now = play.loudness()[0] / FULL;
    assert!(now > 0.3 && now < 0.95, "{now}");
    assert_near(play.wait(1.5).loudness()[0] / FULL, 0.25, 0.01);
    assert_eq!(play.count("loop.wav"), 1);
    assert_eq!(play.mixer.counts()[0], 1);
}

#[test]
fn random_sounds_come_again_and_again_from_other_sides() {
    let mut play = play([0.0; 3], &[], &scape("drops", "0 0 60", "-1", &[]));
    let mut sides = Vec::new();
    for _ in 0..1000 {
        play.step(IDLE, false);
        if !play.sounds.started().is_empty() {
            play.step(IDLE, false);
            let [left, right] = play.loudness();
            sides.push(left - right);
        }
    }
    let count = play.count("step.wav");
    assert!((19..=20).contains(&count), "{count}");
    let is_left = sides.iter().filter(|side| **side > 0.0).count();
    assert!(is_left > 2 && is_left < count - 2, "{sides:?}");
}

/// Going from one place to another with the same soundscape does not put its sounds off.
#[test]
fn the_same_soundscape_in_two_places_goes_on() {
    let map = scape("drops", "0 0 60", "100", &[]) + &scape("DROPS", "150 0 60", "100", &[]);
    let mut play = play([0.0; 3], &[], &map);
    for round in 0..10 {
        play.go([f64::from(round % 2) * 150.0, 0.0, 0.0]).wait(0.3);
    }
    let count = play.count("step.wav");
    assert!((5..=6).contains(&count), "{count}");
}

#[test]
fn a_soundscape_can_put_a_sound_to_a_thing() {
    // Nobody has named the second place, so nothing is heard from there.
    let map = scape("fan", "0 0 60", "-1", &[("position0", "Fan")])
        + &entity(&[
            ("classname", "info_target"),
            ("targetname", "fan"),
            ("origin", "0 280 60"),
        ]);
    let mut play = play([0.0; 3], &[], &map);
    let [left, right] = play.wait(0.2).loudness();
    assert_near(left / FULL, 0.5 * std::f64::consts::SQRT_2, 0.01);
    assert!(right < 1e-3);
    assert_eq!(play.mixer.counts()[0], 1);
}

/// Without a change of speed in between, so that every speed can be counted exactly.
fn walker(speed: f64) -> Numbers {
    Numbers {
        walk_speed: speed,
        speeding_up: 1e6,
        stopping: 1e6,
        ..PLACEHOLDERS
    }
}

fn level(speed: f64) -> Play {
    let text = "{\n\"classname\" \"worldspawn\"\n}\n";
    let floor = [[-3000.0, -3000.0, -16.0], [3000.0, 3000.0, 0.0]];
    let map = map_of_boxes(&[vec![floor]], text);
    Play::of_map(&map, [0.0; 3], walker(speed), &[])
}

#[test]
fn steps_follow_the_speed() {
    for (speed, expected) in [(100.0, 25), (150.0, 30), (300.0, 35), (60.0, 20), (19.0, 0)] {
        let mut play = level(speed);
        play.is_mixed = false;
        play.run(walk(0.0), 10.0);
        let count = play.names().len();
        assert!(count.abs_diff(expected) <= 1, "{speed}: {count} steps");
        // Left and right take turns.
        let feet = play.names();
        assert!(feet.windows(2).all(|pair| pair[0] != pair[1]), "{feet:?}");
        assert_eq!(play.wait(1.0).names().len(), count);
    }
}

#[test]
fn slow_steps_are_quiet() {
    let loudness = |speed| {
        let mut play = level(speed);
        while play.started.is_empty() {
            play.step(walk(0.0), false);
        }
        play.step(walk(0.0), false);
        play.loudness()[0]
    };
    assert_near(loudness(210.0) / FULL, 1.0, 0.01);
    assert_near(loudness(105.0) / FULL, 0.5, 0.01);
    assert_near(loudness(400.0) / FULL, 1.0, 0.01);
}

#[test]
fn a_wall_the_air_and_a_landing() {
    let wall = [[60.0, -100.0, 0.0], [70.0, 100.0, 200.0]];
    let mut play = Play::new([0.0; 3], &[wall], &[], "", &[]);
    // To appear on the floor is no landing.
    assert!(play.wait(0.5).names().is_empty());
    play.run(walk(0.0), 1.0);
    let before = play.names().len();
    assert!(before > 0);
    play.run(walk(0.0), 3.0);
    assert_eq!(play.names().len(), before, "a wall is in the way");

    let jump = Controls { jump: true, ..IDLE };
    play.step(jump, false);
    play.wait(0.3);
    assert_eq!(play.names().len(), before, "nothing in the air");
    play.wait(1.0);
    assert_eq!(play.names().len(), before + 1, "one step at the landing");
}

/// Whoever rides does not walk.
#[test]
fn a_ride_makes_no_steps() {
    let platform = [[-100.0, -100.0, 0.0], [100.0, 100.0, 10.0]];
    let door = entity(&[
        ("classname", "func_door"),
        ("targetname", "lift"),
        ("model", "*1"),
        ("origin", "0 0 0"),
        ("movedir", "0 0 0"),
        ("lip", "-800"),
        ("speed", "300"),
        ("wait", "-1"),
        ("spawnflags", "4096"),
    ]) + &entity(&[
        ("classname", "logic_auto"),
        ("OnMapSpawn", "lift,Open,,0.2,-1"),
    ]);
    let mut play = Play::new([0.0, 0.0, 10.0], &[], &[platform], &door, &[]);
    play.wait(3.0);
    assert!(play.player.feet().x > 800.0, "{}", play.player.feet());
    assert!(play.names().is_empty(), "{:?}", play.names());
}

/// The cellar of the test game with other materials: floor, steps of brick, ground, glass and a pool.
fn cellar(feet: [f64; 3]) -> Play {
    let vmt =
        |surface: &str| format!("LightmappedGeneric {{ $basetexture lantern/floor {surface} }}");
    let extra = [
        (
            "materials/lantern/brick.vmt",
            vmt("$surfaceprop metal").into_bytes(),
        ),
        (
            "materials/lantern/ground.vmt",
            vmt("$surfaceprop metal").into_bytes(),
        ),
        (
            "materials/lantern/wall.vmt",
            vmt("$surfaceprop conrete").into_bytes(),
        ),
    ];
    Play::of_map(&map(), feet, walker(150.0), &extra)
}

#[test]
fn steps_sound_like_the_floor() {
    // From the plain floor, which names no surface, up three steps of metal and down a slope.
    let mut play = cellar([20.0, 60.0, 0.0]);
    play.run(walk(0.0), 2.3);
    let names = play.names();
    let of_metal = |name: &&str| name.starts_with("metal.");
    assert!(names[0].starts_with("any."), "{names:?}");
    assert!(
        names.iter().filter(|name| of_metal(name)).count() >= 4,
        "{names:?}"
    );
    assert!(names[names.len() - 1].starts_with("any."), "{names:?}");
    assert!(names.contains(&"metal.left") && names.contains(&"metal.right"));

    // The hill of a displacement, then the floor beside it.
    let mut hill = cellar([90.0, 290.0, 40.0]);
    hill.wait(1.0);
    let landed = hill.started.len();
    hill.run(walk(0.0), 0.35);
    assert!(
        hill.names()[landed..].iter().all(of_metal),
        "{:?}",
        hill.names()
    );
    assert!(hill.names().len() > landed);
    hill.run(walk(0.0), 1.0);
    let names = hill.names();
    assert!(names[names.len() - 1].starts_with("any."), "{names:?}");
}

/// The cellar with another material on the floor around (256, 340), but only on its upper side.
fn with_top(material: &str) -> MapFile {
    let mut file = map();
    let read = Map::read(&file.encode()).unwrap();
    let normal = |side: usize| Vec3::from(read.planes[read.brush_sides[side].plane].normal);
    let distance = |side: usize| read.planes[read.brush_sides[side].plane].distance;
    let point = Vec3::new(256.0, 340.0, -1.0);
    let is_inside = |side: usize| normal(side).dot(point) <= distance(side);
    let mut brushes = read.brushes.iter().map(|brush| brush.sides.clone());
    let mut sides = brushes.find(|sides| sides.clone().all(is_inside)).unwrap();
    let top = sides.find(|side| normal(*side).z == 1.0).unwrap();
    let info = read.texture_infos.iter().position(|info| {
        let path = read.material(&read.texture_data[info.data]);
        path.is_some_and(|path| path.lowercase() == format!("materials/{material}.vmt").as_bytes())
    });
    // The number of the texture info in the lump BRUSHSIDES.
    file.lumps[19][8 * top + 2..][..2].copy_from_slice(&(info.unwrap() as u16).to_le_bytes());
    file
}

#[test]
fn only_the_side_that_one_stands_on_counts() {
    let vmt = "LightmappedGeneric { $basetexture lantern/floor $surfaceprop metal }";
    let extra = [("materials/lantern/brick.vmt", vmt.into())];
    let file = with_top("lantern/brick");
    let mut play = Play::of_map(&file, [230.0, 340.0, 0.0], walker(150.0), &extra);
    play.run(walk(0.0), 0.3);
    assert_eq!(play.names(), ["metal.left"]);
}

/// Maps put invisible slopes over stairs: the stairs are heard.
#[test]
fn an_invisible_floor_sounds_like_the_visible_one_below() {
    let steps = |top: f64| {
        let mut file = with_top("tools/toolsnodraw");
        // Of wood and 32 high.
        let crates = [224.0, 256.0, 288.0].map(|x| Prop::new(CRATE, [x, 340.0, top - 32.0]));
        file.static_props = static_props(&crates);
        let mut play = Play::of_map(&file, [230.0, 340.0, 0.0], walker(150.0), &[]);
        play.run(walk(0.0), 0.3).names().join(" ")
    };
    assert_eq!(steps(-8.0), "wood.left");
    // Too far below, and what is invisible itself has no name.
    assert_eq!(steps(-48.0), "any.left");
}

#[test]
fn water_has_its_own_steps_and_the_deep_one_a_sound_of_swimming() {
    // The water of the pool reaches from -48 to -8. A crate in it is 32 high.
    let on_crate = |top: f64| {
        let mut file = map();
        file.static_props = static_props(&[Prop::new(CRATE, [416.0, 96.0, top - 32.0])]);
        let mut play = Play::of_map(&file, [405.0, 96.0, top], walker(150.0), &[]);
        play.run(walk(0.0), 0.25);
        play.names().join(" ")
    };
    assert_eq!(on_crate(-16.0), "water.left");
    assert_eq!(on_crate(-34.0), "wade.left");

    // It begins again when it is over, and only while the player moves.
    let mut deep = cellar([370.0, 90.0, -48.0]);
    deep.run(walk(0.0), 0.6);
    assert_eq!(deep.names(), ["player.swim"; 2]);
    assert_eq!(deep.wait(1.0).names().len(), 2);
}
