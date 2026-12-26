//! Doors, buttons, trains and what spins. `docs/behaviour/sound.md`, section 4.

mod common;

use common::{FULL, Keys, Play, assert_near, entity};
use headwater_test_game::{CRATE, crate_model};

/// 100 units high, to the right of the player and in reach.
const DOOR: [[f64; 3]; 2] = [[40.0, -30.0, 0.0], [48.0, 30.0, 100.0]];

fn door(keys: Keys) -> String {
    let mut pairs = vec![
        ("classname", "func_door"),
        ("targetname", "door"),
        ("model", "*1"),
        ("origin", "0 0 0"),
        ("movedir", "-90 0 0"),
        ("speed", "100"),
        ("wait", "-1"),
        ("spawnflags", "256"),
    ];
    pairs.retain(|(key, _)| !keys.iter().any(|(own, _)| own == key));
    pairs.extend(keys);
    entity(&pairs)
}

fn play(entities: &str) -> Play {
    Play::new([0.0; 3], &[], &[DOOR], entities, &[])
}

#[test]
fn an_endless_sound_of_a_door_ends_with_its_way() {
    // In the same channel and in another one.
    for arrival in ["Test.Once", "Buttons.snd9"] {
        let mut play = play(&door(&[("noise1", "Test.Loop"), ("noise2", arrival)]));
        play.wait(0.1).press(0.0).wait(0.5);
        assert_eq!(play.names(), ["test.loop"]);
        assert!(play.loudness()[0] > FULL * 0.5);
        // The way takes a second, the sound of the arrival half of one.
        play.wait(0.6);
        assert_eq!(play.names(), ["test.loop", &arrival.to_ascii_lowercase()]);
        assert_eq!(play.wait(0.7).loudness(), [0.0; 2]);
        assert_eq!(play.mixer.counts()[0], 0);
    }
}

#[test]
fn a_door_that_moves_is_heard_after_loading() {
    let mut play = play(&door(&[("noise1", "Test.Loop"), ("noise2", "Test.Once")]));
    play.wait(0.1).press(0.0).wait(0.5);
    let mut play = play.save_and_load();
    assert!(play.wait(0.2).loudness()[0] > FULL * 0.5);
    play.wait(1.0);
    assert_eq!(play.names(), ["test.loop", "test.once"]);
    assert_eq!(play.loudness(), [0.0; 2]);
    assert_eq!(play.mixer.counts()[0], 0);
}

#[test]
fn a_door_has_usual_sounds_and_can_be_silent_or_locked() {
    let cases: [(Keys, &[&str]); 5] = [
        (&[], &["doorsound.defaultmove", "doorsound.defaultarrive"]),
        (&[("spawnflags", "4352")], &[]),
        (&[("spawnflags", "2304")], &["doorsound.defaultlocked"]),
        (
            &[("spawnflags", "2304"), ("locked_sound", "Test.Once")],
            &["test.once"],
        ),
        // Without the use key it is only for signals.
        (&[("spawnflags", "0")], &[]),
    ];
    for (keys, expected) in cases {
        let mut play = play(&door(keys));
        play.press(0.0).wait(1.5);
        assert_eq!(play.names(), expected, "{keys:?}");
    }
}

/// Whoever stands at a wide gate hears it right there and not from its middle.
#[test]
fn a_wide_gate_sounds_where_the_player_stands() {
    let gate = [[40.0, -30.0, 0.0], [48.0, 2000.0, 100.0]];
    let keys = [("noise1", "Test.Loop"), ("lip", "-900")];
    let mut play = Play::new([0.0; 3], &[], &[gate], &door(&keys), &[]);
    play.press(0.0).wait(0.3);
    assert_near(play.loudness()[1] / FULL, 1.0, 0.05);
}

#[test]
fn buttons_have_numbers() {
    let button = |keys: Keys| {
        let mut pairs = vec![
            ("classname", "func_button"),
            ("model", "*1"),
            ("origin", "0 0 0"),
            ("sounds", "9"),
            ("locked_sound", "2"),
            ("wait", "1"),
        ];
        pairs.extend(keys);
        entity(&pairs)
    };
    let mut free = play(&button(&[("spawnflags", "1025")]));
    // It does not react again before it is back.
    free.press(0.0).wait(0.3).press(0.0).wait(1.0).press(0.0);
    assert_eq!(free.names(), ["buttons.snd9"; 2]);
    let mut locked = play(&button(&[("spawnflags", "3073")]));
    locked.press(0.0).wait(0.3);
    assert_eq!(locked.names(), ["buttons.snd2"]);
}

/// Doors with a model name their sounds in the file of the model.
#[test]
fn a_door_with_a_model_takes_the_sounds_of_its_skin() {
    let mut model = crate_model().mdl();
    let start = model.len();
    let notes = r#"mdlkeyvalue { prop_data { } door_options {
"default" { "open" "Test.Once" "close" "Buttons.snd9" "move" "Test.Quiet" }
"skin1" { "open" "Any.Left" "close" "Metal.Left" "move" "Test.Loop" "surfaceprop" "metal" }
"hardware1" { "locked" "Buttons.snd2" "unlocked" "Any.Right" } } }"#;
    model.extend(notes.as_bytes());
    let mut set = |at: usize, value: usize| {
        model[at..at + 4].copy_from_slice(&(value as u32).to_le_bytes());
    };
    set(76, start + notes.len());
    set(312, start);
    set(316, notes.len());
    let extra = [(CRATE, model)];
    let door = |keys: Keys| {
        let mut pairs = vec![
            ("classname", "prop_door_rotating"),
            ("targetname", "door"),
            ("model", CRATE),
            ("origin", "50 0 40"),
            ("speed", "180"),
            ("spawnflags", "8192"),
            ("hardware", "1"),
        ];
        pairs.retain(|(key, _)| !keys.iter().any(|(own, _)| own == key));
        pairs.extend(keys);
        entity(&pairs)
    };
    let cases: [(Keys, &[&str], &[&str]); 5] = [
        (
            &[("skin", "1")],
            &["test.loop", "any.left"],
            &["test.loop", "metal.left"],
        ),
        // Not described: the usual ones.
        (
            &[("skin", "13")],
            &["test.quiet", "test.once"],
            &["test.quiet", "buttons.snd9"],
        ),
        // What the map names comes first. Its old keys do not count.
        (
            &[
                ("skin", "1"),
                ("soundopenoverride", "Wade.Left"),
                ("soundmove", "Water.Left"),
            ],
            &["test.loop", "wade.left"],
            &["test.loop", "metal.left"],
        ),
        (
            &[("spawnflags", "2048")],
            &["buttons.snd2"],
            &["buttons.snd2"],
        ),
        // Neither is a handle that the model leaves out.
        (&[("spawnflags", "2048"), ("hardware", "3")], &[], &[]),
    ];
    for (keys, opening, closing) in cases {
        let mut play = Play::new([0.0; 3], &[], &[], &door(keys), &extra);
        play.press(0.0).wait(1.0);
        assert_eq!(play.names(), opening, "{keys:?}");
        play.started.clear();
        play.press(0.0).wait(1.0);
        assert_eq!(play.names(), closing, "{keys:?}");
    }
}

/// Two stops 300 units from each other.
/// `docs/formats/sound.md`, section 7, and `docs/behaviour/map-physics.md`, 3.1.
#[test]
fn a_crate_sounds_like_wood_below_the_feet_and_when_it_breaks() {
    let entities = entity(&[
        ("classname", "prop_physics"),
        ("targetname", "crate"),
        ("model", CRATE),
        ("origin", "300 0 20"),
    ]) + &entity(&[
        ("classname", "phys_constraint"),
        ("targetname", "nail"),
        ("attach1", "crate"),
        ("breaksound", "Test.Once"),
        ("origin", "300 0 20"),
    ]) + &entity(&[
        ("classname", "logic_auto"),
        ("OnMapSpawn", "nail,Break,,1,-1"),
        ("OnMapSpawn", "crate,Break,,2,-1"),
    ]);
    let mut play = Play::new([0.0; 3], &[], &[], &entities, &[]);
    play.wait(0.1).go([300.0, 0.0, 70.0]).wait(0.8);
    assert_eq!(play.names(), ["wood.left"]);
    // Down with it, which is too short for a landing.
    assert_near(play.player.feet().z, 52.0, 0.5);
    play.wait(1.0);
    assert_near(play.player.feet().z, 32.0, 0.5);
    let nail = play.count("test.once");
    assert_eq!(nail, 1);
    play.wait(0.12);
    assert_eq!(play.count("wood.break"), 1);
    assert!(play.loudness()[0] > FULL * 0.9);
    // Nobody hears it from far away.
    let mut far = Play::new([-2900.0, 0.0, 0.0], &[], &[], &entities, &[]);
    far.wait(2.1);
    assert_eq!(far.count("wood.break"), 1);
    assert!(far.loudness()[0] < FULL * 0.2);
}

fn train(keys: Keys) -> String {
    let stop = |name: &str, place: &str, next: &str| {
        entity(&[
            ("classname", "path_track"),
            ("targetname", name),
            ("target", next),
            ("origin", place),
        ])
    };
    let mut pairs = vec![
        ("classname", "func_tracktrain"),
        ("targetname", "train"),
        ("model", "*1"),
        ("origin", "44 0 50"),
        ("target", "first"),
        ("startspeed", "500"),
        ("startsound", "Test.Once"),
        ("movesound", "once.wav"),
        ("stopsound", "Buttons.snd9"),
        ("spawnflags", "2"),
    ];
    pairs.extend(keys);
    entity(&pairs)
        + &stop("first", "44 200 50", "last")
        + &stop("last", "44 500 50", "")
        + &entity(&[
            ("classname", "logic_auto"),
            ("OnMapSpawn", "train,StartForward,,0.5,-1"),
        ])
}

#[test]
fn a_train_sounds_for_as_long_as_it_goes() {
    let mut play = play(&train(&[]));
    play.wait(0.4);
    assert!(play.names().is_empty());
    // It goes for 0.6 seconds, longer than the file, which has no mark to repeat from.
    play.wait(0.68);
    assert_eq!(play.names(), ["test.once", "once.wav"]);
    assert!(play.loudness()[0] > 0.0);
    play.wait(0.3);
    assert_eq!(play.names(), ["test.once", "once.wav", "buttons.snd9"]);
    assert_eq!(play.wait(1.0).loudness(), [0.0; 2]);
}

#[test]
fn a_fast_train_sounds_higher_and_its_volume_is_a_share_or_a_number_up_to_ten() {
    // Zeros of the wave that go up, in half a second.
    let pitch = |keys: Keys| {
        let mut play = play(&train(keys));
        play.wait(0.6);
        play.heard.clear();
        play.wait(0.3);
        let left = |n: usize| play.heard[n][0];
        let ups = (1..play.heard.len()).filter(|n| left(n - 1) <= 0.0 && left(*n) > 0.0);
        (ups.count() as f64, play.loudness()[0])
    };
    let own = [
        ("startsound", ""),
        ("movesoundminpitch", "50"),
        ("movesoundmaxpitch", "250"),
    ];
    // 500 units per second: half way between both.
    let (ups, loud) = pitch(&own);
    assert_near(ups, 0.3 * 441.0 * 1.5, 3.0);
    let with = |volume| [&own[..], &[("volume", volume)]].concat();
    for (volume, share) in [("10", 1.0), ("5", 0.5), ("0.5", 0.5), ("0", 0.0)] {
        assert_near(pitch(&with(volume)).1 / loud, share, 0.02);
    }
}

/// A gate that follows a wheel stops for a moment again and again.
#[test]
fn short_stops_are_not_heard() {
    let gate = entity(&[
        ("classname", "func_movelinear"),
        ("targetname", "gate"),
        ("model", "*1"),
        ("origin", "0 0 0"),
        ("movedir", "-90 0 0"),
        ("movedistance", "100"),
        ("speed", "1000"),
        ("startsound", "Test.Once"),
        ("stopsound", "Buttons.snd9"),
    ]);
    let moves = (1..=10).map(|n| {
        let connection = format!(
            "gate,SetPosition,{},{},-1",
            f64::from(n) / 10.0,
            f64::from(n) / 20.0
        );
        entity(&[("classname", "logic_auto"), ("OnMapSpawn", &connection)])
    });
    let mut play = play(&(gate + &moves.collect::<String>()));
    play.wait(1.5);
    assert_eq!(play.names(), ["test.once", "buttons.snd9"]);
}

#[test]
fn what_spins_gets_higher_while_it_gets_faster() {
    let rotor = entity(&[
        ("classname", "func_rotating"),
        ("model", "*1"),
        ("origin", "0 0 0"),
        ("maxspeed", "400"),
        // It takes two seconds to its full speed.
        ("fanfriction", "7"),
        ("message", "Test.Loop"),
        ("volume", "5"),
        // Turns from the start, slowly at first, and is not solid.
        ("spawnflags", "81"),
    ]);
    let mut play = play(&rotor);
    play.wait(4.0);
    let ups = |seconds: std::ops::Range<f64>| {
        let place = |second: f64| (second * 44_100.0) as usize;
        let part = &play.heard[place(seconds.start)..place(seconds.end)];
        part.windows(2)
            .filter(|w| w[0][0] <= 0.0 && w[1][0] > 0.0)
            .count() as f64
    };
    assert_near(ups(3.0..4.0), 441.0, 3.0);
    let early = ups(0.1..0.6) * 2.0;
    assert!(early > 100.0 && early < 300.0, "{early}");
}
