//! The sounds of a boat that go on: `docs/behaviour/vehicles.md`, section 8.

mod common;

use common::{IDLE, Play, SCRIPT, entity, look};
use headwater_movement::Controls;
use headwater_test_game::CRATE;

const LOOPS: [&str; 4] = [
    "airboat_engine_idle",
    "airboat_engine_fullthrottle",
    "airboat_fan_idle",
    "airboat_fan_fullthrottle",
];

/// On land, with a boat that looks like a crate. All its sounds are in one channel, which would end the others
/// if they were those of one thing.
fn play() -> Play {
    let boat = entity(&[
        ("classname", "prop_vehicle_airboat"),
        ("model", CRATE),
        ("origin", "50 0 0"),
    ]);
    let entries = LOOPS.map(|name| {
        format!("\"{name}\" {{ \"wave\" \"loop.wav\" \"soundlevel\" \"SNDLVL_70dB\" \"channel\" \"CHAN_BODY\" }}\n")
    });
    let script = SCRIPT.to_owned() + &entries.concat();
    let extra = [("scripts/sounds.txt", script.into_bytes())];
    Play::new([0.0; 3], &[], &[], &boat, &extra)
}

#[test]
fn an_engine_goes_over_from_idle_to_full_throttle() {
    let mut play = play();
    assert!(play.wait(1.0).names().is_empty());
    let down = Controls {
        look: [50.0, 0.0],
        ..IDLE
    };
    play.step(down, true);
    play.wait(3.0);
    assert!(play.game.ridden().is_some());
    assert_eq!(play.names(), ["airboat_fan_idle"]);
    play.wait(3.0);
    assert_eq!(play.names(), ["airboat_fan_idle", "airboat_engine_idle"]);
    let gas = Controls {
        walk: [1.0, 0.0],
        ..look(0.0)
    };
    play.run(gas, 1.0);
    assert_eq!(play.names().len(), 4, "{:?}", play.names());
    // None ends another one or begins anew.
    play.wait(1.0).run(gas, 1.0);
    assert_eq!((play.names().len(), play.mixer.counts()[0]), (4, 4));
    play.press(0.0).wait(2.0);
    assert!(play.game.ridden().is_none());
    assert_eq!((play.names().len(), play.mixer.counts()[0]), (4, 0));
}
