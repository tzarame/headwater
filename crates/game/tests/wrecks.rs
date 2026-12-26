//! What is left of things that break: `docs/behaviour/map-physics.md`, 2.8 and 2.10.

mod common;

use glam::{DVec3, dvec3};
use headwater_files::Game as Files;
use headwater_game::{Blow, Game, Id, PLAYER, harm};
use headwater_test_game::{GAME, ModelFile, crate_model, map_of_boxes, temporary, write_file};
use headwater_world::items;
use headwater_world::models::Models;
use headwater_world::pieces;
use headwater_world::solid::Solids;

use common::{Boxes, IDLE, Play, assert_near, floor, text, walk};

const KINDS: &str = r#""PropData.txt" {
    "Wooden.Small" { "health" "24" "breakable_model" "WoodChunks" "breakable_count" "3" }
    "BreakableModels" {
        "WoodChunks" { "models\Gibs\Chip.mdl" "1" }
        "GlassChunks" { "models\Gibs\Shard.mdl" "1" }
    }
}"#;

type Keys = &'static [(&'static str, &'static str)];

/// A box of wood of this weight, with what its file says about its pieces.
fn model(size: [[f64; 3]; 2], mass: f64, blocks: &str) -> (ModelFile, Vec<u8>) {
    let mut file = crate_model();
    file.meshes[0].boxes = vec![size];
    file.bodies = vec![size];
    file.matter = Some((mass, "\"base\" \"Wooden.Small\"".to_owned()));
    let mut phy = file.phy();
    // The text ends with a zero byte.
    phy.pop();
    phy.extend(blocks.bytes().chain([0]));
    (file, phy)
}

/// The player stands at `feet` on a floor. Returns what was wrong with the pieces, too.
fn play(feet: [f64; 3], models: &[Boxes], entities: &[Keys]) -> (Play, Vec<String>) {
    let dir = temporary();
    let root = dir.path().join(GAME);
    let whole = [[-16.0, -16.0, 0.0], [16.0, 16.0, 32.0]];
    // Two planks around their own middle, one of them with a place of its own, one that is as hard as the
    // player, and two that make no sense.
    let blocks = r#"
        break { "model" "gibs\plank" "fadetime" "2" "health" "10" }
        break { "model" "gibs/plank" "fadetime" "2" "offset" "0 0 28" "burst" "50" "health" "10" }
        break { "model" "gibs/bar" "fadetime" "0" "debris" "0" }
        break { "model" "gibs/absent" "fadetime" "2" }
        break { "fadetime" "nan" }
    "#;
    let plank = [[-16.0, -4.0, -2.0], [16.0, 4.0, 2.0]];
    // It breaks into itself, again and again.
    let again = r#"break { "model" "gibs/plank" "fadetime" "x" "offset" "" "health" "10" }"#;
    let bar = [[-4.0, -4.0, 0.0], [4.0, 4.0, 30.0]];
    for (name, (file, phy)) in [
        ("box", model(whole, 30.0, blocks)),
        ("plain", model(whole, 30.0, "")),
        ("gibs/plank", model(plank, 2.0, again)),
        ("gibs/bar", model(bar, 40.0, "")),
        ("gibs/chip", model([[-3.0; 3], [3.0; 3]], 2.0, "")),
        (
            "gibs/shard",
            model([[-6.0, -1.0, -6.0], [6.0, 1.0, 6.0]], 1.0, ""),
        ),
    ] {
        file.write(dir.path(), &format!("models/{name}.mdl"));
        write_file(&root.join(format!("models/{name}.phy")), phy);
    }
    write_file(&root.join("scripts/propdata.txt"), KINDS);
    let boxes = [&[vec![floor()]], models].concat();
    write_file(
        &root.join("maps/wreck.bsp"),
        map_of_boxes(&boxes, &text(entities)).encode(),
    );
    let mut files = Files::open(dir.path(), GAME).unwrap();
    let mut map = files.open_map("wreck".as_ref()).unwrap();
    items::add_patterns(&mut map);
    let warnings = pieces::add_patterns(&files, &mut map);
    let models = Models::load(&files, &map);
    let solids = Solids::new(&map, &models);
    let mut play = Play::of_solids(map, solids, feet);
    play.game.arms = models.arsenal.clone();
    (play, warnings)
}

/// Everything that is seen but for what the map shows itself.
fn debris(play: &Play) -> Vec<(Id, DVec3, f32)> {
    let all = play.game.placed(1.0);
    let is_piece = |entity: usize| pieces::is_piece(&play.game.map().entities[entity]);
    let all = all.filter(|own| is_piece(own.entity));
    all.map(|own| (own.id, own.origin, own.told.alpha.unwrap_or(1.0)))
        .collect()
}

fn blow(amount: f64, kind: u32, from: DVec3) -> Blow {
    Blow {
        amount,
        kind,
        from: Some(from),
        at: None,
        by: PLAYER,
    }
}

/// Pieces fly fast and are thin. Something that a motor turns slowly is there too: for that alone the
/// simulation need not look at the way between two steps.
#[test]
fn no_piece_flies_through_a_wall() {
    let pane: Keys = &[
        ("classname", "func_breakable"),
        ("targetname", "pane"),
        ("model", "*1"),
        ("health", "5"),
        ("explosion", "2"),
        ("gibdir", "0 0 0"),
    ];
    let wheel: Keys = &[
        ("classname", "func_physbox"),
        ("targetname", "wheel"),
        ("model", "*2"),
        ("origin", "300 300 60"),
        ("spawnflags", "0"),
    ];
    let motor: Keys = &[
        ("classname", "phys_motor"),
        ("attach1", "wheel"),
        ("speed", "30"),
        ("spinup", "1"),
        ("axis", "300 300 100"),
        ("origin", "300 300 60"),
        ("spawnflags", "1"),
    ];
    let models = [
        vec![[[96.0, -60.0, 20.0], [98.0, 60.0, 100.0]]],
        vec![[[-20.0, -2.0, -2.0], [20.0, 2.0, 2.0]]],
        // Two units thick, right behind the pane.
        vec![[[110.0, -400.0, 0.0], [112.0, 400.0, 400.0]]],
    ];
    let wall: Keys = &[("classname", "func_brush"), ("model", "*3")];
    let (mut play, _) = play([0.0; 3], &models, &[pane, wheel, motor, wall]);
    play.wait(0.5);
    let id = play.game.find("pane")[0];
    let from = dvec3(0.0, 0.0, 60.0);
    assert!(play.game.hurt(id, blow(50.0, harm::BLAST, from)));
    let count = debris(&play).len();
    assert!(count > 5, "{count}");
    for _ in 0..100 {
        play.wait(0.01);
        let all = debris(&play);
        assert_eq!(all.len(), count);
        let farthest = all.iter().map(|(_, place, _)| place.x).fold(0.0, f64::max);
        assert!(farthest < 112.0, "{farthest}");
    }
}

const BOX: Keys = &[
    ("classname", "prop_physics"),
    ("targetname", "box"),
    ("model", "models/box.mdl"),
    ("origin", "100 0 1"),
    ("OnBreak", "log,Broken,,0,-1"),
];

#[test]
fn a_thing_falls_into_the_pieces_of_its_model() {
    let (mut play, warnings) = play([0.0; 3], &[], &[BOX]);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("missing: gibs/absent"), "{warnings:?}");
    play.wait(1.0);
    assert!(debris(&play).is_empty());
    let id = play.game.find("box")[0];
    let from = dvec3(0.0, 0.0, 16.0);
    assert!(play.game.hurt(id, blow(50.0, harm::BULLET, from)));
    let all = debris(&play);
    assert_eq!(all.len(), 3);
    // None is outside of what it was, though planks are drawn around their middle.
    let low = all
        .iter()
        .map(|(_, place, _)| place.z)
        .fold(f64::MAX, f64::min);
    let high = all
        .iter()
        .map(|(_, place, _)| place.z)
        .fold(f64::MIN, f64::max);
    assert_near(low, 2.0, 0.3);
    assert_near(high, 30.0, 0.3);
    play.wait(0.2);
    assert_eq!(play.count("log.broken()"), 1);
    assert!(play.game.find("box").is_empty());
    // They have the speed of the blow, away from there.
    assert!(debris(&play).iter().all(|(_, place, _)| place.x > 102.0));

    // The player goes through planks and is stopped by the bar. Nobody can pick them up.
    let bar = debris(&play).into_iter().max_by_key(|own| own.0).unwrap();
    play.run(walk(0.0), 0.8);
    assert!(debris(&play).iter().any(|own| own.0 == bar.0));
    play.wait(0.75);
    assert!(debris(&play).iter().filter(|own| own.2 < 0.5).count() == 2);
    play.wait(0.5);
    // What the map does not want to vanish stays.
    assert_eq!(debris(&play).len(), 1);
}

/// Whatever their files say of themselves, that has an end.
#[test]
fn pieces_break_a_few_times() {
    let (mut play, _) = play([-300.0, 0.0, 0.0], &[], &[BOX]);
    play.wait(0.1);
    let mut counts = Vec::new();
    for _ in 0..6 {
        let first = play.game.find("box").first().copied();
        let is_plank = |own: &&(Id, DVec3, f32)| own.2 >= 0.0;
        let first = first.or_else(|| debris(&play).iter().find(is_plank).map(|own| own.0));
        let Some(id) = first else {
            break;
        };
        play.game.hurt(id, blow(100.0, harm::CLUB, DVec3::ZERO));
        play.wait(0.05);
        counts.push(debris(&play).len());
    }
    assert_eq!(counts[0], 3);
    assert!(counts.iter().all(|count| *count <= 3), "{counts:?}");
}

#[test]
fn what_has_no_pieces_of_its_own_leaves_those_of_its_kind() {
    const PLAIN: Keys = &[
        ("classname", "prop_physics"),
        ("targetname", "box"),
        ("model", "models/plain.mdl"),
        ("origin", "100 0 1"),
    ];
    let (mut plain, _) = play([0.0; 3], &[], &[PLAIN]);
    plain.wait(0.5);
    plain.game.signal("box", "Break");
    plain.wait(0.02);
    assert_eq!(debris(&plain).len(), 3);

    // A pane between the player and the other side, of 64 by 64.
    let pane = |keys: Keys| -> (Vec<DVec3>, Play) {
        let size = vec![[[100.0, -32.0, 100.0], [102.0, 32.0, 164.0]]];
        let base: Keys = &[
            ("classname", "func_breakable"),
            ("targetname", "pane"),
            ("model", "*1"),
            ("health", "5"),
        ];
        let entity: Vec<_> = [base, keys].concat();
        let (mut play, warnings) = play([0.0; 3], &[size], &[Box::leak(entity.into())]);
        assert_eq!(warnings, [""; 0]);
        play.wait(0.1);
        let id = play.game.find("pane")[0];
        assert!(
            play.game
                .hurt(id, blow(10.0, harm::BULLET, dvec3(0.0, 0.0, 130.0)))
        );
        (debris(&play).iter().map(|own| own.1).collect(), play)
    };
    let (glass, mut after) = pane(&[]);
    assert_eq!(glass.len(), 10);
    for place in &glass {
        assert!(place.cmpge(dvec3(99.9, -32.1, 99.9)).all(), "{place}");
        assert!(place.cmple(dvec3(102.1, 32.1, 164.1)).all(), "{place}");
    }
    // They lie on the floor soon, and are gone after five seconds.
    after.wait(3.0);
    assert!(debris(&after).iter().all(|own| own.1.z < 8.0));
    // Nothing threw them far.
    assert!(
        debris(&after)
            .iter()
            .all(|own| (own.1.x - 101.0).abs() < 60.0)
    );
    after.wait(2.1);
    assert!(debris(&after).is_empty());

    assert_eq!(pane(&[("performancemode", "3")]).0.len(), 10);
    assert!(pane(&[("performancemode", "1")]).0.is_empty());
    assert_eq!(pane(&[("material", "1")]).0.len(), 10);
    // Nothing is known of what others are made of.
    assert!(pane(&[("material", "5")]).0.is_empty());
    let (_, mut one_way) = pane(&[("explosion", "2"), ("gibdir", "0 180 0")]);
    one_way.wait(0.1);
    assert!(debris(&one_way).iter().all(|own| own.1.x < 95.0));
    let (_, mut away) = pane(&[("explosion", "1")]);
    away.wait(0.1);
    assert!(debris(&away).iter().all(|own| own.1.x > 105.0));
}

/// `docs/behaviour/map-physics.md`, 2.10: how many pieces a brush leaves, and how fast they fly apart.
#[test]
fn brushes_leave_a_few_pieces_that_fly_as_they_were_broken() {
    let pieces = |size: f64, keys: Keys, hurt: &dyn Fn(&mut Game, u32)| {
        let model = vec![[
            [100.0, -size / 2.0, 100.0],
            [100.0 + size.min(2.0), size / 2.0, 100.0 + size],
        ]];
        let base: Keys = &[
            ("classname", "func_breakable"),
            ("targetname", "pane"),
            ("model", "*1"),
            ("material", "1"),
            ("health", "5"),
        ];
        let entity: Vec<_> = [base, keys].concat();
        let (mut play, _) = play([0.0; 3], &[model], &[Box::leak(entity.into())]);
        play.wait(0.1);
        let id = play.game.find("pane")[0];
        hurt(&mut play.game, id);
        play.step(IDLE, false);
        let [before, after] = [0.0, 0.05].map(|wait| {
            if wait > 0.0 {
                play.wait(wait);
            }
            debris(&play)
        });
        let ways = before.iter().map(|(id, from, _)| {
            let (_, to, _) = after.iter().find(|own| own.0 == *id).unwrap();
            // Without what falling adds.
            (*to - *from).with_z(0.0) / 0.05
        });
        ways.collect::<Vec<_>>()
    };
    let shot = |game: &mut Game, id: u32| {
        game.hurt(id, blow(10.0, harm::BULLET, dvec3(0.0, 0.0, 130.0)));
    };
    let counts = [1.0, 40.0, 1000.0].map(|size| pieces(size, &[], &shot).len());
    assert_eq!(counts, [2, 5, 10]);
    let fastest = |ways: &[DVec3]| ways.iter().map(|way| way.length()).fold(0.0, f64::max);
    let ways = pieces(100.0, &[], &shot);
    assert!((20.0..66.0).contains(&fastest(&ways)), "{ways:?}");
    let away = pieces(100.0, &[("explosion", "1")], &shot);
    assert!(
        away.iter().all(|way| way.x > 25.0 && way.x < 131.0),
        "{away:?}"
    );
    let along = pieces(100.0, &[("explosion", "2"), ("gibdir", "0 90 0")], &shot);
    assert!(
        along.iter().all(|way| way.y > 130.0 && way.y < 261.0),
        "{along:?}"
    );
    // The nearer to the middle of the explosion the faster, and all away from it.
    let burst = |far: f64| {
        let at = dvec3(100.0 - far, 0.0, 130.0);
        pieces(20.0, &[], &move |game, id| {
            game.hurt(id, blow(10.0, harm::BLAST, at));
        })
    };
    assert!(
        burst(60.0).iter().all(|way| way.x > 100.0),
        "{:?}",
        burst(60.0)
    );
}

/// However much breaks, the pieces are not more than so many, and those in sight stay longest.
#[test]
fn too_many_pieces_make_room() {
    let place = |n: usize| -> String { format!("{} {} 1", 100 + n / 6 * 40, n % 6 * 40) };
    let mut boxes: Vec<Keys> = Vec::new();
    for n in 0..36 {
        let keys = vec![
            ("classname", "prop_physics"),
            ("targetname", "box"),
            ("model", "models/box.mdl"),
            ("origin", &*place(n).leak()),
        ];
        boxes.push(keys.leak());
    }
    let (mut play, _) = play([0.0; 3], &[], &boxes);
    play.step(IDLE, false);
    play.game.signal("box", "Break");
    play.wait(0.02);
    assert_eq!(debris(&play).len(), 64);
    assert!(play.game.find("box").is_empty());
}

/// `docs/behaviour/map-physics.md`, 2.13.
#[test]
fn a_shooter_throws_pieces_when_the_map_says_so() {
    const WALL: Keys = &[
        ("classname", "env_shooter"),
        ("targetname", "wall"),
        ("origin", "200 0 60"),
        ("angles", "-90 0 0"),
        ("m_iGibs", "4"),
        ("delay", "0.5"),
        ("m_flVelocity", "300"),
        ("m_flVariance", "0"),
        ("m_flGibLife", "3"),
        ("shootmodel", "models/gibs/chip.mdl"),
        ("simulation", "1"),
        ("spawnflags", "1"),
    ];
    const WINDOW: Keys = &[
        ("classname", "env_shooter"),
        ("targetname", "window"),
        ("origin", "-200 0 60"),
        ("angles", "0 180 0"),
        ("m_iGibs", "12"),
        ("m_flVelocity", "200"),
        ("m_flVariance", "10"),
        ("m_flGibLife", "1.5"),
        ("shootmodel", r"models\Gibs\Shard.mdl"),
        ("spawnflags", "2"),
    ];
    const NOTHING: Keys = &[
        ("classname", "env_shooter"),
        ("targetname", "nothing"),
        ("m_iGibs", "3"),
        ("shootmodel", "models/absent.mdl"),
    ];
    let (mut play, warnings) = play([0.0; 3], &[], &[WALL, WINDOW, NOTHING]);
    assert_eq!(warnings, ["there is nothing to throw: models/absent.mdl"]);
    play.wait(0.5);
    assert!(debris(&play).is_empty());

    // One after the other, straight up.
    play.game.signal("wall", "Shoot");
    play.wait(0.1);
    let first = debris(&play);
    assert_eq!(first.len(), 1);
    assert!(
        first[0].1.z > 80.0 && first[0].1.truncate().distance(DVec3::X.truncate() * 200.0) < 2.0
    );
    play.wait(1.6);
    assert_eq!(debris(&play).len(), 4);
    assert_eq!(play.game.flames(1.0).count(), 0);
    play.wait(4.0);
    assert!(debris(&play).is_empty());
    // It can do that again.
    play.game.signal("wall", "Shoot");
    play.wait(0.1);
    assert_eq!(debris(&play).len(), 1);
    play.wait(6.0);

    // All at once and to all sides, but only the first time.
    play.game.signal("window", "Shoot");
    play.wait(0.1);
    let all = debris(&play);
    assert_eq!(all.len(), 12);
    // These burn, and the others did not.
    assert_eq!(play.game.flames(1.0).count(), 12);
    let middle = dvec3(-200.0, 0.0, 60.0);
    let ways: Vec<_> = all.iter().map(|(_, at, _)| *at - middle).collect();
    assert!(ways.iter().any(|way| way.x > 5.0) && ways.iter().any(|way| way.x < -5.0));
    assert!(ways.iter().all(|way| way.length() < 30.0));
    play.game.signal("window", "Shoot");
    play.wait(0.1);
    assert_eq!(debris(&play).len(), 12);
    play.wait(2.0);
    assert!(debris(&play).is_empty() && play.game.find("window").is_empty());
    assert_eq!(play.game.flames(1.0).count(), 0);
    play.game.signal("nothing", "Shoot");
    play.wait(0.1);
    assert!(debris(&play).is_empty() && play.game.find("nothing").is_empty());
}

#[test]
fn a_helicopter_blows_things_away_below_itself() {
    const CAN: Keys = &[
        ("classname", "env_rotorshooter"),
        ("targetname", "can"),
        ("origin", "1000 200 10"),
        ("m_iGibs", "3"),
        ("m_flVelocity", "200"),
        ("m_flVariance", "0"),
        ("m_flGibLife", "4"),
        ("rotortime", "1"),
        ("rotortimevariance", "0.2"),
        ("shootmodel", "models/gibs/chip.mdl"),
        ("simulation", "1"),
    ];
    const FAR: Keys = &[
        ("classname", "env_rotorshooter"),
        ("targetname", "far"),
        ("origin", "1000 600 10"),
        ("m_iGibs", "3"),
        ("rotortime", "1"),
        ("shootmodel", "models/gibs/chip.mdl"),
    ];
    const HELICOPTER: Keys = &[
        ("classname", "npc_helicopter"),
        ("targetname", "helicopter"),
        ("origin", "1000 0 400"),
    ];
    let (mut play, _) = play([0.0; 3], &[], &[CAN, FAR, HELICOPTER]);
    play.wait(0.7);
    assert!(debris(&play).is_empty());
    play.wait(0.75);
    let all = debris(&play);
    assert_eq!(all.len(), 3);
    // Away from the point below it. They were up in the air and fall again.
    assert!(all.iter().all(|(_, at, _)| at.y > 205.0), "{all:?}");
    assert!(play.game.find("can").is_empty());
    play.wait(5.0);
    assert!(debris(&play).is_empty());
    assert_eq!(play.game.find("far").len(), 1);
}

/// How far aside pieces go, and how fast, without anything that slows them down: in the step in which they come.
#[test]
fn a_shooter_spreads_its_pieces_in_a_round_beam() {
    for (variance, widest, backwards) in [
        ("0", 0.5, 0.0..=0.0),
        ("0.5", 30.5, 0.0..=0.0),
        ("1", 90.5, 0.0..=0.0),
        ("10", 180.0, 0.35..=0.5),
    ] {
        let shooter: &'static [(&str, &str)] = Box::leak(Box::new([
            ("classname", "env_shooter"),
            ("targetname", "many"),
            // Slanted, so that no axis of the map is special.
            ("origin", "0 300 900"),
            ("angles", "-35 50 0"),
            ("m_iGibs", "60"),
            ("m_flVelocity", "900"),
            ("m_flVariance", variance),
            ("m_flGibLife", "9"),
            ("shootmodel", "models/gibs/chip.mdl"),
            ("simulation", "1"),
            ("spawnflags", "1"),
        ]));
        let (mut play, _) = play([0.0; 3], &[], &[shooter]);
        let ahead = DVec3::new(50_f64.to_radians().cos(), 50_f64.to_radians().sin(), 0.0)
            * 35_f64.to_radians().cos()
            + DVec3::Z * 35_f64.to_radians().sin();
        play.game.signal("many", "Shoot");
        play.wait(0.03);
        let speeds: Vec<_> = play.game.moving_things().collect();
        assert_eq!(speeds.len(), 60, "{variance}");
        assert!(
            speeds
                .iter()
                .all(|(_, _, speed)| (speed - 900.0).abs() < 25.0),
            "{speeds:?}"
        );
        let from = dvec3(0.0, 300.0, 900.0);
        let angles = debris(&play).into_iter().map(|(_, at, _)| {
            (at - from)
                .normalize()
                .dot(ahead)
                .clamp(-1.0, 1.0)
                .acos()
                .to_degrees()
        });
        let angles: Vec<_> = angles.collect();
        // Weight bends their way a little even in that time.
        assert!(
            angles.iter().all(|angle| *angle <= widest + 1.0),
            "{variance}: {angles:?}"
        );
        let back = angles.iter().filter(|angle| **angle > 91.0).count() as f64 / 60.0;
        assert!(backwards.contains(&back), "{variance}: {back}");
    }
}
