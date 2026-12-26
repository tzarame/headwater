//! The enemies of Ravenholm. Rules, numbers and what has to hold: `docs/behaviour/enemies.md`, section 12.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::{DVec3, dvec3};
use headwater_files::Game as Files;
use headwater_formats::graph::{Graph, Means, Wild};
use headwater_game::{Blow, Event, Exit, PLAYER, harm};
use headwater_test_game::limp::{faller, half};
use headwater_test_game::{GAME, map_of_boxes, temporary, write_file};
use headwater_world::items::add_patterns;
use headwater_world::models::Models;
use headwater_world::solid::Solids;
use headwater_world::timing::Timing;

use common::{Boxes, IDLE, Play, assert_near, floor, look, text, walk};
use fights::*;

const BLACK: &str = "npc_headcrab_black";
const FAST: &str = "npc_headcrab_fast";
const THROWN: &str = "npc_headcrab_poison";
const RUNNER: &str = "npc_fastzombie";
const CARRIER: &str = "npc_poisonzombie";
/// It looks to where the player stands.
const LOOKS: (&str, &str) = ("angles", "0 180 0");

fn alone(class: &'static str, origin: &'static str, more: &[(&'static str, &'static str)]) -> Play {
    let own = thing(class, origin, &[&[LOOKS], more].concat());
    play([0.0; 3], Vec::new(), &[], &[own])
}

/// Steps on until this is heard, and tells after how many seconds that was.
fn until(play: &mut Play, name: &str, seconds: f64) -> Option<f64> {
    let steps = (seconds * 100.0) as usize;
    let first = (0..steps).find(|_| !sounds(&watch(play, IDLE, 0.01), name).is_empty());
    first.map(|step| step as f64 / 100.0)
}

fn count(play: &Play, class: &str) -> usize {
    play.game.enemies().filter(|own| own.1 == class).count()
}

// The black headcrab.

/// It threatens first and is heard long before it jumps. One point of health is left, whatever there was,
/// and the rest comes back.
#[test]
fn a_black_headcrab_warns_and_leaves_one_point_of_health() {
    for health in [100.0, 50.0, 1.0] {
        let mut play = alone(BLACK, "190 0 1", &[]);
        play.game.kit.health = health;
        play.game.kit.armor = 40.0;
        assert!(until(&mut play, "NPC_BlackHeadcrab.Threat", 1.0).is_some());
        assert!(until(&mut play, "NPC_BlackHeadcrab.Telegraph", 3.0).is_some());
        let leaps = until(&mut play, "NPC_BlackHeadcrab.Attack", 2.0).unwrap();
        assert_near(leaps, 1.0, 0.05);
        assert!(until(&mut play, "NPC_BlackHeadcrab.Bite", 1.0).is_some());
        let kit = &play.game.kit;
        assert_eq!((kit.health, kit.armor), (1.0, 40.0));
        assert!(!play.game.is_dead());
        let id = only(&play, BLACK);
        hit(&mut play, id, 1000.0, harm::BULLET);
        // Nothing for five seconds, and then ten in each.
        play.wait(4.9);
        assert_eq!(play.game.kit.health, 1.0);
        play.wait(3.1);
        assert_near(play.game.kit.health, health.min(31.0), 0.2);
        play.wait(8.0);
        assert_near(play.game.kit.health, health, 1e-6);
        assert_eq!(play.game.kit.armor, 40.0);
    }
}

#[test]
fn poison_is_paid_back_only_once() {
    let bitten = || {
        let mut play = alone(BLACK, "200 0 1", &[]);
        assert!(until(&mut play, "NPC_BlackHeadcrab.Bite", 5.0).is_some());
        let id = only(&play, BLACK);
        hit(&mut play, id, 1000.0, harm::BULLET);
        play
    };
    // Whatever else happens to somebody with one point is the end.
    let mut dies = bitten();
    let blow = Blow {
        amount: 1.0,
        kind: harm::CLAWS,
        from: None,
        at: None,
        by: PLAYER,
    };
    assert!(dies.game.hurt(PLAYER, blow));
    dies.wait(10.0);
    assert!(dies.game.is_dead() && dies.game.kit.health <= 0.0);
    // What a kit gives does not come back a second time, and other harm stays.
    let mut healed = bitten();
    healed.game.kit.heal(25.0);
    healed.wait(4.0);
    healed.game.hurt(
        PLAYER,
        Blow {
            amount: 10.0,
            ..blow
        },
    );
    healed.wait(30.0);
    assert_near(healed.game.kit.health, 90.0, 1e-6);
}

/// The clock of the cure goes along into the next map, before it begins and in the middle of it.
#[test]
fn poison_goes_along_into_the_next_map() {
    let mark = vec![("classname", "info_landmark"), ("targetname", "gate")];
    let health = |crosses_after: Option<f64>| {
        let own = thing(BLACK, "200 0 1", &[LOOKS]);
        let mut play = play([0.0; 3], Vec::new(), &[], &[own, mark.clone()]);
        assert!(until(&mut play, "NPC_BlackHeadcrab.Bite", 5.0).is_some());
        let id = only(&play, BLACK);
        hit(&mut play, id, 1000.0, harm::BULLET);
        if let Some(seconds) = crosses_after {
            play.wait(seconds);
            play.game.exit = Some(Exit {
                map: "next".to_owned(),
                landmark: "gate".to_owned(),
            });
            let mut next = map(Vec::new(), &[], std::slice::from_ref(&mark));
            next.name = "next".to_owned();
            play.go_on(next).unwrap();
        }
        let since = crosses_after.unwrap_or_default();
        play.wait(7.05 - since);
        let first = play.game.kit.health;
        play.wait(3.0);
        [first, play.game.kit.health]
    };
    let expected = [21.0, 51.0];
    assert_eq!(health(None), expected);
    assert_eq!(health(Some(2.0)), expected);
    assert_eq!(health(Some(6.33)), expected);
}

/// After a bite it runs away for a while, and a blow sends it away at once.
#[test]
fn a_black_headcrab_hides_after_a_bite() {
    let after_a_bite = |walls: Boxes| {
        let own = thing(BLACK, "150 0 1", &[LOOKS]);
        let mut play = play([0.0; 3], walls, &[], &[own]);
        assert!(until(&mut play, "NPC_BlackHeadcrab.Bite", 5.0).is_some());
        let log = endure(&mut play, 3.8);
        assert!(sounds(&log, "NPC_BlackHeadcrab.Telegraph").is_empty());
        play
    };
    let mut open = after_a_bite(Vec::new());
    assert!(feet(&open, BLACK).length() > 200.0);
    // It creeps back with 25 units in a second.
    let log = endure(&mut open, 30.0);
    assert!(!sounds(&log, "NPC_BlackHeadcrab.Bite").is_empty());
    // Best it hides where nobody sees it.
    let wall: Boxes = vec![[[60.0, 40.0, 0.0], [70.0, 400.0, 200.0]]];
    let hidden = after_a_bite(wall);
    let there = feet(&hidden, BLACK) + DVec3::Z * 8.0;
    assert!(
        !hidden.game.world.is_open(hidden.player.eyes(), there),
        "{there}"
    );

    let mut hurt = alone(BLACK, "350 0 1", &[]);
    hurt.wait(3.0);
    let before = feet(&hurt, BLACK).length();
    let id = only(&hurt, BLACK);
    assert!(!hit(&mut hurt, id, 10.0, harm::BULLET));
    hurt.wait(2.0);
    assert!(feet(&hurt, BLACK).length() > before + 80.0);
}

/// It sits where it is until it sees somebody.
#[test]
fn a_black_headcrab_waits() {
    let own = thing(BLACK, "300 0 1", &[]);
    let mut play = play([0.0; 3], Vec::new(), &[], &[own]);
    let mut running = walk(90.0);
    running.is_fast = true;
    play.run(running, 0.4).wait(4.0);
    assert_near(feet(&play, BLACK).x, 300.0, 0.1);
}

// The fast headcrab.

#[test]
fn a_fast_headcrab_hardly_rests() {
    let bites = |class: &'static str, sound: &str| {
        let mut play = alone(class, "150 0 1", &[]);
        let log = endure(&mut play, 15.0);
        assert!(blows(&log).iter().all(|(_, amount)| *amount == 5.0));
        sounds(&log, sound).len()
    };
    let [fast, slow] = [
        bites(FAST, "NPC_FastHeadcrab.Bite"),
        bites(CRAB, "NPC_HeadCrab.Bite"),
    ];
    assert!(fast >= 5 && fast > slow, "{fast} {slow}");
    // It has to come nearer than the others, and hops aside in between.
    let mut play = alone(FAST, "240 0 1", &[]);
    until(&mut play, "NPC_FastHeadcrab.Attack", 3.0).unwrap();
    let from = feet(&play, FAST).x;
    assert!((150.0..200.0).contains(&from), "{from}");
    let aside = (0..200).map(|_| {
        play.wait(0.01);
        feet(&play, FAST).y.abs()
    });
    assert!(aside.fold(0.0, f64::max) > 30.0);
}

// The fast zombie.

/// Two claws in half a second with three points each, and every fifth round one blow with ten.
#[test]
fn a_fast_zombie_strikes_again_and_again() {
    let mut play = alone(RUNNER, "35 0 1", &[]);
    let log = endure(&mut play, 14.0);
    let hits = blows(&log);
    let first = hits[0].0;
    let one: Vec<_> = hits.iter().filter(|own| own.0 < first + 2.95).collect();
    let amounts: Vec<_> = one.iter().map(|own| own.1).collect();
    assert_eq!(amounts, [3.0, 3.0, 3.0, 3.0, 3.0, 3.0, 3.0, 3.0, 10.0]);
    assert_near(hits[1].0 - first, 0.15, 0.02);
    assert_near(hits[2].0 - first, 0.5, 0.03);
    // The look of the player stays what it is.
    assert!(play.jumps.is_empty());
}

/// 0.3 degrees for each point of harm, to where the hand goes, with a fifth of it as roll. It is there after
/// a tenth of a second and gone after 0.9, and bullets go where the middle of the screen is then.
#[test]
fn claws_push_the_view_for_a_moment() {
    // The first blow with one of these movements, a while after the one before.
    let struck = |class: &'static str, movements: &[&str]| {
        let mut play = alone(class, "45 0 1", &[]);
        play.game.kit.weapons = [("weapon_357".to_owned(), 6)].into();
        play.game.kit.in_hands = Some("weapon_357".to_owned());
        let mut last = -1.0;
        for _ in 0..6000 {
            play.game.kit.health = 100.0;
            for (now, _) in blows(&watch(&mut play, IDLE, 0.01)) {
                let id = only(&play, class);
                let own = play.game.placed(1.0).find(|own| own.id == id);
                let stance = own.and_then(|own| own.stance).unwrap_or_default();
                let mut shows = stance.layers.iter().map(|own| own.name);
                if shows.any(|name| movements.contains(&name)) && now > last + 0.9 {
                    return play;
                }
                last = now;
            }
        }
        panic!("{class} never strikes with {movements:?}");
    };
    let assert_push = |play: &Play, wanted: [f32; 3]| {
        for (own, wanted) in play.game.jolted(1.0).into_iter().zip(wanted) {
            assert_near(own.into(), wanted.into(), 0.02);
        }
    };
    for (class, movements, wanted) in [
        (RUNNER, &["melee"][..], [0.0, -0.9, 0.18]),
        (ZOMBIE, &["attacka", "attackb"], [0.0, -3.6, 0.72]),
        (ZOMBIE, &["attackc", "attackd"], [0.0, 3.6, -0.72]),
        (ZOMBIE, &["attacke", "attackf"], [7.5, 0.0, 0.0]),
        (CARRIER, &["melee_01"], [0.0, 6.0, -1.2]),
    ] {
        let mut play = struck(class, movements);
        assert_push(&play, [0.0; 3]);
        play.wait(0.05);
        assert_push(&play, wanted.map(|own| own / 2.0));
        play.wait(0.05);
        assert_push(&play, wanted);
        if class == RUNNER {
            // The other hand strikes 0.15 seconds after the first one.
            play.wait(0.15);
            assert_push(&play, [0.0, 0.9 - 0.9 * 0.8125, -0.18 * 0.1875]);
            continue;
        }
        play.wait(0.4);
        assert_push(&play, wanted.map(|own| own / 2.0));
    }
    let mut play = struck(ZOMBIE, &["attacke", "attackf"]);
    play.wait(0.1);
    play.game.wants.attack = true;
    let log = watch(&mut play, IDLE, 0.01);
    let shot = log.iter().find_map(|(_, _, event)| match event {
        Event::Struck(strike) if strike.is_bullet => Some(strike.place),
        _ => None,
    });
    let way = shot.unwrap() - play.player.eyes();
    let down = (-way.z).atan2(way.truncate().length()).to_degrees();
    assert_near(down, 7.4, 0.15);
    // No more than 8 degrees, however many of them strike at once.
    let around = [
        ("45 0 1", "0 180 0"),
        ("-45 0 1", "0 0 0"),
        ("0 45 1", "0 270 0"),
        ("0 -45 1", "0 90 0"),
    ];
    let around = around.map(|(origin, angles)| thing(ZOMBIE, origin, &[("angles", angles)]));
    let mut play = self::play([0.0; 3], Vec::new(), &[], &around);
    let far = (0..1500).map(|_| {
        play.game.kit.health = 100.0;
        play.step(IDLE, false);
        let [down, aside, _] = play.game.jolted(1.0);
        down.hypot(aside)
    });
    assert_near(far.fold(0.0, f32::max).into(), 8.0, 0.001);
}

#[test]
fn a_fast_zombie_leaps_and_shoves() {
    let mut play = alone(RUNNER, "300 0 1", &[]);
    until(&mut play, "NPC_FastZombie.Scream", 4.0).unwrap();
    let from = feet(&play, RUNNER).x;
    assert!((125.0..450.0).contains(&from));
    let mut highest: f64 = 0.0;
    let mut fastest: f64 = 0.0;
    let mut log = Vec::new();
    for _ in 0..110 {
        log.extend(watch(&mut play, IDLE, 0.01));
        highest = highest.max(feet(&play, RUNNER).z);
        fastest = fastest.max(-play.player.velocity().x);
    }
    assert!(highest > 20.0, "{highest}");
    assert!(fastest > 150.0, "{fastest}");
    let hits = blows(&log);
    assert_eq!(hits.iter().filter(|(_, amount)| *amount == 6.0).count(), 1);
    // A heavy blow in the air stops it, a light one does not.
    for (amount, falls) in [(10.0, false), (20.0, true)] {
        let mut play = alone(RUNNER, "380 0 1", &[]);
        until(&mut play, "NPC_FastZombie.LeapAttack", 4.0).unwrap();
        play.wait(0.1);
        let id = only(&play, RUNNER);
        assert!(!hit(&mut play, id, amount, harm::BULLET));
        let from = feet(&play, RUNNER).x;
        play.wait(0.3);
        assert_eq!(from - feet(&play, RUNNER).x < 20.0, falls, "{amount}");
    }
}

/// Whoever loses the leap right above the player does not stay on the head.
#[test]
fn a_fast_zombie_slides_off_the_player() {
    let mut play = alone(RUNNER, "420 0 1", &[]);
    let id = only(&play, RUNNER);
    let above = (0..1500).find_map(|_| {
        play.game.kit.health = 100.0;
        play.wait(0.01);
        Some(feet(&play, RUNNER)).filter(|own| own.z > 78.0)
    });
    let above = above.expect("it leaps");
    let below = dvec3(above.x, above.y, 0.1);
    play.player.teleport(below, DVec3::ZERO, &play.game.world);
    hit(&mut play, id, 16.0, harm::BULLET);
    endure(&mut play, 2.0);
    let end = feet(&play, RUNNER).z;
    assert!(end < 3.0, "{end}");
}

/// A roof with a wall below it, and beside it another one behind a gap.
fn climbers_way() -> (Boxes, Wild) {
    let walls: Boxes = vec![
        [[200.0, -300.0, 0.0], [500.0, 300.0, 300.0]],
        [[700.0, -300.0, 0.0], [900.0, 300.0, 300.0]],
    ];
    let node = |x: f32, z: f32| Some([x, 0.0, z]);
    let graph = Graph {
        nodes: vec![
            node(100.0, 0.0),
            // At the wall, below and above, and twice above.
            node(184.0, 0.0),
            node(184.0, 300.0),
            node(184.0, 300.0),
            node(260.0, 300.0),
            node(480.0, 300.0),
            node(720.0, 300.0),
        ],
        links: vec![[0, 1], [1, 2], [2, 3], [3, 4], [4, 5], [5, 6], [0, 4]],
    };
    use Means::{Climb, Leap, Walk};
    let wild = Wild {
        graph,
        // The last one leads higher than anybody leaps.
        means: vec![Walk, Climb, Climb, Walk, Walk, Leap, Leap],
        walls: vec![0.0; 7],
    };
    (walls, wild)
}

/// "От создания до крыши добирается сам": up the wall and over the gap, never through anything.
#[test]
fn a_fast_zombie_climbs_and_leaps_over_gaps() {
    let (walls, wild) = climbers_way();
    let own = thing(RUNNER, "20 0 1", &[]);
    let mut play = play([800.0, 0.0, 300.0], walls, &[], &[own]);
    play.game.timing.wild = Some(wild);
    let id = only(&play, RUNNER);
    // It hears where the player is.
    play.game.hurt(
        id,
        Blow {
            amount: 1.0,
            kind: harm::BULLET,
            from: Some(play.player.eyes()),
            at: None,
            by: PLAYER,
        },
    );
    let (mut climbs, mut before) = (0, feet(&play, RUNNER));
    for _ in 0..2500 {
        play.game.kit.health = 100.0;
        play.wait(0.01);
        let now = feet(&play, RUNNER);
        assert!(
            now.z > -0.1 && now.distance(before) < 26.0,
            "{before} {now}"
        );
        climbs += usize::from((180.0..190.0).contains(&now.x) && (1.0..299.0).contains(&now.z));
        before = now;
        if now.x > 720.0 {
            break;
        }
    }
    assert!(before.x > 720.0 && before.z > 299.0, "{before}");
    // 90 units in a second, then 45 in every half a second up to 194. On the last ones it gets ahead too.
    assert!((216..366).contains(&climbs), "{climbs}");
}

/// The fence between the two halves of the cemetery on `d1_town_02a`: the leap over it is short, and has to
/// be high.
#[test]
fn a_fast_zombie_leaps_over_a_fence() {
    let comes_over = |height: f64| {
        let fence = vec![[[300.0, -900.0, 0.0], [310.0, 900.0, height]]];
        let own = thing(RUNNER, "0 0 1", &[]);
        let mut play = play([900.0, 0.0, 0.0], fence, &[], &[own]);
        let graph = Graph {
            nodes: vec![Some([240.0, 0.0, 0.0]), Some([362.0, 0.0, 0.0])],
            links: vec![[0, 1]],
        };
        play.game.timing.wild = Some(Wild {
            graph,
            means: vec![Means::Leap],
            walls: vec![0.0; 2],
        });
        let id = only(&play, RUNNER);
        hit(&mut play, id, 1.0, harm::BULLET);
        (0..60).any(|_| {
            play.game.kit.health = 100.0;
            play.wait(0.1);
            feet(&play, RUNNER).x > 400.0
        })
    };
    assert!(comes_over(8.0) && comes_over(72.0));
    assert!(!comes_over(130.0));
}

/// The map has set it on the player, and waits for its end. After it has lost the player it does not stand
/// there for ever.
#[test]
fn a_fast_zombie_goes_on_with_what_the_map_told_it() {
    let comes = |is_sent: bool| {
        let wall = vec![[[1500.0, -900.0, 0.0], [1510.0, 900.0, 400.0]]];
        let own = thing(RUNNER, "0 0 1", &[("targetname", "it")]);
        let order = [
            ("targetname", "order"),
            ("m_iszEntity", "it"),
            ("schedule", "3"),
            ("goalent", "!player"),
        ];
        let order = thing("aiscripted_schedule", "0 0 0", &order);
        let start = [("OnMapSpawn", "order,StartSchedule,,0,-1")];
        let auto = thing("logic_auto", "0 0 0", &start[..usize::from(is_sent)]);
        let mut play = play([2500.0, 0.0, 0.0], wall, &[], &[own, order, auto]);
        // Nothing leads through the wall, and after ten seconds it has lost the player.
        play.wait(20.0);
        // Behind it, where it neither sees nor hears anybody.
        let behind = DVec3::new(-900.0, 0.0, 0.0);
        play.player.teleport(behind, DVec3::ZERO, &play.game.world);
        play.wait(30.0);
        feet(&play, RUNNER).x < -500.0
    };
    assert!(comes(true) && !comes(false));
}

/// It runs where one can run, though the graph also has a leap there. Otherwise it leaps from grave to grave.
#[test]
fn a_fast_zombie_leaps_only_where_it_has_to() {
    let fence = vec![[[700.0, -900.0, 0.0], [710.0, 900.0, 40.0]]];
    let own = thing(RUNNER, "0 0 1", &[]);
    let mut play = play([1300.0, 0.0, 0.0], fence, &[], &[own]);
    let node = |x: f32, y: f32| Some([x, y, 0.0]);
    let graph = Graph {
        nodes: vec![
            node(20.0, 0.0),
            node(250.0, 60.0),
            node(400.0, 0.0),
            node(640.0, 0.0),
            node(762.0, 0.0),
        ],
        links: vec![[0, 1], [1, 2], [2, 3], [0, 2], [3, 4]],
    };
    play.game.timing.wild = Some(Wild {
        graph,
        means: vec![
            Means::Walk,
            Means::Walk,
            Means::Walk,
            Means::Leap,
            Means::Leap,
        ],
        walls: vec![0.0; 5],
    });
    let id = only(&play, RUNNER);
    hit(&mut play, id, 1.0, harm::BULLET);
    let mut before = feet(&play, RUNNER);
    for _ in 0..800 {
        play.game.kit.health = 100.0;
        play.wait(0.01);
        before = feet(&play, RUNNER);
        assert!(before.x > 600.0 || before.z < 5.0, "{before}");
        if before.x > 740.0 {
            break;
        }
    }
    assert!(before.x > 740.0, "{before}");
}

/// It has lost the player before it is at the fence, and goes on to where the player was.
#[test]
fn a_fast_zombie_gets_over_a_fence_also_when_it_has_lost_somebody() {
    let fence = vec![[[850.0, -2000.0, 0.0], [860.0, 2000.0, 72.0]]];
    let own = thing(RUNNER, "-1950 0 1", &[]);
    let mut play = play([1250.0, 0.0, 0.0], fence, &[], &[own]);
    let nodes = [-1950.0, -1250.0, -550.0, 150.0, 790.0, 912.0];
    let graph = Graph {
        nodes: nodes.map(|x| Some([x, 0.0, 0.0])).into(),
        links: (0..5).map(|n| [n, n + 1]).collect(),
    };
    play.game.timing.wild = Some(Wild {
        graph,
        means: (0..5)
            .map(|n| if n == 4 { Means::Leap } else { Means::Walk })
            .collect(),
        walls: vec![0.0; 6],
    });
    let id = only(&play, RUNNER);
    hit(&mut play, id, 1.0, harm::BULLET);
    play.wait(11.0);
    assert!((-1500.0..750.0).contains(&feet(&play, RUNNER).x));
    assert_eq!(play.game.foe_of(id), None);
    let comes = (0..100).any(|_| {
        play.game.kit.health = 100.0;
        play.wait(0.1);
        feet(&play, RUNNER).x > 900.0
    });
    assert!(comes, "{}", feet(&play, RUNNER));
}

/// Two links of the cemetery lead through gravestones. It finds that out and takes another one.
#[test]
fn a_fast_zombie_does_not_try_the_same_leap_for_ever() {
    let walls = vec![
        [[300.0, -900.0, 0.0], [310.0, 150.0, 300.0]],
        [[300.0, 150.0, 0.0], [310.0, 900.0, 40.0]],
    ];
    let own = thing(RUNNER, "0 0 1", &[]);
    let mut play = play([900.0, 0.0, 0.0], walls, &[], &[own]);
    let nodes = [[240.0, 0.0], [362.0, 0.0], [240.0, 300.0], [362.0, 300.0]];
    let graph = Graph {
        nodes: nodes.map(|[x, y]: [f32; 2]| Some([x, y, 0.0])).into(),
        links: vec![[0, 2], [1, 3], [0, 1], [2, 3]],
    };
    play.game.timing.graph = Some(Graph {
        links: vec![[0, 2], [1, 3]],
        ..graph.clone()
    });
    play.game.timing.wild = Some(Wild {
        graph,
        means: vec![Means::Walk, Means::Walk, Means::Leap, Means::Leap],
        walls: vec![0.0; 4],
    });
    let id = only(&play, RUNNER);
    hit(&mut play, id, 1.0, harm::BULLET);
    let comes = (0..80).any(|_| {
        play.game.kit.health = 100.0;
        play.wait(0.1);
        feet(&play, RUNNER).x > 400.0
    });
    assert!(comes, "{}", feet(&play, RUNNER));
}

/// Where nothing leads up it waits as near as it can get.
#[test]
fn a_fast_zombie_waits_below_a_player_out_of_reach() {
    let (walls, mut wild) = climbers_way();
    wild.graph.links.remove(1);
    wild.means.remove(1);
    let own = thing(RUNNER, "-200 0 1", &[]);
    let mut play = play([400.0, 0.0, 300.0], walls, &[], &[own]);
    play.game.timing.wild = Some(wild);
    let id = only(&play, RUNNER);
    hit(&mut play, id, 1.0, harm::BULLET);
    play.wait(8.0);
    let now = feet(&play, RUNNER);
    assert!(now.x > 60.0 && now.z < 1.0, "{now}");
}

// The poison zombie.

/// How many headcrabs it shows on its back.
fn shows(play: &Play) -> Option<String> {
    let own = play.seen(1)[0].movement;
    own.map(|(name, _)| name.to_owned())
}

#[test]
fn a_poison_zombie_throws_what_it_carries() {
    let mut play = alone(CARRIER, "400 0 1", &[("crabcount", "2")]);
    until(&mut play, "NPC_PoisonZombie.ThrowWarn", 2.0).unwrap();
    let from = feet(&play, CARRIER).x;
    assert_near(from, 374.0, 2.0);
    assert_eq!(count(&play, THROWN), 0);
    let sound = until(&mut play, "NPC_PoisonZombie.Throw", 3.0).unwrap();
    assert_near(sound, 1.2 + 1.0, 0.05);
    let time = (0..200).find(|_| {
        play.wait(0.01);
        count(&play, THROWN) == 1
    });
    assert_near(time.unwrap() as f64 / 100.0, 0.3, 0.05);
    assert_eq!(shows(&play).as_deref(), Some("back_1"));
    // It bites where it arrives, without a jump of its own.
    let flies = until(&mut play, "NPC_BlackHeadcrab.Bite", 1.2).unwrap();
    assert_near(flies, from / 350.0, 0.15);
    assert_eq!(play.game.kit.health, 1.0);
    // The next one after five seconds, and that was the last.
    endure(&mut play, 20.0);
    assert_eq!(shows(&play).as_deref(), Some("back_0"));
    assert!(count(&play, THROWN) == 2);
    assert!(feet(&play, CARRIER).x > 50.0, "it never runs");
}

#[test]
fn a_poison_zombie_strikes_with_the_hand_and_flinches_late() {
    let mut play = alone(CARRIER, "55 0 1", &[("crabcount", "0")]);
    let log = endure(&mut play, 4.0);
    assert!(blows(&log).len() >= 2);
    assert!(blows(&log).iter().all(|(_, amount)| *amount == 20.0));
    // 175 points of health.
    let id = only(&play, CARRIER);
    assert!(!hit(&mut play, id, 174.0, harm::BULLET) && hit(&mut play, id, 1.0, harm::BULLET));
}

/// Killed before the first throw it leaves as many as it has carried, and the one of the head.
#[test]
fn all_headcrabs_leave_a_dead_poison_zombie() {
    for (crabs, count_of) in [("1", 1), ("3", 3), ("", 3), ("99", 3)] {
        let more = [("crabcount", crabs), ("angles", "0 0 0")];
        let own = thing(CARRIER, "300 0 1", &more);
        let mut play = play([0.0; 3], Vec::new(), &[], &[own]);
        play.wait(0.1);
        let id = only(&play, CARRIER);
        assert!(hit(&mut play, id, 1000.0, harm::BULLET));
        assert_eq!(count(&play, THROWN), count_of + 1, "{crabs}");
        play.wait(1.5);
        assert_in_the_open(&mut play);
    }
    // None of the head after a blow against it.
    let own = thing(CARRIER, "300 0 1", &[("crabcount", "2")]);
    let mut play = play([0.0; 3], Vec::new(), &[], &[own]);
    play.wait(0.1);
    let id = only(&play, CARRIER);
    assert!(hit(&mut play, id, 1000.0, harm::BULLET | harm::HEAD));
    assert_eq!(count(&play, THROWN), 2);
}

// Fire.

#[test]
fn all_zombies_burn_and_their_headcrabs_with_them() {
    for (class, crab, seconds) in [
        (ZOMBIE, CRAB, 20.0),
        (RUNNER, FAST, 17.0),
        (CARRIER, THROWN, 59.0),
    ] {
        for _ in 0..3 {
            let own = thing(class, "700 0 1", &[("crabcount", "0")]);
            let mut play = play([0.0; 3], Vec::new(), &[], &[own]);
            let id = only(&play, class);
            hit(&mut play, id, 0.1, harm::FIRE);
            let mut lasts = 0.0;
            while count(&play, class) == 1 && lasts < 70.0 {
                play.game.kit.health = 100.0;
                play.wait(0.5);
                lasts += 0.5;
            }
            assert_near(lasts, seconds, 1.1);
            assert_eq!(count(&play, crab), 0, "{class}");
        }
    }
}

// Cut in two.

/// A zombie with parts that can fall, and models for its halves.
fn with_halves(class: &'static str, models: &[Boxes], entities: &[Pairs]) -> Play {
    let dir = temporary();
    let [whole, legs, torso] = if class == RUNNER {
        [
            "zombie/fast",
            "gibs/fast_zombie_legs",
            "gibs/fast_zombie_torso",
        ]
    } else {
        [
            "zombie/classic",
            "zombie/classic_legs",
            "zombie/classic_torso",
        ]
    };
    // The upper half lies on the floor in its own movements.
    let mut upper = half(&[1, 2]);
    upper.rig.as_mut().unwrap().bones[0].place[2] = 2.0;
    let files = [
        (whole, faller()),
        ("zombie/poison", faller()),
        ("headcrab", faller()),
        ("headcrabclassic", faller()),
        ("headcrabblack", faller()),
        (legs, half(&[0, 3, 4, 5, 6])),
        (torso, upper),
    ];
    for (name, model) in files {
        model.write(dir.path(), &format!("models/{name}.mdl"));
    }
    let entities: Vec<_> = entities.iter().map(Vec::as_slice).collect();
    let boxes = [&[vec![floor()]], models].concat();
    let mut file = map_of_boxes(&boxes, &text(&entities));
    file.weigh(&vec![(1, 150.0, "metal"); models.len()]);
    let path = dir.path().join(format!("{GAME}/maps/cut.bsp"));
    write_file(&path, file.encode());
    let mut files = Files::open(dir.path(), GAME).unwrap();
    let mut map = files.open_map("cut".as_ref()).unwrap();
    add_patterns(&mut map);
    let models = Models::load(&files, &map);
    let solids = Solids::new(&map, &models);
    let arms = arsenal(&map);
    let timing = Timing::load(&files, &map, &models);
    let mut play = Play::of_solids(map, solids, [-600.0, 0.0, 0.0]);
    play.game.arms = arms;
    play.game.learn(timing);
    play
}

/// Kills somebody with a blow at this height, and tells what is there then: bodies and their parts, living
/// upper halves and headcrabs.
fn cut(
    class: &'static str,
    kind: u32,
    amount: f64,
    height: f64,
) -> (Vec<usize>, usize, usize, Play) {
    let own = thing(
        class,
        "0 0 1",
        &[
            ("OnDeath", "log,Dead,,0,-1"),
            ("angles", "0 0 0"),
            ("crabcount", "0"),
        ],
    );
    let mut play = with_halves(class, &[], &[own]);
    play.wait(0.1);
    let id = only(&play, class);
    let blow = Blow {
        amount,
        kind,
        from: Some(dvec3(-100.0, 0.0, height)),
        at: Some(dvec3(-5.0, 0.0, height)),
        by: PLAYER,
    };
    assert!(play.game.hurt(id, blow));
    let mut is_torn = false;
    for _ in 0..3 {
        let mut events = play.game.events().iter();
        is_torn |= events.any(|(_, event)| matches!(event, Event::Sprays { .. }));
        play.wait(0.01);
    }
    assert_eq!(play.count("log.dead()"), 1);
    let mut parts: Vec<_> = play
        .game
        .placed(1.0)
        .filter_map(|own| Some(own.limp?.parts.len()))
        .collect();
    parts.sort_unstable();
    // The legs have five of them.
    assert_eq!(is_torn, parts.contains(&5), "{parts:?}");
    let crabs = play
        .game
        .enemies()
        .filter(|own| own.1.starts_with("npc_headcrab"));
    let crabs = crabs.count();
    let torsos = count(&play, "npc_zombie_torso");
    (parts, torsos, crabs, play)
}
const BLADE: u32 = harm::CLAWS | harm::BLADE;

/// "Диск убивает зомби: два тела, один `OnDeath`".
#[test]
fn a_blade_cuts_a_zombie_in_two() {
    // Through the chest: both halves are dead, and the headcrab gets away.
    let (parts, torsos, crabs, mut play) = cut(ZOMBIE, BLADE, 231.0, 50.0);
    assert_eq!((&parts[..], torsos, crabs), (&[2, 5][..], 0, 1));
    // They fall from where they were.
    let heights = |play: &Play| -> Vec<f64> {
        let limps = play.game.placed(1.0).filter_map(|own| own.limp);
        limps.map(|limp| limp.parts[0].translation.z).collect()
    };
    let start = heights(&play);
    assert!(start.iter().any(|z| (30.0..40.0).contains(z)), "{start:?}");
    assert!(start.iter().any(|z| (40.0..52.0).contains(z)), "{start:?}");
    play.wait(6.0);
    // The legs of this model are so straight that they may stand for good.
    let end = heights(&play);
    assert!(end.iter().any(|z| (0.0..15.0).contains(z)), "{end:?}");
    assert!(end.iter().all(|z| (0.0..37.0).contains(z)), "{end:?}");
    assert_eq!(play.game.fallen(), [2, 0]);

    // Through the legs: the upper half crawls on with what is left, at least ten points.
    let (parts, torsos, crabs, mut play) = cut(ZOMBIE, BLADE, 231.0, 20.0);
    assert_eq!((&parts[..], torsos, crabs), (&[5][..], 1, 0));
    let torso = only(&play, "npc_zombie_torso");
    assert!(!hit(&mut play, torso, 9.0, harm::BULLET) && hit(&mut play, torso, 1.0, harm::BULLET));
    assert_eq!(play.count("log.dead()"), 1);

    // Through the head: the headcrab too.
    let (parts, _, crabs, _) = cut(ZOMBIE, BLADE, 231.0, 68.0);
    assert_eq!((&parts[..], crabs), (&[2, 5][..], 0));
    // There is no upper half of a fast one that could go on.
    let (parts, torsos, ..) = cut(RUNNER, BLADE, 231.0, 20.0);
    assert_eq!((&parts[..], torsos), (&[2, 5][..], 0));
}

/// The blade is still there when the upper half appears, and does not hurt it at once again.
#[test]
fn the_upper_half_outlives_the_blade_that_made_it() {
    let blade = vec![[[-20.0, -20.0, -2.0], [20.0, 20.0, 2.0]]];
    let things = [
        thing(
            "func_physbox",
            "-60 0 22",
            &[
                ("model", "*1"),
                ("targetname", "saw"),
                ("spawnflags", "32768"),
            ],
        ),
        thing(
            ZOMBIE,
            "0 0 1",
            &[("OnDeath", "log,Dead,,0,-1"), ("angles", "0 0 0")],
        ),
        thing(
            "env_physexplosion",
            "-100 0 22",
            &[
                ("targetname", "blast"),
                ("targetentityname", "saw"),
                ("magnitude", "160"),
                ("spawnflags", "1"),
            ],
        ),
        thing(
            "logic_auto",
            "0 0 0",
            &[
                ("OnMapSpawn", "saw,EnableMotion,,0.1,-1"),
                ("OnMapSpawn", "blast,Explode,,0.1,-1"),
            ],
        ),
    ];
    let mut play = with_halves(ZOMBIE, &[blade], &things);
    let handling = headwater_formats::model::Handling {
        spins: true,
        ..Default::default()
    };
    let arms = std::rc::Rc::get_mut(&mut play.game.arms).unwrap();
    arms.handling.insert(1, handling);
    play.wait(0.5);
    assert_eq!((count(&play, ZOMBIE), play.count("log.dead()")), (0, 1));
    assert_eq!(count(&play, "npc_zombie_torso"), 1);
}

#[test]
fn only_blades_and_large_explosions_cut() {
    let (parts, _, crabs, _) = cut(ZOMBIE, harm::BLAST, 101.0, 36.0);
    assert_eq!((&parts[..], crabs), (&[2, 5][..], 0));
    for (class, kind, amount) in [
        (ZOMBIE, harm::BLAST, 99.0),
        (ZOMBIE, harm::CLAWS, 231.0),
        (ZOMBIE, harm::CRUSH, 231.0),
        (CARRIER, BLADE, 231.0),
    ] {
        let (parts, torsos, ..) = cut(class, kind, amount, 50.0);
        assert_eq!(
            (&parts[..], torsos),
            (&[7][..], 0),
            "{class} {kind} {amount}"
        );
    }
}

// Makers.

/// "Больше 12 живых врагов сразу не создавать, создателю ждать".
#[test]
fn makers_wait_when_twelve_of_theirs_live() {
    let maker = [
        ("NPCType", CRAB),
        ("spawnflags", "288"),
        ("MaxLiveChildren", "0"),
        ("SpawnFrequency", "0.1"),
        ("Radius", "300"),
    ];
    let own = thing("npc_maker", "600 0 1", &maker);
    // Those that the map puts there do not count.
    let there: Vec<_> = (0..3).map(|_| thing(ZOMBIE, "1500 0 1", &[])).collect();
    let mut play = play(
        [-900.0, 0.0, 0.0],
        Vec::new(),
        &[],
        &[vec![own], there].concat(),
    );
    play.wait(6.0);
    assert_eq!(count(&play, CRAB), 12);
    let one = play.game.find(CRAB)[0];
    hit(&mut play, one, 100.0, harm::BULLET);
    assert_eq!(count(&play, CRAB), 11);
    play.wait(1.0);
    assert_eq!(count(&play, CRAB), 12);
}

/// Everything at once, twice the same, and nobody ends in a wall or below the floor.
#[test]
fn a_crowd_can_be_repeated() {
    let run = || {
        let (walls, wild) = climbers_way();
        let own = [
            thing(RUNNER, "-300 -100 1", &[]),
            thing(RUNNER, "-300 100 1", &[]),
            thing(CARRIER, "-500 0 1", &[]),
            thing(BLACK, "-200 200 1", &[]),
            thing(FAST, "-200 -200 1", &[]),
        ];
        let mut play = play([0.0; 3], walls, &[], &own);
        play.game.timing.wild = Some(wild);
        let mut hurts = 0;
        for step in 0..300 {
            play.game.kit.health = 100.0;
            let controls = look(0.0, f32::from(step as u16 / 40 * 90 % 360), 1.0);
            let log = watch(&mut play, controls, 0.1);
            hurts += blows(&log).len();
            assert_in_the_open(&mut play);
        }
        let places: Vec<_> = play.game.enemies().map(|own| (own.0, own.2)).collect();
        (hurts, places)
    };
    let first = run();
    // 12.5 on average of a hundred fights like this one.
    assert!(first.0 > 5, "{}", first.0);
    assert_eq!(first, run());
}

/// It can end on top of something from where one cannot walk anywhere. It does not stay there for ever.
#[test]
fn a_fast_zombie_gets_down_from_a_stone() {
    let stone = vec![[[-20.0, -20.0, 0.0], [20.0, 20.0, 60.0]]];
    let own = thing(RUNNER, "0 0 61", &[]);
    let mut play = play([1500.0, 0.0, 0.0], stone, &[], &[own]);
    let graph = Graph {
        // The first one cannot be reached: it is inside of the stone.
        nodes: [0.0, 100.0, 700.0, 1400.0]
            .map(|x| Some([x, 0.0, 0.0]))
            .into(),
        links: vec![[1, 2], [2, 3]],
    };
    play.game.timing.wild = Some(Wild {
        graph,
        means: vec![Means::Walk; 2],
        walls: vec![0.0; 4],
    });
    let id = only(&play, RUNNER);
    hit(&mut play, id, 1.0, harm::BULLET);
    endure(&mut play, 9.0);
    assert!(feet(&play, RUNNER).x > 1200.0, "{}", feet(&play, RUNNER));
}
