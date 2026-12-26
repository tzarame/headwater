//! Things that hit something or slide over it: `docs/behaviour/sound.md`, 6.6.

mod common;

use common::{Play, SCRIPT, assert_near, entity};
use headwater_test_game::CRATE;

const SOUNDS: &str = r#"
"Wood.Hard" { "wave" "once.wav" "volume" "0.5" "soundlevel" "SNDLVL_70dB" }
"Wood.Soft" { "wave" "once.wav" "volume" "0.5" "soundlevel" "SNDLVL_70dB" }
"Wood.Rough" { "wave" "loop.wav" "volume" "0.5" "soundlevel" "SNDLVL_70dB" }
"Wood.Short" { "wave" "once.wav" "volume" "0.5" "soundlevel" "SNDLVL_70dB" }
"#;

/// The floor is of a kind that nobody describes, so it is `default`. Crates are of wood.
fn surfaces(wood: &str) -> String {
    format!(
        r#""default" {{ "audiohardnessfactor" "1.0" "audioroughnessfactor" "1.0" }}
"timber" {{ "audiohardnessfactor" "0.25" "impacthard" "Wood.Hard" "impactsoft" "Wood.Soft" "scraperough" "Wood.Rough" }}
"wood" {{ "base" "timber" {wood} }}"#
    )
}

fn play(wood: &str, things: &[String]) -> Play {
    let extra = [
        (
            "scripts/sounds.txt",
            (SCRIPT.to_owned() + SOUNDS).into_bytes(),
        ),
        ("scripts/surfaces.txt", surfaces(wood).into_bytes()),
    ];
    let mut play = Play::new([0.0; 3], &[], &[], &things.concat(), &extra);
    play.is_mixed = false;
    play
}

/// A crate that hangs there until the signal comes.
fn hanging(name: &str, origin: &str) -> String {
    entity(&[
        ("classname", "prop_physics"),
        ("targetname", name),
        ("model", CRATE),
        ("origin", origin),
        ("spawnflags", "8"),
    ])
}

fn after(seconds: &str, target: &str, input: &str) -> String {
    let signal = format!("{target},{input},,{seconds},-1");
    entity(&[("classname", "logic_auto"), ("OnMapSpawn", &signal)])
}

#[test]
fn a_crate_sounds_by_what_it_falls_on() {
    // The second one falls onto the first one, which lies there by then.
    let things = [
        hanging("one", "100 0 100"),
        hanging("two", "100 0 200"),
        after("2.5", "one", "EnableMotion"),
        after("5", "two", "EnableMotion"),
    ];
    let mut own = play("", &things);
    own.wait(4.5);
    // The rest of the sounds are those of small jumps.
    assert_eq!(own.names()[0], "wood.hard");
    assert!(own.count("wood.soft") == 0 && own.names().len() < 5);
    let time = own.started[0].0;
    assert_near(time, 2.5 + (2.0_f64 * 100.0 / 600.0).sqrt(), 0.05);
    own.started.clear();
    own.wait(2.0);
    // Both of them at once.
    let first = own.started[0].0;
    let at_once = own.started.iter().filter(|(time, _)| *time == first);
    let at_once: Vec<_> = at_once.map(|(_, name)| &**name).collect();
    assert_eq!(at_once, ["wood.soft"; 2]);

    // Some kinds take nothing for hard unless they are fast.
    let mut own = play(r#""audiohardminvelocity" "500""#, &things[..3]);
    own.wait(4.5);
    assert!(own.count("wood.hard") == 0 && own.count("wood.soft") > 0);
}

#[test]
fn nothing_is_heard_while_the_map_begins() {
    let things = [
        hanging("one", "100 0 100"),
        after("0.5", "one", "EnableMotion"),
    ];
    let mut own = play("", &things);
    assert!(own.wait(4.0).names().is_empty(), "{:?}", own.names());
}

#[test]
fn of_many_hits_only_the_loudest_are_heard() {
    let mut things: Vec<_> = (0..12)
        .map(|n| hanging("some", &format!("{} 0 100", 200 + 60 * n)))
        .collect();
    things.push(after("2.5", "some*", "EnableMotion"));
    let mut own = play("", &things);
    let (mut most, mut before) = (0, 0);
    for _ in 0..350 {
        own.wait(0.01);
        most = most.max(own.started.len() - before);
        before = own.started.len();
    }
    assert_eq!(most, 6);
}

#[test]
fn a_crate_that_is_pushed_scrapes_until_it_stands() {
    let blast = entity(&[
        ("classname", "env_physexplosion"),
        ("targetname", "blast"),
        ("targetentityname", "one"),
        ("origin", "60 0 16"),
        ("magnitude", "300"),
        ("spawnflags", "1"),
    ]);
    let thing = entity(&[
        ("classname", "prop_physics"),
        ("targetname", "one"),
        ("model", CRATE),
        ("origin", "100 0 1"),
    ]);
    let things = [thing, blast, after("2.5", "blast", "Explode")];
    let mut own = play("", &things);
    own.is_mixed = true;
    own.wait(2.5);
    assert!(own.names().is_empty());
    let mut loudest = 0.0_f64;
    for _ in 0..500 {
        own.wait(0.01);
        loudest = loudest.max(own.loudness()[0]);
    }
    assert_eq!(own.count("wood.rough"), 1, "{:?}", own.started);
    assert!(loudest > 0.01, "{loudest}");
    // It is over when it stands.
    assert_eq!((own.sounds.count(), own.loudness()), (0, [0.0; 2]));
    // A sound without a point to repeat from begins again when it is over, and not before.
    let mut own = play(r#""scraperough" "Wood.Short""#, &things);
    own.wait(7.0);
    let times = own.started.iter().filter(|(_, name)| name == "wood.short");
    let times: Vec<_> = times.map(|(time, _)| *time).collect();
    assert!(!times.is_empty());
    assert!(
        times.windows(2).all(|pair| pair[1] - pair[0] > 0.49),
        "{times:?}"
    );
}
