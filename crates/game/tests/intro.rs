//! `script_intro`. Rules: `docs/behaviour/opening.md`, section 2.

mod common;

use common::{IDLE, Play};
use headwater_game::{Hindrance, Roll};
use headwater_world::credits::Credits;
use headwater_world::films::Blend;

/// The signals reach the thing after so many seconds.
fn play(signals: &[(&str, f64)]) -> Play {
    let signals: Vec<_> = signals
        .iter()
        .map(|(signal, delay)| {
            let (input, parameter) = signal.split_once(' ').unwrap_or((signal, ""));
            format!("intro,{input},{parameter},{delay},-1")
        })
        .collect();
    let mut start = vec![("classname", "logic_auto")];
    start.extend(signals.iter().map(|signal| ("OnMapSpawn", signal.as_str())));
    let intro = [("classname", "script_intro"), ("targetname", "intro")];
    Play::new([0.0; 3], Vec::new(), &[], &[&intro, &start])
}

fn at(play: &mut Play, seconds: f64) {
    play.wait(seconds - play.game.time(1.0));
}

#[test]
fn the_way_of_mixing_changes_at_once_or_slowly() {
    let mut own = play(&[
        // Before it begins this counts too.
        ("SetBlendMode 1", 0.1),
        ("Activate", 0.5),
        ("SetNextBlendMode 6", 1.0),
        ("SetNextBlendTime 2", 1.5),
        // The change before ends where it wanted to.
        ("SetNextBlendMode 1", 2.5),
        ("SetNextBlendTime 1", 3.0),
        ("SetBlendMode 99", 3.2),
        ("SetBlendMode 6", 4.5),
        ("SetBlendMode 1", 5.0),
        ("Deactivate", 5.5),
    ]);
    let mut modes = |seconds: f64| {
        at(&mut own, seconds);
        let blend = own.game.blend(1.0);
        blend.map(|Blend { modes, share, .. }| (modes, (share * 10.0).round() / 10.0))
    };
    assert_eq!(modes(0.3), None);
    assert_eq!(modes(0.8), Some(([1, 1], 1.0)));
    assert_eq!(modes(1.3), Some(([1, 1], 1.0)));
    assert_eq!(modes(1.9), Some(([1, 6], 0.2)));
    // Without a second picture that is what the player sees anyway.
    assert_eq!(modes(2.8), None);
    assert_eq!(modes(3.12), Some(([6, 1], 0.1)));
    assert_eq!(modes(4.0), Some(([1, 1], 1.0)));
    assert_eq!(modes(4.7), None);
    assert_eq!(modes(5.2), Some(([1, 1], 1.0)));
    assert_eq!(modes(5.7), None);
}

#[test]
fn a_color_covers_the_picture() {
    let mut own = play(&[
        ("Activate", 0.1),
        ("FadeTo 255 1", 0.5),
        ("FadeTo 0 1", 1.0),
        ("SetFadeColor 255 51 0", 2.5),
        ("FadeTo 51 .1", 2.5),
        ("FadeTo nonsense", 2.8),
        ("Deactivate", 3.5),
    ]);
    let near = |a: Option<[f64; 4]>, b: [f64; 4]| {
        let a = a.unwrap();
        let is_near = a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.03);
        assert!(is_near, "{a:?} is not {b:?}");
    };
    at(&mut own, 0.3);
    assert_eq!(own.game.paint_over(1.0), None);
    let forever = Hindrance::Passes(f64::INFINITY);
    assert_eq!(own.game.hindrance(&own.player), Some(forever));
    assert!(own.game.save(&own.player).is_err());
    // Black at first. The way back starts from where it is.
    at(&mut own, 0.9);
    near(own.game.paint_over(1.0), [0.0, 0.0, 0.0, 0.4]);
    at(&mut own, 1.5);
    near(own.game.paint_over(1.0), [0.0, 0.0, 0.0, 0.25]);
    at(&mut own, 2.2);
    assert_eq!(own.game.paint_over(1.0), None);
    at(&mut own, 3.0);
    near(own.game.paint_over(1.0), [1.0, 0.2, 0.0, 0.2]);
    at(&mut own, 3.7);
    assert_eq!(own.game.paint_over(1.0), None);
    assert!(own.game.save(&own.player).is_ok());
}

#[test]
fn the_last_fade_replaces_the_one_before() {
    let fade = |name, flags, holds| {
        [
            ("classname", "env_fade"),
            ("targetname", name),
            ("spawnflags", flags),
            ("duration", "1"),
            ("holdtime", holds),
            ("rendercolor", "255 0 0"),
            ("renderamt", "51"),
        ]
    };
    let (out, back) = (fade("out", "0", "60"), fade("back", "1", "0"));
    let start = [
        ("classname", "logic_auto"),
        ("OnMapSpawn", "out,Fade,,0.5,-1"),
        ("OnMapSpawn", "back,Fade,,3,-1"),
    ];
    let mut own = Play::new([0.0; 3], Vec::new(), &[], &[&out, &back, &start]);
    at(&mut own, 0.4);
    assert_eq!(own.game.veil(1.0), None);
    at(&mut own, 2.0);
    assert_eq!(own.game.veil(1.0), Some([1.0, 0.0, 0.0, 0.2]));
    let forever = Hindrance::Passes(f64::INFINITY);
    assert_eq!(own.game.hindrance(&own.player), Some(forever));
    assert!(own.game.save(&own.player).is_err());
    // A save does not have the rest, so this goes on without the saves of `Play::step`.
    while own.game.time(1.0) < 3.495 {
        own.game.tick(&mut own.player, &IDLE, false);
    }
    let [_, _, _, left] = own.game.veil(1.0).unwrap();
    assert!((left - 0.1).abs() < 0.01, "{left}");
    // It clears up already.
    assert_eq!(own.game.hindrance(&own.player), None);
    at(&mut own, 4.2);
    assert_eq!(own.game.veil(1.0), None);
}

#[test]
fn the_second_picture_is_taken_from_anything() {
    let camera = [
        ("classname", "point_camera"),
        ("targetname", "camera"),
        ("origin", "300 0 50"),
        ("angles", "10 90 0"),
        // Off, and with a field of its own: neither counts.
        ("spawnflags", "1"),
        ("FOV", "20"),
    ];
    let wheel = [
        ("classname", "func_rotating"),
        ("targetname", "wheel"),
        ("model", "*1"),
        ("origin", "500 0 100"),
        ("maxspeed", "90"),
        ("fanfriction", "100"),
        ("spawnflags", "1"),
    ];
    let intro = [("classname", "script_intro"), ("targetname", "intro")];
    let start = [
        ("classname", "logic_auto"),
        ("OnMapSpawn", "intro,Activate,,0,-1"),
        ("OnMapSpawn", "intro,SetBlendMode,6,0,-1"),
        ("OnMapSpawn", "intro,SetCameraViewEntity,Camera,0.5,-1"),
        ("OnMapSpawn", "intro,SetFOV,170,1,-1"),
        ("OnMapSpawn", "intro,SetNextFOV,70,1.5,-1"),
        ("OnMapSpawn", "intro,SetFOVBlendTime,2,2,-1"),
        ("OnMapSpawn", "intro,SetCameraViewEntity,wheel,5,-1"),
        ("OnMapSpawn", "wheel,Kill,,6,-1"),
        ("OnMapSpawn", "intro,SetCameraViewEntity,camera,7,-1"),
        ("OnMapSpawn", "intro,SetBlendMode,8,7.5,-1"),
    ];
    let boxes = [vec![[[-8.0, -8.0, -8.0], [8.0, 8.0, 8.0]]]];
    let all: [&[(&str, &str)]; 4] = [&camera, &wheel, &intro, &start];
    let mut own = Play::new([0.0; 3], Vec::new(), &boxes, &all);
    let mut seen = |seconds: f64| {
        at(&mut own, seconds);
        let lens = own.game.second_view(1.0)?;
        let [_, yaw, _] = lens.view.angles;
        let place = lens.view.position.x.round();
        Some((place, yaw.round(), lens.field.round(), lens.hides))
    };
    assert_eq!(seen(0.3), None);
    assert_eq!(seen(0.8), Some((300.0, 90.0, 75.0, Some(1))));
    assert_eq!(seen(1.8), Some((300.0, 90.0, 170.0, Some(1))));
    assert_eq!(seen(3.0), Some((300.0, 90.0, 120.0, Some(1))));
    assert_eq!(seen(4.5), Some((300.0, 90.0, 70.0, Some(1))));
    // It turns, and the camera with it.
    let [a, b] = [5.2, 5.7].map(|seconds| seen(seconds).unwrap());
    assert_eq!((a.0, a.3), (500.0, Some(2)));
    assert!((b.1 - a.1).abs() > 20.0, "{a:?} {b:?}");
    // It is gone, and later the way of mixing does not need it.
    assert_eq!(seen(6.5), None);
    assert!(seen(7.2).is_some());
    assert_eq!(seen(7.8), None);
}

#[test]
fn stars_fly_as_dense_as_the_map_wants() {
    let stars = [("classname", "env_starfield"), ("targetname", "stars")];
    let start = [
        ("classname", "logic_auto"),
        ("OnMapSpawn", "stars,SetDensity,0.15,0.5,-1"),
        ("OnMapSpawn", "stars,TurnOn,,0.5,-1"),
        ("OnMapSpawn", "stars,TurnOff,,1.5,-1"),
    ];
    let mut own = Play::new([0.0; 3], Vec::new(), &[], &[&stars, &start]);
    at(&mut own, 0.3);
    assert_eq!(own.game.stars(), None);
    at(&mut own, 1.0);
    assert_eq!(own.game.stars(), Some(0.15));
    at(&mut own, 1.7);
    assert_eq!(own.game.stars(), None);
}

/// Two things of the first scene: a lamp that is aimed, and a train that goes round.
#[test]
fn lamps_are_aimed_and_small_trains_go_round() {
    let lamp = [
        ("classname", "light_dynamic"),
        ("targetname", "lamp"),
        ("origin", "300 0 50"),
        ("_light", "255 51 0 200"),
        ("brightness", "1"),
        ("distance", "220"),
        ("_cone", "45"),
        ("spawnflags", "2"),
        ("target", "goal"),
    ];
    let goal = [
        ("classname", "info_target"),
        ("targetname", "goal"),
        ("origin", "300 40 50"),
    ];
    let train = [
        ("classname", "func_train"),
        ("targetname", "train"),
        ("model", "*1"),
        ("target", "a"),
        ("speed", "80"),
    ];
    let corner = |name, origin, next| {
        [
            ("classname", "path_corner"),
            ("targetname", name),
            ("origin", origin),
            ("target", next),
        ]
    };
    let corners = [
        corner("a", "500 0 100", "b"),
        corner("b", "580 0 100", "c"),
        corner("c", "580 80 100", "a"),
    ];
    let start = [
        ("classname", "logic_auto"),
        ("OnMapSpawn", "lamp,TurnOff,,0.5,-1"),
        ("OnMapSpawn", "lamp,Toggle,,1,-1"),
        ("OnMapSpawn", "train,Start,,1,-1"),
        ("OnMapSpawn", "train,Stop,,7,-1"),
    ];
    let boxes = [vec![[[-8.0, -8.0, -8.0], [8.0, 8.0, 8.0]]]];
    let mut all: Vec<&[(&str, &str)]> = vec![&lamp, &goal, &train, &start];
    all.extend(corners.iter().map(|corner| &corner[..]));
    let mut own = Play::new([0.0; 3], Vec::new(), &boxes, &all);
    own.wait(0.1);
    let shines: Vec<_> = own.game.shines(1.0).collect();
    let [shine] = shines[..] else {
        panic!("{shines:?}");
    };
    assert_eq!((shine.color, shine.strength), ([1.0, 0.2, 0.0], 2.0));
    assert_eq!((shine.reach, shine.lights), (220.0, [true, false]));
    assert_eq!(shine.cone.unwrap().0.round().to_array(), [0.0, 1.0, 0.0]);
    at(&mut own, 0.7);
    assert_eq!(own.game.shines(1.0).count(), 0);

    let place = |play: &Play| play.seen(3)[0].origin.round().to_array();
    assert_eq!(place(&own), [500.0, 0.0, 100.0]);
    at(&mut own, 1.5);
    assert_eq!(own.game.shines(1.0).count(), 1);
    let [x, y, _] = place(&own);
    assert!((x - 540.0).abs() < 3.0 && y == 0.0, "{x} {y}");
    at(&mut own, 2.5);
    let [x, y, _] = place(&own);
    assert!((y - 40.0).abs() < 3.0 && x == 580.0, "{x} {y}");
    // Round once: 80, 80 and 113 units.
    at(&mut own, 1.0 + 273.1 / 80.0 + 0.5);
    let [x, y, _] = place(&own);
    assert!((x - 540.0).abs() < 4.0 && y == 0.0, "{x} {y}");
    at(&mut own, 7.2);
    let there = place(&own);
    own.wait(0.5);
    assert_eq!(place(&own), there);
}

/// `docs/behaviour/way-citadel.md`, 4: the game waits for the last names, and then for the main menu.
#[test]
fn the_end_comes_after_the_last_names() {
    let credits = [
        ("classname", "env_credits"),
        ("targetname", "credits"),
        ("OnCreditsDone", "menu,Command,startupmenu force,1,-1"),
    ];
    let menu = [("classname", "point_clientcommand"), ("targetname", "menu")];
    let new = || {
        let mut own = Play::new([0.0; 3], Vec::new(), &[], &[&credits, &menu]);
        own.game.timing.credits = Some(Credits {
            logo_times: [1.0, 0.0, 0.0],
            scroll: 3.0,
            ..Credits::default()
        });
        own
    };
    let mut own = new();
    own.game.signal("credits", "ShowLogo");
    own.wait(0.5);
    assert!(matches!(own.game.credits(1.0), Some((Roll::Logo, _))));
    own.wait(1.0);
    assert_eq!(own.game.credits(1.0), None);
    own.game.signal("credits", "RollOutroCredits");
    own.wait(2.9);
    assert!(own.game.is_ending());
    own.wait(0.3);
    assert!(!own.game.is_ending() && !own.game.is_over);
    own.wait(1.0);
    assert!(own.game.is_over);

    // The player can end them too.
    let mut own = new();
    own.game.signal("credits", "RollOutroCredits");
    own.wait(0.5);
    own.game.end_credits();
    own.wait(1.2);
    assert!(own.game.is_over);
}
