//! What signals do to fog, lights in the air, stickers with a name and the look of things.
//! Rules: `docs/formats/materials.md`, 10.9 to 10.11, and `docs/formats/bsp-v20.md`, 17.1.

mod common;

use common::Play;
use glam::DVec3;
use headwater_world::figures::Told;

type Keys<'a> = &'a [(&'a str, &'a str)];

/// Signals from the start of the map, after so many seconds.
fn play(things: &[Keys], signals: &[(&str, f64)]) -> Play {
    let signals: Vec<_> = signals
        .iter()
        .map(|(signal, delay)| {
            let (target, rest) = signal.split_once('.').unwrap();
            let (input, parameter) = rest.split_once(' ').unwrap_or((rest, ""));
            format!("{target},{input},{parameter},{delay},-1")
        })
        .collect();
    let mut start = vec![("classname", "logic_auto")];
    start.extend(signals.iter().map(|signal| ("OnMapSpawn", signal.as_str())));
    let all: Vec<_> = things.iter().copied().chain([&start[..]]).collect();
    let boxes = vec![vec![[[100.0, 0.0, 0.0], [120.0, 20.0, 40.0]]]];
    Play::new([0.0; 3], Vec::new(), &boxes, &all)
}

#[test]
fn signals_switch_what_is_in_the_air() {
    for (class, flags, on, off, toggle) in [
        (
            "env_sprite",
            "1",
            "ShowSprite",
            "HideSprite",
            Some("ToggleSprite"),
        ),
        ("point_spotlight", "1", "LightOn", "LightOff", None),
        ("env_beam", "1", "TurnOn", "TurnOff", Some("Toggle")),
    ] {
        let lit = [
            ("classname", class),
            ("targetname", "a"),
            ("spawnflags", flags),
        ];
        let dark = [("classname", class), ("targetname", "b")];
        let [turn_on, turn_off] = [format!("b.{on}"), format!("a.{off}")];
        let mut signals = vec![(turn_on.as_str(), 0.1), (turn_off.as_str(), 0.1)];
        let toggle = toggle.map(|input| format!("*.{input}"));
        if toggle.is_some() {
            signals.extend([("a.Toggle", 0.3), ("a.ToggleSprite", 0.3)]);
        }
        let mut play = play(&[&lit, &dark], &signals);
        let seen = |play: &Play| [1, 2].map(|entity| play.seen(entity).len());
        assert_eq!(seen(&play), [1, 0], "{class}");
        play.wait(0.2);
        assert_eq!(seen(&play), [0, 1], "{class}");
        play.wait(0.2);
        assert_eq!(seen(&play), [usize::from(toggle.is_some()), 1], "{class}");
    }
}

#[test]
fn stickers_with_a_name_wait_for_their_signal() {
    let plain = [("classname", "infodecal"), ("texture", "x")];
    let named = [("classname", "infodecal"), ("targetname", "blood")];
    let mut play = play(&[&plain, &named], &[("blood.Activate", 0.1)]);
    assert_eq!((play.seen(1).len(), play.seen(2).len()), (1, 0));
    play.wait(0.2);
    assert_eq!((play.seen(1).len(), play.seen(2).len()), (1, 1));
}

#[test]
fn signals_change_color_opacity_and_size() {
    let light = [
        ("classname", "env_sprite"),
        ("targetname", "a"),
        ("spawnflags", "1"),
    ];
    let wall = [
        ("classname", "func_brush"),
        ("targetname", "a"),
        ("model", "*1"),
    ];
    let relay = [("classname", "logic_relay"), ("targetname", "a")];
    let signals = [
        ("a.Color 255 51 0", 0.1),
        ("a.Alpha 51", 0.1),
        ("a.SetScale 1.5", 0.1),
        ("a.Alpha nonsense", 0.3),
        ("a.Color 1 2", 0.3),
        ("a.Alpha 999", 0.5),
    ];
    let mut play = play(&[&light, &wall, &relay], &signals);
    assert_eq!(play.seen(1)[0].told, Told::default());
    play.wait(0.2);
    let told = Told {
        color: Some([1.0, 0.2, 0.0]),
        alpha: Some(0.2),
        scale: Some(1.5),
        ..Told::default()
    };
    assert_eq!((play.seen(1)[0].told, play.seen(2)[0].told), (told, told));
    // What cannot be read changes nothing.
    play.wait(0.2);
    assert_eq!(play.seen(1)[0].told, told);
    play.wait(0.2);
    assert_eq!(play.seen(1)[0].told.alpha, Some(1.0));
    // Only things that are seen know these signals.
    assert_eq!(
        play.notes_with("does nothing yet: alpha to logic_relay")
            .len(),
        1
    );
}

/// Scenario "Туман" with the signals of the maps.
#[test]
fn the_first_fog_that_is_on_counts_and_signals_change_it() {
    let fog = |name, is_on, color| {
        [
            ("classname", "env_fog_controller"),
            ("targetname", name),
            ("fogenable", is_on),
            ("fogcolor", color),
            ("fogcolor2", "0 0 0"),
            ("fogblend", is_on),
            ("fogstart", "100"),
            ("fogend", "2000"),
        ]
    };
    let things = [
        fog("off", "0", "255 0 0"),
        fog("first", "1", "0 255 0"),
        fog("second", "1", "0 0 255"),
    ];
    let things = things.each_ref().map(|thing| &thing[..]);
    let signals = [
        ("first.SetStartDist -50", 0.1),
        ("first.SetEndDist 900.0", 0.1),
        ("first.SetColor 51 0 255", 0.1),
        ("first.SetColorSecondary 255 255 0", 0.1),
        ("first.SetAngles 0 90 0", 0.1),
        ("off.SetColorSecondary 255 255 0", 0.1),
        ("first.TurnOff", 0.3),
        ("off.TurnOn", 0.5),
        ("*.Kill", 0.7),
    ];
    let mut play = play(&things, &signals);
    let color = |play: &Play| play.game.fog().map(|fog| fog.color);
    assert_eq!(color(&play), Some([0.0, 1.0, 0.0]));
    play.wait(0.2);
    let seen = *play.game.fog().unwrap();
    assert_eq!((seen.start, seen.end), (-50.0, 900.0));
    assert_eq!(
        (seen.color, seen.other),
        ([0.2, 0.0, 1.0], Some([1.0, 1.0, 0.0]))
    );
    // The angles tell where the light goes.
    assert!(seen.toward.as_dvec3().distance(DVec3::NEG_Y) < 1e-6);
    play.wait(0.2);
    assert_eq!(color(&play), Some([0.0, 0.0, 1.0]));
    play.wait(0.2);
    let seen = *play.game.fog().unwrap();
    // It has only one color, so a second one changes nothing.
    assert_eq!((seen.color, seen.other), ([1.0, 0.0, 0.0], None));
}

/// Whoever comes out of the tunnel of `d2_coast_09` sees farther and farther: a timer counts from 0 to 1, and
/// that number becomes the end of the fog and its color.
#[test]
fn the_fog_of_a_tunnel_gives_way() {
    let fog = [
        ("classname", "env_fog_controller"),
        ("targetname", "fog"),
        ("fogenable", "1"),
        ("fogcolor", "20 24 20"),
        ("fogstart", "512"),
        ("fogend", "2000"),
    ];
    let timer = [
        ("classname", "logic_timer"),
        ("targetname", "timer"),
        ("StartDisabled", "1"),
        ("RefireTime", ".01"),
        ("OnTimer", "counter,Add,.01,0,-1"),
    ];
    let counter = [
        ("classname", "math_counter"),
        ("targetname", "counter"),
        ("max", "1"),
        ("OutValue", "blend,InValue,,0,-1"),
        ("OnHitMax", "timer,Disable,,0,-1"),
    ];
    let remap = [
        ("classname", "math_remap"),
        ("targetname", "blend"),
        ("spawnflags", "1"),
        ("in2", "1"),
        ("out1", "2000"),
        ("out2", "5000"),
        ("OutValue", "fog,SetEndDist,,0,-1"),
    ];
    let blend = [
        ("classname", "math_colorblend"),
        ("targetname", "blend"),
        ("spawnflags", "1"),
        ("inmax", "1"),
        ("colormin", "20 24 20"),
        ("colormax", "180 204 200"),
        ("OutColor", "fog,SetColor,,0,-1"),
        ("OutColor", "fog,SetColorHDR,,0,-1"),
    ];
    let things: [Keys; 5] = [&fog, &timer, &counter, &remap, &blend];
    let mut play = play(&things, &[("timer.Enable", 1.0)]);
    let seen = |play: &Play| {
        let fog = play.game.fog().unwrap();
        (fog.end, fog.color.map(|part| (part * 255.0).round()))
    };
    play.wait(0.9);
    assert_eq!(seen(&play), (2000.0, [20.0, 24.0, 20.0]));
    play.wait(0.6);
    let (end, color) = seen(&play);
    assert!((3000.0..4000.0).contains(&end), "{end}");
    assert!((80.0..130.0).contains(&color[0]), "{color:?}");
    assert!((color[1] - color[0] - 4.0 - (color[0] - 20.0) / 8.0).abs() < 1.5);
    play.wait(1.0);
    assert_eq!(seen(&play), (5000.0, [180.0, 204.0, 200.0]));
    assert!(play.notes_with("does nothing yet").is_empty());
}

/// Bit 1 leaves out what is outside of the range, and bit 2 ends at its ends.
#[test]
fn numbers_become_others() {
    let told = |flags: &str, value: &str| {
        let remap = [
            ("classname", "math_remap"),
            ("targetname", "remap"),
            ("spawnflags", flags),
            ("in1", "10"),
            ("in2", "20"),
            ("out1", "1"),
            ("out2", "-1"),
            ("OutValue", "out,Value,,0,-1"),
        ];
        let mut play = play(&[&remap], &[(&format!("remap.InValue {value}"), 0.1)]);
        play.wait(0.2);
        let notes = play.notes_with("-> out.value(");
        let value = |note: &&String| {
            let (_, rest) = note.split_once("-> out.value(").unwrap();
            rest.split(')').next().unwrap().parse::<f64>().unwrap()
        };
        notes.first().map(value)
    };
    assert_eq!(told("0", "15"), Some(0.0));
    assert_eq!(told("0", "40"), Some(-5.0));
    assert_eq!(told("1", "40"), None);
    assert_eq!(told("1", "20"), Some(-1.0));
    assert_eq!(told("2", "40"), Some(-1.0));
    assert_eq!(told("2", "0"), Some(1.0));
    assert_eq!(told("0", "much"), None);
}

/// Lights that hang on something go with it.
#[test]
fn a_light_rides_with_the_thing_it_hangs_on() {
    let door = [
        ("classname", "func_movelinear"),
        ("targetname", "lift"),
        ("model", "*1"),
        ("movedir", "-90 0 0"),
        ("speed", "100"),
        ("movedistance", "50"),
    ];
    let lamp = [
        ("classname", "env_sprite"),
        ("origin", "110 10 50"),
        ("parentname", "lift"),
    ];
    let mut play = play(&[&door, &lamp], &[("lift.Open", 0.1)]);
    assert_eq!(play.seen(2)[0].origin, DVec3::new(110.0, 10.0, 50.0));
    play.wait(1.0);
    let seen = play.seen(2)[0].origin;
    assert!(
        seen.distance(DVec3::new(110.0, 10.0, 100.0)) < 0.01,
        "{seen}"
    );
}
