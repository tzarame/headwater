//! Sounds that the map puts somewhere: scenario "Звук сбоку" of
//! `openspec/changes/living-map/specs/map-sound/spec.md`, and `docs/behaviour/sound.md`, sections 3 and 6.

mod common;

use common::{FULL, IDLE, Keys, Play, assert_near, entity, look, steady};
use headwater_test_game::WavFile;

/// One at the height of the eyes.
fn ambient(name: &str, keys: Keys) -> String {
    let mut pairs = vec![
        ("classname", "ambient_generic"),
        ("targetname", name),
        ("origin", "0 0 60"),
    ];
    pairs.extend(keys);
    entity(&pairs)
}

/// Sends an input to a thing so many seconds after the start.
fn signal(target: &str, input: &str, parameter: &str, time: f64) -> String {
    let connection = format!("{target},{input},{parameter},{time},-1");
    entity(&[
        ("classname", "logic_auto"),
        ("OnMapSpawn", &connection),
        ("spawnflags", "1"),
    ])
}

fn play(feet: [f64; 3], entities: &str) -> Play {
    Play::new(feet, &[], &[], entities, &[])
}

/// Both channels together, as if the sound came from the middle.
fn whole([left, right]: [f64; 2]) -> f64 {
    ((left * left + right * right) / 2.0).sqrt()
}

#[test]
fn a_sound_comes_from_its_side_and_fades_with_the_distance() {
    // Looking along x, its place is to the left.
    let mut play = play(
        [0.0, -200.0, 0.0],
        &ambient("hum", &[("message", "Test.Loop")]),
    );
    let mut before = f64::INFINITY;
    for y in [-200.0, -400.0, -800.0, -1600.0] {
        let [left, right] = play.go([0.0, y, 0.0]).wait(0.1).loudness();
        assert!(left > 0.01 && right < left * 0.01, "{y}: {left} {right}");
        assert!(left < before * 0.71, "{y}: {left} after {before}");
        before = left;
    }
    // Turned around, it is on the other side, and ahead it is in the middle.
    let [left, right] = play.run(look(180.0), 0.1).loudness();
    assert!(left < right * 0.01, "{left} {right}");
    let [left, right] = play.run(look(90.0), 0.1).loudness();
    assert_near(left, right, 1e-4);
    // Half aside, before and behind, first on the left and then on the right.
    for (yaws, near) in [([45.0, -45.0], 0), ([135.0, 225.0], 1)] {
        let [front, back] = yaws.map(|yaw| play.run(look(yaw), 0.1).loudness());
        assert!(front[near] > front[1 - near] * 2.0, "{front:?}");
        assert_near(front[0], back[0], 1e-4);
        assert_near(front[1], back[1], 1e-4);
        // Both channels swing the same way, or it would sound hollow.
        let last = &play.heard[play.heard.len() - 441..];
        assert!(last.iter().all(|[left, right]| left * right >= 0.0));
    }
}

/// The numbers of section 8: 1, 0.5 and 0.25 of the loudness for a level of 70.
#[test]
fn loudness_halves_with_each_double_distance() {
    let mut play = play([0.0; 3], &ambient("hum", &[("message", "Test.Loop")]));
    for (distance, expected) in [(0.0, 1.0), (140.0, 1.0), (280.0, 0.5), (560.0, 0.25)] {
        let heard = play.go([distance, 0.0, 0.0]).wait(0.1).loudness();
        assert_near(whole(heard) / FULL, expected, 0.01);
    }
}

/// From the very first sample on.
#[test]
fn a_sound_begins_as_loud_as_it_is_where_the_player_stands() {
    let mut play = play(
        [560.0, 0.0, 0.0],
        &ambient("hum", &[("message", "Test.Loop")]),
    );
    play.step(IDLE, false);
    let loudest = play
        .heard
        .as_flattened()
        .iter()
        .fold(0.0_f32, |a, b| a.max(b.abs()));
    assert_near(loudest.into(), FULL * 0.25, 1e-3);
}

#[test]
fn a_radius_fades_out_at_its_edge() {
    let keys = [("message", "Test.Loop"), ("radius", "300")];
    let mut play = play([0.0; 3], &ambient("hum", &keys));
    for (distance, expected) in [
        (200.0, 140.0 / 200.0),
        (270.0, 140.0 / 270.0 / 2.0),
        (300.0, 0.0),
        (900.0, 0.0),
    ] {
        let heard = play.go([distance, 0.0, 0.0]).wait(0.1).loudness();
        assert_near(whole(heard) / FULL, expected, 0.01);
    }
    // It has gone on meanwhile and comes back.
    assert!(whole(play.go([0.0; 3]).wait(0.1).loudness()) > FULL * 0.99);
}

#[test]
fn some_sounds_are_as_loud_everywhere() {
    for keys in [
        &[("message", "Test.Everywhere"), ("radius", "300")][..],
        &[
            ("message", "Test.Loop"),
            ("spawnflags", "1"),
            ("radius", "300"),
        ],
    ] {
        let mut play = play([0.0; 3], &ambient("hum", keys));
        for feet in [[0.0, 0.0, 0.0], [0.0, -2500.0, 0.0]] {
            let [left, right] = play.go(feet).wait(0.1).loudness();
            assert_near(left / FULL, 1.0, 0.01);
            assert_near(right, left, 1e-6);
        }
    }
}

#[test]
fn a_file_without_an_entry_carries_as_far_as_its_radius_says() {
    // 600 / 600 is an attenuation of 1.
    let keys = [("message", "loop.wav"), ("radius", "600"), ("health", "5")];
    let mut play = play([0.0; 3], &ambient("hum", &keys));
    let near = whole(play.wait(0.1).loudness());
    assert_near(near / FULL, 0.5, 0.01);
    let far = whole(play.go([280.0, 0.0, 0.0]).wait(0.1).loudness());
    assert_near(far / near, 0.5, 0.01);
}

#[test]
fn stereo_stays_stereo_only_without_a_place() {
    // Only the left channel has a sound.
    let samples: Vec<i16> = (0..88_200_i32)
        .map(|n| {
            if n % 2 == 1 {
                0
            } else if n / 100 % 2 == 0 {
                16_384
            } else {
                -16_384
            }
        })
        .collect();
    let file = WavFile {
        smpl: Some(0),
        ..WavFile::new(2, samples)
    };
    let extra = [("sound/stereo.wav", file.encode())];
    for (flags, expected) in [("1", [0.5 * 0.72, 0.0]), ("0", [FULL / 2.0; 2])] {
        let keys = [("message", "stereo.wav"), ("spawnflags", flags)];
        let mut play = Play::new([0.0; 3], &[], &[], &ambient("hum", &keys), &extra);
        let [left, right] = play.wait(0.1).loudness();
        assert_near(left, expected[0], 1e-3);
        assert_near(right, expected[1], 1e-3);
    }
}

#[test]
fn a_sound_waits_for_its_signal_and_stops_at_another_one() {
    let map = ambient(
        "hum",
        &[
            ("message", "Test.Loop"),
            ("spawnflags", "16"),
            ("fadeout", "5"),
        ],
    ) + &signal("hum", "PlaySound", "", 0.5)
        + &signal("hum", "Volume", "5", 1.0)
        + &signal("hum", "StopSound", "", 2.0)
        + &signal("hum", "ToggleSound", "", 3.0)
        + &signal("hum", "Kill", "", 4.0);
    let mut play = play([0.0; 3], &map);
    let mut at = |time: f64| {
        let passed = play.heard.len() as f64 / 44_100.0;
        whole(play.wait(time - passed).loudness()) / FULL
    };
    assert_eq!(at(0.4), 0.0);
    assert_near(at(0.9), 1.0, 0.01);
    assert_near(at(1.5), 0.5, 0.01);
    // Half a second of fading.
    assert_near(at(2.25), 0.25, 0.02);
    assert_eq!(at(2.7), 0.0);
    // The volume of the signal stays.
    assert_near(at(3.5), 0.5, 0.01);
    assert_eq!(at(4.2), 0.0);
    assert_eq!(play.count("test.loop"), 2);
}

/// What signals have switched on goes on after loading, as loud as before and from the same place in the
/// file, and what they have switched off stays silent.
#[test]
fn a_save_keeps_what_plays() {
    let keys = |sound, flags| [("message", sound), ("spawnflags", flags)];
    let map = ambient("hum", &keys("Test.Loop", "16"))
        + &ambient("once", &keys("Test.Once", "16"))
        + &ambient("off", &keys("Test.Loop", "0"))
        + &signal("hum", "PlaySound", "", 0.5)
        + &signal("hum", "Volume", "5", 0.6)
        + &signal("off", "StopSound", "", 0.7)
        + &signal("once", "PlaySound", "", 0.75);
    let mut play = play([0.0; 3], &map);
    play.wait(1.0);
    let mut play = play.save_and_load();
    // The file with half a second goes on for the other half of it.
    let mut at = |time: f64| {
        let passed = play.heard.len() as f64 / 44_100.0;
        whole(play.wait(time - passed).loudness()) / FULL
    };
    assert!(at(0.2) > 0.6);
    assert_near(at(0.3), 0.5, 0.01);
    assert_near(at(1.3), 0.5, 0.01);
    assert_eq!(play.started.len(), 2);
}

/// It goes on getting louder and higher from where it was.
#[test]
fn a_save_in_the_middle_of_a_fade_goes_on_with_it() {
    let keys = [("message", "Test.Loop"), ("fadein", "100")];
    let mut first = play([0.0; 3], &ambient("hum", &keys));
    let mut second = play([0.0; 3], &ambient("hum", &keys));
    first.wait(0.5);
    second.wait(0.5);
    let mut second = second.save_and_load();
    let [own, loaded] = [&mut first, &mut second].map(|play| {
        play.wait(0.2);
        whole(play.loudness()) / FULL
    });
    assert!((0.01..0.5).contains(&own), "{own}");
    assert_near(loaded, own, 0.01);
}

/// The noise of a rockfall has only bit 32 and must not be heard when the map begins.
#[test]
fn only_sounds_without_both_bits_begin_with_the_map() {
    for (flags, expected) in [("0", 1), ("1", 1), ("16", 0), ("32", 0), ("48", 0)] {
        let keys = [("message", "Test.Loop"), ("spawnflags", flags)];
        let mut play = play([0.0; 3], &ambient("hum", &keys));
        assert_eq!(play.wait(0.1).count("test.loop"), expected, "{flags}");
    }
}

#[test]
fn a_new_start_ends_the_old_one_unless_the_map_wants_both() {
    let keys = |flags| [("message", "Test.Loop"), ("spawnflags", flags)];
    let starts = signal("hum", "PlaySound", "", 0.2) + &signal("hum", "PlaySound", "", 0.4);
    for (flags, expected) in [("16", 1), ("48", 2)] {
        let mut play = play([0.0; 3], &(ambient("hum", &keys(flags)) + &starts));
        play.wait(0.8);
        assert_eq!(play.count("test.loop"), 2);
        assert_eq!(play.mixer.counts()[0], expected, "{flags}");
    }
}

/// A trigger inside of which the player stands sends its signal again and again.
#[test]
fn sounds_do_not_pile_up() {
    let trigger = entity(&[
        ("classname", "trigger_multiple"),
        ("model", "*1"),
        ("spawnflags", "1"),
        ("wait", "0.02"),
        ("OnTrigger", "hum,PlaySound,,0,-1"),
    ]);
    let hum = ambient("hum", &[("message", "Test.Loop"), ("spawnflags", "48")]);
    let area = [[-50.0, -50.0, 0.0], [50.0, 50.0, 80.0]];
    let mut play = Play::new([0.0; 3], &[], &[area], &(trigger + &hum), &[]);
    play.wait(1.5);
    assert!(play.count("test.loop") > 50);
    assert!(play.mixer.counts()[0] <= 5, "{:?}", play.mixer.counts());
}

#[test]
fn a_sound_follows_the_thing_that_makes_it() {
    // A gate that goes 1000 units to the left.
    let gate = entity(&[
        ("classname", "func_door"),
        ("targetname", "gate"),
        ("model", "*1"),
        ("origin", "0 0 0"),
        ("spawnflags", "4104"),
        ("movedir", "0 90 0"),
        ("lip", "-992"),
        ("speed", "1000"),
        ("wait", "-1"),
    ]);
    let map = ambient(
        "hum",
        &[("message", "Test.Loop"), ("sourceentityname", "Gate")],
    ) + &gate
        + &signal("gate", "Open", "", 0.2);
    let small = [[-4.0, -4.0, 56.0], [4.0, 4.0, 64.0]];
    let mut play = Play::new([0.0; 3], &[], &[small], &map, &[]);
    assert_near(whole(play.wait(0.1).loudness()) / FULL, 1.0, 0.01);
    let [left, right] = play.wait(1.9).loudness();
    assert_near(left / FULL, 140.0 / 996.0 * std::f64::consts::SQRT_2, 0.01);
    assert!(right < 1e-3);
}

/// It plays its beginning once and then only the part after the mark.
#[test]
fn a_mark_inside_of_a_file_makes_a_beginning_that_is_heard_once() {
    // Loud for a tenth of a second, then quiet.
    let samples = |n: i16| {
        let loud = if n < 4410 { 16_000 } else { 4000 };
        if n / 50 % 2 == 0 { loud } else { -loud }
    };
    let file = |smpl| {
        WavFile {
            smpl,
            ..WavFile::new(1, (0..13_230).map(samples).collect())
        }
        .encode()
    };
    let extra = [
        ("sound/begins.wav", file(Some(4410))),
        ("sound/ends.wav", file(None)),
    ];
    let loudness = |name: &str| {
        let map = ambient("hum", &[("message", name), ("spawnflags", "1")]);
        let mut play = Play::new([0.0; 3], &[], &[], &map, &extra);
        // One in each tenth of a second.
        let parts = (0..12).map(|_| (play.wait(0.1).loudness()[0] / FULL * 8.0).round() as i32);
        parts.collect::<Vec<_>>()
    };
    assert_eq!(loudness("begins.wav"), [8, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2]);
    assert_eq!(loudness("ends.wav"), [8, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
}

#[test]
fn pitch_changes_the_speed_only_of_files() {
    let length = |message: &str| {
        let keys = [("message", message), ("pitch", "200")];
        let mut play = play([0.0; 3], &ambient("hum", &keys));
        play.wait(1.0);
        let last = play.heard.iter().rposition(|frame| frame[0] != 0.0);
        last.unwrap() as f64 / 44_100.0
    };
    assert_near(length("once.wav"), 0.25, 0.01);
    assert_near(length("Test.Once"), 0.5, 0.01);
}

#[test]
fn what_the_game_does_not_have_is_told_once_and_stays_silent() {
    let missing = [("message", "Nobody.Knows")];
    let map = ambient("a", &missing)
        + &ambient("b", &missing)
        + &ambient("c", &[("message", "lost.wav")])
        + &ambient("d", &[("message", "!SENTENCE")])
        + &ambient("e", &[("message", "damaged.wav")])
        + &signal("*", "PlaySound", "", 0.1);
    let mut broken = steady(0.1, false);
    broken[20] = 77;
    let extra = [("sound/damaged.wav", broken)];
    let mut play = Play::new([0.0; 3], &[], &[], &map, &extra);
    play.wait(0.5);
    assert!(play.started.is_empty() && play.loudness() == [0.0; 2]);
    let notes = play.sounds.notes.join("\n");
    assert!(
        notes.contains("does not have: 3: Nobody.Knows, damaged.wav, lost.wav"),
        "{notes}"
    );
    assert!(notes.contains("not supported: 1: !SENTENCE"), "{notes}");
    let warnings = &play.sounds.warnings;
    let about: Vec<_> = warnings
        .iter()
        .filter(|w| w.contains("damaged.wav"))
        .collect();
    assert_eq!(about.len(), 1, "{warnings:?}");
    play.step(IDLE, false);
}

/// Loudness of music and of everything else in `docs/behaviour/menu-saves.md`, 2.3.
#[test]
fn music_and_other_sounds_get_quieter_on_their_own() {
    let everywhere = [("health", "10"), ("spawnflags", "1")];
    for (message, own) in [("loop.wav", 0), ("#loop.wav", 1)] {
        let entities = ambient("hum", &[&[("message", message)], &everywhere[..]].concat());
        let mut play = play([0.0; 3], &entities);
        let mut loudness = |volumes: [f64; 2]| {
            play.sounds.set_volumes(volumes);
            whole(play.wait(0.3).loudness())
        };
        let all = loudness([1.0; 2]);
        assert!(all > 0.1, "{message}: {all}");
        let mut volumes = [1.0; 2];
        volumes[own] = 0.25;
        assert_near(loudness(volumes), all * 0.25, 1e-3);
        volumes = [0.0; 2];
        volumes[own] = 1.0;
        assert_near(loudness(volumes), all, 1e-3);
        volumes[own] = 0.0;
        assert_eq!(loudness(volumes), 0.0);
    }
}
