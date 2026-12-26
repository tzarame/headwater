//! What people say in scenes, and their movements. `docs/behaviour/acting.md`, 6.1; scenario "Говорящий сбоку" of
//! `openspec/changes/acting/specs/speech/spec.md`.

mod common;

use common::{FULL, Play, assert_near, entity, steady};
use headwater_test_game::actor::{ACTOR, ACTRESS, MOUTH_ABOVE_FEET};
use headwater_test_game::face::said;
use headwater_test_game::scenes::{EventFile, SCENES, SPEAK, event, play as scene, scenes_image};

const VOICES: &str = r#"
"Ann.Hello" { "channel" "CHAN_VOICE" "wave" "hello.wav" "soundlevel" "SNDLVL_70dB" }
"Ann.Bye" { "channel" "CHAN_VOICE" "wave" "bye.wav" "soundlevel" "SNDLVL_70dB" }
"Any.Hello" { "channel" "CHAN_VOICE" "wave" "vo/$gender01/hello.wav" "soundlevel" "SNDLVL_70dB" }
"Test.Once" { "channel" "CHAN_AUTO" "wave" "vo/$gender01/hello.wav" "soundlevel" "SNDLVL_70dB" }
"Test.Bump" { "channel" "CHAN_BODY" "wave" "bye.wav" "soundlevel" "SNDLVL_70dB" }
"#;

fn says(who: &str, start: f32, end: f32, sound: &str, volume: &str) -> EventFile {
    let mut words = event(who, SPEAK, start, end, sound);
    words.parameters[1] = volume.to_owned();
    words
}

/// The same file, which tells that this sound is said.
fn spoken(file: &[u8], code: u32) -> Vec<u8> {
    let text = said(&[(code, 0.1, 0.3)]);
    let mut file = file.to_vec();
    file.extend(b"VDAT");
    file.extend((text.len() as u32).to_le_bytes());
    file.extend(text.as_bytes());
    file.resize(file.len().next_multiple_of(2), 0);
    file
}

/// Ann stands 100 units to the left of the player, who looks along x, and Bob far behind her. The
/// scene begins with the map.
fn play(events: &[EventFile], signals: &[&str]) -> Play {
    let person = |name: &str, model: &str, origin: &str| {
        entity(&[
            ("classname", "npc_citizen"),
            ("targetname", name),
            ("model", model),
            ("origin", origin),
        ])
    };
    let mut keys = vec![
        ("classname", "logic_auto"),
        ("OnMapSpawn", "scene,Start,,0,-1"),
    ];
    keys.extend(signals.iter().map(|signal| ("OnMapSpawn", *signal)));
    let entities = person("ann", ACTRESS, "0 100 0")
        + &person("bob", ACTOR, "0 100 0")
        + &entity(&keys)
        + &entity(&[
            ("classname", "logic_choreographed_scene"),
            ("targetname", "scene"),
            ("SceneFile", "scenes/a.vcd"),
        ]);
    let image = scenes_image(&[scene("scenes\\a.vcd", 4000, events)]);
    // Of two with the same name the first one counts.
    let script = format!("{VOICES}{}", common::SCRIPT);
    let extra = [
        (SCENES, image),
        ("scripts/sounds.txt", script.into_bytes()),
        ("sound/hello.wav", spoken(&steady(1.0, false), 104)),
        ("sound/bye.wav", steady(1.0, false)),
        // Told apart by their lengths.
        (
            "sound/vo/male01/hello.wav",
            spoken(&steady(0.5, false), 109),
        ),
        (
            "sound/vo/female01/hello.wav",
            spoken(&steady(2.0, false), 119),
        ),
    ];
    Play::new([0.0; 3], &[], &[], &entities, &extra)
}

#[test]
fn words_come_from_the_mouth_at_their_moment() {
    let mut play = play(&[says("Ann", 0.5, 1.0, "Ann.Hello", "")], &[]);
    play.wait(0.49);
    assert!(play.started.is_empty() && play.loudness() == [0.0; 2]);
    play.wait(0.2);
    assert_eq!(play.started.len(), 1);
    assert_near(play.started[0].0, 0.51, 0.011);
    let [left, right] = play.loudness();
    assert!(left > FULL * 1.2 && right < left / 20.0, "{left} {right}");
    // Twice as far away as a sound of this level is in full loudness.
    let far = 280.0_f64;
    let above = MOUTH_ABOVE_FEET - 60.05;
    let beside = (far.powi(2) - above.powi(2)).sqrt();
    play.go([0.0, 100.0 - beside, 0.0]).wait(0.1);
    assert_near(play.loudness()[0] / left, 0.5, 0.01);
    // To the other side.
    play.go([0.0, 200.0, 0.0]).wait(0.1);
    let [now_left, now_right] = play.loudness();
    assert!(now_right > now_left * 20.0);
    // The end of the event cuts off nothing.
    play.wait(0.4);
    assert!(play.loudness()[1] > FULL);
    play.wait(0.5);
    assert_eq!(play.loudness(), [0.0; 2]);
}

/// 60 units from the mouth it does not matter how far the feet are.
#[test]
fn a_mouth_is_a_point_and_not_a_body() {
    let mut play = play(&[says("Ann", 0.0, 1.0, "Ann.Hello", "50dB")], &[]);
    play.wait(0.1);
    // The mouth is 4 units ahead of her, along x: from there it is straight to the left.
    let mouth = play.game.mouth_of(play.game.find("ann")[0]).unwrap();
    assert!(
        mouth.distance(glam::DVec3::new(4.0, 100.0, MOUTH_ABOVE_FEET)) < 0.05,
        "{mouth}"
    );
    let distance = mouth.distance(play.player.eyes());
    let [left, right] = play.loudness();
    // The attenuation of 50 decibels.
    let expected = FULL * std::f64::consts::SQRT_2 * 140.0 / (3.9 * distance);
    assert_near(left.hypot(right) / expected, 1.0, 0.01);
}

#[test]
fn a_scene_can_want_another_loudness() {
    let loudness = |volume: &str| {
        let mut play = play(&[says("Ann", 0.0, 1.0, "Ann.Hello", volume)], &[]);
        play.go([0.0, -300.0, 0.0]).wait(0.2);
        play.loudness()[0]
    };
    let usual = loudness("");
    for (volume, share) in [
        ("VOL_NORM", 1.0),
        ("0.65", 0.65),
        (".5", 0.5),
        // Attenuation 0.5 in place of 1.
        ("90dB", 2.0),
        ("nonsense", 1.0),
    ] {
        assert_near(loudness(volume) / usual, share, 0.02);
    }
}

#[test]
fn everybody_has_the_voice_of_their_model() {
    for (who, seconds) in [("ann", 2.0), ("bob", 0.5)] {
        let mut play = play(&[says(who, 0.0, 1.0, "Any.Hello", "")], &[]);
        play.wait(seconds - 0.1);
        assert!(play.loudness()[0] > FULL, "{who}");
        play.wait(0.2);
        assert_eq!(play.loudness(), [0.0; 2], "{who}");
    }
}

#[test]
fn new_words_end_the_old_ones_and_so_does_the_end_of_the_scene() {
    let events = [
        says("ann", 0.0, 1.0, "Ann.Hello", ""),
        says("ann", 0.2, 1.2, "Test.Bump", ""),
        says("ann", 0.5, 1.5, "Ann.Bye", ""),
        says("bob", 0.5, 1.5, "Ann.Bye", ""),
        // Nobody and nothing.
        says("nobody", 0.5, 1.5, "Ann.Bye", ""),
        says("ann", 0.5, 0.6, "Ann.Unknown", ""),
    ];
    let mut whole = play(&events, &[]);
    whole.wait(0.4);
    assert_eq!(whole.mixer.counts()[0], 2);
    whole.wait(0.3);
    assert_eq!(
        whole.names(),
        ["ann.hello", "test.bump", "ann.bye", "ann.bye"]
    );
    // The voice of Ann has begun anew, all others go on.
    assert_eq!(whole.mixer.counts()[0], 3);

    let mut cut = play(&events, &["scene,Cancel,,0.8,-1"]);
    cut.wait(0.78);
    assert!(cut.mixer.counts()[0] == 3);
    cut.wait(0.2);
    // Only their words: what else a scene lets sound ends by itself.
    assert_eq!(cut.mixer.counts()[0], 1);
}

#[test]
fn movements_make_their_sounds_in_the_voice_of_whoever_shows_them() {
    // At a quarter and at three quarters of a second. The words of the scene have nothing to do
    // with them, and its end does not cut them off.
    let events = [says("ann", 0.0, 1.0, "Ann.Hello", "")];
    let signals = [
        "ann,SetAnimation,push,0,-1",
        "bob,SetAnimation,push,0,-1",
        "scene,Cancel,,0.5,-1",
    ];
    let mut play = play(&events, &signals);
    play.wait(0.7);
    assert_eq!(play.names(), ["ann.hello", "test.once", "test.once"]);
    assert_near(play.started[1].0, 0.26, 0.011);
    assert_eq!(play.mixer.counts()[0], 2);
    // That of a man is over after half a second.
    play.wait(0.15);
    assert_eq!(play.mixer.counts()[0], 1);
}

#[test]
fn mouths_get_what_the_recording_of_a_man_or_a_woman_says() {
    let events = ["Ann.Hello", "Any.Hello", "Ann.Bye"];
    let events = events.map(|sound| says("Ann", 0.0, 1.0, sound, ""));
    let words = play(&events, &[]).sounds.words();
    let said = |of_woman: usize, sound: &str| {
        let words = words[of_woman].get(sound);
        words.map(|words| words.iter().map(|w| w.code).collect::<Vec<_>>())
    };
    assert_eq!(said(0, "any.hello"), Some(vec![109]));
    assert_eq!(said(1, "any.hello"), Some(vec![119]));
    assert_eq!(
        [0, 1].map(|n| said(n, "ann.hello")),
        [(); 2].map(|()| Some(vec![104]))
    );
    // This recording does not tell it.
    assert_eq!([0, 1].map(|n| said(n, "ann.bye")), [None, None]);
}
