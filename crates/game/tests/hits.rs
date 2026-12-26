//! What flies into somebody or something hurts. Rules and numbers: `docs/behaviour/weapons.md`, 4.6.

mod common;
#[path = "common/fights.rs"]
mod fights;

use std::rc::Rc;

use headwater_formats::model::Handling;
use headwater_game::{Event, PLAYER, harm};
use headwater_world::toughness::Toughness;

use common::{Boxes, IDLE, assert_near, walk};
use fights::{Log, POLICE, Pairs, ZOMBIE, only, thing, watch, weighed as play};

type Keys<'a> = &'a [(&'static str, &'static str)];

const BOX: &str = "func_physbox";

const NOWHERE: [f64; 3] = [-900.0, -900.0, 0.0];

fn cube() -> Boxes {
    vec![[[-8.0; 3], [8.0; 3]]]
}

/// A cube that hangs there until something lets it go.
fn hanging(origin: &'static str, more: Keys) -> Pairs {
    let own = [
        ("model", "*1"),
        ("targetname", "cube"),
        ("spawnflags", "32768"),
        ("OnBreak", "log,Broken,,0,-1"),
        ("OnHealthChanged", "left,SetValue,,0,-1"),
    ];
    // The first of two equal keys counts.
    thing(BOX, origin, &[more, &own].concat())
}

/// So that a blast, which gives nothing more than 300 units a second, makes 80 points of harm with it.
const CUBE: f64 = 200.0 / 3.0;

/// Lets it go after a tenth of a second, and pushes it along x if there is a blast: it gets those 300.
fn start(origin: &'static str) -> [Pairs; 2] {
    let blast = [
        ("targetname", "blast"),
        ("targetentityname", "cube"),
        ("magnitude", "68"),
        ("spawnflags", "1"),
    ];
    let signals = [
        ("OnMapSpawn", "cube,EnableMotion,,0.1,-1"),
        ("OnMapSpawn", "blast,Explode,,0.1,-1"),
    ];
    [
        thing("env_physexplosion", origin, &blast),
        thing("logic_auto", "0 0 0", &signals),
    ]
}

fn hurts(log: &Log) -> Vec<(f64, u32, u32)> {
    let hurt = |(_, _, event): &(f64, u32, Event)| match event {
        Event::Hurt(blow) => Some((blow.amount, blow.kind, blow.by)),
        _ => None,
    };
    log.iter().filter_map(hurt).collect()
}

/// Kilograms times units a second, a part of 250, once, and not for slow things.
#[test]
fn what_an_explosion_throws_hurts_the_player() {
    let flies = |magnitude: &'static str| {
        let [mut blast, auto] = start("60 0 40");
        // The first of two equal keys counts.
        blast.insert(0, ("magnitude", magnitude));
        let things = [hanging("100 0 40", &[]), blast, auto];
        let mut play = play([160.0, 0.0, 0.0], Vec::new(), &[(cube(), CUBE)], &things);
        hurts(&watch(&mut play, IDLE, 2.0))
    };
    let [(amount, kind, by)] = flies("68")[..] else {
        panic!("not once");
    };
    assert_near(amount, 80.0, 2.0);
    assert_eq!(kind, harm::CRUSH);
    assert_ne!(by, PLAYER, "the map has thrown it");
    // 220 and 180 units a second.
    assert_near(flies("49.6")[0].0, CUBE * 220.0 / 250.0, 2.0);
    assert_eq!(flies("40.5"), []);
}

/// Maps drop things where the player has to pass: those weigh up to 555 kg, and what shall kill 2000.
#[test]
fn what_falls_by_itself_hurts_the_player_only_if_it_is_very_heavy() {
    let falls = |origin: &'static str, mass: f64| {
        let [_, auto] = start("0 0 0");
        let things = [hanging(origin, &[]), auto];
        let mut play = play([0.0; 3], Vec::new(), &[(cube(), mass)], &things);
        hurts(&watch(&mut play, IDLE, 1.0))
    };
    assert_eq!(falls("0 0 272", 555.0), []);
    assert_near(falls("0 0 272", 1500.0)[0].0, 500.0, 1e-6);
}

/// Something heavy that slides at a zombie does not stop at it, however slow it is, and one that is light or
/// slower still does. Nor does it kill those who are no enemies of the player.
#[test]
fn something_heavy_does_not_stop_at_an_enemy() {
    // The block, which starts there with this speed, and what the map says of the zombie.
    let slides = |mass: f64, magnitude: &'static str, keys: Keys| {
        let [mut blast, auto] = start("-60 0 8");
        blast.insert(0, ("magnitude", magnitude));
        let keys = [&[("OnDeath", "log,Dead,,0,-1"), ("angles", "0 0 0")], keys].concat();
        let things = [
            hanging("0 0 8.1", &[]),
            blast,
            auto,
            thing(ZOMBIE, "19 0 1", &keys),
        ];
        let mut play = play(NOWHERE, Vec::new(), &[(cube(), mass)], &things);
        play.wait(1.0);
        (play.count("log.dead()"), play.seen(1)[0].origin[0])
    };
    let (dead, far) = slides(500.0, "160", &[]);
    assert_eq!(dead, 1);
    // The zombie was three units before it, and the block goes on.
    assert!(far > 5.0, "{far}");
    for (mass, magnitude, keys) in [
        (240.0, "77", &[][..]),
        (500.0, "60", &[]),
        (500.0, "160", &[("relationship", "!player D_NU 1")]),
        (500.0, "160", &[("physdamagescale", "0")]),
    ] {
        let (dead, far) = slides(mass, magnitude, keys);
        assert!(
            dead == 0 && far < 5.0,
            "{mass} {magnitude} {keys:?}: {dead} {far}"
        );
    }
}

/// Somebody at the bottom of a shaft, and a lid that comes down softly. Returns how often it harms.
#[test]
fn who_is_pinned_by_something_heavy_is_hurt_again_and_again() {
    let shaft: Boxes = [
        [[-60.0, -60.0, 0.0], [-34.0, 60.0, 200.0]],
        [[34.0, -60.0, 0.0], [60.0, 60.0, 200.0]],
        [[-34.0, -60.0, 0.0], [34.0, -34.0, 200.0]],
        [[-34.0, 34.0, 0.0], [34.0, 60.0, 200.0]],
    ]
    .into();
    let lid = |mass| [(vec![[[-32.0, -32.0, -8.0], [32.0, 32.0, 8.0]]], mass)];
    let policeman = |mass| {
        let [_, auto] = start("0 0 0");
        let keys = [("physdamagescale", "0.01"), ("OnDamaged", "log,Hurt,,0,-1")];
        let things = [hanging("0 0 90", &[]), auto, thing(POLICE, "0 0 1", &keys)];
        let mut play = play(NOWHERE, shaft.clone(), &lid(mass), &things);
        play.wait(3.2);
        play.heard("log.hurt()")
    };
    assert_eq!(policeman(240.0), []);
    let times = policeman(300.0);
    assert!((4..8).contains(&times.len()), "{times:?}");
    assert!(
        times.windows(2).all(|pair| pair[1] - pair[0] > 0.45),
        "{times:?}"
    );
    let player = |mass| {
        let [_, auto] = start("0 0 0");
        let things = [hanging("0 0 90", &[]), auto];
        let mut play = play([0.0; 3], shaft.clone(), &lid(mass), &things);
        hurts(&watch(&mut play, IDLE, 3.0)).len()
    };
    assert_eq!(player(555.0), 0);
    assert!(player(1500.0) > 0);
}

/// Glass and pottery break from the height of a table.
#[test]
fn a_bottle_breaks_sooner_than_a_box() {
    let breaks = |origin: &'static str, is_brittle: bool| {
        let [_, auto] = start("0 0 0");
        let things = [hanging(origin, &[]), auto];
        let mut play = play(NOWHERE, Vec::new(), &[(cube(), 1.0)], &things);
        let tough = Toughness {
            health: 5.0,
            is_brittle,
            ..Toughness::default()
        };
        let arms = Rc::get_mut(&mut play.game.arms).unwrap();
        arms.toughness.insert(1, tough);
        play.wait(1.0);
        play.count("log.broken()") == 1
    };
    assert!(breaks("0 0 48", true) && !breaks("0 0 26", true));
    assert!(!breaks("0 0 48", false));
}

/// Only the thing itself has to be fast.
#[test]
fn who_runs_into_something_is_not_hurt() {
    let own = thing(BOX, "60 0 40", &[("model", "*1")]);
    let post: Boxes = vec![[[-8.0, -8.0, -40.0], [8.0, 8.0, 40.0]]];
    let mut play = play([0.0; 3], Vec::new(), &[(post, 60.0)], &[own]);
    let mut running = walk(0.0);
    running.is_fast = true;
    let log = watch(&mut play, running, 1.0);
    assert!(play.player.feet().x > 25.0);
    assert_eq!(hurts(&log), []);
}

/// A policeman whom the map protects stands it, others do not. The thing flies on with half of its
/// speed.
#[test]
fn enemies_die_of_what_flies_into_them() {
    let hit = |keys: Keys| {
        let [blast, auto] = start("60 0 40");
        let own = [
            ("OnDeath", "log,Dead,,0,-1"),
            ("OnDamaged", "log,Hurt,,0,-1"),
        ];
        let things = [
            hanging("100 0 40", &[]),
            blast,
            auto,
            thing(POLICE, "200 0 1", &[keys, &own].concat()),
        ];
        let mut play = play(NOWHERE, Vec::new(), &[(cube(), CUBE)], &things);
        let mut places = Vec::new();
        while play.count("log.hurt()") == 0 && places.len() < 100 {
            places.push(play.seen(1)[0].origin.x);
            play.wait(0.01);
        }
        // The signal comes one step after the blow.
        let last = places.len() - 2;
        let before = (places[last] - places[last - 1]) * 100.0;
        let from = play.seen(1)[0].origin.x;
        // It soon scrapes along him.
        play.wait(0.01);
        let after = (play.seen(1)[0].origin.x - from) / 0.01;
        play.wait(1.0);
        (
            play.count("log.dead()"),
            before,
            after,
            play.count("log.hurt()"),
        )
    };
    let (deaths, before, after, _) = hit(&[]);
    assert_near(before, 300.0, 5.0);
    assert_near(after, 150.0, 15.0);
    assert_eq!(deaths, 1);
    let (deaths, .., blows) = hit(&[("physdamagescale", "0.001")]);
    assert_eq!((deaths, blows), (0, 1));
}

/// What a thing meets hurts the thing, less than it hurts somebody.
#[test]
fn things_break_when_they_hit_the_floor() {
    let breaks = |origin: &'static str, keys: Keys| {
        let [_, auto] = start("0 0 0");
        let things = [hanging(origin, keys), auto];
        let mut play = play(NOWHERE, Vec::new(), &[(cube(), 30.0)], &things);
        play.wait(2.0);
        assert_eq!(play.count("log.broken()") == 1, play.seen(1).is_empty());
        play.count("log.broken()") == 1
    };
    // From 192: 518 units a second, 27 points of harm.
    let from_a_window = |health| breaks("0 0 200", &[("health", health)]);
    assert!(!from_a_window("30") && from_a_window("25"));
    // Those that the dog plays with break after 60.
    let weak = [("health", "1"), ("physdamagescale", "1")];
    assert!(breaks("0 0 72", &weak) && !breaks("0 0 45", &weak));
    let stands = [("health", "1"), ("spawnflags", "33792")];
    assert!(!breaks("0 0 200", &stands));
}

/// Boards that the map holds and windows are hurt like somebody.
#[test]
fn a_thing_breaks_what_it_flies_into() {
    let hit = |class: &'static str, keys: Keys| {
        let [blast, auto] = start("60 0 40");
        let own = [("model", "*2"), ("OnBreak", "log,Through,,0,-1")];
        let things = [
            hanging("100 0 40", &[]),
            blast,
            auto,
            thing(class, "0 0 0", &[keys, &own].concat()),
        ];
        let board = vec![[[200.0, -40.0, 0.0], [204.0, 40.0, 90.0]]];
        let models = [(cube(), CUBE), (board, 20.0)];
        let mut play = play(NOWHERE, Vec::new(), &models, &things);
        play.wait(1.0);
        play.count("log.through()") == 1
    };
    assert!(hit("func_breakable", &[("health", "70")]));
    assert!(!hit("func_breakable", &[("health", "90")]));
    // A blow of less than that does not count at all.
    let least = |least| {
        hit(
            "func_breakable",
            &[("health", "1"), ("minhealthdmg", least)],
        )
    };
    assert!(least("70") && !least("90"));
    // Bits: any hit breaks it, and none.
    let flags = |health, flags| {
        hit(
            "func_breakable",
            &[("health", health), ("spawnflags", flags)],
        )
    };
    assert!(flags("5000", "512") && !flags("1", "1024"));
    // A loose thing that something holds: a tenth of what is above 250.
    let held = |health| hit(BOX, &[("health", health), ("spawnflags", "32768")]);
    assert!(held("4") && !held("6"));
}

/// Panes with bit 512, on which something falls or is laid down.
#[test]
fn any_hit_breaks_some_panes_but_not_what_is_laid_on_them() {
    let breaks = |origin: &'static str| {
        let pane = [
            ("model", "*2"),
            ("health", "100"),
            ("spawnflags", "512"),
            ("OnBreak", "log,Through,,0,-1"),
        ];
        let [_, auto] = start("0 0 0");
        let things = [
            hanging(origin, &[]),
            auto,
            thing("func_breakable", "0 0 0", &pane),
        ];
        let pane = vec![[[-30.0, -30.0, 50.0], [30.0, 30.0, 54.0]]];
        let models = [(cube(), 5.0), (pane, 20.0)];
        let mut play = play(NOWHERE, Vec::new(), &models, &things);
        play.wait(1.0);
        play.count("log.through()") == 1
    };
    assert!(breaks("0 0 66") && !breaks("0 0 62.5"));
}

/// What breaks a board flies on as fast as before.
#[test]
fn a_board_that_breaks_holds_nothing_up() {
    let [blast, auto] = start("60 0 40");
    let own = [
        ("model", "*2"),
        ("OnBreak", "log,Through,,0,-1"),
        ("health", "10"),
    ];
    let things = [
        hanging("100 0 40", &[]),
        blast,
        auto,
        thing("func_breakable", "0 0 0", &own),
    ];
    let board = vec![[[150.0, -40.0, 0.0], [154.0, 40.0, 90.0]]];
    let models = [(cube(), CUBE), (board, 20.0)];
    let mut play = play(NOWHERE, Vec::new(), &models, &things);
    while play.count("log.through()") == 0 && play.game.time(1.0) < 1.0 {
        play.wait(0.01);
    }
    let from = play.seen(1)[0].origin.x;
    play.wait(0.05);
    assert_near((play.seen(1)[0].origin.x - from) / 0.05, 300.0, 15.0);
}

/// Bit 2: whoever touches it. Bit 4: whoever stands on it, after a moment.
#[test]
fn some_boards_break_when_somebody_comes() {
    let broken = |flags: &'static str, feet: [f64; 3], controls| {
        let own = [
            ("model", "*1"),
            ("health", "100"),
            ("spawnflags", flags),
            ("pressuredelay", "0.5"),
            ("OnBreak", "log,Through,,0,-1"),
        ];
        let things = [thing("func_breakable", "0 0 0", &own)];
        let board = vec![[[60.0, -40.0, 0.0], [160.0, 40.0, 40.0]]];
        let mut play = play(feet, Vec::new(), &[(board, 20.0)], &things);
        watch(&mut play, controls, 1.5);
        play.heard("log.through()")
    };
    let (beside, above) = ([0.0; 3], [100.0, 0.0, 40.0]);
    assert_eq!(broken("0", beside, walk(0.0)), []);
    assert_eq!(broken("4", beside, walk(0.0)), []);
    assert_eq!(broken("3", beside, walk(0.0)), []);
    assert_eq!(broken("2", beside, walk(0.0)).len(), 1);
    assert_eq!(broken("0", above, IDLE), []);
    let [time] = broken("4", above, IDLE)[..] else {
        panic!("not once");
    };
    assert_near(time, 0.5, 0.1);
}

/// Scenario "Полицейские не ломают укрытие": the filter asks who has thrown it.
#[test]
fn it_is_known_who_has_thrown_a_thing() {
    // The player picks the cube up and throws it against the box, or only lets it fall.
    let throws = |keys: Keys, does_throw: bool, is_brittle: bool| {
        let own = [
            ("model", "*2"),
            ("damagefilter", "me"),
            ("OnBreak", "log,Through,,0,-1"),
            ("health", "20"),
        ];
        let filter = [("targetname", "me"), ("filtername", "!player")];
        let things = [
            thing(
                BOX,
                "40 0 50",
                &[keys, &[("model", "*1"), ("health", "500")]].concat(),
            ),
            thing("func_breakable", "0 0 0", &own),
            thing("filter_activator_name", "0 0 0", &filter),
        ];
        let board = vec![[[120.0, -40.0, 0.0], [124.0, 40.0, 120.0]]];
        let shelf = vec![[[30.0, -20.0, 0.0], [50.0, 20.0, 42.0]]];
        let models = [(cube(), 30.0), (board, 20.0)];
        let mut play = play([0.0; 3], shelf, &models, &things);
        let tough = Toughness {
            health: 500.0,
            ..Toughness::default()
        };
        let handling = Handling {
            is_brittle,
            ..Handling::default()
        };
        let arms = Rc::get_mut(&mut play.game.arms).unwrap();
        arms.toughness.insert(1, tough);
        arms.handling.insert(1, handling);
        play.press(10.0, 0.0).wait(0.5);
        assert!(play.game.is_holding());
        if does_throw {
            play.game.wants.attack = true;
        } else {
            play.press(0.0, 0.0);
        }
        play.wait(1.5);
        assert!(!play.game.is_holding());
        (play.count("log.through()") == 1, play.seen(1).is_empty())
    };
    assert_eq!(throws(&[], true, false), (true, false));
    // Some of them break as soon as they meet something, if they are thrown.
    assert_eq!(throws(&[], true, true), (true, true));
    assert_eq!(throws(&[], false, true), (false, false));
}

/// Nobody has thrown a thing that falls by itself, and no filter lets it through.
#[test]
fn a_thing_that_nobody_has_thrown_passes_no_filter() {
    let filters = |class: &'static str, negated: &'static str| {
        let [blast, auto] = start("60 0 40");
        let own = [
            ("model", "*2"),
            ("damagefilter", "me"),
            ("OnBreak", "log,Through,,0,-1"),
            ("health", "20"),
        ];
        let filter = [
            ("targetname", "me"),
            ("filterclass", class),
            ("Negated", negated),
        ];
        let things = [
            hanging("100 0 40", &[]),
            blast,
            auto,
            thing("func_breakable", "0 0 0", &own),
            thing("filter_activator_class", "0 0 0", &filter),
        ];
        let board = vec![[[200.0, -40.0, 0.0], [204.0, 40.0, 90.0]]];
        let models = [(cube(), CUBE), (board, 20.0)];
        let mut play = play(NOWHERE, Vec::new(), &models, &things);
        play.wait(1.0);
        play.count("log.through()") == 1
    };
    assert!(!filters("npc_metropolice", "1") && !filters("func_physbox", "0"));
}

/// Scenario "Зомби бросает бочку": it hurts the player, not more than the strongest blow of a zombie, and
/// it is known who did it.
#[test]
fn a_swatted_thing_hurts() {
    let swats = |mass| {
        let own = [("model", "*1"), ("massscale", mass)];
        let things = [
            thing(BOX, "240 0 0", &own),
            thing(ZOMBIE, "300 0 1", &[("angles", "0 180 0")]),
        ];
        let loose: Boxes = vec![[[-12.0, -20.0, 0.0], [12.0, 20.0, 40.0]]];
        let mut play = play([0.0; 3], Vec::new(), &[(loose, 200.0)], &things);
        let zombie = only(&play, ZOMBIE);
        let log = watch(&mut play, IDLE, 5.0);
        let (amount, kind, by) = hurts(&log)[0];
        assert_eq!((kind, by), (harm::CRUSH, zombie));
        amount
    };
    // 10 kg with 500 units a second, and 40 kg.
    assert_near(swats("0.05"), 20.0, 3.0);
    assert_eq!(swats("0.2"), 25.0);
}

/// The same limit for an ally of the player, who has 100 points: 80 would be too much for him.
#[test]
fn a_swatted_thing_hurts_an_ally_no_more_than_the_player() {
    let own = [("model", "*1"), ("massscale", "0.2")];
    let things = [
        thing(BOX, "240 0 0", &own),
        thing(ZOMBIE, "300 0 1", &[("angles", "0 180 0")]),
        thing("npc_monk", "0 0 1", &[("OnDamaged", "log,Hit,,0,-1")]),
    ];
    let loose: Boxes = vec![[[-12.0, -20.0, 0.0], [12.0, 20.0, 40.0]]];
    let mut play = play([-900.0, 0.0, 0.0], Vec::new(), &[(loose, 200.0)], &things);
    let monk = only(&play, "npc_monk");
    for _ in 0..50 {
        if play.count("log.hit()") == 0 {
            play.wait(0.1);
        }
    }
    assert_eq!(play.count("log.hit()"), 1);
    let zombie = only(&play, ZOMBIE);
    let mut hurt = |amount| {
        let blow = headwater_game::Blow {
            amount,
            kind: harm::CLAWS,
            from: None,
            at: None,
            by: zombie,
        };
        play.game.hurt(monk, blow)
    };
    assert!(!hurt(74.0) && hurt(2.0));
}
