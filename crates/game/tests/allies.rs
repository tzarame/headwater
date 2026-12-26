//! Father Grigori fights on the side of the player, leads and follows.
//! `docs/behaviour/way-ravenholm.md`, section 3.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::DVec3;
use headwater_formats::graph::{Graph, Means, Wild};
use headwater_game::{Exit, Game, harm};
use headwater_world::arms::{Arsenal, Skill};
use headwater_world::models::Models;
use headwater_world::solid::Solids;
use headwater_world::timing::{Leg, Pace};

use common::{IDLE, Play, assert_near, walk};
use fights::{Pairs, ZOMBIE, assert_in_the_open, endure, hit, only, sounds, thing, watch};

const MONK: &str = "npc_monk";
const SHOT: &str = "Weapon_Shotgun.NPC_Single";

type Keys<'a> = &'a [(&'static str, &'static str)];

/// Grigori looks along x. A bullet takes 30.
fn monk(origin: &'static str, more: Keys) -> Pairs {
    let own = [
        ("targetname", "monk"),
        ("additionalequipment", "weapon_annabelle"),
        ("OnDeath", "log,Dead,,0,-1"),
        ("OnHearPlayer", "log,Heard,,0,-1"),
    ];
    thing(MONK, origin, &[more, &own].concat())
}

fn play(feet: [f64; 3], walls: common::Boxes, entities: &[Pairs]) -> Play {
    let map = fights::map(walls, &[], entities);
    let monks: Vec<_> = (0..)
        .zip(&map.entities)
        .filter_map(|(number, own)| (own.class() == MONK.as_bytes()).then_some(number))
        .collect();
    let mut play = fights::play_map(feet, map);
    let pace = |seconds, loops, speed, events: &[(f64, &str)]| Pace {
        seconds,
        loops,
        speed,
        events: events
            .iter()
            .map(|(t, e)| (t / seconds, (*e).to_owned()))
            .collect(),
        ..Pace::default()
    };
    for number in monks {
        let build = play.game.timing.people.get_mut(&number).unwrap();
        build.eyes = DVec3::Z * 60.0;
        let own = play.game.timing.movements.entry(number).or_default();
        let all = [
            ("shoot_gun", pace(1.5, false, 0.0, &[(0.5, "50")])),
            ("reload_smg1", pace(3.0, false, 0.0, &[(2.0, "3015")])),
            ("run_holding_all", pace(0.5, true, 200.0, &[])),
            ("walkholdall1", pace(1.0, true, 80.0, &[])),
            ("idle_smg1_aim", pace(1.0, true, 0.0, &[])),
        ];
        own.extend(all.map(|(name, pace)| (name.to_owned(), pace)));
    }
    play.game.arms = Arsenal {
        skill: Skill::read(
            b"sk_npc_dmg_357 \"30\"\nsk_npc_head \"3\"\nsk_npc_chest \"1\"\n\
              sk_zombie_dmg_one_slash \"20\"\nsk_zombie_dmg_both_slash \"25\"\n",
        ),
        ..Arsenal::default()
    }
    .into();
    play
}

fn place(play: &Play, class: &str) -> DVec3 {
    let id = only(play, class);
    let own = play.game.placed(1.0).find(|own| own.id == id).unwrap();
    own.origin
}

fn zombie(origin: &'static str, more: Keys) -> Pairs {
    thing(
        ZOMBIE,
        origin,
        // Its headcrab always gets away, and nobody here waits for that.
        &[
            more,
            &[
                ("OnDeath", "log,Killed,,0,-1"),
                ("OnDeath", "npc_headcrab,Kill,,0.02,-1"),
            ],
        ]
        .concat(),
    )
}

/// It stands behind a low wall that it cannot get over.
const FENCE: [[f64; 3]; 2] = [[300.0, -900.0, 0.0], [310.0, 900.0, 40.0]];

/// Sends these signals when the map begins.
fn auto(signals: &[&'static str]) -> Pairs {
    let signals: Vec<_> = signals.iter().map(|own| ("OnMapSpawn", *own)).collect();
    thing("logic_auto", "0 0 0", &signals)
}

const LAST: &str = "it,SetHealth,5000,0,-1";
const IT: (&str, &str) = ("targetname", "it");
/// Behind him.
const BEHIND: [f64; 3] = [-300.0, 0.0, 0.0];

/// A shot takes the whole body, and the next one comes when its movement is over. After two he loads.
#[test]
fn he_shoots_at_what_he_sees_and_loads_after_two() {
    let entities = [monk("0 0 1", &[]), zombie("500 0 1", &[IT]), auto(&[LAST])];
    let mut play = play(BEHIND, vec![FENCE], &entities);
    let shots = sounds(&watch(&mut play, IDLE, 14.0), SHOT);
    let gaps: Vec<_> = shots.windows(2).map(|pair| pair[1] - pair[0]).collect();
    assert!(shots.len() >= 4, "{shots:?}");
    assert_near(gaps[0], 1.5, 0.05);
    assert!((4.0..6.0).contains(&gaps[1]), "{gaps:?}");
    assert_near(gaps[2], 1.5, 0.05);
    assert!(place(&play, MONK).length() < 20.0, "he stays");
}

/// 50 points of health: two shots each.
#[test]
fn he_kills_and_hurts_no_friends() {
    let entities = [
        monk("0 0 1", &[]),
        zombie("350 0 1", &[]),
        zombie("350 90 1", &[]),
    ];
    let mut own = play(BEHIND, vec![FENCE], &entities);
    let log = endure(&mut own, 30.0);
    // Also the second one, whenever the first one falls.
    assert_eq!(own.count("log.killed()"), 2);
    assert!((4..12).contains(&sounds(&log, SHOT).len()));
    // Right behind his shoulder the player is in no danger.
    let mut near = play([-30.0, 0.0, 0.0], vec![FENCE], &entities);
    assert!(!sounds(&endure(&mut near, 8.0), SHOT).is_empty());
    // One behind the other: then the first one gets it, and he does not wait.
    let row = [
        monk("0 0 1", &[]),
        zombie("400 0 1", &[]),
        zombie("360 0 1", &[]),
        zombie("320 0 1", &[]),
    ];
    let ditch = vec![[[290.0, -900.0, 0.0], [300.0, 900.0, 40.0]]];
    let mut many = play([0.0, 300.0, 0.0], ditch, &row);
    endure(&mut many, 30.0);
    assert_eq!(many.count("log.killed()"), 3);
    // The player stands in the way. He steps aside.
    let mut play = play([100.0, 0.0, 0.0], vec![FENCE], &entities);
    let log = endure(&mut play, 8.0);
    assert!(!sounds(&log, SHOT).is_empty());
    assert!(place(&play, MONK).y.abs() > 30.0, "{}", place(&play, MONK));
    // Also if it is right behind the player and strikes.
    let close = [
        monk("0 0 1", &[]),
        zombie("95 0 1", &[("angles", "0 180 0")]),
    ];
    let mut beside = crate::play([60.0, 0.0, 0.0], Vec::new(), &close);
    endure(&mut beside, 15.0);
    assert_eq!(beside.count("log.killed()"), 1);
    assert_eq!(play.game.kit.health, 100.0);
}

#[test]
fn an_exact_shot_never_misses() {
    let shots_for = |signal: &'static str| {
        let entities = [
            monk("0 0 1", &[]),
            zombie("1500 0 1", &[IT, ("OnDamaged", "log,Hit,,0,-1")]),
            auto(&[LAST, signal]),
        ];
        let mut play = play(BEHIND, vec![FENCE], &entities);
        let shots = sounds(&endure(&mut play, 30.0), SHOT).len();
        (shots, play.count("log.hit()"))
    };
    let (shots, hits) = shots_for("monk,PerfectAccuracyOn,,0,-1");
    assert!(shots >= 7 && hits == shots, "{shots} {hits}");
    let (shots, hits) = shots_for("monk,PerfectAccuracyOff,,0,-1");
    assert!(shots >= 7 && hits < shots, "{shots} {hits}");
}

/// Zombies can kill him, and then the map is told. The player cannot. Only the map makes him better.
#[test]
fn he_can_die_but_not_by_the_player() {
    let mut own = play(BEHIND, Vec::new(), &[monk("0 0 1", &[])]);
    let id = only(&own, MONK);
    for _ in 0..20 {
        assert!(!hit(&mut own, id, 50.0, harm::BULLET));
    }
    own.wait(0.5);
    assert_eq!(own.count("log.dead()"), 0);
    let harm = |play: &mut Play, amount, kind| {
        let blow = headwater_game::Blow {
            amount,
            kind,
            from: None,
            at: None,
            by: id,
        };
        play.game.hurt(id, blow)
    };
    let hurt = |play: &mut Play, amount| harm(play, amount, harm::CLAWS);
    assert!(!hurt(&mut own, 90.0));
    own.wait(25.0);
    assert!(!hurt(&mut own, 9.0), "one is left");
    assert!(hurt(&mut own, 2.0));
    own.wait(0.1);
    assert_eq!(own.count("log.dead()"), 1);
    // His medicine helps against poison.
    let mut bitten = play(BEHIND, Vec::new(), &[monk("0 0 1", &[])]);
    assert!(!harm(&mut bitten, 500.0, harm::POISON));
    // He may shoot at a canister beside him.
    assert!(!harm(&mut bitten, 500.0, harm::BLAST));
    assert!(!hurt(&mut bitten, 99.0));
    // They are too many, and there is no way out.
    let around = ["60 0 1", "90 60 1", "90 -60 1", "120 0 1", "150 40 1"];
    let around = around.map(|place| zombie(place, &[("angles", "0 180 0")]));
    let entities = [&[monk("0 0 1", &[])][..], &around].concat();
    let corner = vec![
        [[-40.0, -200.0, 0.0], [-30.0, 200.0, 200.0]],
        [[-40.0, 100.0, 0.0], [200.0, 110.0, 200.0]],
        [[-40.0, -110.0, 0.0], [200.0, -100.0, 200.0]],
        [[190.0, -200.0, 0.0], [200.0, 200.0, 200.0]],
    ];
    let mut play = play([-900.0, 0.0, 0.0], corner, &entities);
    endure(&mut play, 40.0);
    assert_eq!(play.count("log.dead()"), 1);
}

/// A row of nodes along x to walk over.
fn row(from: f32, count: usize) -> Graph {
    let nodes = (0..count).map(|n| Some([from + 150.0 * n as f32, 0.0, 0.0]));
    Graph {
        nodes: nodes.collect(),
        links: (1..count).map(|n| [n - 1, n]).collect(),
    }
}

/// Slow ones never get him in the open: he runs to the next node and loads on the way. At a point of an
/// attack too, and then he goes back there.
#[test]
fn he_goes_back_from_whoever_comes_near() {
    let entities = [
        monk("0 0 1", &[("OnDamaged", "log,Hurt,,0,-1")]),
        zombie("150 0 1", &[IT]),
        auto(&["it,SetHealth,240,0,-1"]),
    ];
    let aside = [-300.0, 300.0, 0.0];
    let mut own = play(aside, Vec::new(), &entities);
    own.game.timing.graph = Some(row(-900.0, 9));
    let log = endure(&mut own, 40.0);
    assert_eq!([own.count("log.killed()"), own.count("log.hurt()")], [1, 0]);
    assert!(place(&own, MONK).x < -60.0, "{}", place(&own, MONK));
    // Three seconds for loading, less than half a second more to begin.
    let shots = sounds(&log, SHOT);
    assert_near(shots[2] - shots[1], 3.0 + 1.5, 0.7);
    let assault = thing(
        "ai_goal_assault",
        "0 0 0",
        &[
            ("actor", "monk"),
            ("rallypoint", "rally"),
            ("StartActive", "1"),
        ],
    );
    let rally = thing(
        "assault_rallypoint",
        "0 0 1",
        &[("targetname", "rally"), ("assaultpoint", "point")],
    );
    let point = thing(
        "assault_assaultpoint",
        "0 0 1",
        &[("targetname", "point"), ("nevertimeout", "1")],
    );
    let entities = [&entities[..], &[assault, rally, point]].concat();
    let mut play = play(aside, Vec::new(), &entities);
    play.game.timing.graph = Some(row(-900.0, 9));
    let mut farthest = 0.0_f64;
    for _ in 0..50 {
        endure(&mut play, 1.0);
        farthest = farthest.min(place(&play, MONK).x);
    }
    assert_eq!(
        [play.count("log.killed()"), play.count("log.hurt()")],
        [1, 0]
    );
    assert!(farthest < -100.0, "{farthest}");
    assert!(place(&play, MONK).length() < 40.0, "{}", place(&play, MONK));
}

/// Nothing leads to the point of an attack. He is put there as soon as the player does not look, and in the
/// end all the same: the gate of the cemetery waits for him.
#[test]
fn he_is_at_his_point_in_the_end() {
    let wall = vec![
        [[400.0, -900.0, 0.0], [410.0, 900.0, 40.0]],
        [[400.0, -900.0, 60.0], [410.0, 900.0, 200.0]],
    ];
    let attack = [
        ("actor", "monk"),
        ("rallypoint", "rally"),
        ("StartActive", "1"),
    ];
    let rally = [("targetname", "rally"), ("assaultpoint", "point")];
    let point = [
        ("targetname", "point"),
        ("nevertimeout", "1"),
        ("OnArrival", "log,There,,0,-1"),
    ];
    let entities = [
        monk("0 0 1", &[]),
        thing("ai_goal_assault", "0 0 0", &attack),
        thing("assault_rallypoint", "0 0 1", &rally),
        thing("assault_assaultpoint", "800 0 1", &point),
    ];
    let arrives = |looks: f32| {
        let mut play = play(BEHIND, wall.clone(), &entities);
        let look = headwater_movement::Controls {
            look: [0.0, looks],
            ..IDLE
        };
        (0..120).find(|_| {
            watch(&mut play, look, 1.0);
            place(&play, MONK).x > 700.0
        })
    };
    // Looks away, and at him.
    assert!((28..34).contains(&arrives(180.0).unwrap()));
    assert!((100..107).contains(&arrives(0.0).unwrap()));
    // Nobody is put on the head of somebody else, or into them.
    let taken = [&entities[..], &[thing("npc_citizen", "800 0 1", &[])]].concat();
    let mut play = play(BEHIND, wall.clone(), &taken);
    let away = headwater_movement::Controls {
        look: [0.0, 180.0],
        ..IDLE
    };
    watch(&mut play, away, 34.0);
    let [there, other] = [MONK, "npc_citizen"].map(|class| place(&play, class));
    assert!(there.x > 650.0 && there.z < 1.0, "{there}");
    assert!(there.distance(other) > 32.0, "{there} {other}");
}

/// Nobody gets away from a fast one, so he shoots it. And from two places he takes the one from where he can
/// run on.
#[test]
fn he_knows_when_and_where_to_run() {
    let entities = [
        monk("0 0 1", &[]),
        thing(
            "npc_fastzombie",
            "900 0 1",
            &[("angles", "0 180 0"), ("OnDeath", "log,Killed,,0,-1")],
        ),
    ];
    let mut fast = play([0.0, 700.0, 0.0], Vec::new(), &entities);
    fast.game.timing.graph = Some(row(-900.0, 9));
    let mut least = 0.0_f64;
    for _ in 0..400 {
        endure(&mut fast, 0.1);
        least = least.min(place(&fast, MONK).x);
        if fast.count("log.killed()") == 1 {
            break;
        }
    }
    assert_eq!(fast.count("log.killed()"), 1);
    assert!(least > -60.0, "{least}");

    let entities = [monk("0 0 1", &[]), zombie("110 0 1", &[IT]), auto(&[LAST])];
    let mut slow = play([900.0, 700.0, 0.0], Vec::new(), &entities);
    // A corner far away, and a way on that begins nearer.
    let nodes = [[0.0, 0.0], [-700.0, 300.0], [0.0, -300.0], [0.0, -700.0]];
    slow.game.timing.graph = Some(Graph {
        nodes: nodes.map(|[x, y]: [f32; 2]| Some([x, y, 0.0])).into(),
        links: vec![[0, 1], [0, 2], [2, 3]],
    });
    endure(&mut slow, 1.5);
    let there = place(&slow, MONK);
    assert!(there.y < -30.0, "{there}");
}

/// Two have him at a wall. He runs out beside them, and is not beaten there.
#[test]
fn he_breaks_out_of_a_corner() {
    let corner = vec![
        [[-40.0, -300.0, 0.0], [-30.0, 300.0, 200.0]],
        [[-40.0, 290.0, 0.0], [900.0, 300.0, 200.0]],
        [[-40.0, -300.0, 0.0], [900.0, -290.0, 200.0]],
    ];
    let away = ("angles", "0 180 0");
    let hurt = ("OnDamaged", "log,Hurt,,0,-1");
    let entities = [
        monk("0 0 1", &[hurt]),
        zombie("45 20 1", &[away, IT]),
        zombie("45 -25 1", &[away, IT]),
        auto(&[LAST]),
    ];
    let mut play = play([800.0, 60.0, 0.0], corner, &entities);
    endure(&mut play, 3.0);
    assert!(
        place(&play, MONK).length() > 100.0,
        "{}",
        place(&play, MONK)
    );
    assert!(play.count("log.hurt()") <= 2);
}

/// The gate of the cemetery is shut, though the graph has a link through it. He does not run against it.
#[test]
fn he_does_not_run_away_through_a_shut_gate() {
    let entities = [
        monk("0 0 1", &[("OnDamaged", "log,Hurt,,0,-1")]),
        zombie("150 0 1", &[IT, ("angles", "0 180 0")]),
        auto(&["it,SetHealth,120,0,-1"]),
    ];
    let gate = vec![[[-160.0, -900.0, 0.0], [-150.0, 900.0, 200.0]]];
    let mut play = play([600.0, 600.0, 0.0], gate, &entities);
    // The one behind the gate would be the farthest from it.
    let nodes = [[0.0, 0.0], [-900.0, 0.0]].into_iter();
    let nodes = nodes.chain((1..8).map(|n| [0.0, -250.0 * n as f32]));
    let nodes = nodes.map(|[x, y]: [f32; 2]| Some([x, y, 0.0]));
    play.game.timing.graph = Some(Graph {
        nodes: nodes.collect(),
        links: [[0, 1], [0, 2]]
            .into_iter()
            .chain((2..8).map(|n| [n, n + 1]))
            .collect(),
    });
    endure(&mut play, 30.0);
    assert_eq!(
        [play.count("log.killed()"), play.count("log.hurt()")],
        [1, 0]
    );
}

/// Somebody stands in the way of his flight. He shoots then, and does not only try to get away.
#[test]
fn he_shoots_if_he_does_not_get_away() {
    let entities = [
        monk("0 0 1", &[]),
        thing("npc_citizen", "-100 0 1", &[]),
        zombie("120 0 1", &[IT, ("angles", "0 180 0")]),
        auto(&[LAST]),
    ];
    let lane = vec![
        [[-900.0, 24.0, 0.0], [900.0, 30.0, 200.0]],
        [[-900.0, -30.0, 0.0], [900.0, -24.0, 200.0]],
    ];
    let mut play = play([2000.0, 600.0, 0.0], lane, &entities);
    play.game.timing.graph = Some(row(-300.0, 3));
    let shots = sounds(&endure(&mut play, 14.0), SHOT);
    assert!(shots.len() >= 2, "{shots:?}");
}

/// Whoever comes from behind does not get him either.
#[test]
fn he_notices_who_comes_from_behind() {
    let entities = [
        monk("0 0 1", &[("OnDamaged", "log,Hurt,,0,-1")]),
        zombie("-170 0 1", &[]),
    ];
    let mut play = play([0.0, 300.0, 0.0], Vec::new(), &entities);
    endure(&mut play, 15.0);
    assert_eq!(
        [play.count("log.killed()"), play.count("log.hurt()")],
        [1, 0]
    );
}

/// He does not stop for somebody far away when he leads, and loads on the way.
#[test]
fn he_leads_on_past_whoever_is_far_away() {
    let entities = [
        monk("0 0 1", &[]),
        zombie("700 500 1", &[IT]),
        there("1500 0 1"),
        lead(&[("LeadDistance", "5000"), ("WaitDistance", "5000")]),
        auto(&[LAST, "lead,Activate,,0,-1"]),
    ];
    let fence = vec![[[-900.0, 250.0, 0.0], [3000.0, 260.0, 40.0]]];
    let mut play = play(BEHIND, fence, &entities);
    endure(&mut play, 9.0);
    assert!(place(&play, MONK).x > 1400.0, "{}", place(&play, MONK));
}

/// They are many, and he cannot shoot all of them. He runs past those who are not in his way, and stops
/// for one who is.
#[test]
fn he_runs_past_slow_ones_beside_his_way() {
    let passes = |places: [&'static str; 3]| {
        let slow = places.map(|place| zombie(place, &[]));
        let entities = [
            monk("0 0 1", &[("OnDamaged", "log,Hurt,,0,-1")]),
            there("1500 0 1"),
            lead(&[("LeadDistance", "5000"), ("WaitDistance", "5000")]),
            auto(&["lead,Activate,,0,-1"]),
        ];
        let entities = [&entities[..], &slow].concat();
        let mut play = play(BEHIND, Vec::new(), &entities);
        let shots = sounds(&endure(&mut play, 9.0), SHOT).len();
        let is_there = place(&play, MONK).x > 1400.0;
        (is_there, shots, play.count("log.hurt()"))
    };
    // One shot before he sets out.
    let (is_there, shots, _) = passes(["400 150 1", "600 -150 1", "800 160 1"]);
    assert!(is_there && shots <= 1, "{shots}");
    // Nor does he run into them if they stand on it.
    let (is_there, shots, hurt) = passes(["400 0 1", "600 20 1", "800 -20 1"]);
    assert!(!is_there && shots > 1 && hurt == 0, "{shots} {hurt}");
}

/// He does not care for the noises of a friend.
#[test]
fn he_does_not_look_for_the_player() {
    let mut play = play([-200.0, 0.0, 0.0], Vec::new(), &[monk("0 0 1", &[])]);
    play.run(walk(180.0), 0.5);
    let fast = headwater_movement::Controls {
        is_fast: true,
        ..walk(90.0)
    };
    play.run(fast, 3.0).wait(5.0);
    assert!(place(&play, MONK).length() < 5.0);
}

fn lead(more: Keys) -> Pairs {
    let own = [
        ("targetname", "lead"),
        ("actor", "monk"),
        ("goal", "there"),
        ("Run", "1"),
        ("Retrieve", "1"),
        ("LeadDistance", "128"),
        ("RetrieveDistance", "160"),
        ("WaitDistance", "250"),
        ("OnArrival", "log,Arrived,,0,-1"),
        ("OnSuccess", "log,Success,,0,-1"),
    ];
    thing("ai_goal_lead", "0 0 0", &[more, &own].concat())
}

fn there(place: &'static str) -> Pairs {
    thing("info_target", place, &[("targetname", "there")])
}

/// He sets out when the player is near, waits when the player stays behind, comes back, and goes on.
#[test]
fn he_leads_waits_and_comes_back() {
    let entities = [
        monk("0 0 1", &[]),
        there("900 0 1"),
        lead(&[]),
        auto(&["lead,Activate,,1,-1"]),
    ];
    let mut play = play([-400.0, 0.0, 0.0], Vec::new(), &entities);
    play.wait(1.5);
    assert!(
        place(&play, MONK).length() < 5.0,
        "the player is too far away"
    );
    // He comes to fetch the player, and then they go.
    play.wait(6.5);
    let fetched = place(&play, MONK).distance(play.player.feet());
    assert!(fetched < 160.0, "{fetched}");
    play.wait(4.0);
    let mut farthest = 0f64;
    let mut nearest = f64::INFINITY;
    for _ in 0..40 {
        play.wait(0.2);
        let far = place(&play, MONK).distance(play.player.feet());
        (farthest, nearest) = (farthest.max(far), nearest.min(far));
        assert_in_the_open(&mut play);
    }
    assert!((128.0..260.0).contains(&farthest), "{farthest}");
    assert!(nearest < 160.0, "{nearest}");
    // With the player at his side he gets there.
    for _ in 0..150 {
        let left = place(&play, MONK).x - play.player.feet().x;
        play.run(if left > 40.0 { walk(0.0) } else { IDLE }, 0.1);
        if play.count("log.success()") == 1 {
            break;
        }
    }
    assert_near(place(&play, MONK).x, 900.0, 40.0);
    assert_eq!(
        [play.count("log.arrived()"), play.count("log.success()")],
        [1, 1]
    );
}

#[test]
fn a_goal_that_is_over_leads_nobody() {
    let entities = [
        monk("0 0 1", &[]),
        there("900 0 1"),
        lead(&[("LeadDistance", "5000"), ("WaitDistance", "5000")]),
        auto(&["lead,Activate,,0,-1", "lead,Deactivate,,2,-1"]),
    ];
    let mut own = play([-100.0, 0.0, 0.0], Vec::new(), &entities);
    own.wait(3.0);
    let stopped = place(&own, MONK).x;
    assert!((200.0..500.0).contains(&stopped), "{stopped}");
    own.wait(2.0);
    assert_near(place(&own, MONK).x, stopped, 1.0);
}

#[test]
fn he_follows_the_player() {
    let follow = thing(
        "ai_goal_follow",
        "0 0 0",
        &[
            ("targetname", "follow"),
            ("actor", "monk"),
            ("Formation", "1"),
        ],
    );
    let entities = [monk("0 0 1", &[]), follow, auto(&["follow,Activate,,0,-1"])];
    let mut play = play([-200.0, 0.0, 0.0], Vec::new(), &entities);
    play.wait(2.0);
    assert!(place(&play, MONK).length() < 5.0, "near enough");
    play.run(walk(180.0), 6.0).wait(5.0);
    assert!(play.player.feet().x < -1000.0);
    let far = place(&play, MONK).distance(play.player.feet());
    assert!((140.0..300.0).contains(&far), "{far}");
}

/// On `d1_town_02` he takes a gun from the floor and throws it to the player.
#[test]
fn he_throws_what_the_movement_names_to_a_place() {
    let gift = thing("prop_physics", "40 40 1", &[("targetname", "gift")]);
    let spot = thing("info_target", "500 200 40", &[("targetname", "spot")]);
    let script = thing(
        "scripted_sequence",
        "0 0 0",
        &[
            ("targetname", "script"),
            ("m_iszEntity", "monk"),
            ("m_iszPlay", "offer"),
            ("m_fMoveTo", "0"),
        ],
    );
    let signals = auto(&["script,BeginSequence,,1,-1"]);
    // The player stands where it comes down.
    let entities = [monk("0 0 1", &[]), gift, spot, script, signals];
    let mut play = play([500.0, 200.0, 0.0], Vec::new(), &entities);
    let id = only(&play, MONK);
    let own = play.game.things().find(|(own, _)| *own == id).unwrap().1;
    let offer = Pace {
        seconds: 2.0,
        events: vec![
            (0.25, "2040 gift".to_owned()),
            (0.75, "2041 spot".to_owned()),
        ],
        ..Pace::default()
    };
    let movements = play.game.timing.movements.get_mut(&own).unwrap();
    movements.insert("offer".to_owned(), offer);
    let gift = |play: &Play| place(play, "prop_physics");
    play.wait(1.4);
    let lies = gift(&play);
    play.wait(0.2);
    assert_ne!(gift(&play), lies);
    assert_eq!(gift(&play), place(&play, MONK), "it hangs on him");
    // It leaves his hand one and a half seconds after the start, and flies for 0.8.
    play.wait(0.85);
    assert_eq!(gift(&play), place(&play, MONK));
    let mut nearest = (f64::INFINITY, 0.0);
    for step in 0..150 {
        play.step(IDLE, false);
        let far = gift(&play).distance(DVec3::new(500.0, 200.0, 40.0));
        if far < nearest.0 {
            nearest = (far, f64::from(step) / 100.0);
        }
    }
    assert!(nearest.0 < 40.0, "{nearest:?}");
    assert_near(nearest.1, 0.85, 0.15);
    assert_eq!(play.game.kit.health, 100.0);
}

/// Between two places where one can walk there is only a jump. He goes to the shorter one, though that is
/// a way round, and a script carries him over the wall. `d1_town_02a`.
#[test]
fn he_goes_to_where_a_script_lets_him_jump() {
    // The second one hides the place for the jump from where he starts.
    let wall = vec![
        [[300.0, -900.0, 0.0], [340.0, 900.0, 100.0]],
        [[100.0, 60.0, 0.0], [120.0, 900.0, 100.0]],
    ];
    let script = thing(
        "scripted_sequence",
        "250 200 0",
        &[
            ("targetname", "over"),
            ("m_iszEntity", "monk"),
            ("m_iszPlay", "jump"),
            ("m_fMoveTo", "1"),
        ],
    );
    let entities = [
        monk("0 0 1", &[]),
        there("600 0 1"),
        lead(&[("LeadDistance", "5000"), ("WaitDistance", "5000")]),
        script,
        auto(&["lead,Activate,,0,-1", "over,BeginSequence,,6,-1"]),
    ];
    let mut play = play(BEHIND, wall, &entities);
    let nodes = [
        [0.0, 0.0],
        [200.0, 0.0],
        [250.0, 200.0],
        [390.0, 200.0],
        [600.0, 0.0],
    ];
    let nodes = nodes.map(|[x, y]: [f32; 2]| Some([x, y, 0.0]));
    let graph = |links: &[[usize; 2]]| Graph {
        nodes: nodes.into(),
        links: links.into(),
    };
    play.game.timing.graph = Some(graph(&[[0, 1], [1, 2], [3, 4]]));
    play.game.timing.wild = Some(Wild {
        // The last three: one within the first half, a long one, and the right one.
        graph: graph(&[[0, 1], [1, 2], [3, 4], [0, 2], [1, 4], [2, 3]]),
        means: [[Means::Walk; 3], [Means::Leap; 3]].concat(),
        walls: vec![0.0; 5],
    });
    let id = only(&play, MONK);
    let own = play.game.things().find(|(own, _)| *own == id).unwrap().1;
    let jump = Pace {
        seconds: 1.0,
        path: vec![Leg {
            until: 1.0,
            speeds: [1.0; 2],
            place: DVec3::X * 150.0,
            turn: 0.0,
        }],
        ..Pace::default()
    };
    let movements = play.game.timing.movements.get_mut(&own).unwrap();
    movements.insert("jump".to_owned(), jump);
    play.wait(5.0);
    let waits = place(&play, MONK);
    assert!(
        waits.distance(DVec3::new(250.0, 200.0, 0.0)) < 15.0,
        "{waits}"
    );
    play.wait(6.0);
    let arrived = place(&play, MONK);
    assert!(
        arrived.distance(DVec3::new(600.0, 0.0, 0.0)) < 40.0,
        "{arrived}"
    );
}

/// Zombies want the player. They take a companion only if he is twice as near, or if they have not seen the
/// player for three seconds.
#[test]
fn zombies_leave_a_companion_alone_who_is_not_much_nearer() {
    // He cannot shoot, and nobody gets to anybody.
    let unarmed = |origin| {
        let mut own = monk(origin, &[]);
        own.retain(|(key, _)| *key != "additionalequipment");
        own
    };
    let chosen = |at: &'static str, feet: [f64; 3], walls: common::Boxes| {
        let mut play = play(feet, walls, &[unarmed(at), zombie("0 0 1", &[])]);
        play.wait(2.0);
        let zombie = only(&play, ZOMBIE);
        (play.game.foe_of(zombie), play)
    };
    let player = headwater_game::PLAYER;
    let (foe, _) = chosen("150 60 1", [250.0, 0.0, 0.0], Vec::new());
    assert_eq!(foe, Some(player));
    let (foe, play) = chosen("100 60 1", [350.0, 0.0, 0.0], Vec::new());
    assert_eq!(foe, Some(only(&play, MONK)));
    // Nobody sees the player behind a wall.
    let wall = vec![[[200.0, -900.0, 0.0], [210.0, 900.0, 200.0]]];
    let (foe, play) = chosen("150 60 1", [250.0, 0.0, 0.0], wall.clone());
    assert_eq!(foe, Some(only(&play, MONK)));
    // Whoever has just gone behind it is still wanted for a while.
    let (foe, mut play) = chosen("150 -600 1", [180.0, -300.0, 0.0], wall);
    assert_eq!(foe, Some(player));
    let there = DVec3::new(250.0, -300.0, 0.1);
    play.player.teleport(there, DVec3::ZERO, &play.game.world);
    let zombie = only(&play, ZOMBIE);
    play.wait(2.5);
    assert_eq!(play.game.foe_of(zombie), Some(player));
    play.wait(1.5);
    assert_eq!(play.game.foe_of(zombie), Some(only(&play, MONK)));
}

/// `docs/behaviour/map-transition.md`, 3. Into a map that has him for a start he comes in any case, and into
/// others only while he leads.
#[test]
fn he_crosses_with_his_wounds_while_he_leads() {
    // Not by the player, who does nothing to him.
    let hurt = |play: &mut Play, amount: f64| {
        let id = only(play, MONK);
        let blow = headwater_game::Blow {
            amount,
            kind: harm::CLUB,
            from: None,
            at: None,
            by: id,
        };
        play.game.hurt(id, blow)
    };
    let landmark = thing("info_landmark", "0 0 0", &[("targetname", "between")]);
    for (leads, is_awaited) in [(true, true), (false, true), (true, false), (false, false)] {
        let begins: &[&str] = if leads { &["lead,Activate,,0,-1"] } else { &[] };
        let entities = [
            monk("0 0 1", &[]),
            there("900 0 1"),
            lead(&[]),
            auto(begins),
            landmark.clone(),
        ];
        let mut before = play([-60.0, 0.0, 0.0], Vec::new(), &entities);
        before.wait(1.0);
        assert!(!hurt(&mut before, 40.0));
        let was = place(&before, MONK);
        assert_eq!(was.x > 50.0, leads, "{was}");

        let template = [("Template01", "monk"), ("targetname", "start")];
        let next = [
            landmark.clone(),
            monk("300 300 1", &[]),
            thing("point_template", "0 0 0", &template),
        ];
        let next = if is_awaited { &next[..] } else { &next[..1] };
        let mut next = fights::map(Vec::new(), &[], next);
        next.leaves
            .iter_mut()
            .for_each(|leaf| leaf.cluster = Some(0));
        let exit = Exit {
            map: "second".to_owned(),
            landmark: "between".to_owned(),
        };
        let luggage = before.game.pack(&exit, &mut next).unwrap();
        let mut solids = Solids::new(&next, &Models::default());
        solids.entities.extend(fights::shapes(&next));
        let mut player = before.player.clone();
        let game = Game::arrive(next.into(), solids, &luggage, &mut player);
        let mut after = Play::in_game(game, player);
        let there = after.game.find("monk");
        assert_eq!(there.len(), usize::from(leads || is_awaited));
        if !there.is_empty() {
            assert_near(place(&after, MONK).distance(was), 0.0, 2.0);
            assert!(hurt(&mut after, 70.0), "{leads} {is_awaited}");
        }
    }
}

/// If such a script has played already he does it without one, with the same movement.
#[test]
fn he_jumps_down_himself_if_no_script_is_left() {
    let rock = vec![[[-300.0, -300.0, 0.0], [250.0, 300.0, 71.0]]];
    let script = thing(
        "scripted_sequence",
        "230 0 71",
        &[
            ("targetname", "over"),
            ("m_iszEntity", "nobody"),
            ("m_iszPlay", "jump"),
        ],
    );
    let entities = [
        monk("0 0 72", &[]),
        script,
        there("600 0 1"),
        lead(&[("LeadDistance", "5000"), ("WaitDistance", "5000")]),
        auto(&["lead,Activate,,0,-1"]),
    ];
    let mut play = play([700.0, 200.0, 0.0], rock, &entities);
    let nodes = [
        [0.0, 0.0, 71.0],
        [230.0, 0.0, 71.0],
        [330.0, 0.0, 0.0],
        [600.0, 0.0, 0.0],
    ];
    let graph = |links: &[[usize; 2]]| Graph {
        nodes: nodes.map(Some).into(),
        links: links.into(),
    };
    play.game.timing.graph = Some(graph(&[[0, 1], [2, 3]]));
    play.game.timing.wild = Some(Wild {
        graph: graph(&[[0, 1], [2, 3], [1, 2]]),
        means: vec![Means::Walk, Means::Walk, Means::Leap],
        walls: vec![0.0; 4],
    });
    let id = only(&play, MONK);
    let own = play.game.things().find(|(own, _)| *own == id).unwrap().1;
    let jump = Pace {
        seconds: 1.0,
        path: vec![Leg {
            until: 1.0,
            speeds: [1.0; 2],
            place: DVec3::new(49.0, 0.0, -71.0),
            turn: 0.0,
        }],
        ..Pace::default()
    };
    let movements = play.game.timing.movements.get_mut(&own).unwrap();
    movements.insert("graveyard_jump_down".to_owned(), jump);
    play.wait(4.0);
    let waits = place(&play, MONK);
    assert!(
        waits.distance(DVec3::new(230.0, 0.0, 71.0)) < 20.0,
        "{waits}"
    );
    play.game.signal("over", "Kill");
    play.wait(6.0);
    let arrived = place(&play, MONK);
    assert!(
        arrived.distance(DVec3::new(600.0, 0.0, 0.0)) < 40.0,
        "{arrived}"
    );
}

/// `d1_town_02a` has him only for whoever begins there, and nothing goes on without him. He comes from the
/// map before, wherever he is there.
#[test]
fn he_comes_along_into_a_map_that_waits_for_him() {
    let landmark = |place| thing("info_landmark", place, &[("targetname", "between")]);
    let arrives = |origin: &'static str, more: &[Pairs]| {
        let entities = [&[landmark("300 0 0"), monk(origin, &[])][..], more].concat();
        let mut play = play([0.0; 3], Vec::new(), &entities);
        let template = &[("Template01", "monk"), ("targetname", "begin")];
        let own = monk("-200 700 65", &[("OnDamaged", "log,Mine,,0,-1")]);
        let there = [
            landmark("-700 500 64"),
            thing("point_template", "0 0 0", template),
            own,
        ];
        let floor = vec![[[-1500.0, 0.0, 0.0], [0.0, 1000.0, 64.0]]];
        let mut next = fights::map(floor.clone(), &[], &there);
        for leaf in &mut next.leaves {
            leaf.cluster = (leaf.contents & 1 == 0).then_some(0);
        }
        let exit = headwater_game::Exit {
            map: "second".to_owned(),
            landmark: "between".to_owned(),
        };
        // Where the player has been already he has been too.
        let mut known = fights::map(floor, &[], &there);
        let again = play.game.pack_again(&exit, &mut known).unwrap();
        assert_eq!(again.count(), 0);
        let luggage = play.game.pack(&exit, &mut next).unwrap();
        // Nobody finds him on both sides.
        play.game.leave_behind(&luggage).unwrap();
        assert!(play.game.find("monk").is_empty());
        let mut solids = headwater_world::solid::Solids::new(&next, &Default::default());
        solids.entities.extend(fights::shapes(&next));
        let mut player = play.player.clone();
        let game = headwater_game::Game::arrive(next.into(), solids, &luggage, &mut player);
        Play::in_game(game, player)
    };
    let mut near = arrives("500 100 1", &[]);
    let place_of = |play: &Play| place(play, MONK);
    let way = place_of(&near).distance(DVec3::new(-500.0, 600.0, 65.0));
    assert!(way < 2.0, "{}", place_of(&near));
    // He is as that map knows him.
    let id = only(&near, MONK);
    let blow = headwater_game::Blow {
        amount: 10.0,
        kind: harm::CLAWS,
        from: None,
        at: None,
        by: id,
    };
    near.game.hurt(id, blow);
    near.wait(0.1);
    assert_eq!(near.count("log.mine()"), 1);
    // What would be outside of that map.
    let far = arrives("500 0 -9000", &[]);
    let way = place_of(&far).distance(DVec3::new(-200.0, 700.0, 65.0));
    assert!(way < 2.0, "{}", place_of(&far));
}

/// Nobody gets away from a fast one. He stands and shoots.
#[test]
fn he_does_not_run_from_fast_ones() {
    let entities = [
        monk("0 0 1", &[]),
        thing("npc_fastzombie", "110 0 1", &[IT, ("angles", "0 180 0")]),
        auto(&[LAST]),
    ];
    // They see each other through a slit.
    let wall = vec![
        [[60.0, -1900.0, 0.0], [66.0, 1900.0, 44.0]],
        [[60.0, -1900.0, 72.0], [66.0, 1900.0, 300.0]],
    ];
    let mut play = play([-300.0, 700.0, 0.0], wall, &entities);
    play.game.timing.graph = Some(row(-900.0, 9));
    let shots = sounds(&endure(&mut play, 2.5), SHOT);
    assert!(!shots.is_empty());
    assert!(place(&play, MONK).length() < 20.0, "{}", place(&play, MONK));
}

/// The map waits for him at his point. He runs from there, and comes back when nobody is left.
#[test]
fn he_comes_back_to_his_point() {
    let attack = [
        ("actor", "monk"),
        ("rallypoint", "rally"),
        ("StartActive", "1"),
    ];
    let rally = [("targetname", "rally"), ("assaultpoint", "point")];
    let point = [("targetname", "point"), ("nevertimeout", "1")];
    // It comes from behind, so he has long been there when he notices it.
    let entities = [
        monk("0 0 1", &[("angles", "0 180 0")]),
        zombie("400 0 1", &[IT, ("angles", "0 180 0")]),
        thing("ai_goal_assault", "0 0 0", &attack),
        thing("assault_rallypoint", "0 0 1", &rally),
        thing("assault_assaultpoint", "0 0 1", &point),
        auto(&["it,SetHealth,180,0,-1"]),
    ];
    let mut play = play([-900.0, 900.0, 0.0], Vec::new(), &entities);
    play.game.timing.graph = Some(row(-900.0, 9));
    let mut dies = None;
    for n in 0..120 {
        endure(&mut play, 0.5);
        if play.count("log.killed()") == 1 && dies.is_none() {
            dies = Some((n, place(&play, MONK).length()));
        }
    }
    assert!(dies.unwrap().1 > 60.0, "{dies:?}");
    assert!(place(&play, MONK).length() < 40.0, "{}", place(&play, MONK));
}

/// After two shots he has to load. If the map calls him meanwhile he goes, and is ready when he is there.
#[test]
fn he_loads_on_the_way() {
    let entities = [
        monk("0 0 1", &[]),
        zombie("1500 500 1", &[IT]),
        there("1000 0 1"),
        lead(&[("LeadDistance", "5000"), ("WaitDistance", "5000")]),
        auto(&[LAST, "lead,Activate,,4,-1"]),
    ];
    let wall = vec![[[-900.0, 300.0, 0.0], [1900.0, 310.0, 40.0]]];
    let mut play = play(BEHIND, wall, &entities);
    assert_eq!(sounds(&endure(&mut play, 4.0), SHOT).len(), 2);
    // Three seconds for loading have just begun.
    assert!(place(&play, MONK).length() < 1.0);
    endure(&mut play, 1.5);
    assert!(place(&play, MONK).x > 200.0, "{}", place(&play, MONK));
    endure(&mut play, 3.5);
    assert!(place(&play, MONK).x > 900.0, "{}", place(&play, MONK));
    assert!(!sounds(&endure(&mut play, 1.5), SHOT).is_empty());
}

/// `docs/behaviour/way-city.md`, 3.6: the rubble of `d3_c17_06a` blows up when the man who shall do it dies,
/// and not once more when his time comes.
#[test]
fn the_rubble_blows_up_once_although_its_man_dies() {
    let man = |health: &'static str| {
        let signals: &[&'static str] = match health {
            "dies" => &["rubble,Trigger,,8,-1", "it,SetHealth,0,3,-1"],
            _ => &["rubble,Trigger,,8,-1"],
        };
        let blast = vec![
            ("classname", "logic_relay"),
            ("targetname", "rubble"),
            ("spawnflags", "1"),
            ("OnTrigger", "log,Blast,,0,-1"),
        ];
        let man = vec![
            ("classname", "npc_citizen"),
            ("targetname", "it"),
            ("origin", "0 0 0"),
            ("additionalequipment", "weapon_smg1"),
            ("OnDeath", "rubble,Trigger,,0,-1"),
        ];
        let mut play = play([0.0, -400.0, 0.0], Vec::new(), &[auto(signals), man, blast]);
        play.wait(12.0);
        play.heard("log.blast()")
    };
    let [at_once, in_time] = [man("dies"), man("lives")];
    assert_eq!(
        (at_once.len(), in_time.len()),
        (1, 1),
        "{at_once:?} {in_time:?}"
    );
    common::assert_near(at_once[0], 3.0, 0.05);
    common::assert_near(in_time[0], 8.0, 0.05);
}
