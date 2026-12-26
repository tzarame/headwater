//! What the thread of the sound output may do, and what comes out there.
//! `docs/behaviour/sound.md`, sections 6.1 and 6.4.

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use common::{FULL, IDLE, Play, assert_near, entity, steady, walk};
use headwater_test_game::{WavFile, mp3};

/// Counts what this thread asks for and gives back.
struct Counting;

thread_local! {
    static CALLS: Cell<usize> = const { Cell::new(0) };
}

fn count() {
    // A thread that ends has none any more.
    let _ = CALLS.try_with(|calls| calls.set(calls.get() + 1));
}

// SAFETY: hands everything over to the allocator of the system.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, place: *mut u8, layout: Layout) {
        count();
        unsafe { System.dealloc(place, layout) }
    }

    unsafe fn realloc(&self, place: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count();
        unsafe { System.realloc(place, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Everywhere, with a pause before each start.
fn ambient(message: &str, start: f64, health: &str) -> String {
    let name = format!("{message}{start}");
    let connection = format!("{name},PlaySound,,{start},-1");
    entity(&[
        ("classname", "ambient_generic"),
        ("targetname", &name),
        ("message", message),
        ("health", health),
        ("spawnflags", "17"),
    ]) + &entity(&[("classname", "logic_auto"), ("OnMapSpawn", &connection)])
}

/// Packed sounds, sounds that end, endless ones, more than fit, and steps.
fn crowd() -> Play {
    let mut map = String::new();
    for n in 0..42 {
        let start = f64::from(n % 20) / 40.0;
        map += &ambient("loop.wav", start + f64::from(n) / 1e4, "1");
        map += &ambient("once.wav", start + f64::from(n) / 1e4, "2");
    }
    for n in 0..4 {
        map += &ambient("tone.mp3", f64::from(n) / 10.0, "10");
        map += &ambient("packed.wav", f64::from(n) / 7.0, "10");
    }
    let wave = |n: i16| (n % 50 - 25) * 300;
    let packed = WavFile {
        bits: 4,
        rate: 22_050,
        ..WavFile::new(2, (0..9000).map(wave).collect())
    };
    let extra = [
        ("sound/tone.mp3", mp3(20, 20)),
        ("sound/packed.wav", packed.encode()),
    ];
    Play::new([0.0; 3], &[], &[], &map, &extra)
}

#[test]
fn mixing_never_asks_for_memory_and_never_gives_any_back() {
    let mut play = crowd();
    let mut frames = vec![[0.0; 2]; 441];
    let mut most = [0; 2];
    for step in 0..110 {
        let controls = if step % 40 < 20 { walk(0.0) } else { IDLE };
        play.game.tick(&mut play.player, &controls, false);
        play.sounds.tick(&play.game, &play.player, 0.0);
        let before = CALLS.get();
        play.mixer.mix(&mut frames);
        assert_eq!(CALLS.get(), before, "step {step}");
        let counts = play.mixer.counts();
        most = [0, 1].map(|n| most[n].max(counts[n]));
    }
    // Sounds have ended meanwhile, and not all were heard.
    assert!(most[0] > 70, "{most:?}");
    assert!(play.mixer.counts()[0] < most[0]);
}

#[test]
fn no_more_than_the_limit_is_heard_and_the_loudest_are() {
    let mut map = ambient("Test.Everywhere", 0.0, "10");
    for n in 0..100 {
        map += &ambient("yard.wav", f64::from(n + 1) / 1e4, "0.01");
    }
    let extra = [("sound/yard.wav", steady(1.0, true))];
    let mut play = Play::new([0.0; 3], &[], &[], &map, &extra);
    play.wait(0.1);
    let [on, heard] = play.mixer.counts();
    assert_eq!(on, 101);
    assert_eq!(
        heard,
        if cfg!(target_arch = "aarch64") {
            32
        } else {
            64
        }
    );
    assert!(play.loudness()[0] > FULL * 0.9);
}

/// A sound that was not heard for some time comes back in the right place.
#[test]
fn sounds_go_on_while_they_are_not_heard() {
    // Half a second loud, half a second quiet.
    let samples = |n: i32| {
        let loud = if n < 22_050 { 16_384 } else { 2048 };
        (if n / 50 % 2 == 0 { loud } else { -loud }) as i16
    };
    let file = WavFile {
        smpl: Some(0),
        ..WavFile::new(1, (0..44_100).map(samples).collect())
    };
    let extra = [("sound/turns.wav", file.encode())];
    let map = entity(&[
        ("classname", "ambient_generic"),
        ("message", "turns.wav"),
        ("origin", "0 0 60"),
        ("radius", "300"),
    ]);
    let mut play = Play::new([0.0; 3], &[], &[], &map, &extra);
    assert_near(play.wait(0.2).loudness()[0] / FULL, 1.0, 0.01);
    assert_eq!(play.go([1000.0, 0.0, 0.0]).wait(3.5).loudness(), [0.0; 2]);
    assert_near(
        play.go([0.0; 3]).wait(0.1).loudness()[0] / FULL,
        0.125,
        0.01,
    );
    assert_near(play.wait(0.3).loudness()[0] / FULL, 1.0, 0.01);
}

#[test]
fn a_loud_crowd_gets_quieter_instead_of_clipping() {
    let many = |count: u32| {
        let sounds = (0..count).map(|n| ambient("loop.wav", f64::from(n) / 1e4, "10"));
        let mut play = Play::new([0.0; 3], &[], &[], &sounds.collect::<String>(), &[]);
        play.wait(0.3);
        play
    };
    let play = many(20);
    let samples = play.heard.as_flattened();
    assert!(samples.iter().all(|sample| sample.abs() <= 1.0));
    // As loud as it may be, and nothing is bent any more: all peaks are alike.
    assert_near(play.loudness()[0], 0.9, 0.01);
    // A few sounds are left as they are.
    assert_near(many(2).loudness()[0], 2.0 * FULL, 0.01);
}

#[test]
fn nothing_clicks_when_the_player_turns_or_a_sound_stops() {
    // A slow wave: between two samples it changes by 0.0036 of its height at most.
    let wave = |n: i32| (f64::from(n) / 1764.0 * std::f64::consts::TAU).sin() * 32_000.0;
    let file = WavFile {
        smpl: Some(0),
        ..WavFile::new(1, (0..44_100).map(|n| wave(n) as i16).collect())
    };
    let map = entity(&[
        ("classname", "ambient_generic"),
        ("targetname", "hum"),
        ("message", "slow.wav"),
        ("origin", "0 200 60"),
    ]) + &entity(&[
        ("classname", "logic_auto"),
        ("OnMapSpawn", "hum,StopSound,,1.507,-1"),
    ]);
    let extra = [("sound/slow.wav", file.encode())];
    let mut play = Play::new([0.0; 3], &[], &[], &map, &extra);
    for step in 0..150 {
        play.step(
            common::look(if step % 20 < 10 { 0.0 } else { 180.0 }),
            false,
        );
    }
    play.wait(0.5);
    let jumps = play.heard.windows(2).map(|w| (w[1][0] - w[0][0]).abs());
    let largest = jumps.fold(0.0, f32::max);
    assert!(largest > 0.0 && largest < 0.01, "{largest}");
    assert_eq!(play.loudness(), [0.0; 2]);
}

#[test]
fn the_same_steps_give_the_same_sound_however_it_is_taken() {
    let run = |sizes: &[usize]| {
        let mut play = crowd();
        let mut heard = Vec::new();
        for _ in 0..25 {
            play.game.tick(&mut play.player, &walk(20.0), false);
            play.sounds.tick(&play.game, &play.player, 20.0);
            // As much as a step lasts, in one or in many parts.
            let mut frames = vec![[0.0; 2]; 441];
            let mut rest = &mut frames[..];
            for size in sizes.iter().cycle() {
                let (part, later) = rest.split_at_mut((*size).min(rest.len()));
                play.mixer.mix(part);
                rest = later;
                if rest.is_empty() {
                    break;
                }
            }
            heard.extend(frames);
        }
        heard
    };
    let whole = run(&[441]);
    assert!(whole.iter().any(|frame| frame[0] != 0.0));
    assert!(run(&[441]) == whole);
    assert!(run(&[1, 7, 300, 64]) == whole);
}

/// Nobody takes the sound: the game must neither wait nor collect commands without an end.
#[test]
fn a_dead_output_does_not_hold_the_game() {
    let map = entity(&[
        ("classname", "ambient_generic"),
        ("message", "Test.Loop"),
        ("origin", "0 200 60"),
    ]);
    let mut play = Play::new([0.0; 3], &[], &[], &map.repeat(50), &[]);
    play.step(IDLE, false);
    assert_eq!(play.sounds.count(), 50);
    // All of them change with every step.
    for step in 0..500 {
        let yaw = (step % 90) as f32;
        play.sounds.tick(&play.game, &play.player, yaw);
    }
    assert_eq!(play.sounds.count(), 0);
    drop(play.mixer);
    play.sounds.tick(&play.game, &play.player, 0.0);
}
