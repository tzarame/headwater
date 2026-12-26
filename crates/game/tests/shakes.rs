//! The ground shakes: `docs/behaviour/map-logic.md`, 3.15.

mod common;

use glam::DVec3;
use headwater_movement::Controls;

use common::{IDLE, Play};

type Pairs = &'static [(&'static str, &'static str)];

/// As on `d2_coast_11`: 2 units, 100 times a second, for 3 seconds, and `more`.
fn play(more: Pairs) -> Play {
    let shake: Pairs = &[
        ("classname", "env_shake"),
        ("targetname", "shake"),
        ("amplitude", "2"),
        ("frequency", "100"),
        ("duration", "3"),
        ("origin", "0 0 0"),
    ];
    let stronger: Pairs = &[
        ("classname", "logic_relay"),
        ("targetname", "stronger"),
        ("OnTrigger", "shake,Amplitude,10,0,-1"),
    ];
    let keys = |key: &str| more.iter().any(|(own, _)| *own == key);
    let shake = shake.iter().filter(|(key, _)| !keys(key)).chain(more);
    let shake: Vec<_> = shake.copied().collect();
    let mut play = Play::new([0.0; 3], Vec::new(), &[], &[&shake, stronger]);
    play.wait(0.5);
    play
}

/// The farthest that the eyes go in so many seconds, aside and up.
fn most(play: &mut Play, seconds: f64, controls: Controls) -> [f64; 2] {
    let mut most = [0.0_f64; 2];
    for _ in 0..(seconds * 100.0).round() as usize {
        play.step(controls, false);
        let own = play.game.shaken(1.0);
        most[0] = most[0].max(own.x.abs()).max(own.y.abs());
        most[1] = most[1].max(own.z.abs());
    }
    most
}

#[test]
fn the_eyes_leave_their_place_less_and_less_and_come_back() {
    // Far away, but it is felt on the whole map.
    let mut play = play(&[("spawnflags", "1"), ("radius", "1")]);
    let feet = play.player.feet();
    assert_eq!(most(&mut play, 0.5, IDLE), [0.0; 2]);
    play.game.signal("shake", "StartShake");
    let start = most(&mut play, 0.5, IDLE);
    assert!(start[0] > 1.0 && start[0] <= 2.0, "{start:?}");
    assert!(start[1] > 0.4 && start[1] <= 1.0, "{start:?}");
    most(&mut play, 1.0, IDLE);
    let middle = most(&mut play, 0.5, IDLE);
    assert!(middle[0] > 0.3 && middle[0] <= 1.0, "{middle:?}");
    most(&mut play, 1.0, IDLE);
    assert_eq!(most(&mut play, 0.5, IDLE), [0.0; 2]);
    assert_eq!(play.player.feet(), feet);

    // It ends at once, and a new strength counts for the one that goes on.
    play.game.signal("shake", "StartShake");
    most(&mut play, 0.3, IDLE);
    play.game.signal("shake", "StopShake");
    assert_eq!(most(&mut play, 0.01, IDLE), [0.0; 2]);
    play.game.signal("shake", "StartShake");
    most(&mut play, 0.1, IDLE);
    play.game.signal("stronger", "Trigger");
    let strong = most(&mut play, 0.5, IDLE);
    assert!(strong[0] > 4.0 && strong[0] <= 10.0, "{strong:?}");
}

#[test]
fn it_is_weaker_far_away_and_nobody_feels_it_in_the_air() {
    let jump = Controls { jump: true, ..IDLE };
    let mut far = play(&[("radius", "100")]);
    far.player
        .teleport(DVec3::new(50.0, 0.0, 0.05), DVec3::ZERO, &far.game.world);
    far.game.signal("shake", "StartShake");
    let half = most(&mut far, 0.5, IDLE);
    assert!(half[0] > 0.5 && half[0] <= 1.0, "{half:?}");
    far.step(jump, false);
    assert_eq!(most(&mut far, 0.2, IDLE), [0.0; 2]);
    most(&mut far, 0.6, IDLE);
    assert!(most(&mut far, 0.2, IDLE)[0] > 0.0);
    far.player
        .teleport(DVec3::new(120.0, 0.0, 0.05), DVec3::ZERO, &far.game.world);
    far.wait(0.1);
    assert_eq!(most(&mut far, 0.3, IDLE), [0.0; 2]);

    let mut air = play(&[("radius", "100"), ("spawnflags", "4")]);
    air.game.signal("shake", "StartShake");
    air.step(jump, false);
    assert!(!air.player.is_on_floor());
    assert!(most(&mut air, 0.2, IDLE)[0] > 0.5);
}

/// However strong it is, or nobody could trust the walls.
#[test]
fn the_eyes_stay_in_the_body() {
    let mut play = play(&[("spawnflags", "1"), ("amplitude", "500")]);
    play.game.signal("shake", "StartShake");
    let [aside, up] = most(&mut play, 0.8, IDLE);
    assert!(aside > 8.0 && aside <= 13.0, "{aside}");
    assert!(up > 3.0 && up <= 8.0, "{up}");
}
