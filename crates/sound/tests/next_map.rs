//! What is heard on the way from one map to the next. `docs/behaviour/map-transition.md`, section 4.

mod common;

use common::{Play, assert_near, entity};
use headwater_sound::Stage;
use headwater_test_game::WavFile;

/// Frames of one wave of [`slow`].
const WAVE: usize = 1764;

/// An endless wave so slow that it changes by 0.0036 of its height at most between two samples.
fn slow(height: f64) -> Vec<u8> {
    let wave = |n: i32| (f64::from(n) / WAVE as f64 * std::f64::consts::TAU).sin() * height;
    let file = WavFile {
        smpl: Some(0),
        ..WavFile::new(1, (0..44_100).map(|n| wave(n) as i16).collect())
    };
    file.encode()
}

/// A map with a sound of its own and a soundscape.
fn map(sound: &str, scape: &str) -> String {
    let place = ("origin", "0 0 60");
    entity(&[("classname", "info_landmark"), ("targetname", "mark")])
        + &entity(&[
            ("classname", "ambient_generic"),
            ("message", sound),
            ("spawnflags", "1"),
        ])
        + &entity(&[
            ("classname", "env_soundscape"),
            ("soundscape", scape),
            ("radius", "500"),
            place,
        ])
}

fn play(map: &str) -> Play {
    let scapes = br#"
"before" { "playlooping" { "wave" "low.wav" "volume" "1" } }
"after" { "playlooping" { "wave" "low.wav" "volume" "0.25" } }
"#;
    let extra = [
        ("scripts/scapes.txt", scapes.to_vec()),
        ("sound/high.wav", slow(20_000.0)),
        ("sound/low.wav", slow(5_000.0)),
    ];
    Play::new([0.0; 3], &[], &[], map, &extra)
}

/// Loudness of the last whole wave in the left channel.
fn level(play: &Play) -> f64 {
    let last = &play.heard[play.heard.len() - WAVE..];
    let squares: f64 = last.iter().map(|frame| f64::from(frame[0]).powi(2)).sum();
    (squares / WAVE as f64).sqrt()
}

#[test]
fn the_next_map_is_heard_and_nothing_is_left_of_the_one_before() {
    let mut first = play(&map("high.wav", "before"));
    first.wait(0.5);
    let before = level(&first);
    assert_eq!(first.mixer.counts()[0], 2);

    let mut second = first.go_on(&map("low.wav", "after"));
    // Silence comes at once but without a click, and not only when the next map is there.
    assert_eq!(second.loudness(), [0.0; 2]);
    assert_eq!(second.mixer.counts()[0], 0);
    second.wait(0.5);
    let jumps = second.heard.windows(2).map(|w| (w[1][0] - w[0][0]).abs());
    let largest = jumps.fold(0.0, f32::max);
    assert!(largest > 0.0 && largest < 0.01, "{largest}");

    // Just as if it were the only one.
    let mut alone = play(&map("low.wav", "after"));
    alone.wait(0.5);
    assert_eq!(second.names(), alone.names());
    assert_eq!(second.sounds.scape(), Some("after"));
    assert_eq!(second.sounds.count(), alone.sounds.count());
    let after = level(&second);
    assert_near(after, level(&alone), 1e-4);
    assert!(after > 0.0 && after < before / 2.0, "{before} {after}");
}

/// The sound card is gone while the next map is loaded.
#[test]
fn without_an_output_the_next_map_is_only_silent() {
    let mut first = play(&map("high.wav", "before"));
    first.wait(0.1);
    first.mixer = Stage::new(1.0).1;
    let mut second = first.go_on(&map("low.wav", "after"));
    second.wait(1.0);
    assert_eq!(second.sounds.scape(), Some("after"));
    assert_eq!(second.loudness(), [0.0; 2]);
    assert!(second.player.is_on_floor());
}
