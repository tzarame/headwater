//! Enemies: how they notice, fight and die. The scenarios are those of
//! `openspec/changes/combat/specs/enemies/spec.md`, the numbers those of
//! `docs/behaviour/enemies.md`.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::{DVec3, dvec3};
use headwater_formats::graph::Graph;
use headwater_game::{Blow, Event, Id, PLAYER, harm};
use headwater_movement::{Body, Controls, PLACEHOLDERS};
use headwater_world::items::PATTERN;

use common::{Boxes, IDLE, Play, assert_near, look, walk};
use fights::*;

// To notice and to forget.

/// Scenario "Игрок за стеной". The enemies look at the wall.
#[test]
fn nobody_attacks_a_quiet_player_behind_a_wall() {
    let wall: Boxes = vec![[[190.0, -600.0, 0.0], [210.0, 600.0, 300.0]]];
    let enemies = [
        thing(
            ZOMBIE,
            "300 0 1",
            &[("angles", "0 180 0"), FOUND[0], FOUND[1], FOUND[2]],
        ),
        thing(CRAB, "300 100 1", &[("angles", "0 180 0"), FOUND[0]]),
    ];
    let mut hidden = play([0.0; 3], wall, &[], &enemies);
    let log = watch(&mut hidden, look(0.0, 90.0, 0.2), 4.0);
    assert_eq!(hidden.notes_with("-> log").len(), 0);
    assert!(sounds(&log, "Zombie.Alert").is_empty() && blows(&log).is_empty());
    assert_near(feet(&hidden, ZOMBIE).x, 300.0, 0.1);
    // Whoever runs is heard, also through a wall. It looks there, but knows no way.
    let mut running = walk(90.0);
    running.is_fast = true;
    hidden.run(running, 0.4).wait(0.5);
    assert_eq!(
        (hidden.count("log.heard()"), hidden.count("log.player()")),
        (1, 0)
    );
    assert_near(feet(&hidden, ZOMBIE).x, 300.0, 0.1);
    hidden.wait(2.0);
    assert_near(feet(&hidden, ZOMBIE).x, 300.0, 0.1);
    let id = only(&hidden, ZOMBIE);
    let own = hidden.game.placed(1.0).find(|own| own.id == id).unwrap();
    let ahead = own.turn * DVec3::X;
    assert!(ahead.y > 0.3, "it looks to where the player ran: {ahead}");

    let mut open = play([0.0; 3], Vec::new(), &[], &enemies[..1]);
    let log = watch(&mut open, IDLE, 1.0);
    // Seen for a third of a second, looked for five times in a second.
    let alert = sounds(&log, "Zombie.Alert");
    assert!((0.3..0.7).contains(&alert[0]), "{alert:?}");
    assert_eq!(
        (open.count("log.player()"), open.count("log.enemy()")),
        (1, 1)
    );
}

/// `ai_script_conditions` can ask for somebody who fights, and for somebody who does not.
#[test]
fn a_condition_knows_who_fights() {
    let fights = |yaw: &'static str| {
        let wait = |least, most, yes| {
            vec![
                ("classname", "ai_script_conditions"),
                ("Actor", "one"),
                ("MinimumState", least),
                ("MaximumState", most),
                ("OnConditionsSatisfied", yes),
            ]
        };
        let mut play = play(
            [0.0; 3],
            Vec::new(),
            &[],
            &[
                thing(ZOMBIE, "300 0 1", &[("targetname", "one"), ("angles", yaw)]),
                wait("3", "3", "log,Fights,,0,-1"),
                wait("1", "2", "log,Rests,,0.9,-1"),
            ],
        );
        play.wait(1.0);
        [play.count("log.fights()"), play.count("log.rests()")]
    };
    // The second one is already true before the player is seen.
    assert_eq!([fights("0 180 0"), fights("0 0 0")], [[1, 1], [0, 1]]);
}

/// The nodes of the map lead around the wall. The one that heard the player goes there, sees the
/// player, and follows to wherever the player goes. A crab that is dug in stays where it is.
#[test]
fn enemies_take_the_ways_of_the_map() {
    let wall: Boxes = vec![[[190.0, -600.0, 0.0], [210.0, 100.0, 300.0]]];
    let crab = &[("angles", "0 180 0"), ("startburrowed", "1")];
    let enemies = [
        thing(ZOMBIE, "300 0 1", &[("angles", "0 180 0"), FOUND[1]]),
        thing(CRAB, "330 -80 1", crab),
    ];
    let mut play = play([60.0, -100.0, 0.0], wall, &[], &enemies);
    let node = |x: f32, y: f32| Some([x, y, 0.0]);
    play.game.timing.graph = Some(Graph {
        nodes: vec![node(320.0, 60.0), node(280.0, 160.0), node(120.0, 160.0)],
        links: vec![[0, 1], [1, 2]],
    });
    let mut running = walk(90.0);
    running.is_fast = true;
    play.run(running, 0.4);
    let mut highest = 0.0_f64;
    for _ in 0..115 {
        play.wait(0.1);
        assert_in_the_open(&mut play);
        highest = highest.max(feet(&play, ZOMBIE).y);
        play.game.kit.health = 100.0;
    }
    assert!(highest > 110.0, "{highest}");
    assert_eq!(play.count("log.enemy()"), 1);
    let far = |play: &Play| feet(play, ZOMBIE).distance(play.player.feet());
    assert!(far(&play) < 60.0, "{}", far(&play));
    // Its foe goes away, and it goes on after that.
    play.run(walk(180.0), 2.0);
    let before = far(&play);
    play.wait(5.0);
    assert!(
        before > 200.0 && far(&play) < before - 150.0,
        "{before} {}",
        far(&play)
    );
}

/// A low wall that signals can remove. The straight way leads over it, and the enemy sees the player.
#[test]
fn enemies_walk_around_walls_that_the_map_can_remove() {
    let low: Boxes = vec![[[190.0, -300.0, 0.0], [210.0, 100.0, 45.0]]];
    let brush = vec![("classname", "func_brush"), ("model", "*1")];
    let enemy = thing(ZOMBIE, "300 0 1", ZOMBIE_AHEAD);
    let mut play = play([0.0; 3], Vec::new(), &[low], &[brush, enemy]);
    let node = |x: f32, y: f32| Some([x, y, 0.0]);
    play.game.timing.graph = Some(Graph {
        nodes: vec![node(280.0, 60.0), node(270.0, 160.0), node(120.0, 160.0)],
        links: vec![[0, 1], [1, 2]],
    });
    for _ in 0..100 {
        play.wait(0.1);
        assert_in_the_open(&mut play);
        play.game.kit.health = 100.0;
    }
    assert!(
        feet(&play, ZOMBIE).length() < 60.0,
        "{}",
        feet(&play, ZOMBIE)
    );
}

/// They push light things along as people do, and heavy ones stop them.
#[test]
fn enemies_push_light_things_and_stop_at_heavy_ones() {
    let walls: Boxes = [20.0, -60.0]
        .map(|y| [[-100.0, y, 0.0], [400.0, y + 40.0, 200.0]])
        .into();
    let meets = |mass_scale: &'static str| {
        let cube: Boxes = vec![[[-15.0, -15.0, 0.0], [15.0, 15.0, 30.0]]];
        let keys = &[
            ("model", "*1"),
            ("targetname", "crate"),
            ("massscale", mass_scale),
        ];
        let entities = [
            thing(ZOMBIE, "300 0 1", ZOMBIE_AHEAD),
            thing("func_physbox", "200 0 0", keys),
        ];
        let mut play = play([0.0; 3], walls.clone(), &[cube], &entities);
        for _ in 0..120 {
            play.wait(0.1);
            play.game.kit.health = 100.0;
        }
        let crate_now = play.game.whereabouts(play.game.find("crate")[0]).unwrap();
        [feet(&play, ZOMBIE).x, crate_now.bounds[0].x + 15.0]
    };
    // As far as the player, who holds it. A heavier one would kill the player when the zombie strikes it.
    let [zombie, pushed] = meets("0.05");
    assert!(zombie < 80.0 && pushed < 50.0, "{zombie} {pushed}");
    // There is no way past that one.
    let [zombie, stays] = meets("10");
    assert!(zombie > 215.0, "{zombie}");
    assert_near(stays, 200.0, 0.5);
}

/// The crate is light, but wider than the gap. There is another one farther away.
#[test]
fn a_light_thing_that_is_stuck_holds_up_nobody_for_ever() {
    let walls: Boxes = vec![
        [[200.0, -600.0, 0.0], [210.0, -25.0, 200.0]],
        [[200.0, 25.0, 0.0], [210.0, 270.0, 200.0]],
        [[200.0, 330.0, 0.0], [210.0, 600.0, 200.0]],
    ];
    let wide: Boxes = vec![[[-15.0, -35.0, 0.0], [15.0, 35.0, 30.0]]];
    let entities = [
        thing(ZOMBIE, "300 0 1", ZOMBIE_AHEAD),
        thing(
            "func_physbox",
            "240 0 0",
            &[("model", "*1"), ("massscale", "0.05")],
        ),
    ];
    let mut play = play([0.0; 3], walls, &[wide], &entities);
    let node = |x: f32, y: f32| Some([x, y, 0.0]);
    play.game.timing.graph = Some(Graph {
        nodes: vec![node(300.0, 100.0), node(280.0, 300.0), node(130.0, 300.0)],
        links: vec![[0, 1], [1, 2]],
    });
    let mut log = Vec::new();
    for _ in 0..25 {
        play.game.kit.health = 100.0;
        log.extend(watch(&mut play, IDLE, 1.0));
    }
    assert!(!blows(&log).is_empty(), "{}", feet(&play, ZOMBIE));
    assert_in_the_open(&mut play);
}

/// The player stands in a narrow tunnel between a manhack, which is a friend, and its foe. That the
/// player is never inside of anything is checked in every step.
#[test]
fn whoever_flies_does_not_get_into_the_player() {
    let tunnel: Boxes = vec![
        [[-400.0, -40.0, 0.0], [400.0, -17.0, 90.0]],
        [[-400.0, 17.0, 0.0], [400.0, 40.0, 90.0]],
        [[-400.0, -40.0, 74.0], [400.0, 40.0, 90.0]],
    ];
    let entities = [
        thing(
            MANHACK,
            "200 0 60",
            &[("angles", "0 180 0"), ("relationship", "!player D_LI 1")],
        ),
        // It cannot come to the manhack either.
        thing(ZOMBIE, "-60 0 1", &[]),
    ];
    let mut play = play([0.0; 3], tunnel, &[], &entities);
    let log = watch(&mut play, IDLE, 4.0);
    assert!(!sounds(&log, "NPC_Manhack.ChargeAnnounce").is_empty());
    let x = feet(&play, MANHACK).x;
    assert!((20.0..200.0).contains(&x), "{x}");
}

#[test]
fn an_enemy_does_not_see_what_is_behind_it_or_too_far() {
    let found = |origin, angles| {
        let enemy = thing(ZOMBIE, origin, &[("angles", angles), FOUND[1]]);
        let mut play = play([0.0; 3], Vec::new(), &[], &[enemy]);
        play.wait(1.0).count("log.enemy()")
    };
    assert_eq!(found("500 0 1", "0 180 0"), 1);
    assert_eq!(found("500 0 1", "0 110 0"), 1, "70 degrees beside its look");
    assert_eq!(found("500 0 1", "0 90 0"), 0);
    assert_eq!(found("500 0 1", "0 0 0"), 0);
    // The floor of the map ends at 2000, but nobody has to stand there.
    assert_eq!(found("1990 1990 1", "0 225 0"), 0, "2800 units away");
}

/// A door is a wall as long as it is closed.
#[test]
fn a_closed_door_hides_the_player() {
    let door: Boxes = vec![[[190.0, -100.0, 0.0], [200.0, 100.0, 120.0]]];
    let mut leaf = thing(
        "func_door",
        "0 0 0",
        &[("model", "*1"), ("targetname", "door"), ("speed", "900")],
    );
    leaf.extend([("movedir", "-90 0 0"), ("wait", "-1"), ("lip", "0")]);
    let walls: Boxes = vec![
        [[190.0, -900.0, 0.0], [200.0, -100.0, 200.0]],
        [[190.0, 100.0, 0.0], [200.0, 900.0, 200.0]],
        [[190.0, -900.0, 120.0], [200.0, 900.0, 300.0]],
    ];
    let guard = thing(ZOMBIE, "400 0 1", &[("angles", "0 180 0"), FOUND[1]]);
    let auto = vec![
        ("classname", "logic_auto"),
        ("OnMapSpawn", "door,Open,,2,-1"),
    ];
    let mut play = play([0.0; 3], walls, &[door], &[leaf, guard, auto]);
    assert_eq!(play.wait(1.9).count("log.enemy()"), 0);
    assert_eq!(play.wait(1.2).count("log.enemy()"), 1);
}

#[test]
fn whoever_is_out_of_sight_for_long_enough_is_lost() {
    let wall: Boxes = vec![[[-20.0, 100.0, 0.0], [400.0, 110.0, 300.0]]];
    let mut keys = vec![("angles", "0 180 0")];
    keys.extend([
        ("OnFoundEnemy", "log,Enemy,,0,-1"),
        ("OnLostEnemyLOS", "log,Hidden,,0,-1"),
        ("OnLostEnemy", "log,Lost,,0,-1"),
        ("OnLostPlayer", "log,LostPlayer,,0,-1"),
    ]);
    let enemy = thing(ZOMBIE, "600 0 1", &keys);
    let mut play = play([0.0; 3], wall, &[], &[enemy]);
    play.wait(1.0);
    assert_eq!(play.count("log.enemy()"), 1);
    play.player
        .teleport(dvec3(200.0, 200.0, 0.1), DVec3::ZERO, &play.game.world);
    play.wait(0.15);
    assert_eq!(play.count("log.hidden()"), 0);
    // It goes to where it saw the player last, 50 units in a second.
    play.wait(9.0);
    let there = feet(&play, ZOMBIE);
    assert!(
        (90.0..130.0).contains(&there.x) && there.y.abs() < 5.0,
        "{there}"
    );
    assert_eq!(
        (play.count("log.hidden()"), play.count("log.lost()")),
        (1, 0)
    );
    play.wait(1.5);
    assert_eq!(
        (play.count("log.lost()"), play.count("log.lostplayer()")),
        (1, 1)
    );
}

#[test]
fn a_squad_shares_what_one_of_it_knows() {
    // The second one looks the other way.
    let entities = |squad| {
        [
            thing(
                ZOMBIE,
                "400 0 1",
                &[("angles", "0 180 0"), ("squadname", "one")],
            ),
            thing(
                CRAB,
                "600 300 1",
                &[("angles", "0 0 0"), ("squadname", squad)],
            ),
        ]
    };
    let alerts = |squad| {
        let mut play = play([0.0; 3], Vec::new(), &[], &entities(squad));
        let log = watch(&mut play, IDLE, 1.5);
        (
            sounds(&log, "Zombie.Alert"),
            sounds(&log, "NPC_HeadCrab.Alert"),
        )
    };
    let (first, second) = alerts("one");
    let pause = second[0] - first[0];
    assert!((0.29..0.65).contains(&pause), "{pause}");
    assert_eq!(alerts("two").1, [0.0; 0]);
}

#[test]
fn sleepers_wake_for_different_reasons() {
    let sleeper = |more: &[(&'static str, &'static str)]| {
        let mut keys = vec![
            ("targetname", "sleeper"),
            ("OnWake", "log,Wake,,0,-1"),
            ("OnFoundEnemy", "log,Enemy,,0,-1"),
        ];
        keys.extend(more);
        // Of a key that is there twice the first one counts.
        keys.push(("angles", "0 180 0"));
        play(
            [0.0; 3],
            Vec::new(),
            &[],
            &[thing(ZOMBIE, "300 0 1", &keys)],
        )
    };
    let woken = |play: &Play| (play.count("log.wake()"), play.count("log.enemy()"));
    // 1: until it sees the player.
    assert_eq!(woken(sleeper(&[("sleepstate", "1")]).wait(2.5)), (1, 1));
    let mut turned = sleeper(&[("sleepstate", "1"), ("angles", "0 0 0")]);
    assert_eq!(woken(turned.wait(2.5)), (0, 0));
    let id = only(&turned, ZOMBIE);
    hit(&mut turned, id, 1.0, harm::BULLET);
    assert_eq!(woken(turned.wait(0.1)), (1, 1), "a wound wakes it");
    // 2: until the player could see it, whatever the player looks at.
    let mut near = sleeper(&[("sleepstate", "2")]);
    near.run(look(0.0, 180.0, 0.0), 2.5);
    assert_eq!(woken(&near), (1, 1));
    // Bit 1: until the player looks at it.
    let mut waits = sleeper(&[("spawnflags", "1")]);
    waits.run(look(0.0, 180.0, 0.0), 2.5);
    assert_eq!(woken(&waits), (0, 0));
    assert_eq!(woken(waits.wait(2.5)), (1, 1));
    // 3: until it is told.
    assert_eq!(woken(sleeper(&[("sleepstate", "3")]).wait(2.5)), (0, 0));
    let told = [
        thing(
            ZOMBIE,
            "300 0 1",
            &[
                ("sleepstate", "3"),
                ("targetname", "one"),
                ("wakeradius", "200"),
            ],
        ),
        thing(
            ZOMBIE,
            "300 100 1",
            &[("sleepstate", "3"), ("OnWake", "log,Near,,0,-1")],
        ),
        thing(
            ZOMBIE,
            "300 500 1",
            &[("sleepstate", "3"), ("OnWake", "log,Far,,0,-1")],
        ),
        vec![
            ("classname", "logic_auto"),
            ("OnMapSpawn", "one,Wake,,1,-1"),
        ],
    ];
    let mut told = play([0.0; 3], Vec::new(), &[], &told);
    told.wait(1.2);
    assert_eq!((told.count("log.near()"), told.count("log.far()")), (1, 0));
}

// Friends and enemies.

/// Scenario "Полицейские на вокзале", and what `d1_canals_01a` does with it.
#[test]
fn police_is_friendly_until_the_map_changes_that() {
    let guard = thing(
        POLICE,
        "300 0 1",
        &[("angles", "0 180 0"), FOUND[0], FOUND[1]],
    );
    let peace = |keys: &[(&'static str, &'static str)]| {
        let mut pairs = vec![
            ("classname", "ai_relationship"),
            ("targetname", "peace"),
            ("subject", "npc_metropolice"),
            ("target", "!player"),
            ("disposition", "3"),
        ];
        pairs.extend(keys);
        pairs
    };
    let auto = |signal| vec![("classname", "logic_auto"), ("OnMapSpawn", signal)];
    let found = |entities: &[Pairs]| {
        let mut play = play([0.0; 3], Vec::new(), &[], entities);
        play.wait(3.0);
        (play.count("log.player()"), play.count("log.enemy()"))
    };
    let on = ("StartActive", "1");
    assert_eq!(found(std::slice::from_ref(&guard)), (1, 1));
    // It sees the player all the same: `d1_trainstation_06` waits for that.
    assert_eq!(found(&[guard.clone(), peace(&[on])]), (1, 0));
    // Without the key it does not count yet.
    assert_eq!(found(&[guard.clone(), peace(&[])]), (1, 1));
    let revert = auto("peace,RevertRelationship,,1,-1");
    assert_eq!(found(&[guard.clone(), peace(&[on]), revert]), (1, 1));
    let apply = auto("peace,ApplyRelationship,,0,-1");
    assert_eq!(found(&[guard.clone(), peace(&[]), apply]), (1, 0));
    // What a signal says to one of them counts more, because its rank is higher.
    let told = auto("npc_metropolice,SetRelationship,!player D_HT 9999,1,-1");
    assert_eq!(
        found(&[guard.clone(), peace(&[on, ("rank", "5")]), told]),
        (1, 1)
    );
    // Of the same rank the last one counts.
    let mut own = guard.clone();
    own.push(("relationship", "!player D_LI 7"));
    let hates = |rank| {
        vec![
            ("classname", "ai_relationship"),
            ("subject", "npc_metropolice"),
            ("target", "!player"),
            ("disposition", "1"),
            on,
            ("rank", rank),
        ]
    };
    assert_eq!(found(std::slice::from_ref(&own)), (1, 0));
    assert_eq!(found(&[own.clone(), hates("7")]), (1, 1));
    // One of a lower rank does not, however late it comes. What is no number is 0.
    assert_eq!(found(&[own.clone(), hates("6")]), (1, 0));
    assert_eq!(found(&[own, hates("many")]), (1, 0));
}

#[test]
fn the_police_does_not_look_for_an_innocent_player() {
    let guard = thing(POLICE, "300 0 1", &[("angles", "0 180 0"), FOUND[1]]);
    let state = vec![
        ("classname", "env_global"),
        ("globalstate", "gordon_precriminal"),
        ("initialstate", "1"),
        ("spawnflags", "1"),
    ];
    let mut play = play([0.0; 3], Vec::new(), &[], &[guard, state]);
    play.game.kit.has_suit = false;
    assert_eq!(play.wait(1.5).count("log.enemy()"), 0);
    play.game.kit.has_suit = true;
    assert_eq!(play.wait(1.5).count("log.enemy()"), 1);
}

/// Zombies and policemen fight each other. Neither has to do with people.
#[test]
fn enemies_fight_each_other_but_leave_people_alone() {
    let entities = [
        thing(ZOMBIE, "500 0 1", &[]),
        thing(
            POLICE,
            "600 0 1",
            &[("angles", "0 180 0"), ("OnDeath", "log,Dead,,0,-1")],
        ),
        thing(
            "npc_citizen",
            "540 30 1",
            &[("OnDamaged", "log,Citizen,,0,-1")],
        ),
    ];
    let mut play = play([-1500.0, 0.0, 0.0], Vec::new(), &[], &entities);
    play.wait(12.0);
    assert_eq!(
        (play.count("log.dead()"), play.count("log.citizen()")),
        (1, 0)
    );
}

// Pain and death.

/// Scenario "Полицейский с пистолетом".
#[test]
fn a_killed_policeman_leaves_his_pistol_and_the_way_free() {
    let keys = [
        ("angles", "0 180 0"),
        ("targetname", "guard"),
        ("additionalequipment", "weapon_pistol"),
        ("spawnflags", "131080"),
        ("OnDamaged", "log,Damaged,,0,-1"),
        ("OnDamagedByPlayer", "log,ByPlayer,,0,-1"),
        ("OnHalfHealth", "log,Half,,0,-1"),
        ("OnDeath", "!activator,Killer,,0,-1"),
    ];
    let mut play = play(
        [0.0; 3],
        Vec::new(),
        &[],
        &[thing(POLICE, "150 0 1", &keys)],
    );
    play.game.kit.weapons.insert("weapon_pistol".to_owned(), 18);
    play.game.kit.in_hands = Some("weapon_pistol".to_owned());
    play.wait(1.0);
    let id = only(&play, POLICE);
    // Bit 131072: 26 of health and not 40, so 6 bullets of 5 into the chest.
    let aim = look(9.0, 0.0, 0.0);
    let mut shots = 0;
    let mut log = Vec::new();
    while play.game.find("guard") == [id] {
        play.game.wants.attack = true;
        log.extend(watch(&mut play, aim, 0.01));
        log.extend(watch(&mut play, aim, 0.6));
        shots += 1;
        assert!(shots < 20, "it never dies");
    }
    assert_eq!(shots, 6);
    assert_eq!(sounds(&log, "metropolice_die").len(), 1);
    // Pain is heard, but not at every blow.
    assert_eq!(sounds(&log, "metropolice_pain").len(), 1);
    let counts = [
        "log.damaged()",
        "log.byplayer()",
        "log.half()",
        "!activator.killer()",
    ];
    assert_eq!(counts.map(|signal| play.count(signal)), [6, 6, 1, 1]);
    // It lies there and stops nobody any more. The pistol is worth a magazine.
    play.wait(1.0);
    let body = play.player.body();
    assert!(play.game.world.is_free(body, dvec3(150.0, 0.0, 0.1)));
    assert!(play.game.find(POLICE).is_empty());
    let own = play.game.placed(1.0).find(|own| own.id == id).unwrap();
    assert!((own.turn * DVec3::Z).z.abs() < 0.01, "it lies on its side");
    assert!(own.holds.is_none() && own.origin.z < 20.0);
    // What he had has fallen to the floor.
    for own in ["weapon_pistol", "item_healthvial"] {
        let [id] = play.game.find(own)[..] else {
            panic!("not one {own}");
        };
        let height = play.game.whereabouts(id).unwrap().bounds[0].z;
        assert_near(height, 0.0, 0.1);
    }
    let before = play.game.kit.ammo("pistol");
    play.game.kit.health = 50.0;
    play.run(walk(0.0), 1.2);
    assert_eq!(play.game.kit.ammo("pistol"), before + 18);
    assert_eq!(play.game.kit.health, 60.0);
}

#[test]
fn a_bullet_into_the_head_counts_three_times() {
    let keys = [("angles", "0 180 0"), ("targetname", "guard")];
    let mut play = play(
        [0.0; 3],
        Vec::new(),
        &[],
        &[thing(POLICE, "150 0 1", &keys)],
    );
    play.game.kit.weapons.insert("weapon_pistol".to_owned(), 18);
    play.game.kit.in_hands = Some("weapon_pistol".to_owned());
    play.wait(1.0);
    // Its head is a little below the eyes of the player. 40 of health, 15 for each.
    let at = look(1.5, 0.0, 0.0);
    let mut shots = 0;
    while !play.game.find("guard").is_empty() {
        play.game.wants.attack = true;
        play.run(at, 0.01).run(at, 0.6);
        shots += 1;
        assert!(shots < 20);
    }
    assert_eq!(shots, 3);
}

/// The text of a pattern can have a body here, as the models of the game have.
#[test]
fn a_dropped_weapon_falls_and_can_be_pushed() {
    let armed = [
        ("angles", "0 180 0"),
        ("additionalequipment", "weapon_pistol"),
    ];
    let pattern = [("model", "*1"), (PATTERN, "1")];
    let entities = [
        thing(POLICE, "150 0 1", &armed),
        thing("weapon_pistol", "0 0 0", &pattern),
        // It only holds somebody else.
        thing(
            "func_clip_vphysics",
            "150 0 10",
            &[("model", "*2"), ("filtername", "other")],
        ),
        vec![
            ("classname", "filter_activator_name"),
            ("targetname", "other"),
            ("filtername", "somebody"),
        ],
    ];
    let small: Boxes = vec![[[-4.0, -4.0, 0.0], [4.0, 4.0, 4.0]]];
    let shelf: Boxes = vec![[[-50.0, -50.0, 0.0], [50.0, 50.0, 4.0]]];
    let mut play = play([0.0; 3], Vec::new(), &[small, shelf], &entities);
    play.wait(0.1);
    let id = only(&play, POLICE);
    assert!(hit(&mut play, id, 1000.0, harm::BULLET));
    let low = |play: &Play| {
        let id = play.game.find("weapon_pistol")[0];
        play.game.whereabouts(id).unwrap().bounds[0]
    };
    assert!(low(&play).z > 20.0, "it was in the hands");
    play.wait(1.5);
    let lies = low(&play);
    assert_near(lies.z, 0.0, 0.3);
    let weapon = play.game.find("weapon_pistol")[0];
    hit(&mut play, weapon, 10.0, harm::BULLET);
    play.wait(0.5);
    assert!(low(&play).distance(lies) > 1.0);
}

#[test]
fn some_keep_their_weapon_and_some_leave_no_corpse() {
    let keys = |flags| {
        let guard = [
            ("additionalequipment", "weapon_pistol"),
            ("spawnflags", flags),
            ("OnDeath", "log,Dead,,0,-1"),
        ];
        play(
            [0.0; 3],
            Vec::new(),
            &[],
            &[thing(POLICE, "150 0 1", &guard)],
        )
    };
    let mut keeps = keys("8192");
    let id = only(&keeps, POLICE);
    assert!(hit(&mut keeps, id, 100.0, harm::BULLET));
    keeps.wait(6.0);
    assert!(keeps.game.find("weapon_pistol").is_empty());
    assert!(keeps.game.whereabouts(id).is_some());
    // Nobody dies twice, also while the corpse is there.
    assert!(!hit(&mut keeps, id, 100.0, harm::BULLET));
    assert_eq!(keeps.wait(0.1).count("log.dead()"), 1);
    // Bit 512: it goes when the player does not look, and later even then.
    for (yaw, lies, gone) in [(180.0, 11.5, 13.0), (0.0, 21.5, 23.0)] {
        let mut goes = keys("512");
        let id = only(&goes, POLICE);
        assert!(hit(&mut goes, id, 100.0, harm::BULLET));
        goes.run(look(20.0, yaw, 0.0), lies);
        assert!(goes.game.whereabouts(id).is_some(), "{yaw}");
        goes.run(look(20.0, yaw, 0.0), gone - lies);
        assert!(goes.game.whereabouts(id).is_none(), "{yaw}");
        assert_eq!(goes.game.find("weapon_pistol").len(), 1);
    }
}

/// `docs/behaviour/map-physics.md`, 3.8: of those that the map does not want for long only a few lie at once.
#[test]
fn few_of_the_marked_corpses_lie_at_once() {
    let left = |most: Option<&'static str>, input: Option<&'static str>| {
        let mut things: Vec<_> = (0..10)
            .map(|n| {
                let origin = format!("150 {} 1", 40 * n - 200).leak();
                thing(CRAB, origin, &[("spawnflags", "512")])
            })
            .collect();
        // Nobody has marked this one.
        things.insert(0, thing(CRAB, "150 300 1", &[]));
        let keys = most.map(|most| ("maxragdollcount", most));
        let keys: Vec<_> = keys.into_iter().chain([("targetname", "bodies")]).collect();
        things.extend(most.map(|_| thing("game_ragdoll_manager", "0 0 0", &keys)));
        let mut play = play([0.0; 3], Vec::new(), &[], &things);
        for id in play.game.find(CRAB) {
            hit(&mut play, id, 1.0, harm::CLUB);
        }
        if let Some(most) = input {
            play.game.signal_with("bodies", "SetMaxRagdollCount", most);
        }
        let mut count = |seconds| {
            play.wait(seconds);
            play.game.placed(1.0).count()
        };
        [count(3.0), count(20.0)]
    };
    assert_eq!(left(None, None), [9, 1]);
    assert_eq!(left(Some("3"), None), [4, 1]);
    assert_eq!(left(Some("-1"), None), [9, 1]);
    assert_eq!(left(Some("-1"), Some("2")), [3, 1]);
}

#[test]
fn the_oldest_corpses_make_room() {
    let origins: Vec<_> = (0..40).map(|n| format!("{} 600 1", n * 40 - 800)).collect();
    let crab = |origin: String| thing(CRAB, origin.leak(), &[]);
    let crabs: Vec<_> = origins.into_iter().map(crab).collect();
    let mut play = play([0.0; 3], Vec::new(), &[], &crabs);
    for id in play.game.find(CRAB) {
        assert!(hit(&mut play, id, 1.0, harm::CLUB), "one blow is enough");
    }
    let count = |play: &Play| play.game.placed(1.0).count();
    play.run(look(0.0, 90.0, 0.0), 2.5);
    assert_eq!(count(&play), 40, "the player looks at them");
    play.run(look(0.0, -90.0, 0.0), 3.5);
    assert_eq!(count(&play), 32);
}

#[test]
fn signals_change_the_health_and_end_it() {
    let mut keys = vec![("targetname", "guard"), ("health", "500")];
    keys.push(("OnDeath", "log,Dead,,0,-1"));
    let auto = vec![
        ("classname", "logic_auto"),
        ("OnMapSpawn", "guard,SetHealth,x,0,-1"),
        ("OnMapSpawn", "guard,SetHealth,7,0,-1"),
        ("OnMapSpawn", "guard,SetHealth,nan,0.1,-1"),
    ];
    let mut play = play(
        [0.0; 3],
        Vec::new(),
        &[],
        &[thing(POLICE, "150 0 1", &keys), auto],
    );
    play.wait(0.2);
    let id = only(&play, POLICE);
    assert!(!hit(&mut play, id, 6.0, harm::BULLET));
    assert!(hit(&mut play, id, 1.0, harm::BULLET));
    assert_eq!(play.wait(0.1).count("log.dead()"), 1);
}

/// The key `health` is not heard. The number of the game is, also when it is told first.
#[test]
fn health_comes_from_the_numbers_of_the_game() {
    let mut play = play(
        [0.0; 3],
        Vec::new(),
        &[],
        &[thing(ZOMBIE, "150 0 1", &[("health", "1")])],
    );
    play.wait(0.1);
    let id = only(&play, ZOMBIE);
    assert!(!hit(&mut play, id, 59.0, harm::BULLET));
    assert!(hit(&mut play, id, 1.0, harm::BULLET));
}

// Those who make more of them.

#[test]
fn a_maker_waits_until_its_last_one_is_dead() {
    let sample = thing(
        POLICE,
        "900 0 1",
        &[
            ("targetname", "guard"),
            ("spawnflags", "2048"),
            ("OnDeath", "log,Dead,,0,-1"),
        ],
    );
    let maker = thing(
        "npc_template_maker",
        "300 0 1",
        &[
            ("angles", "0 90 0"),
            ("TemplateName", "guard"),
            ("StartDisabled", "0"),
            ("MaxNPCCount", "3"),
            ("MaxLiveChildren", "1"),
            ("SpawnFrequency", "1"),
            ("OnSpawnNPC", "log,Made,,0,-1"),
            ("OnAllSpawned", "log,All,,0,-1"),
            ("OnAllLiveChildrenDead", "log,LiveDead,,0,-1"),
            ("OnAllSpawnedDead", "log,AllDead,,0,-1"),
        ],
    );
    let mut play = play([0.0; 3], Vec::new(), &[], &[sample, maker]);
    for round in 1..=3 {
        play.wait(3.0);
        assert_eq!(play.count("log.made()"), round);
        // It stands where the maker is, turned like that.
        assert_near(feet(&play, POLICE).x, 300.0, 0.1);
        let id = only(&play, "guard");
        assert_eq!(play.game.placed(1.0).count(), round, "with the corpses");
        let own = play.game.placed(1.0).find(|own| own.id == id).unwrap();
        assert_near((own.turn * DVec3::X).y, 1.0, 1e-6);
        assert!(hit(&mut play, id, 100.0, harm::BULLET));
        assert_eq!(play.wait(0.1).count("log.dead()"), round);
        assert_eq!(play.count("log.livedead()"), round);
    }
    play.wait(3.0);
    let counts = ["log.made()", "log.all()", "log.alldead()"];
    assert_eq!(counts.map(|signal| play.count(signal)), [3, 1, 1]);
}

/// As at the stairs of the second battle on `d2_prison_07`: the maker is high above the floor, and something is in the
/// way there, but not below.
#[test]
fn a_maker_above_the_floor_uses_the_room_below() {
    let sample = thing(
        POLICE,
        "900 0 1",
        &[("targetname", "guard"), ("spawnflags", "2048")],
    );
    let maker = [("TemplateName", "guard"), ("StartDisabled", "0")];
    let maker = thing("npc_template_maker", "300 0 44", &maker);
    let beam = [[200.0, -100.0, 76.0], [400.0, 100.0, 140.0]];
    let made = |walls: Boxes| {
        let mut play = play([0.0; 3], walls, &[], &[sample.clone(), maker.clone()]);
        play.wait(1.0);
        assert_eq!(play.game.find(POLICE).len(), 1);
        feet(&play, POLICE)
    };
    let feet = made(vec![beam]);
    assert!(feet.distance(DVec3::new(300.0, 0.0, 0.0)) < 1.0, "{feet}");
    // The story goes on also if there is no room at all.
    let feet = made(vec![[[200.0, -100.0, 0.0], [400.0, 100.0, 140.0]]]);
    assert!(
        feet.distance(DVec3::new(300.0, 0.0, 44.0)) < 100.0,
        "{feet}"
    );
}

#[test]
fn a_maker_that_is_off_follows_signals_and_waits_for_room() {
    let maker = |most: &'static str| {
        thing(
            "npc_maker",
            "300 0 60",
            &[
                ("targetname", "maker"),
                ("NPCType", MANHACK),
                ("NPCTargetname", "swarm"),
                ("StartDisabled", "1"),
                ("MaxNPCCount", "2"),
                ("MaxLiveChildren", most),
                ("SpawnFrequency", "zero"),
            ],
        )
    };
    let auto = vec![
        ("classname", "logic_auto"),
        ("OnMapSpawn", "maker,Spawn,,1,-1"),
        ("OnMapSpawn", "maker,Spawn,,1,-1"),
        ("OnMapSpawn", "maker,Spawn,,1,-1"),
        ("OnMapSpawn", "maker,AddMaxChildren,1,3,-1"),
        ("OnMapSpawn", "maker,Spawn,,4,-1"),
    ];
    let entities = [maker("0"), auto.clone()];
    let mut free = play([-1500.0, 0.0, 0.0], Vec::new(), &[], &entities);
    assert_eq!(free.wait(0.9).game.find("swarm").len(), 0);
    free.wait(1.5);
    assert_eq!(free.game.find("swarm").len(), 2, "not more than it may");
    free.wait(2.0);
    assert_eq!(free.game.find("swarm").len(), 3);
    assert_in_the_open(&mut free);
    // The player stands there.
    let mut taken = play([300.0, 0.0, 0.0], Vec::new(), &[], &entities);
    taken.wait(2.5);
    assert_eq!(taken.game.find("swarm").len(), 0);
    taken.run(walk(180.0), 1.0).wait(6.0);
    assert!(!taken.game.find("swarm").is_empty());
    // One of them lives already. The signals for more are lost, also when it is dead.
    let few = [maker("1"), auto];
    let mut few = play([-1500.0, 0.0, 0.0], Vec::new(), &[], &few);
    few.wait(3.5);
    let id = few.game.find("swarm")[0];
    assert_eq!(few.game.find("swarm").len(), 1);
    hit(&mut few, id, 100.0, harm::BULLET);
    assert_eq!(few.wait(0.3).game.find("swarm").len(), 0);
    // Only the last signal comes in time.
    few.wait(1.0);
    assert_eq!(few.game.find("swarm").len(), 1);
}

/// `radius` of an `ai_relationship`: only those near it change their mind. `reciprocal`: the others feel
/// the same for them.
#[test]
fn relations_can_be_for_those_near_by_and_mutual() {
    let guard = |place, name| {
        let keys = [("angles", "0 180 0"), ("targetname", name), FOUND[1]];
        thing(POLICE, place, &keys)
    };
    let like = |more: &[(&'static str, &'static str)]| {
        let mut keys = vec![
            ("subject", POLICE),
            ("disposition", "4"),
            ("rank", "9"),
            ("StartActive", "1"),
        ];
        keys.extend(more);
        thing("ai_relationship", "300 0 0", &keys)
    };
    let near = [
        guard("300 0 1", "near"),
        guard("300 400 1", "far"),
        like(&[("target", "!player"), ("radius", "200")]),
    ];
    let mut some = play([0.0; 3], Vec::new(), &[], &near);
    some.wait(2.0);
    // Without a squad nobody tells the other.
    assert_eq!(some.count("log.enemy()"), 1);

    let peace = |reciprocal| {
        let things = [
            guard("300 0 1", "guard"),
            thing(ZOMBIE, "100 0 1", &[("angles", "0 0 0"), FOUND[1]]),
            like(&[("target", ZOMBIE), ("reciprocal", reciprocal)]),
        ];
        let mut play = play([0.0, 1900.0, 0.0], Vec::new(), &[], &things);
        play.wait(2.0);
        play.count("log.enemy()")
    };
    // The zombie, and nobody.
    assert_eq!((peace("0"), peace("1")), (1, 0));
}

/// The key `damagefilter`: only blows of those whom the filter lets through count.
#[test]
fn signals_change_how_many_a_maker_makes_and_where() {
    let place = |name, origin| thing("info_target", origin, &[("targetname", name)]);
    let keys = [
        ("targetname", "maker"),
        ("NPCType", CRAB),
        ("StartDisabled", "0"),
        ("SpawnFrequency", "0.5"),
        ("MaxNPCCount", "1"),
        ("MaxLiveChildren", "9"),
        ("DestinationGroup", "left"),
        ("OnSpawnNPC", "log,Made,,0,-1"),
    ];
    let signals = [
        ("OnMapSpawn", "maker,SetMaxChildren,2,1,-1"),
        ("OnMapSpawn", "maker,AddMaxChildren,1,3,-1"),
        ("OnMapSpawn", "maker,ChangeDestinationGroup,Right,0.8,-1"),
    ];
    let entities = [
        thing("npc_maker", "0 0 1", &keys),
        place("left", "-900 0 1"),
        place("right", "900 0 1"),
        thing("logic_auto", "0 0 0", &signals),
    ];
    let mut play = play([0.0, -1500.0, 0.0], Vec::new(), &[], &entities);
    let sides = |play: &Play| -> Vec<_> { play.game.enemies().map(|own| own.2.x > 0.0).collect() };
    play.wait(0.7);
    assert_eq!(sides(&play), [false]);
    play.wait(2.0);
    assert_eq!(sides(&play), [false, true, true]);
    play.wait(2.0);
    assert_eq!(play.count("log.made()"), 4);
}

/// The map says the same thing again and again, and then he dies: nothing of it is left.
#[test]
fn feelings_do_not_pile_up() {
    let sizes = |times: usize| {
        let cop = thing(POLICE, "900 0 1", &[("targetname", "cop")]);
        let tells = ("OnTrigger", "cop,SetRelationship,nobody D_LI 99,0,-1");
        let relay = [("targetname", "relay"), ("spawnflags", "2"), tells];
        let entities = [cop, thing("logic_relay", "0 0 0", &relay)];
        let mut play = play([0.0; 3], Vec::new(), &[], &entities);
        for n in 0..50 {
            if n < times {
                play.game.signal("relay", "Trigger");
            }
            play.wait(0.02);
        }
        let size = |play: &Play| play.game.save(&play.player).unwrap().len();
        let alive = size(&play);
        let id = only(&play, POLICE);
        hit(&mut play, id, 1000.0, harm::BULLET);
        play.wait(0.1);
        assert!(play.game.enemies().next().is_none());
        [alive, size(&play)]
    };
    let [none, once, often] = [0, 1, 50].map(sizes);
    assert!(once[0] > none[0]);
    assert_eq!(often[0], once[0], "one for each of whom he thinks so");
    assert_eq!((once[1], often[1]), (none[1], none[1]));
}

#[test]
fn a_filter_tells_whose_blows_count() {
    let keys = [
        ("damagefilter", "not_police"),
        ("targetname", "victim"),
        ("OnDamaged", "log,Hurt,,0,-1"),
    ];
    let filter = [
        ("targetname", "not_police"),
        ("filterclass", POLICE),
        ("Negated", "1"),
    ];
    let nobody = [("targetname", "nobody"), ("filtername", "null")];
    let things = [
        thing(ZOMBIE, "300 0 1", &keys),
        thing(POLICE, "300 900 1", &[]),
        thing("filter_activator_class", "0 0 0", &filter),
        thing("filter_activator_name", "0 0 0", &nobody),
        thing(
            "logic_auto",
            "0 0 0",
            &[
                ("OnMapSpawn", "victim,SetDamageFilter,nobody,1,-1"),
                ("OnMapSpawn", "nobody,Kill,,2,-1"),
            ],
        ),
    ];
    let mut play = play([0.0; 3], Vec::new(), &[], &things);
    play.wait(0.1);
    let [victim, police] = ["victim", POLICE].map(|name| play.game.find(name)[0]);
    let counts = |play: &mut Play, by: Id| {
        let before = play.count("log.hurt()");
        let blow = Blow {
            amount: 1.0,
            kind: harm::CLUB,
            from: None,
            at: None,
            by,
        };
        play.game.hurt(victim, blow);
        play.wait(0.02).count("log.hurt()") - before
    };
    assert_eq!(
        (counts(&mut play, police), counts(&mut play, PLAYER)),
        (0, 1)
    );
    play.wait(1.0);
    // Nobody has that name.
    assert_eq!(
        (counts(&mut play, police), counts(&mut play, PLAYER)),
        (0, 0)
    );
    play.wait(1.0);
    assert_eq!(
        (counts(&mut play, police), counts(&mut play, PLAYER)),
        (1, 1)
    );
}

// Barnacle.

/// Its tongue ends 16 above the floor, 184 below its place.
const HANGING: &[(&str, &str)] = &[("RestDist", "16"), ("OnDeath", "log,Dead,,0,-1")];

fn tongue(play: &Play) -> f64 {
    let own = play.seen(1)[0].told.tongue;
    own.expect("it has one").into()
}

#[test]
fn a_barnacle_pulls_the_player_up_and_eats() {
    let mut play = play(
        [-100.0, 0.0, 0.0],
        Vec::new(),
        &[],
        &[thing(BARNACLE, "0 0 200", HANGING)],
    );
    play.wait(0.5);
    assert_near(tongue(&play), 184.0, 0.1);
    let mut log = Vec::new();
    while !play.game.sound_names().is_empty()
        && sounds(&log, "NPC_Barnacle.TongueStretch").is_empty()
    {
        log = watch(&mut play, walk(0.0), 0.01);
        assert!(play.player.feet().x < 40.0, "it has let the player pass");
    }
    // From here on the keys for walking do nothing, but the player can look around.
    let start = play.player.feet();
    watch(&mut play, walk(0.0), 1.0);
    let up = play.player.feet() - start;
    assert_near(up.z, 60.0, 2.0);
    assert_near(play.player.feet().x, 0.0, 1.0);
    let head = play.player.feet().z + PLACEHOLDERS.standing_height;
    assert_near(head, 200.0 - tongue(&play), 1.0);
    let log = watch(&mut play, walk(0.0), 6.0);
    // At the mouth, and not in it.
    let mouth = 200.0 - 36.0;
    assert_near(
        play.player.feet().z,
        mouth - PLACEHOLDERS.standing_height,
        1.5,
    );
    let bites = blows(&log);
    assert!(bites.len() >= 3, "{bites:?}");
    assert!(bites.iter().all(|(_, amount)| *amount == 10.0));
    assert!(
        bites
            .windows(2)
            .all(|own| (own[1].0 - own[0].0 - 1.4).abs() < 0.03),
        "{bites:?}"
    );
}

#[test]
fn a_blow_with_the_crowbar_frees_the_player_who_falls_softly() {
    let mut play = play(
        [0.0; 3],
        Vec::new(),
        &[],
        &[thing(BARNACLE, "0 0 500", HANGING)],
    );
    play.game.kit.weapons.insert("weapon_crowbar".to_owned(), 0);
    play.game.kit.in_hands = Some("weapon_crowbar".to_owned());
    play.game.kit.has_suit = false;
    // Up to its mouth: the pull is so slow that this takes some seconds.
    let up = look(-90.0, 0.0, 0.0);
    play.run(up, 7.3);
    let height = play.player.feet().z;
    assert!(height > 380.0, "{height}");
    let before = play.game.kit.health;
    let id = only(&play, BARNACLE);
    play.game.wants.attack = true;
    play.run(up, 0.02);
    assert!(play.game.find(BARNACLE).is_empty(), "one blow is enough");
    let log = watch(&mut play, up, 2.0);
    assert!(play.player.is_on_floor());
    // From this height it would be nearly half of all health.
    assert_eq!(
        blows(&log).iter().map(|own| own.1).collect::<Vec<_>>(),
        [10.0]
    );
    assert_eq!(play.game.kit.health, before - 10.0);
    assert_eq!(play.count("log.dead()"), 1);
    assert!(play.game.whereabouts(id).is_some(), "it hangs there still");
    // The next fall is an ordinary one.
    play.player
        .teleport(dvec3(500.0, 0.0, 420.0), DVec3::ZERO, &play.game.world);
    let log = watch(&mut play, IDLE, 2.0);
    assert!(blows(&log)[0].1 > 30.0, "{:?}", blows(&log));
}

#[test]
fn a_tongue_that_has_lost_somebody_needs_a_while() {
    let keys = [("targetname", "one"), HANGING[0]];
    let mut play = play(
        [0.0; 3],
        Vec::new(),
        &[],
        &[thing(BARNACLE, "0 0 300", &keys)],
    );
    play.wait(1.0);
    // The player gets away by leaving the game for a moment.
    play.player.start_flying();
    play.wait(0.02);
    play.player
        .teleport(dvec3(0.0, 0.0, 0.1), DVec3::ZERO, &play.game.world);
    play.player.stop_flying(&play.game.world);
    let caught = |play: &Play| play.player.feet().z > 1.0;
    play.wait(0.2);
    assert!(!caught(&play), "the tongue is not down again");
    assert!(tongue(&play) < 283.0);
    play.wait(2.5);
    assert!(caught(&play));
}

#[test]
fn a_barnacle_without_a_tongue_waits_for_a_signal() {
    let keys = [("targetname", "one"), ("spawnflags", "131072")];
    let auto = vec![
        ("classname", "logic_auto"),
        ("OnMapSpawn", "one,DropTongue,,1,-1"),
    ];
    let mut play = play(
        [0.0; 3],
        Vec::new(),
        &[],
        &[thing(BARNACLE, "0 0 300", &keys), auto],
    );
    play.wait(0.9);
    assert!(play.player.is_on_floor());
    assert_near(tongue(&play), 36.0, 0.5);
    // It comes down 60 units in a second.
    play.wait(1.1);
    assert_near(tongue(&play), 96.0, 2.0);
    play.wait(4.5);
    assert!(!play.player.is_on_floor());
}

#[test]
fn a_barnacle_eats_enemies_and_spits_things_out() {
    let entities = [
        thing(BARNACLE, "0 0 200", HANGING),
        thing(POLICE, "0 0 1", &[("OnDeath", "log,Eaten,,0,-1")]),
        thing(BARNACLE, "500 0 200", HANGING),
        // Its own kind is left alone.
        thing(CRAB, "500 0 1", &[]),
        thing(BARNACLE, "900 0 200", HANGING),
        thing(
            "func_physbox",
            "1200 0 0",
            &[
                ("model", "*2"),
                ("targetname", "crate"),
                ("massscale", "0.1"),
            ],
        ),
        // This one lies below the tongue from the start: it is the floor there.
        thing(BARNACLE, "-900 0 200", HANGING),
        thing(
            "func_physbox",
            "0 0 0",
            &[("model", "*1"), ("targetname", "box")],
        ),
        thing(
            "point_teleport",
            "900 0 40",
            &[("target", "crate"), ("targetname", "throw")],
        ),
        // Too heavy for a tongue.
        thing(BARNACLE, "1500 0 200", HANGING),
        thing(
            "func_physbox",
            "1800 0 0",
            &[("model", "*2"), ("targetname", "safe")],
        ),
        thing(
            "point_teleport",
            "1500 0 40",
            &[("target", "safe"), ("targetname", "throw")],
        ),
        vec![
            ("classname", "logic_auto"),
            ("OnMapSpawn", "throw,Teleport,,1,-1"),
        ],
    ];
    let lying: Boxes = vec![[[-910.0, -10.0, 0.0], [-890.0, 10.0, 20.0]]];
    let loose: Boxes = vec![[[-10.0, -10.0, 0.0], [10.0, 10.0, 20.0]]];
    let mut play = play([-1500.0, 0.0, 0.0], Vec::new(), &[lying, loose], &entities);
    let height = |play: &Play, name: &str| {
        let id = play.game.find(name)[0];
        play.game.whereabouts(id).unwrap().bounds[0].z
    };
    let crate_height = |play: &Play| height(play, "crate");
    play.wait(1.0);
    assert!(feet(&play, POLICE).z > 30.0);
    play.wait(0.5);
    assert!((60.0..80.0).contains(&crate_height(&play)));
    assert_near(feet(&play, CRAB).z, 0.0, 0.1);
    play.wait(1.5);
    assert_near(crate_height(&play), 200.0 - 36.0 - 20.0, 1.5);
    assert_near(height(&play, "box"), 0.0, 0.1);
    assert_near(height(&play, "safe"), 0.0, 0.1);
    play.wait(4.0);
    assert_eq!(play.count("log.eaten()"), 1);
    assert!(play.game.find(POLICE).is_empty());
    assert_near(crate_height(&play), 0.0, 0.1);
    // The crate lies below the tongue now, and is left there.
    play.wait(4.0);
    assert_near(crate_height(&play), 0.0, 0.1);
    assert_eq!(play.count("log.dead()"), 0);
}

/// `docs/behaviour/enemies.md`, 9: whatever is no number counts as the usual one.
#[test]
fn numbers_of_the_map_that_are_none_give_the_usual_ones() {
    for rest in ["", "abc", "nan", "inf", "-5", "1e99", "1e9"] {
        let own = thing(BARNACLE, "0 0 200", &[("RestDist", rest)]);
        let mut play = play([400.0, 0.0, 0.0], Vec::new(), &[], &[own]);
        play.wait(0.1);
        // The last one is a number, and means that there is no tongue.
        let length = if rest == "1e9" { 36.0 } else { 184.0 };
        assert_near(tongue(&play), length, 0.5);
    }
}

// Zombie.

const ZOMBIE_AHEAD: &[(&str, &str)] = &[("angles", "0 180 0")];

/// Fire lights a zombie, and nothing puts it out but water (`docs/behaviour/weapons.md`, 6.8).
#[test]
fn whoever_burns_dies_of_it() {
    let burns = |class: &'static str| {
        let own = thing(
            class,
            "600 0 1",
            &[("targetname", "own"), ("OnIgnite", "log,Lit,,0,-1")],
        );
        let mut play = play([-900.0, 0.0, 0.0], Vec::new(), &[], &[own]);
        play.wait(0.1);
        let id = only(&play, class);
        hit(&mut play, id, 1.0, harm::FIRE);
        let is_lit = play.game.flames(1.0).count() == 1;
        let log = watch(&mut play, IDLE, 20.0);
        let steps = play.count("log.lit()");
        (is_lit, steps, play.game.find("own").is_empty(), log)
    };
    // 50 of health, and 3 less in each second.
    let (is_lit, times, is_dead, log) = burns(ZOMBIE);
    assert!(is_lit && is_dead && times == 1);
    assert_eq!(sounds(&log, "Zombie.Die").len(), 1);
    // A policeman only feels the blow.
    let (is_lit, times, is_dead, _) = burns(POLICE);
    assert!(!is_lit && !is_dead && times == 0);
}

#[test]
fn a_signal_lights_a_policeman_who_screams() {
    let own = thing(POLICE, "600 0 1", &[("targetname", "own")]);
    let auto = vec![
        ("classname", "logic_auto"),
        ("OnMapSpawn", "own,Ignite,,1,-1"),
    ];
    let things = [own, auto];
    let mut play = play([-900.0, 0.0, 0.0], Vec::new(), &[], &things);
    let log = watch(&mut play, IDLE, 18.0);
    let screams = sounds(&log, "NPC_MetroPolice.OnFireScream");
    assert_eq!(screams.len(), 1);
    // 40 of health, and 3 less in each second.
    let dies = sounds(&log, "metropolice_die");
    assert_eq!(dies.len(), 1);
    assert_near(dies[0] - screams[0], 14.0, 0.1);
    // The body smoulders for a while.
    assert_eq!(play.game.flames(1.0).count(), 1);
    play.wait(3.0);
    assert_eq!(play.game.flames(1.0).count(), 0);

    // Water puts him out at once.
    let mut map = map(Vec::new(), &[], &things);
    map.leaves.iter_mut().for_each(|leaf| leaf.contents |= 0x20);
    let mut wet = play_map([-900.0, 0.0, 0.0], map);
    wet.wait(1.5);
    assert_eq!(wet.count("own.ignite()"), 1);
    assert_eq!(wet.game.flames(1.0).count(), 0);
}

#[test]
fn a_burning_zombie_walks_in_its_own_way() {
    let zombie = [thing(ZOMBIE, "300 0 1", ZOMBIE_AHEAD)];
    let walked = |burns: bool| {
        let mut play = play([0.0; 3], Vec::new(), &[], &zombie);
        play.wait(1.5);
        if burns {
            let id = only(&play, ZOMBIE);
            hit(&mut play, id, 1.0, harm::FIRE);
        }
        play.wait(1.0);
        let from = feet(&play, ZOMBIE).x;
        play.wait(1.0);
        from - feet(&play, ZOMBIE).x
    };
    assert_near(walked(false), 50.0, 2.0);
    assert_near(walked(true), 25.0, 2.0);
}

/// The one hand takes 12 by the numbers of the game, both take 25 by those of the engine.
#[test]
fn a_zombie_walks_to_the_player_and_strikes() {
    let mut play = play(
        [0.0; 3],
        Vec::new(),
        &[],
        &[thing(ZOMBIE, "200 0 1", ZOMBIE_AHEAD)],
    );
    play.wait(1.5);
    let x = feet(&play, ZOMBIE).x;
    assert_near(x, 200.0 - 50.0, 15.0);
    let log = watch(&mut play, IDLE, 9.0);
    let (cries, hits) = (sounds(&log, "Zombie.Attack"), blows(&log));
    assert!(hits.len() >= 2 && hits.len() == sounds(&log, "Zombie.AttackHit").len());
    for ((time, amount), cry) in hits.iter().zip(&cries) {
        assert!([12.0, 25.0].contains(amount), "{amount}");
        // The events of the movement.
        assert_near(time - cry, 0.7, 0.011);
    }
    assert!(!play.game.is_dead());
    // It lunges with some of its blows, but neither walks into the player nor pushes.
    assert!(feet(&play, ZOMBIE).x > 20.0);
    assert!(play.player.feet().truncate().length() < 0.01);
}

/// Scenario "Удар зомби": half a second after the cry the player steps back.
#[test]
fn whoever_steps_back_after_the_cry_is_not_hit() {
    let mut play = play(
        [0.0; 3],
        Vec::new(),
        &[],
        &[thing(ZOMBIE, "60 0 1", ZOMBIE_AHEAD)],
    );
    let mut log = Vec::new();
    while sounds(&log, "Zombie.Attack").is_empty() {
        log = watch(&mut play, IDLE, 0.01);
    }
    // Backwards at an ordinary walk.
    let log = watch(&mut play, look(0.0, 0.0, -1.0), 0.5);
    let rest = watch(&mut play, IDLE, 0.6);
    assert!(blows(&log).is_empty() && blows(&rest).is_empty());
    assert_eq!(sounds(&rest, "Zombie.AttackMiss").len(), 1);
}

#[test]
fn a_zombie_does_not_strike_through_a_wall() {
    let wall: Boxes = vec![[[24.0, -100.0, 0.0], [26.0, 100.0, 50.0]]];
    // Low enough to look over, high enough to hide the chest.
    let mut play = play(
        [0.0; 3],
        wall,
        &[],
        &[thing(ZOMBIE, "45 0 1", ZOMBIE_AHEAD)],
    );
    let log = watch(&mut play, IDLE, 5.0);
    assert!(!sounds(&log, "Zombie.Attack").is_empty());
    assert!(blows(&log).is_empty(), "{:?}", blows(&log));
}

/// "Голова за жизнь зомби получила 10 и больше, либо убил взрыв или огонь: хедкраб мёртв. Иначе он отцепляется
/// всегда".
#[test]
fn headcrabs_get_away_unless_they_were_hit() {
    let crabs = |kind, head: f64| {
        let origins = (0..4).map(|n| format!("{} 900 1", n * 45 - 900));
        let zombies: Vec<_> = origins.map(|own| thing(ZOMBIE, own.leak(), &[])).collect();
        let mut play = play([0.0; 3], Vec::new(), &[], &zombies);
        for id in play.game.find(ZOMBIE) {
            hit(&mut play, id, head, harm::BULLET | harm::HEAD);
            assert!(hit(&mut play, id, 100.0, kind));
        }
        play.wait(1.5);
        assert_in_the_open(&mut play);
        let bare = play.game.placed(1.0);
        let bare = bare.filter(|own| own.movement.is_some_and(|(name, _)| name == "without_crab"));
        let count = play.game.find(CRAB).len();
        assert_eq!(bare.count(), count);
        count
    };
    // `sk_npc_head` 3 comes on top.
    assert_eq!(crabs(harm::BULLET, 29.0), 4);
    assert_eq!(crabs(harm::BULLET, 30.0), 0);
    assert_eq!(crabs(harm::BULLET | harm::HEAD, 0.0), 0);
    assert_eq!(crabs(harm::BLAST, 0.0), 0);
    assert_eq!(crabs(harm::FIRE, 0.0), 0);
}

/// A third of the health in one blow stops it for a moment.
/// It has heard the player and stands before a closed door. When that opens, it goes on.
#[test]
fn a_zombie_pounds_on_a_closed_door() {
    let wall: Boxes = vec![
        [[190.0, -600.0, 0.0], [210.0, -40.0, 300.0]],
        [[190.0, 40.0, 0.0], [210.0, 600.0, 300.0]],
        [[190.0, -40.0, 100.0], [210.0, 40.0, 300.0]],
    ];
    let door: Boxes = vec![[[195.0, -40.0, 0.0], [205.0, 40.0, 100.0]]];
    let keys = [
        ("model", "*1"),
        ("targetname", "door"),
        ("movedir", "0 90 0"),
        ("speed", "200"),
        ("wait", "-1"),
    ];
    let things = [
        thing("func_door", "0 0 0", &keys),
        thing(ZOMBIE, "300 0 1", &[("angles", "0 180 0")]),
    ];
    let mut play = play([0.0; 3], wall, &[door], &things);
    let id = only(&play, ZOMBIE);
    hit(&mut play, id, 1.0, harm::BULLET);
    let log = endure(&mut play, 6.0);
    let pounds = sounds(&log, "NPC_BaseZombie.PoundDoor");
    // Twice in each circle.
    assert!((5..=9).contains(&pounds.len()), "{pounds:?}");
    let before = feet(&play, ZOMBIE);
    assert!((210.0..235.0).contains(&before.x), "{before}");
    play.game.signal("door", "Open");
    let log = endure(&mut play, 6.0);
    assert!(sounds(&log, "NPC_BaseZombie.PoundDoor").len() <= 1);
    assert!(!blows(&log).is_empty());
}

/// It sends what stands in its way to the player, if it is not too heavy, and not all the time.
#[test]
fn a_zombie_swats_things_at_the_player() {
    let swats = |mass| {
        let own = [("model", "*1"), ("targetname", "box"), ("massscale", mass)];
        let things = [
            thing("func_physbox", "240 0 0", &own),
            thing(ZOMBIE, "300 0 1", ZOMBIE_AHEAD),
            thing(
                "point_teleport",
                "240 0 1",
                &[("target", "box"), ("targetname", "back")],
            ),
        ];
        let loose: Boxes = vec![[[-12.0, -20.0, 0.0], [12.0, 20.0, 40.0]]];
        let mut play = play([0.0; 3], Vec::new(), &[loose], &things);
        let mut nearest = f64::MAX;
        let mut times = Vec::new();
        for _ in 0..1000 {
            let log = watch(&mut play, IDLE, 0.01);
            times.extend(sounds(&log, "NPC_BaseZombie.Swat"));
            let place = feet(&play, "func_physbox");
            assert!(
                place.x > 100.0 || nearest <= 100.0 || place.z > 5.0,
                "it flies"
            );
            nearest = nearest.min(place.x);
            // As soon as it has come to the player it lies before the zombie again.
            if place.x < 60.0 {
                play.game.signal("back", "Teleport");
            }
        }
        assert_in_the_open(&mut play);
        (times, nearest)
    };
    let (times, nearest) = swats("0.05");
    assert!(times.len() == 2 && nearest < 60.0, "{times:?} {nearest}");
    assert_near(times[1] - times[0], 3.0, 0.1);
    let (times, nearest) = swats("1");
    assert!(times.is_empty() && nearest > 100.0, "{times:?} {nearest}");
}

#[test]
fn a_heavy_blow_interrupts_a_zombie() {
    let mut play = play(
        [0.0; 3],
        Vec::new(),
        &[],
        &[thing(ZOMBIE, "50 0 1", ZOMBIE_AHEAD)],
    );
    let mut log = Vec::new();
    while sounds(&log, "Zombie.Attack").is_empty() {
        log = watch(&mut play, IDLE, 0.01);
    }
    let id = only(&play, ZOMBIE);
    hit(&mut play, id, 21.0, harm::BULLET);
    let log = watch(&mut play, IDLE, 1.0);
    assert!(blows(&log).is_empty());
    assert!(
        !blows(&watch(&mut play, IDLE, 1.5)).is_empty(),
        "it goes on"
    );
}

// Headcrab.

/// It runs until the player is within the reach of its jump.
#[test]
fn a_headcrab_jumps_from_200_units() {
    let mut play = play(
        [0.0; 3],
        Vec::new(),
        &[],
        &[thing(CRAB, "250 0 1", ZOMBIE_AHEAD)],
    );
    while sounds(&watch(&mut play, IDLE, 0.01), "NPC_HeadCrab.Attack").is_empty() {
        assert!(play.game.time(1.0) < 10.0, "it does not jump");
    }
    assert_near(feet(&play, CRAB).x, 199.0, 2.0);
}

#[test]
fn a_headcrab_jumps_bites_once_and_rests() {
    let mut play = play(
        [0.0; 3],
        Vec::new(),
        &[],
        &[thing(CRAB, "220 0 1", ZOMBIE_AHEAD)],
    );
    let log = watch(&mut play, IDLE, 12.0);
    let (jumps, bites) = (sounds(&log, "NPC_HeadCrab.Attack"), blows(&log));
    assert!(jumps.len() >= 3, "{jumps:?}");
    assert!(bites.iter().all(|(_, amount)| *amount == 5.0));
    // The crouch, the flight and the pause.
    assert!(
        jumps.windows(2).all(|own| own[1] - own[0] > 1.5),
        "{jumps:?}"
    );
    let bites_after = |jump: &f64| {
        let is_after = |bite: &&(f64, f64)| (0.2..1.2).contains(&(bite.0 - jump));
        bites.iter().filter(is_after).count()
    };
    let counts: Vec<_> = jumps[..jumps.len() - 1].iter().map(bites_after).collect();
    assert!(counts.iter().all(|count| *count == 1), "{counts:?}");
    assert_in_the_open(&mut play);
}

/// From wherever it comes, and however near it is after that.
#[test]
fn one_jump_is_one_bite() {
    for distance in (50..250).step_by(10) {
        let origin = format!("{distance} 0 1").leak();
        let mut play = play(
            [0.0; 3],
            Vec::new(),
            &[],
            &[thing(CRAB, origin, ZOMBIE_AHEAD)],
        );
        let log = watch(&mut play, IDLE, 2.0);
        assert_eq!(sounds(&log, "NPC_HeadCrab.Attack").len(), 1);
        assert_eq!(blows(&log).len(), 1, "from {distance}");
    }
}

#[test]
fn whoever_steps_aside_is_not_bitten() {
    let mut play = play(
        [0.0; 3],
        Vec::new(),
        &[],
        &[thing(CRAB, "250 0 1", ZOMBIE_AHEAD)],
    );
    let mut log = Vec::new();
    while sounds(&log, "NPC_HeadCrab.Attack").is_empty() {
        log = watch(&mut play, IDLE, 0.01);
    }
    let log = watch(&mut play, walk(90.0), 1.1);
    assert!(blows(&log).is_empty(), "{:?}", blows(&log));
}

#[test]
fn a_buried_headcrab_is_not_there_until_it_hears_somebody() {
    let keys = [("angles", "0 180 0"), ("startburrowed", "1")];
    let mut play = play([0.0; 3], Vec::new(), &[], &[thing(CRAB, "600 0 1", &keys)]);
    play.wait(1.5);
    assert_eq!(play.game.placed(1.0).count(), 0);
    let body = Body {
        width: 30.0,
        height: 70.0,
    };
    assert!(play.game.world.is_free(body, dvec3(600.0, 0.0, 0.1)));
    let far = |play: &Play| 600.0 - play.player.feet().x;
    let mut log = Vec::new();
    while sounds(&log, "NPC_HeadCrab.BurrowOut").is_empty() {
        assert!(far(&play) > 200.0, "it does not hear");
        log = watch(&mut play, walk(0.0), 0.1);
    }
    // Somebody who walks is not so loud.
    assert!(far(&play) < 260.0, "{}", far(&play));
    assert_eq!(play.game.placed(1.0).count(), 1);
    let log = watch(&mut play, IDLE, 4.0);
    assert!(!blows(&log).is_empty());
}

/// It has lost the player, who is far away, and the map has a hole for it near.
#[test]
fn a_headcrab_without_a_foe_digs_itself_in_again() {
    let hint = thing("info_node_hint", "500 300 0", &[("hinttype", "450")]);
    let other = thing("info_node_hint", "450 100 0", &[("hinttype", "100")]);
    let keys = [("angles", "0 180 0")];
    let entities = [thing(CRAB, "500 0 1", &keys), hint, other];
    let mut play = play([300.0, 0.0, 0.0], Vec::new(), &[], &entities);
    play.wait(1.0);
    assert_eq!(play.game.enemies().count(), 1);
    let far = dvec3(-1900.0, 1500.0, 0.1);
    play.player.teleport(far, DVec3::ZERO, &play.game.world);
    // It searches where it saw the player, looks around there, and goes to the hole.
    let mut log = Vec::new();
    for _ in 0..40 {
        log.extend(watch(&mut play, look(0.0, 90.0, 0.0), 1.0));
    }
    assert_eq!(sounds(&log, "NPC_HeadCrab.BurrowIn").len(), 1);
    assert_eq!(play.game.enemies().count(), 0, "it is in the ground");
    let id = only(&play, CRAB);
    let place = play.game.whereabouts(id).unwrap().bounds[0].truncate();
    assert!(place.distance(glam::dvec2(500.0, 300.0)) < 40.0, "{place}");
    // And comes out again for somebody whom it hears.
    play.player
        .teleport(dvec3(580.0, 430.0, 0.1), DVec3::ZERO, &play.game.world);
    play.wait(3.0);
    assert_eq!(play.game.enemies().count(), 0, "nobody walks");
    play.run(walk(0.0), 0.5).wait(3.0);
    assert_eq!(play.game.enemies().count(), 1);
}

/// It does not matter how near the player hides.
#[test]
fn a_headcrab_digs_itself_in_where_a_hole_is_open() {
    let hint = |place, more: &[(&'static str, &'static str)]| {
        thing(
            "info_node_hint",
            place,
            &[&[("hinttype", "450")], more].concat(),
        )
    };
    let keys = [("angles", "0 180 0")];
    // The nearer hole is shut.
    let entities = [
        thing(CRAB, "500 0 1", &keys),
        hint("500 300 0", &[]),
        hint("500 200 0", &[("StartHintDisabled", "1")]),
    ];
    let wall = vec![[[-20.0, -1000.0, 0.0], [0.0, 1000.0, 300.0]]];
    let mut play = play([300.0, 0.0, 0.0], wall, &[], &entities);
    play.wait(1.0);
    let hides = dvec3(-100.0, 0.0, 0.1);
    play.player.teleport(hides, DVec3::ZERO, &play.game.world);
    let log = watch(&mut play, look(0.0, 90.0, 0.0), 30.0);
    assert_eq!(sounds(&log, "NPC_HeadCrab.BurrowIn").len(), 1);
    let place = feet(&play, CRAB).truncate();
    assert!(place.distance(glam::dvec2(500.0, 300.0)) < 40.0, "{place}");
}

/// It falls on the head of the player, and does not stay there.
#[test]
fn a_headcrab_slides_off_the_player() {
    let mut play = play([0.0; 3], Vec::new(), &[], &[thing(CRAB, "0 0 150", &[])]);
    endure(&mut play, 2.0);
    let end = feet(&play, CRAB).z;
    assert!(end < 60.0, "{end}");
}

// Manhack.

#[test]
fn a_manhack_cuts_and_leaps_back() {
    let mut play = play(
        [0.0; 3],
        Vec::new(),
        &[],
        &[thing(MANHACK, "400 0 100", ZOMBIE_AHEAD)],
    );
    let mut log = Vec::new();
    for _ in 0..60 {
        log.extend(watch(&mut play, IDLE, 0.1));
        assert_in_the_open(&mut play);
        play.game.kit.health = 100.0;
    }
    let cuts = blows(&log);
    assert!((3..=8).contains(&cuts.len()), "{cuts:?}");
    assert!(cuts.iter().all(|(_, amount)| *amount == 20.0));
    assert!(cuts.windows(2).all(|own| own[1].0 - own[0].0 >= 0.795));
    let hums = |name: &str| {
        let is_it = |event: &Event| matches!(event, Event::Hums(own) if own == name);
        log.iter().filter(|(.., event)| is_it(event)).count()
    };
    assert_eq!(hums("NPC_Manhack.BladeSound"), 1);
}

/// In a chamber it cannot leap back, and waits for its next cut all the same.
#[test]
fn a_manhack_in_a_chamber_cuts_no_faster() {
    let chamber: Boxes = vec![
        [[-40.0, -40.0, 0.0], [70.0, -20.0, 90.0]],
        [[-40.0, 20.0, 0.0], [70.0, 40.0, 90.0]],
        [[-40.0, -40.0, 0.0], [-20.0, 40.0, 90.0]],
        [[50.0, -40.0, 0.0], [70.0, 40.0, 90.0]],
        [[-40.0, -40.0, 80.0], [70.0, 40.0, 90.0]],
    ];
    let own = thing(MANHACK, "36 0 50", ZOMBIE_AHEAD);
    let mut play = play([0.0; 3], chamber, &[], &[own]);
    let log = watch(&mut play, IDLE, 3.5);
    let cuts = blows(&log);
    assert!(cuts.len() >= 3, "{cuts:?}");
    assert!(
        cuts.windows(2).all(|own| own[1].0 - own[0].0 >= 0.795),
        "{cuts:?}"
    );
}

/// It sees the player past the edge of a wall, but its blades do not get past it.
#[test]
fn the_blades_of_a_manhack_leave_marks_and_sparks() {
    let wall: Boxes = vec![[[100.0, 6.0, 0.0], [120.0, 300.0, 200.0]]];
    let own = thing(MANHACK, "250 0 64", ZOMBIE_AHEAD);
    let mut play = play([0.0; 3], wall, &[], &[own]);
    let mut met = None;
    for _ in 0..500 {
        let log = watch(&mut play, IDLE, 0.01);
        let strike = log.iter().find_map(|(_, _, event)| match event {
            Event::Struck(strike) => Some(*strike),
            _ => None,
        });
        if let Some(strike) = strike {
            assert_eq!(sounds(&log, "NPC_Manhack.Grind").len(), 1);
            met = Some(strike);
            break;
        }
    }
    let strike = met.expect("it meets the wall");
    assert_eq!((strike.leaves, strike.thing), (Some("manhackcut"), None));
    assert_near(strike.place.x, 120.0, 0.5);
    let sparks: Vec<_> = play.game.sparks().collect();
    assert_eq!(sparks.len(), 1);
    assert!(sparks[0].1.x > 0.9, "away from the wall");
    // They are particles that fly up in their own space.
    let sources: Vec<_> = play.game.flames(1.0).collect();
    assert_eq!(sources.len(), 1);
    assert!(sources[0].place.matrix3.z_axis.x > 0.9);
    play.wait(0.5);
    assert_eq!(play.game.sparks().count(), 0);
}

/// Around a wall it finds the way over the nodes of the map: with the bit for that those in the air,
/// and otherwise those on the ground, high above them.
#[test]
fn a_manhack_flies_over_the_nodes_of_the_map() {
    // The way in the air leads over the wall, that on the ground around its end.
    let wall: Boxes = vec![[[190.0, -1500.0, 0.0], [210.0, 500.0, 300.0]]];
    let go = |flags: &'static str, has_nodes: bool| {
        let keys = [("angles", "0 180 0"), ("spawnflags", flags)];
        let own = thing(MANHACK, "400 0 64", &keys);
        let mut play = play([0.0; 3], wall.clone(), &[], &[own]);
        if has_nodes {
            let air = [
                [400.0, 0.0, 200.0],
                [300.0, 0.0, 400.0],
                [100.0, 0.0, 400.0],
                [60.0, 0.0, 150.0],
            ];
            let ground = [
                [400.0, 100.0, 0.0],
                [300.0, 600.0, 0.0],
                [100.0, 600.0, 0.0],
                [60.0, 100.0, 0.0],
            ];
            let all = |places: [[f32; 3]; 4]| places.map(Some).to_vec();
            let links = || vec![[0, 1], [1, 2], [2, 3]];
            play.game.timing.graph = Some(Graph {
                nodes: all(ground),
                links: links(),
            });
            play.game.timing.air = Some(Graph {
                nodes: all(air),
                links: links(),
            });
        }
        let id = only(&play, MANHACK);
        hit(&mut play, id, 1.0, harm::BULLET);
        let (mut highest, mut farthest) = (0.0_f64, 0.0_f64);
        let mut hurt = 0;
        for _ in 0..120 {
            let log = watch(&mut play, IDLE, 0.1);
            hurt += blows(&log).len();
            play.game.kit.health = 100.0;
            if hurt == 0 {
                let place = feet(&play, MANHACK);
                highest = highest.max(place.z);
                farthest = farthest.max(place.y);
            }
        }
        (hurt > 0, highest, farthest)
    };
    let (arrives, highest, farthest) = go("262144", true);
    assert!(
        arrives && highest > 280.0 && farthest < 300.0,
        "{highest} {farthest}"
    );
    let (arrives, highest, farthest) = go("0", true);
    assert!(
        arrives && highest < 200.0 && farthest > 500.0,
        "{highest} {farthest}"
    );
    assert!(!go("262144", false).0);
}

/// As in the hall of `d2_prison_07`: above something wide no node can be reached. From where it has come one can.
#[test]
fn a_manhack_without_a_way_goes_back_to_where_it_had_one() {
    let roof: Boxes = vec![[[-400.0, -400.0, 300.0], [400.0, 400.0, 310.0]]];
    let keys = [("spawnflags", "262144"), ("squadname", "swarm")];
    let own = thing(MANHACK, "-600 0 350", &keys);
    // It hears where the player is now.
    let eyes = [("starton", "1"), ("squadname", "swarm")];
    let eyes = thing("npc_enemyfinder", "0 0 200", &eyes);
    let mut play = play([0.0, 0.0, 311.0], roof, &[], &[own, eyes]);
    let air = [
        [-600.0, 0.0, 200.0],
        [-600.0, 0.0, 60.0],
        [-300.0, 0.0, 60.0],
    ];
    play.game.timing.air = Some(Graph {
        nodes: air.map(Some).to_vec(),
        links: vec![[0, 1], [1, 2]],
    });
    let hurts = |seconds: f64, play: &mut Play| {
        let mut count = 0;
        for _ in 0..(seconds * 10.0) as usize {
            play.game.kit.health = 100.0;
            count += blows(&watch(play, IDLE, 0.1)).len();
        }
        count
    };
    assert!(hurts(6.0, &mut play) > 0);
    let world = &play.game.world;
    play.player.teleport(DVec3::ZERO, DVec3::ZERO, world);
    assert!(hurts(20.0, &mut play) > 0, "{}", feet(&play, MANHACK));
}

#[test]
fn three_blows_with_the_crowbar_burst_a_manhack_and_each_sends_it_away() {
    let mut play = play(
        [0.0; 3],
        Vec::new(),
        &[],
        &[thing(MANHACK, "60 0 64", ZOMBIE_AHEAD)],
    );
    let id = only(&play, MANHACK);
    let mut last = 0.0;
    for blow in 1..=3 {
        play.wait(0.05);
        let is_end = hit(&mut play, id, 10.0, harm::CLUB);
        assert_eq!(is_end, blow == 3);
        last = play.game.time(1.0);
        if !is_end {
            let before = play.game.whereabouts(id).unwrap().bounds[0];
            play.wait(0.3);
            let way = play.game.whereabouts(id).unwrap().bounds[0] - before;
            assert!(way.x > 60.0, "{way}");
            // Back to where the player can reach it.
            play.wait(1.5);
        }
    }
    assert!(
        last > 0.0 && play.game.placed(1.0).count() == 0,
        "nothing is left of it"
    );
    // One that is shot falls.
    let mut shot = self::play(
        [0.0; 3],
        Vec::new(),
        &[],
        &[thing(MANHACK, "300 0 90", &[])],
    );
    let id = only(&shot, MANHACK);
    assert!(hit(&mut shot, id, 30.0, harm::BULLET));
    shot.wait(1.0);
    let own = shot.game.placed(1.0).next().unwrap();
    assert!((0.0..12.0).contains(&own.origin.z), "{}", own.origin);
}

#[test]
fn a_folded_manhack_waits_for_its_signal() {
    let keys = [
        ("angles", "0 180 0"),
        ("targetname", "one"),
        ("spawnflags", "65536"),
    ];
    let auto = vec![
        ("classname", "logic_auto"),
        ("OnMapSpawn", "one,Unpack,,1,-1"),
    ];
    let mut play = play(
        [0.0; 3],
        Vec::new(),
        &[],
        &[thing(MANHACK, "200 0 30", &keys), auto],
    );
    let start = feet(&play, MANHACK);
    // It unfolds for one second and a half.
    play.wait(2.4);
    assert_eq!(feet(&play, MANHACK), start);
    assert!(!blows(&watch(&mut play, IDLE, 3.0)).is_empty());
}

// Together with the rest of the map.

/// "Враг, погибший в сцене, не останавливает сцену", and nobody disturbs those who are led.
#[test]
fn a_script_leads_an_enemy_and_goes_on_without_it() {
    let script = vec![
        ("classname", "scripted_sequence"),
        ("targetname", "script"),
        ("m_iszEntity", "guard"),
        ("m_iszPlay", "wave"),
        ("origin", "300 0 0"),
        ("angles", "0 180 0"),
        ("OnBeginSequence", "log,Begin,,0,-1"),
        ("OnEndSequence", "log,End,,0,-1"),
    ];
    let auto = vec![
        ("classname", "logic_auto"),
        ("OnMapSpawn", "script,BeginSequence,,0,-1"),
    ];
    let guard = |class| {
        thing(
            class,
            "300 0 1",
            &[("angles", "0 180 0"), ("targetname", "guard")],
        )
    };
    let mut led = play(
        [0.0; 3],
        Vec::new(),
        &[],
        &[guard(POLICE), script.clone(), auto.clone()],
    );
    let log = watch(&mut led, IDLE, 1.4);
    assert_eq!(alerts(&log), 0, "it is busy");
    let log = watch(&mut led, IDLE, 1.0);
    assert_eq!(alerts(&log), 1);
    assert_eq!((led.count("log.begin()"), led.count("log.end()")), (1, 1));

    let mut killed = play([0.0; 3], Vec::new(), &[], &[guard(POLICE), script, auto]);
    killed.wait(0.5);
    let id = only(&killed, POLICE);
    assert!(hit(&mut killed, id, 100.0, harm::BULLET));
    killed.wait(2.0);
    assert_eq!(
        (killed.count("log.begin()"), killed.count("log.end()")),
        (1, 1)
    );
}

/// A fight can be hard, but nobody is shut in by it: friends and enemies give way after a second.
#[test]
fn whoever_stands_in_a_passage_lets_the_player_out() {
    let through = |class, more: &[(&'static str, &'static str)]| {
        let own = thing(class, "100 0 1", more);
        let walls: Boxes = vec![
            [[60.0, -300.0, 0.0], [140.0, -20.0, 200.0]],
            [[60.0, 20.0, 0.0], [140.0, 300.0, 200.0]],
        ];
        let mut play = play([0.0; 3], walls, &[], &[own]);
        play.run(walk(0.0), 1.0);
        assert!(play.player.feet().x < 100.0);
        play.run(walk(0.0), 3.0);
        play.player.feet().x > 150.0
    };
    for own in [POLICE, ZOMBIE] {
        assert!(through(own, &[("relationship", "!player D_LI 1")]), "{own}");
        assert!(through(own, &[]), "{own}");
    }
}

/// A yard with walls, steps and a pit, and some of every kind. The player runs around in it.
fn battle() -> Play {
    let mut walls: Boxes = vec![
        [[-600.0, -600.0, 0.0], [-580.0, 600.0, 300.0]],
        [[580.0, -600.0, 0.0], [600.0, 600.0, 300.0]],
        [[-600.0, -600.0, 0.0], [600.0, -580.0, 300.0]],
        [[-600.0, 580.0, 0.0], [600.0, 600.0, 300.0]],
        [[-600.0, -600.0, 300.0], [600.0, 600.0, 320.0]],
    ];
    for n in 0..12 {
        let x = f64::from(n % 4) * 260.0 - 420.0;
        let y = f64::from(n / 4) * 300.0 - 330.0;
        walls.push([[x, y, 0.0], [x + 60.0, y + 14.0, 200.0]]);
        walls.push([[x - 60.0, y, 0.0], [x - 20.0, y + 60.0, f64::from(n) * 3.0]]);
    }
    let classes = [ZOMBIE, CRAB, MANHACK, POLICE];
    let mut entities: Vec<_> = (0..20)
        .map(|n| {
            let (x, y) = (n % 5 * 200 - 400, [-230, -120, 70, 390][n as usize / 5]);
            let height = if n % 4 == 2 { 90 } else { 1 };
            let origin = format!("{x} {y} {height}").leak();
            thing(classes[n as usize % 4], origin, &[("angles", "0 45 0")])
        })
        .collect();
    entities.push(thing(BARNACLE, "150 100 300", &[]));
    play([0.0, 0.0, 0.0], walls, &[], &entities)
}

/// So that nobody dies too soon, and in no other way than the player could.
fn fight(play: &mut Play, step: usize) -> u64 {
    let mut controls = walk((step / 60 * 77) as f32);
    controls.is_fast = step % 400 < 200;
    play.game.kit.health = 100.0;
    play.step(controls, false);
    let mut mix = 0_u64;
    for (id, _, feet, _) in play.game.enemies() {
        for value in feet.to_array() {
            mix = (mix ^ value.to_bits() ^ u64::from(id)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        }
    }
    mix ^ play.player.feet().x.to_bits() ^ play.game.events().len() as u64
}

/// The same steps give the same battle, in which nobody ends in a wall or below the floor.
#[test]
fn a_battle_can_be_repeated_and_nobody_leaves_the_map() {
    let run = |checks: bool| {
        let mut play = battle();
        let mut seen = Vec::new();
        for step in 0..1200 {
            seen.push(fight(&mut play, step));
            if checks && step % 5 == 0 {
                assert_in_the_open(&mut play);
            }
        }
        let count = play.game.enemies().count();
        assert!(count < 21, "nobody has died");
        seen
    };
    assert_eq!(run(true), run(false));
}

/// "Двадцать врагов и игрок за закрытой дверью: шаг игры не длиннее 4 мс".
#[test]
fn twenty_enemies_behind_a_closed_door_cost_little() {
    let walls: Boxes = vec![
        [[-20.0, -1000.0, 0.0], [0.0, -60.0, 300.0]],
        [[-20.0, 60.0, 0.0], [0.0, 1000.0, 300.0]],
        [[-20.0, -1000.0, 110.0], [0.0, 1000.0, 320.0]],
    ];
    let door: Boxes = vec![[[-18.0, -60.0, 0.0], [-2.0, 60.0, 110.0]]];
    let leaf = thing(
        "func_door",
        "0 0 0",
        &[("model", "*1"), ("movedir", "-90 0 0")],
    );
    let classes = [ZOMBIE, CRAB, MANHACK, POLICE];
    let mut entities: Vec<_> = (0..20)
        .map(|n| {
            let origin = format!("{} {} 40", 100 + n % 5 * 90, n / 5 * 100 - 150).leak();
            thing(classes[n as usize % 4], origin, &[("angles", "0 180 0")])
        })
        .collect();
    entities.push(leaf);
    let mut play = play([-100.0, 0.0, 0.0], walls, &[door], &entities);
    // The noise calls them to the door, where they press against it and each other.
    let mut running = walk(90.0);
    running.is_fast = true;
    play.run(running, 0.3).wait(1.0);
    // Other programs can take the processor away, so the best of some seconds counts.
    let second = |play: &mut Play| {
        let begin = std::time::Instant::now();
        play.wait(1.0);
        begin.elapsed().as_secs_f64() / 100.0
    };
    let best = (0..4)
        .map(|_| second(&mut play))
        .fold(f64::INFINITY, f64::min);
    assert!(best < 0.004, "a step takes {:.2} ms", best * 1000.0);
}

/// 2.3, rule 4: how far each kind of noise is heard. Nobody is seen: it looks away.
#[test]
fn how_far_a_noise_is_heard_depends_on_its_kind() {
    let heard = |far: f64, moves: Controls, blast: bool| {
        let place = format!("{far} 0 1").leak();
        let keys = [
            ("OnHearPlayer", "log,Step,,0,-1"),
            ("OnHearCombat", "log,Fight,,0,-1"),
        ];
        let mine = [("targetname", "mine"), ("iMagnitude", "1")];
        let mine = thing("env_explosion", "0 0 20", &mine);
        let mut play = play(
            [0.0; 3],
            Vec::new(),
            &[],
            &[thing(ZOMBIE, place, &keys), mine],
        );
        play.run(moves, 0.6);
        if blast {
            play.game.signal("mine", "Explode");
        }
        play.wait(0.4);
        (play.count("log.step()"), play.count("log.fight()"))
    };
    let runs = Controls {
        is_fast: true,
        ..walk(90.0)
    };
    assert_eq!([310.0, 400.0].map(|far| heard(far, runs, false).0), [1, 0]);
    let walks = walk(90.0);
    assert_eq!([225.0, 270.0].map(|far| heard(far, walks, false).0), [1, 0]);
    let ducks = Controls {
        crouch: true,
        ..walk(90.0)
    };
    assert_eq!([225.0, 270.0].map(|far| heard(far, ducks, false).0), [0, 0]);
    assert_eq!(heard(100.0, IDLE, false), (0, 0));
    assert_eq!([1350.0, 1450.0].map(|far| heard(far, IDLE, true).1), [1, 0]);
}

/// 2.3, rule 8: "держаться её, пока она жива и видна или пока не ранил кто-то другой".
#[test]
fn whoever_sees_its_foe_does_not_turn_to_a_nearer_one() {
    let things = [
        thing(ZOMBIE, "0 0 1", &[]),
        // He looks away.
        thing(
            "npc_metropolice",
            "-900 0 1",
            &[("targetname", "other"), ("angles", "0 180 0")],
        ),
        thing(
            "point_teleport",
            "150 100 1",
            &[("target", "other"), ("targetname", "brings")],
        ),
    ];
    let mut play = play([700.0, 0.0, 0.0], Vec::new(), &[], &things);
    play.wait(1.0);
    let id = only(&play, ZOMBIE);
    assert_eq!(play.game.foe_of(id), Some(PLAYER));
    play.game.signal("brings", "Teleport");
    play.wait(0.7);
    assert_eq!(play.game.foe_of(id), Some(PLAYER));
    let other = play.game.find("other")[0];
    let blow = Blow {
        amount: 1.0,
        kind: harm::CLAWS,
        from: Some(feet(&play, "npc_metropolice")),
        at: None,
        by: other,
    };
    play.game.hurt(id, blow);
    play.wait(0.1);
    assert_eq!(play.game.foe_of(id), Some(other));
}

/// "Приземление: один шаг полной громкостью".
#[test]
fn whoever_comes_down_is_heard_like_somebody_who_runs() {
    let heard = |place, height| {
        let keys = [("OnHearPlayer", "log,Step,,0,-1")];
        let zombie = thing(ZOMBIE, place, &keys);
        let mut play = play([0.0, 0.0, height], Vec::new(), &[], &[zombie]);
        play.wait(1.0).count("log.step()")
    };
    assert_eq!([heard("330 0 1", 40.0), heard("380 0 1", 40.0)], [1, 0]);
    assert_eq!(heard("330 0 1", 1.0), 0);
}

/// "Упавшая вещь считается, только если её за последние 5 с держал, бросил, толкнул или сбил пулей игрок. Сигнала
/// нет".
#[test]
fn a_thing_that_the_player_has_thrown_is_heard() {
    let comes = |by: Id| {
        let own = [("model", "*1"), ("targetname", "box")];
        let keys = [
            ("OnHearPlayer", "log,Step,,0,-1"),
            ("OnHearCombat", "log,Fight,,0,-1"),
        ];
        let things = [
            thing("func_physbox", "300 200 0", &own),
            thing(
                "point_teleport",
                "300 200 150",
                &[("target", "box"), ("targetname", "lifts")],
            ),
            thing(ZOMBIE, "400 0 1", &keys),
        ];
        let loose: Boxes = vec![[[-12.0, -12.0, 0.0], [12.0, 12.0, 24.0]]];
        let mut play = play([0.0; 3], Vec::new(), &[loose], &things);
        let id = play.game.find("box")[0];
        let blow = Blow {
            amount: 1.0,
            kind: harm::BLAST,
            from: Some(dvec3(300.0, 200.0, 0.0)),
            at: None,
            by,
        };
        play.wait(0.1);
        play.game.signal("lifts", "Teleport");
        play.wait(0.1);
        play.game.hurt(id, blow);
        play.wait(4.0);
        assert_eq!(play.count("log.step()") + play.count("log.fight()"), 0);
        feet(&play, ZOMBIE).distance(dvec3(400.0, 0.0, 0.0)) > 20.0
    };
    assert!(comes(PLAYER));
    assert!(!comes(Id::MAX), "nobody has thrown it");
}

/// "Нижней границы нет": standing right in front of its nose is not safe.
#[test]
fn a_headcrab_jumps_from_right_beside_somebody() {
    let mut play = play(
        [0.0; 3],
        Vec::new(),
        &[],
        &[thing(CRAB, "31 0 1", &[("angles", "0 180 0")])],
    );
    let log = watch(&mut play, IDLE, 3.0);
    assert!(!blows(&log).is_empty());
}

/// `docs/behaviour/map-logic.md`, 3.9: which of several places a maker takes, that a place rests afterwards, and
/// that nobody appears if none is left.
#[test]
fn a_maker_takes_the_place_that_its_keys_ask_for() {
    // The player looks along x.
    let made = |sight: &'static str, distance: &'static str, spots: &[&'static str]| {
        let keys = [
            ("targetname", "maker"),
            ("NPCType", CRAB),
            ("StartDisabled", "0"),
            ("SpawnFrequency", "0.5"),
            ("MaxNPCCount", "2"),
            ("MaxLiveChildren", "9"),
            ("DestinationGroup", "spot"),
            ("CriterionVisibility", sight),
            ("CriterionDistance", distance),
        ];
        let spot = [("targetname", "spot"), ("ReuseDelay", "9")];
        let spots = spots
            .iter()
            .map(|place| thing("info_npc_spawn_destination", place, &spot));
        let maker = thing("npc_maker", "0 1500 1", &keys);
        let things: Vec<_> = [maker].into_iter().chain(spots).collect();
        let mut play = play([0.0; 3], Vec::new(), &[], &things);
        play.player.start_flying();
        play.wait(0.3);
        let first: Vec<_> = play.game.enemies().map(|own| own.2.x.round()).collect();
        play.wait(0.6);
        let all: Vec<_> = play.game.enemies().map(|own| own.2.x.round()).collect();
        (first, all)
    };
    let spots = ["300 0 1", "900 0 1", "-400 0 1", "-1500 0 1"];
    assert_eq!(
        made("1", "0", &spots),
        (vec![-400.0], vec![-400.0, -1500.0])
    );
    assert_eq!(
        made("1", "1", &spots),
        (vec![-1500.0], vec![-1500.0, -400.0])
    );
    assert_eq!(made("0", "0", &spots), (vec![300.0], vec![300.0, 900.0]));
    assert_eq!(made("2", "1", &spots).0, [-1500.0]);
    assert_eq!(made("1", "0", &spots[..2]), (vec![], vec![]));
}
