//! What the way through `d1_town_01` needs: `docs/behaviour/way-eli-town.md`, section 4, and
//! `docs/behaviour/way-ravenholm.md`, section 4.

mod common;
#[path = "common/fights.rs"]
mod fights;

use headwater_movement::{Controls, PLACEHOLDERS};

use common::{Boxes, IDLE, Play, assert_near, look, walk};
use fights::*;

/// In the order of the models: what slides on the rail, the car on the floor below it, and the switch.
fn models() -> Vec<(Boxes, f64)> {
    vec![
        (vec![[[90.0, -10.0, 300.0], [110.0, 10.0, 320.0]]], 800.0),
        (vec![[[60.0, -40.0, 2.0], [140.0, 40.0, 40.0]]], 2000.0),
        (vec![[[-40.0, -4.0, 50.0], [-36.0, 4.0, 70.0]]], 0.0),
    ]
}

/// The signals are those of the first car in `d1_town_01`.
fn trap(more: &[Pairs]) -> Vec<Pairs> {
    let mut all = vec![
        vec![
            ("classname", "func_physbox"),
            ("model", "*1"),
            ("targetname", "ballast"),
            ("spawnflags", "16384"),
        ],
        vec![
            ("classname", "func_physbox"),
            ("model", "*2"),
            ("targetname", "car"),
        ],
        vec![
            ("classname", "func_rot_button"),
            ("model", "*3"),
            ("targetname", "switch"),
            ("spawnflags", "1154"),
            ("distance", "10"),
            ("speed", "25"),
            ("wait", "4"),
            ("OnPressed", "up,Trigger,,0,-1"),
            ("OnPressed", "down,Trigger,,0,-1"),
        ],
        vec![
            ("classname", "phys_slideconstraint"),
            ("targetname", "rail"),
            ("origin", "100 0 310"),
            ("slideaxis", "100 0 453"),
            ("attach2", "ballast"),
            ("spawnflags", "1"),
        ],
        vec![
            ("classname", "phys_lengthconstraint"),
            ("origin", "100 0 300"),
            ("attachpoint", "100 0 40"),
            ("attach1", "ballast"),
            ("attach2", "car"),
            ("spawnflags", "1"),
        ],
        vec![
            ("classname", "logic_relay"),
            ("targetname", "up"),
            ("OnTrigger", "rail,SetVelocity,10,0,-1"),
            ("OnTrigger", "up,Disable,,0,-1"),
            ("OnTrigger", "down,Enable,,0,-1"),
        ],
        vec![
            ("classname", "logic_relay"),
            ("targetname", "down"),
            ("StartDisabled", "1"),
            ("OnTrigger", "rail,SetVelocity,0,0,-1"),
            ("OnTrigger", "down,Disable,,0,-1"),
            ("OnTrigger", "up,Enable,,0,-1"),
            ("OnTrigger", "up,Trigger,,2,-1"),
        ],
    ];
    all.extend_from_slice(more);
    all
}

fn height(play: &Play) -> f64 {
    play.shift(2).z
}

/// The switch pulls the car up at first. After that it lets it fall, and it comes up again by itself.
#[test]
fn a_switch_drops_a_car_and_pulls_it_up_again() {
    let mut play = weighed([-70.0, 0.0, 0.0], Vec::new(), &models(), &trap(&[]));
    play.wait(1.0);
    assert_near(height(&play), 0.0, 3.0);
    let lowest = height(&play);
    play.press(0.0, 0.0).wait(2.0);
    assert_near(height(&play) - lowest, 80.0, 2.0);
    play.wait(2.5);
    assert_near(height(&play) - lowest, 160.0, 1e-6);
    // The switch comes back after four seconds and can be pressed again.
    play.wait(0.5);
    assert_near(play.yaw(3), 0.0, 1e-6);
    play.press(0.0, 0.0).wait(0.5);
    let on_the_way = height(&play) - lowest;
    assert!((60.0..120.0).contains(&on_the_way), "{on_the_way}");
    play.wait(0.5);
    assert_near(height(&play) - lowest, 0.0, 1e-6);
    play.wait(0.9);
    assert_near(height(&play) - lowest, 0.0, 1e-6);
    play.wait(5.0);
    assert_near(height(&play) - lowest, 160.0, 1e-6);
}

/// Whoever stands on it goes up with it, and down again.
#[test]
fn a_car_is_a_lift() {
    let mut play = weighed([100.0, 0.0, 45.0], Vec::new(), &models(), &trap(&[]));
    play.wait(1.0);
    let feet = play.player.feet();
    play.game.signal("up", "Trigger");
    play.wait(5.0);
    assert_near(play.player.feet().z - feet.z, 160.0, 0.5);
    assert!(play.player.is_on_floor());
    play.game.signal("down", "Trigger");
    play.wait(1.0);
    assert_near(play.player.feet().z, feet.z, 0.5);
    assert_near(play.game.kit.health, 100.0, 1e-6);
}

/// It kills whoever it falls on, the player too, and nobody else.
#[test]
fn nobody_stands_a_car_that_falls_on_them() {
    let maker = |origin: &'static str| {
        let keys = [
            ("targetname", "makers"),
            ("NPCType", "npc_zombie"),
            ("StartDisabled", "1"),
            ("MaxNPCCount", "1"),
        ];
        thing("npc_maker", origin, &keys)
    };
    // The middle of a zombie is as far from the car as half its width and some more.
    let makers = ["75 -20 1", "100 20 1", "125 -20 1", "100 70 1"].map(maker);
    let start = || weighed([100.0, -200.0, 0.0], Vec::new(), &models(), &trap(&makers));
    let mut play = start();
    play.game.signal("up", "Trigger");
    play.wait(5.0);
    play.game.signal("makers", "Spawn");
    play.wait(0.1);
    // Which of them live, by their place.
    let there =
        |play: &Play| -> Vec<f64> { play.game.enemies().map(|(.., feet, _)| feet.y).collect() };
    assert_eq!(there(&play), [-20.0, 20.0, -20.0, 70.0]);
    play.game.signal("down", "Trigger");
    for _ in 0..100 {
        play.wait(0.01);
        // Not even for a moment does one of them get away.
        assert!(play.game.find("npc_headcrab").is_empty());
    }
    assert_eq!(there(&play), [70.0]);

    let mut play = start();
    play.game.signal("up", "Trigger");
    play.wait(5.0);
    while play.player.feet().y < -10.0 {
        play.step(walk(90.0), false);
    }
    play.game.signal("down", "Trigger");
    let log = watch(&mut play, IDLE, 1.0);
    let harm: Vec<_> = blows(&log).into_iter().map(|(_, amount)| amount).collect();
    assert_eq!(harm, [500.0]);
    assert!(play.game.is_dead());
}

fn trigger(class: &'static str, more: &Pairs) -> Pairs {
    [
        &[("classname", class), ("model", "*1"), ("spawnflags", "1")][..],
        more,
    ]
    .concat()
}

/// It throws back whoever it hurts, and does nothing more once the lever is pulled.
#[test]
fn an_electric_fence_throws_the_player_back() {
    let fence: Boxes = vec![[[100.0, -100.0, 0.0], [140.0, 100.0, 100.0]]];
    let mut hurts = trigger(
        "trigger_hurt",
        &vec![
            ("targetname", "hurts"),
            ("damage", "20"),
            ("damagetype", "256"),
            ("OnHurtPlayer", "pushes,Enable,,0,-1"),
            ("OnHurtPlayer", "pushes,Disable,,0.2,-1"),
        ],
    );
    let mut pushes = trigger(
        "trigger_push",
        &vec![
            ("targetname", "pushes"),
            ("speed", "500"),
            ("pushdir", "0 180 0"),
            ("StartDisabled", "1"),
        ],
    );
    pushes[1].1 = "*2";
    hurts.push(("origin", "0 0 0"));
    // The push does not reach farther than the harm, so the player leaves it after a few steps.
    let mut play = play(
        [0.0; 3],
        Vec::new(),
        &[fence.clone(), fence],
        &[hurts, pushes],
    );
    let mut farthest = 0.0_f64;
    while play.game.kit.health == 100.0 {
        play.step(walk(0.0), false);
        farthest = farthest.max(play.player.feet().x);
    }
    play.wait(1.0);
    let back = farthest - play.player.feet().x;
    assert!((35.0..60.0).contains(&back), "{back}");
    play.game.signal("hurts", "Kill");
    let health = play.game.kit.health;
    play.run(walk(0.0), 2.0);
    assert!(play.player.feet().x > 140.0);
    assert_eq!(play.game.kit.health, health);
}

/// 100 is less than the pace of walking: one gets on against it, but slowly, and never into a wall.
#[test]
fn a_push_on_land_is_added_to_the_pace() {
    let zone: Boxes = vec![[[-2000.0, -100.0, 0.0], [2000.0, 100.0, 100.0]]];
    let wall: Boxes = vec![[[-400.0, -100.0, 0.0], [-390.0, 100.0, 100.0]]];
    let keys = vec![("speed", "100"), ("pushdir", "0 180 0")];
    let far = |push: &Pairs, controls| {
        let own = [trigger("trigger_push", push)];
        let mut play = play([0.0; 3], wall.clone(), std::slice::from_ref(&zone), &own);
        play.run(controls, 2.0);
        play.player.feet().x
    };
    let off = [&keys[..], &[("StartDisabled", "1")]].concat();
    assert_near(far(&keys, IDLE), -200.0, 3.0);
    assert_near(far(&off, walk(0.0)) - far(&keys, walk(0.0)), 200.0, 3.0);
    let at_the_wall = far(&keys, walk(180.0));
    assert_near(at_the_wall, -390.0 + PLACEHOLDERS.width / 2.0, 0.2);
}

/// Whoever leaves a push slides on as far as friction lets everybody, in the air no farther.
#[test]
fn a_push_ends_soon_after_its_place() {
    let zone: Boxes = vec![[[-100.0, -100.0, 0.0], [100.0, 100.0, 400.0]]];
    let after = |feet: [f64; 3]| {
        let own = [trigger("trigger_push", &vec![("speed", "500")])];
        let mut play = play(feet, Vec::new(), std::slice::from_ref(&zone), &own);
        while play.player.feet().x < 100.0 + PLACEHOLDERS.width / 2.0 {
            play.step(IDLE, false);
        }
        let left = play.player.feet().x;
        play.wait(1.0);
        play.player.feet().x - left
    };
    // A tenth of a second is what friction needs for two thirds of a speed.
    assert_near(after([0.0; 3]), 50.0, 6.0);
    assert_near(after([0.0, 0.0, 300.0]), 50.0, 6.0);
}

/// Below a blade nobody gets up who has crept there, and in the window everybody crouches.
#[test]
fn some_places_keep_the_player_low() {
    let zone: Boxes = vec![[[100.0, -100.0, 0.0], [300.0, 100.0, 100.0]]];
    let start = |flags| {
        let mut own = trigger("trigger_playermovement", &Vec::new());
        own[2].1 = flags;
        play(
            [200.0, 0.0, 0.0],
            Vec::new(),
            std::slice::from_ref(&zone),
            &[own],
        )
    };
    let crouch = Controls {
        crouch: true,
        ..IDLE
    };
    let mut play = start("129");
    play.wait(1.0);
    assert!(!play.player.is_crouched());
    play.run(crouch, 1.0).wait(1.0);
    assert!(play.player.is_crouched());
    play.run(walk(0.0), 3.0).wait(1.0);
    assert!(play.player.feet().x > 320.0 && !play.player.is_crouched());

    let mut play = start("2177");
    play.wait(1.0);
    assert!(play.player.is_crouched());
}

/// The lever breaks off its box: what a signal names becomes a thing that falls, with what it held.
#[test]
fn a_lever_breaks_off_and_falls() {
    let lever = |model, name| {
        vec![
            ("classname", "func_brush"),
            ("model", model),
            ("targetname", name),
        ]
    };
    let mut entities = [
        lever("*1", "box"),
        lever("*2", "lever"),
        lever("*3", "knob"),
    ];
    entities[1].push(("parentname", "box"));
    entities[2].push(("parentname", "lever"));
    let mut entities = entities.to_vec();
    entities.push(vec![
        ("classname", "phys_convert"),
        ("targetname", "breaks"),
        ("target", "Lever"),
    ]);
    let at = |z: f64| -> Boxes { vec![[[100.0, -5.0, z], [110.0, 5.0, z + 10.0]]] };
    let models = [at(100.0), at(60.0), at(80.0)];
    let mut play = play([0.0; 3], Vec::new(), &models, &entities);
    play.wait(1.0);
    assert_near(play.shift(2).z, 0.0, 1e-9);
    play.game.signal("breaks", "ConvertTarget");
    play.wait(2.0);
    assert_near(play.shift(2).z, -60.0, 1.0);
    assert_near(play.shift(1).z, 0.0, 1e-9);
    assert_near(play.shift(3).z, 0.0, 1e-9);
    // A second time it is a thing already.
    play.game.signal("breaks", "ConvertTarget");
    play.wait(0.5);
    assert_near(play.shift(2).z, -60.0, 1.0);
}

/// The pane of the attic of `d1_town_01a`, with a health of 5.
#[test]
fn a_pane_gets_holes_until_one_can_pass() {
    let pane: Boxes = vec![[[40.0, -40.0, 0.0], [41.0, 40.0, 100.0]]];
    let own = vec![
        ("classname", "func_breakable_surf"),
        ("model", "*1"),
        ("health", "5"),
        ("OnBreak", "a,Broken,,0,-1"),
    ];
    let mut play = play([0.0; 3], Vec::new(), &[pane], &[own]);
    play.game.kit.weapons = [("weapon_crowbar".to_owned(), 0)].into();
    play.game.kit.in_hands = Some("weapon_crowbar".to_owned());
    play.run(walk(0.0), 1.0);
    assert!(play.player.feet().x < 40.0);
    play.game.wants.attack = true;
    play.step(IDLE, false);
    play.run(walk(0.0), 1.0);
    assert_eq!(play.count("a.broken()"), 1);
    // Below the hole the glass still stands higher than a step.
    assert!(play.player.feet().x < 40.0);
    play.game.wants.attack = true;
    play.step(look(50.0, 0.0, 0.0), false);
    play.run(walk(0.0), 1.0);
    assert_eq!(play.count("a.broken()"), 1);
    assert!(play.player.feet().x > 60.0);
}
