//! What the map wants of the program: `docs/behaviour/menu-saves.md`, sections 3.1 to 3.3.

mod common;

use headwater_game::{Ask, Event, Hindrance};

use glam::DVec3;

use common::{IDLE, Play, assert_near, walk};

type Pairs<'a> = &'a [(&'a str, &'a str)];

/// A place on the way of whoever walks along x.
const GATE: [[f64; 3]; 2] = [[100.0, -50.0, 0.0], [140.0, 50.0, 100.0]];

fn play(entities: &[Pairs]) -> Play {
    Play::new([0.0; 3], Vec::new(), &[vec![GATE]], entities)
}

/// All that the map asks for within some time.
fn asked(play: &mut Play, yaw: f32, seconds: f64) -> Vec<Ask> {
    let steps = (seconds * 100.0) as usize;
    let mut all = Vec::new();
    for _ in 0..steps {
        play.step(walk(yaw), false);
        all.extend(play.game.asks.take());
    }
    all
}

#[test]
fn a_trigger_asks_once_for_a_save() {
    let save = &[("classname", "trigger_autosave"), ("model", "*1")];
    let mut own = play(&[save]);
    assert_eq!(asked(&mut own, 0.0, 2.0), [Ask { danger: None }]);
    // There and back again.
    assert_eq!(asked(&mut own, 180.0, 3.0), []);

    let timed = &[
        ("classname", "trigger_autosave"),
        ("model", "*1"),
        ("DangerousTimer", "6"),
        ("MinimumHitPoints", "20"),
        ("MinHitPointsToCommit", "7"),
    ];
    let mut own = play(&[timed]);
    own.game.kit.health = 19.0;
    assert_eq!(asked(&mut own, 0.0, 2.0), []);
    own.game.kit.health = 20.0;
    let danger = Some([6.0, 7.0]);
    assert_eq!(asked(&mut own, 180.0, 3.0), [Ask { danger }]);
}

#[test]
fn a_signal_asks_for_a_save() {
    let save = &[("classname", "logic_autosave"), ("targetname", "save")];
    let auto = &[
        ("classname", "logic_auto"),
        ("OnMapSpawn", "save,Save,,1,-1"),
        ("OnMapSpawn", "save,SaveDangerous,4,2,-1"),
        // Of these two the one without conditions counts, whichever comes first.
        ("OnMapSpawn", "save,SaveDangerous,4,3,-1"),
        ("OnMapSpawn", "save,Save,,3,-1"),
        ("OnMapSpawn", "save,SaveDangerous,4,3,-1"),
    ];
    let mut own = play(&[save, auto]);
    let danger = Some([4.0, 0.0]);
    let expected = [None, danger, None].map(|danger| Ask { danger });
    assert_eq!(asked(&mut own, 90.0, 4.0), expected);
    assert!(own.notes_with("does nothing yet").is_empty());
}

/// Father Grigori has died: it gets dark, the player can only look on, and then the last save comes.
#[test]
fn a_game_can_be_lost_by_a_signal() {
    let reload = &[
        ("classname", "player_loadsaved"),
        ("targetname", "lost"),
        ("duration", "2"),
        ("holdtime", "30"),
        ("loadtime", "3"),
        ("renderamt", "255"),
        ("rendercolor", "0 0 0"),
    ];
    let auto = &[
        ("classname", "logic_auto"),
        ("OnMapSpawn", "lost,Reload,,1,-1"),
        // Nobody can lose twice.
        ("OnMapSpawn", "lost,Reload,,3,-1"),
    ];
    let mut own = play(&[reload, auto]);
    own.run(walk(90.0), 0.9);
    assert!(own.game.darkness().is_none() && own.game.save(&own.player).is_ok());
    own.run(walk(90.0), 1.1);
    let [_, _, _, half] = own.game.darkness().unwrap();
    assert_near(half, 0.5, 0.02);
    let there = own.player.feet();
    own.run(walk(90.0), 1.5);
    assert!(own.player.feet().distance(there) < 1.0);
    assert_eq!(own.game.darkness(), Some([0.0, 0.0, 0.0, 1.0]));
    assert_eq!(own.game.hindrance(&own.player), Some(Hindrance::End));
    assert!(own.game.save(&own.player).is_err() && !own.game.is_lost());
    own.wait(0.6);
    assert!(own.game.is_lost());
}

#[test]
fn some_moments_are_not_right_for_a_save() {
    let hurt = |damage: &'static str| {
        [
            ("classname", "trigger_hurt"),
            ("model", "*1"),
            ("spawnflags", "1"),
            ("damage", damage),
        ]
    };
    // It takes 5 every half a second, and 55 within five seconds. Whoever has more gets through.
    for (health, expected) in [(100.0, None), (50.0, Some(Hindrance::End))] {
        let mut own = play(&[&hurt("10")]);
        own.game.kit.health = health;
        assert_eq!(own.game.hindrance(&own.player), None);
        while own.player.feet().x < 100.0 {
            own.step(walk(0.0), false);
        }
        assert_eq!(own.game.hindrance(&own.player), expected, "{health}");
    }

    // A long way down.
    let mut own = play(&[]);
    let high = DVec3::Z * 900.0;
    own.player.teleport(high, DVec3::ZERO, &own.game.world);
    own.run(IDLE, 0.3);
    assert_eq!(own.game.hindrance(&own.player), None);
    own.run(IDLE, 0.8);
    assert_eq!(
        own.game.hindrance(&own.player),
        Some(Hindrance::Passes(5.0))
    );
}

#[test]
fn a_signal_changes_how_much_health_a_save_wants() {
    let entities: [&[(&str, &str)]; 2] = [
        &[
            ("classname", "logic_autosave"),
            ("targetname", "save"),
            ("MinimumHitPoints", "5"),
        ],
        &[
            ("classname", "logic_auto"),
            ("OnMapSpawn", "save,Save,,0.1,-1"),
            ("OnMapSpawn", "save,SetMinHitpointsThreshold,20,0.2,-1"),
            ("OnMapSpawn", "save,Save,,0.3,-1"),
        ],
    ];
    let mut play = play(&entities);
    play.game.kit.health = 10.0;
    assert_eq!(asked(&mut play, 0.0, 0.25).len(), 1);
    assert!(asked(&mut play, 0.0, 0.75).is_empty());
}

/// `env_hudhint`: `docs/behaviour/hud.md`.
#[test]
fn a_map_tells_which_key_does_something() {
    let hint = &[
        ("classname", "env_hudhint"),
        ("targetname", "hint"),
        ("message", "Valve_Hint_Jump"),
    ];
    let signal = &[
        ("classname", "logic_auto"),
        ("OnMapSpawn", "hint,ShowHudHint,,0.5,-1"),
    ];
    let mut own = play(&[hint, signal]);
    let mut told = Vec::new();
    for step in 0..100 {
        own.step(IDLE, false);
        let events = own.game.events().iter();
        told.extend(events.filter_map(|(_, event)| match event {
            Event::Hinted(name) => Some((name.clone(), step)),
            _ => None,
        }));
    }
    assert_eq!(told, [("valve_hint_jump".to_owned(), 49)]);
}
