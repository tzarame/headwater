//! Policemen. The rules and numbers are those of `docs/behaviour/enemies.md`, 3.4, the scenarios those
//! of `openspec/changes/combat/specs/enemies/spec.md`.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::DVec3;
use headwater_formats::graph::Graph;
use headwater_game::{Event, Id, PLAYER, harm};

use common::{Boxes, IDLE, Play, assert_near, look, walk};
use fights::*;

const SHOT: &str = "Weapon_Pistol.NPC_Single";
const PISTOL: (&str, &str) = ("additionalequipment", "weapon_pistol");
const DRAWN: (&str, &str) = ("weapondrawn", "1");
/// He looks to where the player stands.
const LOOKS: (&str, &str) = ("angles", "0 180 0");

fn shooters(log: &Log) -> Vec<(f64, Id)> {
    let is_it = |event: &Event| matches!(event, Event::Plays(own) if own == SHOT);
    let own = log.iter().filter(|(_, _, event)| is_it(event));
    own.map(|(time, id, _)| (*time, *id)).collect()
}

/// How high the body of somebody is now.
fn height(play: &Play, id: Id) -> f64 {
    let [min, max] = play.game.whereabouts(id).unwrap().bounds;
    max.z - min.z
}

#[test]
fn he_draws_his_pistol_and_shoots_in_bursts() {
    let own = thing(POLICE, "300 0 1", &[LOOKS, PISTOL, ("weapondrawn", "0")]);
    let mut play = play([0.0; 3], Vec::new(), &[], &[own]);
    let id = only(&play, POLICE);
    let holds = |play: &Play| {
        let own = play.game.placed(1.0).find(|own| own.id == id).unwrap();
        own.holds.map(str::to_owned)
    };
    play.wait(0.1);
    assert_eq!(holds(&play), None);
    // Shorter than one magazine lasts.
    let log = endure(&mut play, 15.0);
    assert_eq!(holds(&play).as_deref(), Some("weapon_pistol"));
    let shots = sounds(&log, SHOT);
    // He notices after 0.4 seconds and draws for one.
    assert!((1.3..2.0).contains(&shots[0]), "{shots:?}");
    let mut bursts = vec![1];
    for pair in shots.windows(2) {
        let pause = pair[1] - pair[0];
        if pause < 0.9 {
            assert_near(pause, 0.3, 1e-6);
            *bursts.last_mut().unwrap() += 1;
        } else {
            assert!((0.99..2.1).contains(&pause), "{shots:?}");
            bursts.push(1);
        }
    }
    // The last one may be cut off, and so is the one with the last round.
    assert!(bursts.iter().all(|shots| (1..=3).contains(shots)));
    assert!(bursts.contains(&1) && bursts.contains(&3), "{bursts:?}");
    let own = play.game.placed(1.0).find(|own| own.id == id).unwrap();
    let shot = own.told.shot.unwrap();
    assert_near(shot, shots[shots.len() - 1], 1e-6);
    // Not each of them hits, and each hit takes the number of the game.
    let hits = blows(&log);
    assert!(hits.iter().all(|(_, amount)| *amount == 3.0));
    let share = hits.len() as f64 / shots.len() as f64;
    assert!((0.4..1.0).contains(&share), "{share}");
}

/// "Через стекло видят, первая пуля его разбивает": also through glass of the world, but he does not shoot at that.
#[test]
fn he_sees_through_glass() {
    let shoots = |contents: u32, health: &'static str| {
        let own = thing(POLICE, "300 0 1", &[LOOKS, PISTOL, DRAWN]);
        let pane = thing(
            "func_breakable",
            "0 0 0",
            &[
                ("model", "*1"),
                ("health", health),
                ("OnBreak", "log,Hurt,,0,-1"),
            ],
        );
        let wall: Boxes = vec![[[150.0, -1500.0, 0.0], [152.0, 1500.0, 500.0]]];
        let mut map = map(Vec::new(), &[wall], &[own, pane]);
        map.brushes.last_mut().unwrap().contents = contents;
        let mut play = play_map([0.0; 3], map);
        let log = endure(&mut play, 4.0);
        let shots = sounds(&log, SHOT).len();
        (alerts(&log), play.count("log.hurt()"), shots > 0)
    };
    let [wall, window, opaque] = [0x1, 0x2, 0x82];
    assert_eq!(shoots(window, "1"), (1, 1, true));
    assert_eq!(shoots(wall, "1"), (0, 0, false));
    assert_eq!(shoots(opaque, "1"), (0, 0, false));
    assert_eq!(shoots(window, "0"), (1, 0, false));
}

#[test]
fn the_farther_he_is_the_less_he_hits() {
    let share = |far: &'static str| {
        let own = thing(POLICE, far, &[LOOKS, PISTOL, DRAWN]);
        let mut play = play([-900.0, 0.0, 0.0], Vec::new(), &[], &[own]);
        let log = endure(&mut play, 60.0);
        let shots = sounds(&log, SHOT).len() as f64;
        assert!(shots > 30.0, "{shots}");
        blows(&log).len() as f64 / shots
    };
    let [near, far] = [share("-700 0 1"), share("0 0 1")];
    assert!(near > 0.8 && (0.2..0.6).contains(&far), "{near} {far}");
}

/// From farther away he comes nearer first, and shoots meanwhile.
#[test]
fn he_runs_until_he_is_near_enough() {
    let own = thing(POLICE, "1000 0 1", &[LOOKS, PISTOL, DRAWN]);
    let mut play = play([0.0; 3], Vec::new(), &[], &[own]);
    let log = endure(&mut play, 2.0);
    assert!(!sounds(&log, SHOT).is_empty());
    let steps = sounds(&log, "NPC_MetroPolice.RunFootstepLeft").len();
    assert!((2..=3).contains(&steps), "{steps}");
    let log = endure(&mut play, 3.0);
    assert!(!sounds(&log, SHOT).is_empty());
    let there = feet(&play, POLICE).x;
    assert!((460.0..500.0).contains(&there), "{there}");
}

/// Scenario "Игрок за стеной", during a fight: he does not shoot at the wall but comes.
#[test]
fn he_does_not_shoot_at_walls() {
    let wall: Boxes = vec![[[190.0, -600.0, 0.0], [210.0, 100.0, 300.0]]];
    let own = thing(POLICE, "300 160 1", &[LOOKS, PISTOL, DRAWN]);
    let mut play = play([0.0, 160.0, 0.0], wall, &[], &[own]);
    let node = |x: f32, y: f32| Some([x, y, 0.0]);
    play.game.timing.graph = Some(Graph {
        nodes: vec![node(300.0, 60.0), node(300.0, 160.0), node(120.0, 160.0)],
        links: vec![[0, 1], [1, 2]],
    });
    let log = endure(&mut play, 3.0);
    assert!(!sounds(&log, SHOT).is_empty());
    let mut running = walk(-90.0);
    running.is_fast = true;
    play.run(running, 1.0);
    let mut had_shot = false;
    for _ in 0..60 {
        let eyes = play.player.eyes();
        let own = feet(&play, POLICE) + DVec3::Z * 60.0;
        let is_open = play
            .game
            .without_people(|game| game.world.is_open(own, eyes));
        let log = endure(&mut play, 0.1);
        let shots = sounds(&log, SHOT).len();
        assert!(is_open || shots == 0);
        had_shot |= shots > 0;
    }
    assert!(had_shot);
}

/// The magazine holds 18. He loads behind the box, where he is lower than it, and comes up again.
#[test]
fn he_hides_to_load() {
    let cover: Boxes = vec![[[380.0, -80.0, 0.0], [400.0, 80.0, 60.0]]];
    let hint = thing("info_node_hint", "430 0 5", &[("hinttype", "100")]);
    let own = thing(POLICE, "300 150 1", &[LOOKS, PISTOL, DRAWN]);
    let mut play = play([0.0, 100.0, 0.0], cover, &[], &[own, hint]);
    let node = |x: f32, y: f32| Some([x, y, 0.0]);
    play.game.timing.graph = Some(Graph {
        nodes: vec![node(300.0, 150.0), node(430.0, 150.0), node(430.0, 0.0)],
        links: vec![[0, 1], [1, 2]],
    });
    let id = only(&play, POLICE);
    let upright = height(&play, id);
    let mut log = Vec::new();
    while height(&play, id) == upright {
        log.extend(endure(&mut play, 0.1));
        assert!(log.len() < 10_000, "he never hides");
    }
    let shots = sounds(&log, SHOT).len();
    assert_eq!(shots, 18);
    assert_eq!(sounds(&log, "metropolice_cover_no_ammo").len(), 1);
    assert_near(height(&play, id), 40.0, 0.1);
    let there = feet(&play, POLICE);
    assert!(there.distance(DVec3::new(430.0, 0.0, 0.0)) < 2.0, "{there}");
    // Low enough that a bullet at the height of a head passes over him.
    let log = endure(&mut play, 3.0);
    assert!(sounds(&log, SHOT).is_empty());
    let mut waited = 0.0;
    while height(&play, id) < upright {
        endure(&mut play, 0.1);
        waited += 0.1;
        assert!(waited < 6.0, "he never comes up");
    }
    let log = endure(&mut play, 4.0);
    assert!(!sounds(&log, SHOT).is_empty());
}

/// Without anything to hide behind he loads where he stands.
#[test]
fn he_loads_where_he_stands() {
    let own = thing(POLICE, "200 0 1", &[LOOKS, PISTOL, DRAWN]);
    let mut play = play([0.0; 3], Vec::new(), &[], &[own]);
    let shots = sounds(&endure(&mut play, 60.0), SHOT);
    assert!(shots.len() > 20, "{shots:?}");
    // It takes a second and a bit.
    let pause = shots[18] - shots[17];
    assert!(pause > 1.2, "{pause}");
}

/// Who is hurt often goes to hide, with rounds left.
#[test]
fn he_hides_when_he_is_hurt() {
    let cover: Boxes = vec![[[380.0, -80.0, 0.0], [400.0, 80.0, 60.0]]];
    let hint = thing("info_node_hint", "430 0 5", &[("hinttype", "101")]);
    let own = [LOOKS, PISTOL, DRAWN, ("targetname", "man")];
    let own = thing(POLICE, "430 110 1", &own);
    // Then he does so at every fourth blow, and shoots seldom.
    let careful = [
        ("actor", "man"),
        ("Aggressiveness", "0"),
        ("StartActive", "1"),
    ];
    let careful = thing("ai_goal_standoff", "0 0 0", &careful);
    let auto = common_auto("npc_metropolice,SetHealth,1000,0,-1");
    let mut play = play([0.0, 0.0, 0.0], cover, &[], &[own, hint, auto, careful]);
    let id = only(&play, POLICE);
    let upright = height(&play, id);
    let calm = endure(&mut play, 6.0);
    assert!((2..18).contains(&sounds(&calm, SHOT).len()));
    assert_eq!(height(&play, id), upright);
    let mut blows = 0;
    let mut log = Vec::new();
    while height(&play, id) == upright {
        hit(&mut play, id, 1.0, harm::BULLET);
        log.extend(endure(&mut play, 1.0));
        blows += 1;
        assert!(blows < 40, "he never hides");
    }
    assert!(blows > 1, "not each time");
    assert_eq!(sounds(&log, "metropolice_cover_heavy_damage").len(), 1);
}

fn common_auto(connection: &'static str) -> Pairs {
    thing("logic_auto", "0 0 0", &[("OnMapSpawn", connection)])
}

/// Two of a squad shoot, the others look for another place meanwhile and have their turn later. Those
/// of another squad do not care.
#[test]
fn a_squad_takes_turns() {
    let mate = |place| {
        thing(
            POLICE,
            place,
            &[LOOKS, PISTOL, DRAWN, ("squadname", "blue")],
        )
    };
    let alone = |place| thing(POLICE, place, &[LOOKS, PISTOL, DRAWN]);
    let places = ["400 -150 1", "400 -50 1", "400 50 1", "400 150 1"];
    let node = |n: i32| {
        Some([
            350.0 + 100.0 * (n % 3) as f32,
            -350.0 + 100.0 * (n / 3) as f32,
            0.0,
        ])
    };
    let graph = || Graph {
        nodes: (0..24).map(node).collect(),
        links: (0..21).map(|n| [n, n + 3]).collect(),
    };
    let squad = places.map(mate);
    let mut squad = play([0.0; 3], Vec::new(), &[], &squad);
    squad.game.timing.graph = Some(graph());
    let start: Vec<_> = squad.game.enemies().map(|own| (own.0, own.2)).collect();
    let mut log = endure(&mut squad, 3.0);
    let who = |log: &Log| {
        let mut who: Vec<_> = shooters(log).iter().map(|own| own.1).collect();
        who.sort_unstable();
        who.dedup();
        who
    };
    let first = who(&log);
    assert_eq!(first.len(), 2);
    for (id, place) in &start {
        let now = squad.game.enemies().find(|own| own.0 == *id).unwrap().2;
        let has_moved = now.distance(*place) > 30.0;
        assert_eq!(has_moved, !first.contains(id), "{place} {now}");
    }
    log.extend(endure(&mut squad, 37.0));
    assert_eq!(who(&log).len(), 4);

    let others = places.map(alone);
    let mut others = play([0.0; 3], Vec::new(), &[], &others);
    let log = endure(&mut others, 3.0);
    assert_eq!(who(&log).len(), 4);
}

/// Only one of them is heard when all of them notice the player.
#[test]
fn a_squad_does_not_speak_at_once() {
    let mate = |place| {
        thing(
            POLICE,
            place,
            &[LOOKS, PISTOL, DRAWN, ("squadname", "blue")],
        )
    };
    let places = ["500 -150 1", "500 -50 1", "500 50 1", "500 150 1"].map(mate);
    let mut play = play([0.0; 3], Vec::new(), &[], &places);
    let log = endure(&mut play, 1.0);
    assert_eq!(alerts(&log), 1);
}

/// He does not shoot through somebody of whom the map tells stories, nor through another policeman.
#[test]
fn nobody_is_shot_who_stands_in_between() {
    for class in ["npc_citizen", POLICE] {
        let own = thing(POLICE, "300 0 1", &[LOOKS, PISTOL, DRAWN]);
        let hurt = ("OnDamaged", "log,Hurt,,0,-1");
        let other = thing(class, "150 0 1", &[hurt]);
        let mut play = play([0.0; 3], Vec::new(), &[], &[own, other]);
        let log = endure(&mut play, 5.0);
        assert!(sounds(&log, SHOT).is_empty(), "{class}");
        assert_eq!(play.count("log.hurt()"), 0);
        // He gets around, and he has not forgotten.
        play.run(look(0.0, 90.0, 1.0), 1.0);
        assert!(!sounds(&endure(&mut play, 4.0), SHOT).is_empty(), "{class}");
    }
}

/// His own points are around (300, 0), and the player is too far away. He shoots from there.
#[test]
fn he_does_not_leave_his_points() {
    let group = ("group", "home");
    let node = |place| thing("info_node_hint", place, &[group]);
    let bound = ("hintlimiting", "1");
    let own = [LOOKS, PISTOL, DRAWN, ("hintgroup", "home"), bound];
    let own = thing(POLICE, "300 0 1", &own);
    let things = [own, node("300 0 5"), node("200 40 5"), node("300 80 5")];
    let mut play = play([-1100.0, 0.0, 0.0], Vec::new(), &[], &things);
    let log = endure(&mut play, 8.0);
    assert!(!sounds(&log, SHOT).is_empty());
    let there = feet(&play, POLICE);
    assert!(
        there.distance(DVec3::new(200.0, 40.0, 0.0)) < 25.0,
        "{there}"
    );
}

#[test]
fn he_lets_his_manhack_go_once() {
    let bits = |flags| {
        [
            LOOKS,
            PISTOL,
            DRAWN,
            ("manhacks", "1"),
            ("squadname", "blue"),
            ("spawnflags", flags),
            ("targetname", "owner"),
        ]
    };
    let own = |place, flags| thing(POLICE, place, &bits(flags));
    let mut goes = play([0.0; 3], Vec::new(), &[], &[own("400 0 1", "0")]);
    let log = endure(&mut goes, 1.0);
    assert!(goes.game.find(MANHACK).is_empty());
    assert_eq!(sounds(&log, "metropolice_deploy_manhack").len(), 1);
    endure(&mut goes, 1.0);
    let id = only(&goes, MANHACK);
    // It has heard of the player from him.
    let log = endure(&mut goes, 4.0);
    let charges = log.iter().filter(|(_, own, event)| {
        *own == id && matches!(event, Event::Plays(name) if name == "NPC_Manhack.ChargeAnnounce")
    });
    assert!(charges.count() > 0);
    hit(&mut goes, id, 100.0, harm::BULLET);
    endure(&mut goes, 6.0);
    assert!(goes.game.find(MANHACK).is_empty(), "he has only one");

    let mut near = play([0.0; 3], Vec::new(), &[], &[own("150 0 1", "0")]);
    endure(&mut near, 4.0);
    assert!(near.game.find(MANHACK).is_empty());

    let mut keeps = play([0.0; 3], Vec::new(), &[], &[own("400 0 1", "8388608")]);
    endure(&mut keeps, 4.0);
    assert!(keeps.game.find(MANHACK).is_empty());
    keeps.game.signal("owner", "EnableManhackToss");
    endure(&mut keeps, 6.0);
    only(&keeps, MANHACK);
}

/// A heavy blow interrupts him before it has left his hand: he tries it again, and still has only one.
#[test]
fn he_keeps_his_manhack_when_he_is_interrupted() {
    let own = [LOOKS, PISTOL, DRAWN, ("manhacks", "1")];
    let mut play = play([0.0; 3], Vec::new(), &[], &[thing(POLICE, "600 0 1", &own)]);
    let id = only(&play, POLICE);
    let begins = (0..300).any(|_| {
        let log = watch(&mut play, IDLE, 0.01);
        !sounds(&log, "metropolice_deploy_manhack").is_empty()
    });
    assert!(begins);
    hit(&mut play, id, 14.0, harm::BULLET);
    endure(&mut play, 0.5);
    assert!(play.game.find(MANHACK).is_empty());
    endure(&mut play, 8.0);
    let manhack = only(&play, MANHACK);
    hit(&mut play, manhack, 100.0, harm::BULLET);
    endure(&mut play, 6.0);
    assert!(play.game.find(MANHACK).is_empty(), "he has only one");
}

/// Zombies are his enemies too, and his bullets do to them what those of the player do.
#[test]
fn he_shoots_at_others() {
    let own = thing(POLICE, "500 0 1", &[LOOKS, PISTOL, DRAWN]);
    let zombie = thing(ZOMBIE, "0 0 1", &[("OnDeath", "log,Dead,,0,-1")]);
    let auto = common_auto("npc_zombie,SetHealth,10,0,-1");
    let mut play = play([0.0, 900.0, 0.0], Vec::new(), &[], &[own, zombie, auto]);
    let id = only(&play, ZOMBIE);
    let log = endure(&mut play, 12.0);
    assert_eq!(play.count("log.dead()"), 1);
    assert!(blows(&log).is_empty());
    let struck = log.iter().filter_map(|(_, who, event)| match event {
        Event::Struck(strike) if *who == PLAYER => strike.thing,
        _ => None,
    });
    let hits = struck.filter(|(thing, _)| *thing == id).count();
    // 10 of health, 3 for each.
    assert_eq!(hits, 4);
}

/// `aiscripted_schedule` is stronger than what the map says about all policemen, but only for the one
/// that it names. The number 6 makes the goal an enemy.
#[test]
fn a_script_makes_him_fight() {
    let own = |place, name| thing(POLICE, place, &[LOOKS, PISTOL, DRAWN, ("targetname", name)]);
    let like = [
        ("subject", POLICE),
        ("target", "!player"),
        ("disposition", "3"),
        ("rank", "99"),
        ("StartActive", "1"),
    ];
    let order = [
        ("targetname", "order"),
        ("m_iszEntity", "hunter"),
        ("goalent", "!player"),
        ("schedule", "6"),
    ];
    let things = [
        own("300 0 1", "hunter"),
        own("300 100 1", "friend"),
        thing("ai_relationship", "0 0 0", &like),
        thing("aiscripted_schedule", "0 0 0", &order),
    ];
    let mut play = play([0.0; 3], Vec::new(), &[], &things);
    assert!(shooters(&endure(&mut play, 3.0)).is_empty());
    play.game.signal("order", "StartSchedule");
    let shots = shooters(&endure(&mut play, 5.0));
    let hunter = play.game.find("hunter")[0];
    assert!(!shots.is_empty() && shots.iter().all(|(_, id)| *id == hunter));
}

/// He is shot from behind. He turns around before he answers. Later the player is now before him, now
/// behind him.
#[test]
fn he_faces_whom_he_shoots_at() {
    let own = thing(POLICE, "300 0 1", &[PISTOL, DRAWN]);
    let auto = common_auto("npc_metropolice,SetHealth,1000,0,-1");
    let mut play = play([0.0; 3], Vec::new(), &[], &[own, auto]);
    let id = only(&play, POLICE);
    assert!(sounds(&endure(&mut play, 2.0), SHOT).is_empty());
    hit(&mut play, id, 1.0, harm::BULLET);
    let start = play.game.time(1.0);
    while sounds(&watch(&mut play, IDLE, 0.01), SHOT).is_empty() {
        assert!(play.game.time(1.0) < start + 3.0, "he never shoots");
    }
    // Half a circle takes a second.
    assert!(play.game.time(1.0) > start + 0.9);
    let aim = |play: &Play| {
        let own = play.game.placed(1.0).find(|own| own.id == id).unwrap();
        let way = (play.player.feet() - own.origin).with_z(0.0).normalize();
        (own.turn * DVec3::X).dot(way)
    };
    assert!(aim(&play) > 0.98);
    let mut shots = 0;
    for n in 0..3000 {
        if n % 70 == 0 {
            let feet = DVec3::X * if n % 140 == 0 { 0.0 } else { 600.0 };
            play.player.teleport(feet, DVec3::ZERO, &play.game.world);
        }
        play.game.kit.health = 100.0;
        if !sounds(&watch(&mut play, IDLE, 0.01), SHOT).is_empty() {
            shots += 1;
            assert!(aim(&play) > 0.98, "{}", aim(&play));
        }
    }
    assert!(shots > 0);
}

/// He looks over a low wall, but his gun is behind it.
#[test]
fn he_does_not_shoot_at_a_wall_that_he_looks_over() {
    let wall: Boxes = vec![[[250.0, -600.0, 0.0], [268.0, 600.0, 60.0]]];
    let own = thing(POLICE, "300 0 1", &[LOOKS, PISTOL, DRAWN]);
    let mut play = play([0.0; 3], wall, &[], &[own]);
    let log = endure(&mut play, 5.0);
    assert_eq!(alerts(&log), 1);
    assert!(sounds(&log, SHOT).is_empty());
}

/// Bullets that miss the player meet somebody of whom the map tells stories, and do nothing to them.
#[test]
fn stray_bullets_do_nothing_to_others() {
    let own = thing(POLICE, "900 0 1", &[LOOKS, PISTOL, DRAWN]);
    let hurt = ("OnDamaged", "log,Hurt,,0,-1");
    let other = thing("npc_citizen", "40 40 1", &[hurt]);
    let mut play = play([0.0; 3], Vec::new(), &[], &[own, other]);
    let id = only(&play, "npc_citizen");
    let log = endure(&mut play, 60.0);
    let met = log.iter().filter(|(_, _, event)| {
        matches!(event, Event::Struck(strike) if strike.thing.is_some_and(|(own, _)| own == id))
    });
    assert!(met.count() > 0);
    assert_eq!(play.count("log.hurt()"), 0);
}

/// The map takes a foe away while he has it in sight.
#[test]
fn he_can_lose_his_foe_at_any_moment() {
    for n in 0..25 {
        let own = thing(POLICE, "300 0 1", &[LOOKS, PISTOL, DRAWN]);
        let zombie = thing(ZOMBIE, "0 0 1", &[]);
        let mut play = play([0.0, 900.0, 0.0], Vec::new(), &[], &[own, zombie]);
        play.wait(2.0 + 0.01 * f64::from(n));
        play.game.signal("npc_zombie", "Kill");
        play.wait(0.5);
        assert!(play.game.find(ZOMBIE).is_empty());
    }
}

/// Ten seconds after he has seen his foe he forgets it, looks around for a while and lowers his gun.
#[test]
fn he_lowers_his_gun_when_nobody_is_left() {
    let own = thing(POLICE, "300 0 1", &[LOOKS, PISTOL, DRAWN]);
    let mut play = play([0.0; 3], Vec::new(), &[], &[own]);
    endure(&mut play, 2.0);
    let id = only(&play, POLICE);
    let aims = |play: &Play| {
        let own = play.game.placed(1.0).find(|own| own.id == id).unwrap();
        let mut layers = own.stance.unwrap().layers.into_iter();
        layers.any(|show| show.name == "pistolangryidle2" && show.share > 0.5)
    };
    assert!(aims(&play));
    let far = DVec3::new(-1900.0, -1900.0, 0.0);
    play.player.teleport(far, DVec3::ZERO, &play.game.world);
    endure(&mut play, 20.0);
    assert!(!aims(&play));
}

/// `docs/formats/animation.md`, 4.11: his gun follows a foe above and below him, not at once, and goes
/// back when there is nobody.
#[test]
fn he_points_his_gun_up_and_down() {
    let aims = |height: f64| {
        let own = thing(POLICE, "300 0 1", &[LOOKS, PISTOL, DRAWN]);
        let platform: Boxes = vec![[[-60.0, -60.0, 0.0], [60.0, 60.0, height.max(0.1)]]];
        let mut play = play([0.0, 0.0, height], platform, &[], &[own]);
        let aim = |play: &Play| play.seen(1)[0].stance.as_ref().unwrap().aim;
        assert_eq!(aim(&play), [0.0; 2]);
        let mut before = aim(&play);
        let mut fastest: f64 = 0.0;
        for _ in 0..200 {
            endure(&mut play, 0.1);
            let now = aim(&play);
            fastest = fastest.max((now[1] - before[1]).abs());
            before = now;
        }
        assert!(fastest < 21.0, "{fastest}");
        let seen = aim(&play);
        // Gone, and out of his sight.
        play.player
            .teleport(DVec3::new(-3000.0, 0.0, 0.0), DVec3::ZERO, &play.game.world);
        endure(&mut play, 25.0);
        assert!(aim(&play)[1].abs() < 5.0);
        seen
    };
    // From 52 up to the chest of the player at 50, so far away.
    let level = aims(0.1);
    assert_near(level[0], 0.0, 3.0);
    assert_near(level[1], 0.0, 3.0);
    let above = aims(300.0);
    assert_near(above[1], -45.0, 4.0);
}

/// The player stands in the corner of a dead end beside its only door. One policeman beats, another
/// one has to come into the door to see where to shoot.
#[test]
fn two_of_them_in_a_doorway_do_not_shut_the_player_in() {
    let walls: Boxes = vec![
        [[-20.0, -100.0, 0.0], [0.0, 100.0, 200.0]],
        [[0.0, 80.0, 0.0], [110.0, 100.0, 200.0]],
        [[0.0, -100.0, 0.0], [110.0, -80.0, 200.0]],
        [[100.0, 24.0, 0.0], [110.0, 300.0, 200.0]],
        [[100.0, -300.0, 0.0], [110.0, -24.0, 200.0]],
    ];
    let stick = ("additionalequipment", "weapon_stunstick");
    let all = [
        thing(POLICE, "220 0 1", &[LOOKS, stick]),
        thing(POLICE, "400 0 1", &[LOOKS, PISTOL, DRAWN]),
    ];
    for corner in [-60.0, 60.0] {
        let mut play = play([50.0, 0.0, 0.0], walls.clone(), &[], &all);
        let node = |x: f32| Some([x, 0.0, 0.0]);
        play.game.timing.graph = Some(Graph {
            nodes: vec![node(200.0), node(130.0), node(60.0)],
            links: vec![[0, 1], [1, 2]],
        });
        let ids = play.game.find(POLICE);
        let place = |play: &Play, id: Id| {
            let [min, max] = play.game.whereabouts(id).unwrap().bounds;
            min.midpoint(max).with_z(min.z)
        };
        endure(&mut play, 1.0);
        let corner = DVec3::new(80.0, corner, 0.0);
        play.player.teleport(corner, DVec3::ZERO, &play.game.world);
        let (mut near, mut hits) = (0, 0);
        for _ in 0..200 {
            let log = endure(&mut play, 0.1);
            hits += blows(&log).iter().filter(|(_, own)| *own == 10.0).count();
            // Whoever has lost the player can stand anywhere: one gets past him.
            let fights = play.game.foe_of(ids[1]) == Some(PLAYER);
            let far = place(&play, ids[1]).distance(play.player.feet());
            near += usize::from(fights && far < 95.0);
        }
        // The fight goes on, but whoever has the gun only looks in for a moment.
        assert!(hits > 5, "{hits}");
        assert!(near < 30, "{near} of 200");
        let out = (0..60).find(|_| {
            play.game.kit.health = 100.0;
            // First to the middle of the room, then straight on.
            let feet = play.player.feet();
            let is_aside = feet.y.abs() > 6.0 && feet.x < 90.0;
            let goal = DVec3::new(if is_aside { 60.0 } else { 160.0 }, 0.0, 0.0) - feet;
            let yaw = goal.y.atan2(goal.x).to_degrees() as f32;
            play.run(walk(yaw), 0.1);
            play.player.feet().x > 150.0
        });
        assert!(out.is_some_and(|tenths| tenths < 40), "{out:?}");
    }
}

/// In the middle of a corridor nobody gets past him. At its side there is room, and he shoots from there.
#[test]
fn he_does_not_stay_in_the_middle_of_a_passage() {
    let walls: Boxes = vec![
        [[-100.0, 46.0, 0.0], [600.0, 66.0, 200.0]],
        [[-100.0, -66.0, 0.0], [600.0, -46.0, 200.0]],
    ];
    let place = |far: &'static str| {
        let own = thing(POLICE, far, &[LOOKS, PISTOL, DRAWN]);
        let mut play = play([0.0; 3], walls.clone(), &[], &[own]);
        let log = endure(&mut play, 6.0);
        assert!(!sounds(&log, SHOT).is_empty());
        feet(&play, POLICE).y.abs()
    };
    let aside = place("250 0 1");
    assert!((16.0..36.0).contains(&aside), "{aside}");
    // Far away it does not matter.
    assert!(place("500 0 1") < 1.0);
}
