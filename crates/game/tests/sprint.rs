//! Running takes the energy of the suit. `docs/behaviour/hud.md`, section 3.

mod common;

use headwater_game::Event;
use headwater_movement::{Controls, PLACEHOLDERS};

use common::{IDLE, Play, assert_near, floor, walk};

const STARTS: &str = "HL2Player.SprintStart";
const DENIED: &str = "HL2Player.SprintNoPower";

fn play(has_suit: bool) -> Play {
    // Room for ten seconds.
    let long = vec![[[1000.0, -100.0, -16.0], [6000.0, 100.0, 0.0]], floor()];
    let mut play = Play::new([-1900.0, 0.0, 0.0], long, &[], &[]);
    play.game.kit.has_suit = has_suit;
    play.wait(0.1);
    play
}

fn fast(controls: Controls) -> Controls {
    Controls {
        is_fast: true,
        ..controls
    }
}

/// Does this for so long. Returns what was heard, with the seconds.
fn run(play: &mut Play, controls: Controls, seconds: f64) -> Vec<(&'static str, f64)> {
    let mut heard = Vec::new();
    for step in 0..(seconds * 100.0).round() as u32 {
        play.step(controls, false);
        for (_, event) in play.game.events() {
            let Event::Plays(sound) = event else {
                continue;
            };
            let known = [STARTS, DENIED].into_iter().find(|own| own == sound);
            heard.extend(known.map(|own| (own, f64::from(step) * 0.01)));
        }
    }
    heard
}

fn speed(play: &Play) -> f64 {
    play.player.velocity().truncate().length()
}

#[test]
fn nobody_runs_without_a_suit() {
    let mut play = play(false);
    assert_eq!(run(&mut play, fast(walk(0.0)), 1.0), []);
    assert_near(speed(&play), PLACEHOLDERS.walk_speed, 1.0);
    assert_eq!(play.game.air(), 1.0);
}

#[test]
fn the_energy_lasts_for_ten_seconds_and_comes_back_as_slowly() {
    let mut play = play(true);
    assert_eq!(run(&mut play, fast(walk(0.0)), 9.9), [(STARTS, 0.0)]);
    assert_near(speed(&play), PLACEHOLDERS.run_speed, 1.0);
    assert!(play.game.is_running());
    // It is over, however long the key is held.
    let heard = run(&mut play, fast(walk(0.0)), 0.9);
    let [(DENIED, time)] = heard[..] else {
        panic!("{heard:?}");
    };
    assert_near(time, 0.1, 0.02);
    assert_near(speed(&play), PLACEHOLDERS.walk_speed, 5.0);
    assert!(!play.game.is_running());
    // Pressed again too early.
    play.step(walk(0.0), false);
    assert_eq!(run(&mut play, fast(walk(0.0)), 0.1), [(DENIED, 0.0)]);
    run(&mut play, walk(180.0), 0.2);
    assert_eq!(run(&mut play, fast(walk(180.0)), 0.3), [(STARTS, 0.0)]);
    let left = play.game.air();
    run(&mut play, walk(180.0), 1.0);
    assert_near(play.game.air() - left, 0.1, 0.002);
    // From where the player stands to the other end there is room enough.
    assert!(play.player.is_on_floor());
}

#[test]
fn only_whoever_really_runs_takes_energy() {
    for idle in [
        fast(IDLE),
        walk(0.0),
        Controls {
            crouch: true,
            ..fast(walk(0.0))
        },
    ] {
        let mut play = play(true);
        run(&mut play, idle, 0.5);
        assert_eq!(play.game.air(), 1.0);
    }
    // Shift can be held before the player goes.
    let mut play = play(true);
    assert_eq!(run(&mut play, fast(IDLE), 0.5), []);
    assert_eq!(run(&mut play, fast(walk(0.0)), 0.5), [(STARTS, 0.0)]);
    assert_near(play.game.air(), 0.95, 0.002);
}

#[test]
fn a_jump_while_running_is_not_free() {
    let mut play = play(true);
    run(&mut play, fast(walk(0.0)), 1.0);
    let jump = Controls {
        jump: true,
        ..fast(walk(0.0))
    };
    run(&mut play, jump, 0.02);
    assert!(!play.player.is_on_floor());
    let before = play.game.air();
    // Not even if the key is let go.
    run(&mut play, walk(0.0), 0.3);
    assert!(!play.player.is_on_floor());
    assert_near(before - play.game.air(), 0.03, 0.002);
    // Whoever only walks jumps for nothing.
    run(&mut play, walk(0.0), 3.0);
    let jump = Controls {
        jump: true,
        ..walk(0.0)
    };
    run(&mut play, jump, 0.5);
    assert_eq!(play.game.air(), 1.0);
}

#[test]
fn the_flashlight_takes_its_share_besides() {
    let mut play = play(true);
    play.game.wants.light = true;
    run(&mut play, IDLE, 0.01);
    run(&mut play, fast(walk(0.0)), 3.0);
    // A tenth and a thirtieth in each second.
    assert_near(play.game.air(), 0.6, 0.005);
    // Both are over at the same time.
    run(&mut play, fast(walk(0.0)), 4.7);
    assert!(!play.game.has_light() && !play.game.is_running());
}
