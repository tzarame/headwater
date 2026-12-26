//! Screens of the map and the cameras they show. Rules: `docs/behaviour/screens.md`, 1.1 to 1.3.

mod common;

use common::Play;
use glam::Vec3;
use headwater_world::films::Lens;

/// Two screens, which are the entities 1 and 2, and three cameras.
fn play(signals: &[&str]) -> Play {
    let screen = |model, target, is_hidden| {
        [
            ("classname", "func_monitor"),
            ("targetname", if model == "*1" { "one" } else { "two" }),
            ("model", model),
            ("target", target),
            ("StartDisabled", is_hidden),
        ]
    };
    let camera = |name, origin, field, flags, fog| {
        [
            ("classname", "point_camera"),
            ("targetname", name),
            ("origin", origin),
            ("angles", "10 90 5"),
            ("FOV", field),
            ("spawnflags", flags),
            ("fogEnable", fog),
        ]
    };
    let (one, two) = (screen("*1", "Hall", "0"), screen("*2", "nobody", "1"));
    let hall = camera("hall", "300 0 50", "20", "0", "1");
    let yard = camera("yard", "400 0 50", "90", "0", "0");
    let dark = camera("dark", "500 0 50", "0", "1", "0");
    let mut start = vec![("classname", "logic_auto")];
    start.extend(signals.iter().map(|signal| ("OnMapSpawn", *signal)));
    let boxes = [200.0, 240.0].map(|x| vec![[[x, 0.0, 0.0], [x + 20.0, 20.0, 40.0]]]);
    let all = [&one[..], &two, &hall, &yard, &dark, &start];
    Play::new([0.0; 3], Vec::new(), &boxes, &all)
}

/// The numbers of the screens that are there, with the place of the camera that each shows.
fn shown(play: &Play) -> Vec<(usize, Option<f32>)> {
    let place = |lens: Lens| lens.view.position.x;
    let showings = play.game.showings(1.0);
    showings
        .map(|showing| (showing.entity, showing.lens.map(place)))
        .collect()
}

#[test]
fn a_screen_shows_the_camera_that_it_names() {
    let play = play(&[]);
    assert_eq!(shown(&play), [(1, Some(300.0))]);
    let lens = play.game.showings(1.0).next().unwrap().lens.unwrap();
    assert_eq!(lens.view.position, Vec3::new(300.0, 0.0, 50.0));
    let turned = lens.view.angles.into_iter().zip([10.0, 90.0, 5.0]);
    assert!(
        turned
            .into_iter()
            .all(|(a, b): (f32, f32)| (a - b).abs() < 1e-3)
    );
    assert!(lens.field == 20.0 && lens.fog.is_on);
    // Only the hidden one misses its camera.
    let notes = play
        .game
        .notes
        .iter()
        .filter(|note| note.contains("camera"));
    let notes: Vec<_> = notes.collect();
    assert!(notes.len() == 1 && notes[0].contains("nobody"), "{notes:?}");
}

/// The state goes through saves on the way, see `Play::step`.
#[test]
fn signals_switch_screens_and_cameras() {
    let mut play = play(&[
        "two,Enable,,0.1,-1",
        "two,SetCamera,YARD,0.3,-1",
        // Nobody has this name, so nothing changes.
        "two,SetCamera,attic,0.5,-1",
        "hall,SetOff,,0.7,-1",
        "one,Disable,,0.9,-1",
        "two,SetCamera,dark,1.1,-1",
        "dark,SetOnAndTurnOthersOff,,1.3,-1",
        "one,Enable,,1.5,-1",
        "one,SetCamera,yard,1.5,-1",
        "yard,SetOn,,1.7,-1",
        "one,Kill,,1.9,-1",
    ]);
    let [hall, yard, dark] = [300.0, 400.0, 500.0].map(Some);
    let expected: [&[_]; 11] = [
        &[(1, hall)],
        &[(1, hall), (2, None)],
        &[(1, hall), (2, yard)],
        &[(1, hall), (2, yard)],
        &[(1, None), (2, yard)],
        &[(2, yard)],
        &[(2, None)],
        &[(2, dark)],
        &[(1, None), (2, dark)],
        &[(1, yard), (2, dark)],
        &[(2, dark)],
    ];
    for (n, expected) in expected.into_iter().enumerate() {
        assert_eq!(shown(&play), expected, "after {n} signals");
        play.wait(0.2);
    }
    assert_eq!(play.notes_with("asks for the camera attic").len(), 1);
    assert_eq!(play.notes_with("does nothing yet").len(), 0);
}
