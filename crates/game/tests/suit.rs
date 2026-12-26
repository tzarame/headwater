//! The flashlight and the glasses of the suit: `docs/behaviour/flashlight-zoom.md`.

mod common;

use glam::{DVec3, Vec3};
use headwater_game::{Event, Lamp, PLAYER};
use headwater_movement::Controls;
use headwater_world::placement::{View, rotation};

use common::{Boxes, IDLE, Play, assert_near, walk};

const ON: &str = "HL2Player.FlashLightOn";
const OFF: &str = "HL2Player.FlashLightOff";
const DENIED: &str = "HL2Player.UseDeny";

/// The player with a suit stands at 0 0 0.
fn play(walls: Boxes) -> Play {
    let mut play = Play::new([0.0; 3], walls, &[], &[]);
    play.game.kit.has_suit = true;
    play
}

/// Seconds without a key. Returns the sounds of the player.
fn wait(play: &mut Play, seconds: f64) -> Vec<String> {
    let mut heard = Vec::new();
    for _ in 0..(seconds * 100.0).round() as usize {
        play.step(IDLE, false);
        heard.extend(play.game.events().iter().filter_map(|event| match event {
            (PLAYER, Event::Plays(sound)) => Some(sound.clone()),
            _ => None,
        }));
    }
    heard
}

fn press(play: &mut Play) -> Vec<String> {
    play.game.wants.light = true;
    wait(play, 0.01)
}

fn view(play: &Play, angles: [f32; 3]) -> View {
    View {
        position: play.player.eyes().as_vec3(),
        angles,
    }
}

#[test]
fn the_flashlight_needs_the_suit_and_goes_out_by_itself() {
    let mut play = play(Vec::new());
    play.game.kit.has_suit = false;
    assert!(press(&mut play).is_empty() && !play.game.has_light());
    play.game.kit.has_suit = true;
    assert_eq!(press(&mut play), [ON]);
    assert_eq!(press(&mut play), [OFF]);
    assert!(play.game.beam(&view(&play, [0.0; 3]), 1.0).is_none());
    wait(&mut play, 1.0);
    assert_eq!(play.game.air(), 1.0);

    // Whoever loses the suit has no light either.
    press(&mut play);
    play.game.kit.has_suit = false;
    assert_eq!(wait(&mut play, 0.05), [OFF]);
    play.game.kit.has_suit = true;

    // The whole energy of the suit lasts for half a minute, and it comes back within ten seconds.
    assert_eq!(press(&mut play), [ON]);
    assert!(wait(&mut play, 15.0).is_empty());
    assert_near(play.game.air(), 0.5, 0.01);
    assert!(wait(&mut play, 14.8).is_empty() && play.game.has_light());
    assert_eq!(wait(&mut play, 0.4), [OFF]);
    // Less than a tenth is not enough to light it up again.
    wait(&mut play, 0.5);
    assert_eq!(press(&mut play), [DENIED]);
    assert!(!play.game.has_light());
    wait(&mut play, 0.5);
    assert_eq!(press(&mut play), [ON]);
    press(&mut play);
    wait(&mut play, 5.0);
    assert_near(play.game.air(), 0.6, 0.03);
}

#[test]
fn the_flashlight_goes_out_with_its_owner_and_where_the_map_forbids_it() {
    let mut play = play(Vec::new());
    press(&mut play);
    play.game.signal("!player", "DisableFlashlight");
    assert_eq!(wait(&mut play, 0.02), [OFF]);
    assert!(press(&mut play).is_empty());
    play.game.signal("!player", "EnableFlashlight");
    wait(&mut play, 0.02);
    assert_eq!(play.game.kit.lamp, Lamp::Off);
    assert_eq!(press(&mut play), [ON]);
    play.game.kit.health = 0.5;
    let blow = headwater_game::Blow {
        amount: 10.0,
        kind: 0,
        from: None,
        at: None,
        by: PLAYER,
    };
    play.game.hurt(PLAYER, blow);
    assert!(play.game.is_dead() && !play.game.has_light());
    press(&mut play);
    assert!(!play.game.has_light());
}

#[test]
fn the_beam_comes_from_beside_the_eyes_and_crosses_the_look() {
    // A wall to the right of the second place, 3 units from the eyes.
    let wall = [[-100.0, 400.0, 0.0], [100.0, 480.0, 200.0]];
    let mut play = play(vec![wall]);
    press(&mut play);
    let angles = [10.0, 30.0, 0.0];
    let seen = view(&play, angles);
    let beam = play.game.beam(&seen, 1.0).unwrap().from;
    let turn = rotation(angles);
    let beside = turn.transpose() * (beam.position - seen.position);
    assert!(
        beside.distance(Vec3::new(0.0, -6.0, -8.0)) < 0.01,
        "{beside}"
    );
    let crossing = seen.position + turn * Vec3::X * 256.0;
    let way = (crossing - beam.position).normalize();
    assert!((rotation(beam.angles) * Vec3::X).dot(way) > 0.99999);

    // In the wall there is no room for it.
    let world = &play.game.world;
    let there = DVec3::new(0.0, 383.0, 0.05);
    play.player.teleport(there, DVec3::ZERO, world);
    let mut seen = view(&play, [0.0, 180.0, 0.0]);
    seen.position.y = 396.0;
    let beam = play.game.beam(&seen, 1.0).unwrap().from;
    assert_eq!(beam.position, seen.position);
}

#[test]
fn the_glasses_come_slowly_and_leave_no_time_to_run() {
    let mut play = play(Vec::new());
    let run = Controls {
        is_fast: true,
        ..walk(0.0)
    };
    play.run(run, 1.0);
    let fast = play.player.velocity().length();
    let mut zooms = Vec::new();
    for _ in 0..100 {
        play.game.wants.zooms = true;
        play.step(run, false);
        play.game.wants.zooms = false;
        zooms.push(f64::from(play.game.zoom(1.0).share));
    }
    assert!(zooms.windows(2).all(|pair| pair[0] <= pair[1]));
    assert_near(zooms[11], 0.47, 0.03);
    assert_eq!(zooms[25], 1.0);
    let slow = play.player.velocity().length();
    assert!(slow > 50.0 && slow < fast * 0.8, "{slow} {fast}");
    wait(&mut play, 0.3);
    assert!(play.game.zoom(1.0).share == 0.0 && !play.game.is_zooming());
    // Nobody has them without the suit.
    play.game.kit.has_suit = false;
    play.game.wants.zooms = true;
    play.step(IDLE, false);
    assert!(!play.game.is_zooming());
}
