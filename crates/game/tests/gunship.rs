//! The gunship of the coast. `docs/behaviour/helicopter.md`, section 12.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::{DVec3, dvec3};
use headwater_game::{Blow, Event, PLAYER, harm};
use headwater_movement::Controls;

use common::{Boxes, IDLE, Play, assert_near, look};
use fights::*;

const GUNSHIP: &str = "npc_combinegunship";
const BEGINS: &str = "NPC_CombineGunship.CannonStartSound";
const PEACE: (&str, &str) = ("relationship", "!player D_NU 1");
const TELLS: [(&str, &str); 7] = [
    ("OnFirstDamage", "log,A,,0,-1"),
    ("OnSecondDamage", "log,B,,0,-1"),
    ("OnThirdDamage", "log,C,,0,-1"),
    ("OnFourthDamage", "log,D,,0,-1"),
    ("OnDeath", "log,Dead,,0,-1"),
    ("OnCrashed", "log,Crashed,,0,-1"),
    ("OnFireCannon", "log,Fire,,0,-1"),
];

fn gunship(place: &'static str, more: &[(&'static str, &'static str)]) -> Pairs {
    let own = [("targetname", "ship"), ("angles", "0 180 0")];
    thing(GUNSHIP, place, &[&own[..], &TELLS, more].concat())
}

fn start(things: &[Pairs]) -> Play {
    let mut play = play([0.0; 3], Vec::new(), &[], things);
    play.game.kit.has_suit = false;
    play
}

fn middle(play: &Play) -> DVec3 {
    let id = play.game.find(GUNSHIP)[0];
    let [min, max] = play.game.whereabouts(id).unwrap().bounds;
    min.midpoint(max)
}

fn counts(play: &Play) -> Vec<usize> {
    let names = ["a", "b", "c", "d", "dead", "crashed"];
    let names = names.map(|name| play.count(&format!("log.{name}()")));
    names.to_vec()
}

/// An explosion of this kind so far from the middle of it.
fn blast(play: &mut Play, far: f64, kind: u32) {
    let id = play.game.find(GUNSHIP)[0];
    let from = middle(play) + dvec3(0.0, far, 0.0);
    let blow = Blow {
        amount: 1.0,
        kind,
        from: Some(from),
        at: None,
        by: PLAYER,
    };
    play.game.hurt(id, blow);
    play.wait(0.05);
}

/// "0,6 с наводится, потом 15 пуль за 1,5 с, пауза 1,2–2 с, не больше 45 урона".
#[test]
fn it_shoots_in_bursts() {
    let mut play = start(&[gunship("900 0 400", &[])]);
    let log = endure(&mut play, 16.0);
    let begins = sounds(&log, BEGINS);
    assert!((4..=5).contains(&begins.len()), "{begins:?}");
    let shots = play.heard("log.fire()");
    for (n, begin) in begins.iter().take(begins.len() - 1).enumerate() {
        let burst: Vec<_> = shots
            .iter()
            .filter(|time| (*begin..begins[n + 1]).contains(*time))
            .collect();
        assert_eq!(burst.len(), 15);
        assert_near(burst[0] - begin, 0.6, 0.03);
        assert_near(burst[14] - burst[0], 1.4, 0.03);
        assert!((3.2..4.3).contains(&(begins[n + 1] - begin)), "{begins:?}");
    }
    let taken = blows(&log);
    assert!(taken.iter().all(|own| own.1 == 3.0));
    // About nine of the fifteen.
    let share = taken.len() as f64 / shots.len() as f64;
    assert!((0.45..0.75).contains(&share), "{share}");
}

/// "Пять попаданий сбивают, пули и гранаты ни одной раны", and none from far away.
#[test]
fn five_rockets_bring_it_down() {
    let mut play = start(&[gunship("900 900 900", &[PEACE])]);
    play.wait(0.2);
    for _ in 0..20 {
        blast(&mut play, 60.0, harm::BULLET | harm::BOAT_GUN);
        blast(&mut play, 60.0, harm::BLAST);
        blast(&mut play, 200.0, harm::BLAST | harm::ROCKET);
    }
    assert_eq!(counts(&play), [0; 6]);
    for n in 1..=4 {
        blast(&mut play, 100.0, harm::BLAST | harm::ROCKET);
        let told: Vec<_> = (0..6).map(|own| usize::from(own < n)).collect();
        assert_eq!(counts(&play), told);
    }
    blast(&mut play, 100.0, harm::BLAST | harm::ROCKET);
    assert_eq!(counts(&play), [1, 1, 1, 1, 1, 0]);
    blast(&mut play, 100.0, harm::BLAST | harm::ROCKET);
    play.wait(7.0);
    assert_eq!(counts(&play), [1, 1, 1, 1, 1, 1]);
    assert!(play.game.find(GUNSHIP).is_empty());
    assert_eq!(play.game.find("prop_physics").len(), 8);
}

/// "Есть включённая: лететь к ближней по прямой, упасть".
#[test]
fn it_falls_where_the_map_wants_it() {
    let place = |name, origin| {
        let own = [("targetname", name)];
        thing("info_target_gunshipcrash", origin, &own)
    };
    let things = [
        gunship("900 900 900", &[PEACE]),
        place("near", "900 0 200"),
        place("far", "-900 -900 200"),
    ];
    let mut play = start(&things);
    play.game.signal("near", "Disable");
    play.wait(0.2);
    play.game.signal("ship", "SelfDestruct");
    let log = watch(&mut play, IDLE, 8.0);
    let bang = log.iter().find_map(|(_, _, event)| match event {
        Event::Exploded { place, .. } => Some(*place),
        _ => None,
    });
    let bang = bang.unwrap();
    assert!(
        bang.distance(dvec3(-900.0, -900.0, 200.0)) < 120.0,
        "{bang}"
    );
}

/// "Ненавистный с большим `rank`, потом ближний."
#[test]
fn a_higher_rank_counts_more_than_the_distance() {
    let hits = |rank: &'static str| {
        let told = [
            ("targetname", "told"),
            ("subject", "ship"),
            ("target", "eye"),
            ("disposition", "1"),
            ("rank", rank),
            ("StartActive", "1"),
        ];
        let eye = [
            ("targetname", "eye"),
            ("health", "1000"),
            ("spawnflags", "65536"),
        ];
        let things = [
            gunship("900 0 400", &[]),
            thing("npc_bullseye", "-700 0 100", &eye),
            thing("ai_relationship", "0 0 0", &told),
        ];
        let mut play = start(&things);
        play.game.signal("told", "ApplyRelationship");
        blows(&endure(&mut play, 8.0)).len()
    };
    assert_eq!(hits("5"), 0);
    assert!(hits("0") > 5);
}

/// "Каждая точка по `OnPass` шлёт `FlyToSpecificTrackViaPath` на точку через одну": so the maps lead it around.
#[test]
fn it_flies_around_from_order_to_order() {
    let point = |name, place, next, order| {
        let own = [("targetname", name), ("target", next), ("OnPass", order)];
        thing("path_track", place, &own)
    };
    let things = [
        gunship("-900 -900 700", &[PEACE, ("target", "a")]),
        point(
            "a",
            "-900 0 700",
            "b",
            "ship,FlyToSpecificTrackViaPath,c,0,-1",
        ),
        point(
            "b",
            "0 900 700",
            "c",
            "ship,FlyToSpecificTrackViaPath,d,0,-1",
        ),
        point(
            "c",
            "900 0 700",
            "d",
            "ship,FlyToSpecificTrackViaPath,a,0,-1",
        ),
        point(
            "d",
            "0 -900 700",
            "a",
            "ship,FlyToSpecificTrackViaPath,b,0,-1",
        ),
    ];
    let mut play = start(&things);
    let mut quarters = Vec::new();
    for _ in 0..300 {
        play.wait(0.1);
        let place = middle(&play);
        let quarter = (place.y.atan2(place.x) / std::f64::consts::FRAC_PI_2).floor() as i32;
        if quarters.last() != Some(&quarter) {
            quarters.push(quarter);
        }
    }
    // A circle of 5000 units in ten seconds.
    assert!(quarters.len() > 9, "{quarters:?}");
}

fn hold(play: &mut Play, attacks: bool, controls: Controls, seconds: f64) {
    for _ in 0..(seconds * 100.0).round() as usize {
        play.game.kit.health = 100.0;
        play.game.wants.attack = attacks;
        play.step(controls, false);
    }
}

fn with_launcher(ship: Pairs, walls: Boxes) -> Play {
    let mut play = play([-900.0, 0.0, 0.0], walls, &[], &[ship]);
    let kit = &mut play.game.kit;
    kit.weapons = [("weapon_rpg".to_owned(), 0)].into();
    kit.ammo = [("rpg_round".to_owned(), 3)].into();
    kit.in_hands = Some("weapon_rpg".to_owned());
    hold(&mut play, false, IDLE, 1.3);
    play
}

/// "Ракета прямо в нос с 1500 сбита, та же ракета по дуге попала."
#[test]
fn it_shoots_down_what_comes_straight() {
    let ship = || gunship("900 0 500", &[]);
    let pitch = -(500.0_f64 - 64.0).atan2(1800.0).to_degrees() as f32;
    let mut play = with_launcher(ship(), Vec::new());
    hold(&mut play, true, look(pitch, 0.0, 0.0), 0.02);
    hold(&mut play, false, look(pitch, 0.0, 0.0), 4.0);
    assert_eq!(counts(&play), [0; 6]);
    // First far aside, and then to it.
    let mut play = with_launcher(ship(), Vec::new());
    hold(&mut play, true, look(pitch, 35.0, 0.0), 0.02);
    hold(&mut play, false, look(pitch, 35.0, 0.0), 1.2);
    let aim = |play: &Play| {
        let way = middle(play) - play.player.eyes();
        let up = way.z.atan2(way.truncate().length()).to_degrees();
        look(-up as f32, way.y.atan2(way.x).to_degrees() as f32, 0.0)
    };
    for _ in 0..400 {
        let controls = aim(&play);
        hold(&mut play, false, controls, 0.01);
    }
    assert_eq!(counts(&play), [1, 0, 0, 0, 0, 0]);
}

/// In the model of the game its head looks to the left and down with positive numbers, and with those its fins and
/// feelers lean back and to the left: they stay behind.
#[test]
fn its_head_looks_at_somebody_and_its_fins_stay_behind() {
    let dial = |play: &Play, name: &str| {
        let ship = play.game.placed(1.0).find(|own| own.dials.len() > 1);
        let dials = ship.unwrap().dials;
        dials.iter().find(|own| own.0 == name).unwrap().1
    };
    // It looks along -x, and the player is on its left and below.
    let mut play = start(&[gunship("900 400 800", &[])]);
    let mut aside = Vec::new();
    for _ in 0..200 {
        play.wait(0.01);
        aside.push(dial(&play, "flex_horz"));
    }
    let [least, most] = [f64::min, f64::max].map(|pick| aside.iter().copied().fold(0.0, pick));
    // Until the whole ship has turned there.
    assert!(most > 5.0 && least > -1.0, "{least} {most}");
    assert_near(dial(&play, "flex_vert"), 40.0, 8.0);

    let point = [("targetname", "one"), ("speed", "0")];
    let point = thing("path_track", "900 -2500 800", &point);
    let ship = gunship("900 400 800", &[("target", "one"), PEACE]);
    let mut play = start(&[point, ship]);
    play.game.signal("ship", "StartPatrol");
    play.wait(0.4);
    assert!(
        dial(&play, "fin_sway") < -0.1,
        "{}",
        dial(&play, "fin_sway")
    );
    assert!(dial(&play, "antenna_sway") < -0.1);
}
