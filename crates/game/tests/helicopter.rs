//! The helicopter of the canals. `docs/behaviour/helicopter.md`, sections 1 to 4.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::{DVec3, dvec3};
use headwater_game::{Event, harm};
use headwater_world::particles::PIECE;

use common::{Boxes, IDLE, Play, assert_near};
use fights::*;

const HELICOPTER: &str = "npc_helicopter";
const CHARGES: &str = "NPC_AttackHelicopter.ChargeGun";
const SHOOTS: &str = "NPC_AttackHelicopter.FireGun";
const PEACE: (&str, &str) = ("relationship", "!player D_NU 1");

fn chopper(place: &'static str, more: &[(&'static str, &'static str)]) -> Pairs {
    let own = [("targetname", "heli"), ("GracePeriod", "0.5")];
    thing(HELICOPTER, place, &[&own[..], more].concat())
}

/// A point of a path that tells when somebody passes it.
fn point(
    name: &'static str,
    place: &'static str,
    next: &'static str,
    more: &[(&'static str, &'static str)],
) -> Pairs {
    let told = ["log,A,,0,-1", "log,B,,0,-1", "log,C,,0,-1", "log,D,,0,-1"];
    let which = usize::from(name.as_bytes()[0] - b'a');
    let own = [
        ("targetname", name),
        ("target", next),
        ("OnPass", told[which]),
    ];
    thing("path_track", place, &[&own[..], more].concat())
}

/// Orders with a parameter, which only the map can send.
const ORDERS: [(&str, &str); 8] = [
    ("fly a", "heli,FlyToSpecificTrackViaPath,a,0,-1"),
    ("fly c", "heli,FlyToSpecificTrackViaPath,c,0,-1"),
    ("track a", "heli,SetTrack,a,0,-1"),
    ("track b", "heli,SetTrack,b,0,-1"),
    ("track nobody", "heli,SetTrack,nobody,0,-1"),
    ("bomb", "heli,DropBombAtTarget,spot,0,-1"),
    ("always bomb", "heli,DropBombAtTargetAlways,spot,0,-1"),
    ("fly nobody", "heli,FlyToSpecificTrackViaPath,nobody,0,-1"),
];

fn tell(play: &mut Play, order: &str) {
    if ORDERS.iter().any(|own| own.0 == order) {
        play.game.signal(order, "Trigger");
    } else {
        play.game.signal("heli", order);
    }
}

fn start(player: [f64; 3], walls: Boxes, things: &[Pairs]) -> Play {
    let mut play = play(player, walls, &[], &things_with(things));
    play.game.kit.has_suit = false;
    play
}

/// And what sends the orders.
fn things_with(things: &[Pairs]) -> Vec<Pairs> {
    let relays = ORDERS.map(|(name, order)| {
        thing(
            "logic_relay",
            "0 0 0",
            &[("targetname", name), ("OnTrigger", order)],
        )
    });
    [things, &relays].concat()
}

fn middle(play: &Play) -> DVec3 {
    let id = only(play, HELICOPTER);
    play.game
        .placed(1.0)
        .find(|own| own.id == id)
        .unwrap()
        .origin
}

/// The names of the points in the order in which it has passed them.
fn passes(play: &Play) -> String {
    let mut all = Vec::new();
    for name in ["a", "b", "c", "d"] {
        let times = play.heard(&format!("log.{name}()"));
        all.extend(times.into_iter().map(|time| (time, name)));
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all.into_iter().map(|own| own.1).collect()
}

/// "Найти на пути ближайшую точку и лететь по пути до названной", and the map takes it away there.
#[test]
fn it_flies_by_and_is_gone() {
    let kills = [("OnPass", "heli,Kill,,0,-1")];
    let things = [
        chopper("-3000 100 800", &[("spawnflags", "64"), PEACE]),
        point("a", "-2500 0 800", "b", &[]),
        point("b", "0 0 800", "c", &[]),
        point("c", "3000 0 800", "", &kills),
    ];
    let mut play = start([0.0, -500.0, 0.0], Vec::new(), &things);
    play.wait(1.0);
    assert_eq!(middle(&play), dvec3(-3000.0, 100.0, 800.0), "it waits");
    tell(&mut play, "Activate");
    tell(&mut play, "fly c");
    let mut fastest = 0.0_f64;
    let mut before = middle(&play);
    for _ in 0..1000 {
        play.wait(0.01);
        if play.game.find(HELICOPTER).is_empty() {
            break;
        }
        let now = middle(&play);
        fastest = fastest.max(now.distance(before) * 100.0);
        before = now;
    }
    assert_eq!(passes(&play), "abc");
    assert!(play.game.find(HELICOPTER).is_empty());
    assert!((800.0..905.0).contains(&fastest), "{fastest}");
    // It gains 450 in a second, so the first 900 take it two of them.
    let [a, c] = ["log.a()", "log.c()"].map(|name| play.heard(name)[0]);
    assert!((5.5..8.0).contains(&(c - a)), "{a} {c}");
}

/// "Летать по пути туда и обратно, не кругом"; without that a circle has no end.
#[test]
fn it_follows_its_path_to_and_fro_or_around() {
    let ways = |last: &'static str, inputs: &[&str]| {
        let things = [
            chopper("0 0 800", &[PEACE]),
            point("a", "600 0 800", "b", &[]),
            point("b", "600 600 800", "c", &[]),
            point("c", "0 600 800", last, &[]),
        ];
        let mut play = start([0.0, -900.0, 0.0], Vec::new(), &things);
        for input in inputs {
            tell(&mut play, input);
        }
        play.wait(30.0);
        passes(&play)
    };
    let patrol = ways("", &["track a", "StartPatrol"]);
    assert!(patrol.starts_with("abcbabcb"), "{patrol}");
    let round = ways("a", &["track a"]);
    assert!(round.starts_with("abcabcab"), "{round}");
    let patrol = ways("a", &["track a", "StartPatrol"]);
    assert!(patrol.starts_with("abcbabcb"), "{patrol}");
    assert_eq!(ways("", &["track a"]), "abc");
    assert_eq!(ways("a", &["track b", "track a"]).chars().next(), Some('b'));
}

/// At the end of its path it stays where it hunts somebody; whoever only flies by does not get slower.
#[test]
fn it_stops_at_the_end_of_its_path_to_hunt() {
    let passes_by = |more: &[(&'static str, &'static str)]| {
        let things = [
            chopper("-2000 900 600", more),
            point("a", "0 900 600", "", &[]),
        ];
        let mut play = start([0.0; 3], Vec::new(), &things);
        tell(&mut play, "GunOff");
        tell(&mut play, "track a");
        let mut farthest = f64::MIN;
        for _ in 0..60 {
            endure(&mut play, 0.1);
            farthest = farthest.max(middle(&play).x);
        }
        farthest
    };
    let own = passes_by(&[]);
    assert!((-10.0..60.0).contains(&own), "{own}");
    let own = passes_by(&[PEACE]);
    assert!(own > 300.0, "{own}");
}

/// "Точка пройдена и тогда, когда он уже пролетел мимо": its circles are too large for sharp corners.
#[test]
fn it_does_not_circle_around_a_point() {
    let things = [
        chopper("-1500 -900 700", &[PEACE]),
        point("a", "0 -900 700", "b", &[]),
        point("b", "300 0 700", "", &[]),
    ];
    let mut play = start([0.0, -1500.0, 0.0], Vec::new(), &things);
    tell(&mut play, "track a");
    play.wait(9.0);
    assert_eq!(passes(&play), "ab");
}

/// "Точка без следующей, круг, точка с именем самой себя, `radius` не число, отрицательный или 10⁹".
#[test]
fn paths_that_make_no_sense_do_no_harm() {
    for (radius, next) in [
        ("x", "a"),
        ("-5", "b"),
        ("1000000000", "b"),
        ("NaN", "nobody"),
        ("inf", ""),
    ] {
        let things = [
            chopper("0 0 800", &[PEACE]),
            point("a", "600 0 800", next, &[("radius", radius)]),
            point("b", "600 600 800", "b", &[("radius", radius)]),
        ];
        let mut play = start([0.0, -900.0, 0.0], Vec::new(), &things);
        for input in ["fly a", "StartPatrol", "track nobody", "track b"] {
            tell(&mut play, input);
            play.wait(5.0);
            assert!(
                middle(&play).is_finite() && middle(&play).length() < 1e5,
                "{radius}"
            );
        }
        play.game.signal("a", "Kill");
        play.wait(5.0);
    }
}

/// "Точки, с которых видно врага", the nearest or the farthest one.
#[test]
fn it_chooses_where_to_hunt_from() {
    let goes = |inputs: &[&str]| {
        let wall: Boxes = vec![[[1500.0, -400.0, 0.0], [1520.0, 400.0, 590.0]]];
        let things = [
            chopper("400 800 700", &[]),
            point("a", "500 700 700", "b", &[]),
            point("b", "1000 700 700", "c", &[]),
            point("c", "1400 0 700", "d", &[]),
            point("d", "1900 0 700", "", &[]),
        ];
        let mut play = start([0.0; 3], wall, &things);
        tell(&mut play, "track a");
        tell(&mut play, "StartBreakableMovement");
        for input in inputs {
            tell(&mut play, input);
        }
        endure(&mut play, 14.0);
        middle(&play)
    };
    let near = |place: DVec3, x: f64, y: f64| place.distance(dvec3(x, y, 700.0)) < 110.0;
    let place = goes(&[]);
    assert!(near(place, 1900.0, 0.0), "{place}");
    let place = goes(&["EnablePathVisibilityTests"]);
    assert!(near(place, 1400.0, 0.0), "{place}");
    let place = goes(&["ChooseNearestPathPoint"]);
    assert!(near(place, 500.0, 700.0), "{place}");
}

/// Its gun against somebody who stands still so far away for some seconds, and it hangs 600 above: when it charged, and all that hit.
fn fire(far: f64, inputs: &[&str], is_seated: bool, seconds: f64) -> (Vec<f64>, Vec<(f64, f64)>) {
    let player = [far - 1600.0, 0.0, 0.0];
    let things = [chopper("-1600 0 600", &[("angles", "0 0 0")])];
    let mut play = start(player, Vec::new(), &things);
    for input in inputs {
        tell(&mut play, input);
    }
    let mut log = Vec::new();
    for _ in 0..(seconds * 100.0) as usize {
        play.game.kit.health = 100.0;
        if is_seated {
            let feet = DVec3::from(player);
            play.player.sit(feet, feet + DVec3::Z * 40.0, DVec3::ZERO);
        }
        log.extend(watch(&mut play, IDLE, 0.01));
    }
    (sounds(&log, CHARGES), blows(&log))
}

/// How many bullets hit in each burst that is over.
fn hits_of_bursts((charges, blows): &(Vec<f64>, Vec<(f64, f64)>), long: f64) -> Vec<usize> {
    let ends = blows.last().map_or(0.0, |own| own.0);
    let all = charges
        .iter()
        .map(|charge| charge + 1.6..charge + 1.6 + long + 0.02);
    let done = all.filter(|own| own.end < ends);
    let count =
        |own: std::ops::Range<f64>| blows.iter().filter(|blow| own.contains(&blow.0)).count();
    done.map(count).collect()
}

/// `docs/behaviour/helicopter.md`, 3.1: a charge of 1.6 seconds, 1.94 of bullets, a pause of 2.
#[test]
fn its_gun_charges_shoots_and_rests() {
    let near = fire(800.0, &[], false, 30.0);
    let (charges, blows) = &near;
    assert!(charges.len() >= 5, "{charges:?}");
    for pair in charges.windows(2) {
        assert_near(pair[1] - pair[0], 1.6 + 1.94 + 2.0, 0.6);
    }
    assert!(blows.iter().all(|own| own.1 == 3.0), "{blows:?}");
    let shoots = |time: f64| {
        let mut all = charges.iter().map(|charge| time - charge);
        all.any(|passed| (1.55..1.6 + 1.94 + 0.05).contains(&passed))
    };
    let other: Vec<_> = blows.iter().filter(|own| !shoots(own.0)).collect();
    assert!(other.is_empty(), "{other:?} {charges:?}");
    // Its order takes the pause away.
    let things = [chopper("0 0 600", &[("angles", "0 0 0")])];
    let mut play = start([800.0, 0.0, 0.0], Vec::new(), &things);
    let mut log = Vec::new();
    while sounds(&log, CHARGES).is_empty() {
        log.extend(endure(&mut play, 0.1));
    }
    let log = endure(&mut play, 1.6 + 1.94 + 0.2);
    let hums = |event: &Event| matches!(event, Event::Hums(name) if name == SHOOTS);
    assert_eq!(log.iter().filter(|(.., event)| hums(event)).count(), 1);
    tell(&mut play, "ResetIdleTime");
    assert_eq!(sounds(&endure(&mut play, 0.1), CHARGES).len(), 1);
    // And another one the gun.
    assert!(fire(800.0, &["GunOff"], false, 5.0).0.is_empty());
}

/// "Предел попаданий": 8 on foot and 2 in a vehicle for each time that the sound goes around.
#[test]
fn its_gun_spares_whoever_stands_near() {
    let near = 800.0;
    let hits = hits_of_bursts(&fire(near, &[], false, 30.0), 1.94);
    assert!(
        hits.len() >= 4 && hits.iter().all(|own| *own == 8),
        "{hits:?}"
    );
    let hits = hits_of_bursts(&fire(near, &[], true, 30.0), 1.94);
    assert!(
        hits.len() >= 3 && hits.iter().all(|own| *own == 2),
        "{hits:?}"
    );
    // Three times around.
    let hits = hits_of_bursts(&fire(near, &["StartLongCycleShooting"], false, 30.0), 5.82);
    assert!(
        hits.len() >= 2 && hits.iter().all(|own| *own == 24),
        "{hits:?}"
    );
}

/// "`EnableDeadlyShooting`": whoever turns the wheel of `d1_canals_13` 880 away, for 11.7 seconds, dies of that.
#[test]
fn deadly_shooting_has_no_limit_but_for_whoever_drives() {
    let wheel = 645.0;
    let deadly = &["EnableDeadlyShooting"][..];
    let shots = fire(wheel, deadly, false, 30.0);
    let harm: f64 = shots
        .1
        .iter()
        .filter(|own| own.0 < 11.7)
        .map(|own| own.1)
        .sum();
    assert!(harm > 100.0, "{harm}");
    // The first bullets run over the ground, so not all of the 26 can hit.
    let hits = hits_of_bursts(&shots, 1.94);
    assert!(hits.iter().all(|own| (12..=26).contains(own)), "{hits:?}");
    let hits = hits_of_bursts(&fire(wheel, deadly, true, 30.0), 1.94);
    assert!(hits.iter().all(|own| *own == 2), "{hits:?}");
    let off = ["EnableDeadlyShooting", "DisableDeadlyShooting"];
    let hits = hits_of_bursts(&fire(wheel, &off, false, 30.0), 1.94);
    assert!(hits.iter().all(|own| *own <= 8), "{hits:?}");
}

/// "Стоящий без заряда гибнет за 30 с" on the whole of `d1_canals_02`. This is the middle of its distances, where more
/// of the bullets hit than on both sides of it together. And nothing gets farther than 3000.
#[test]
fn far_away_it_needs_half_a_minute() {
    let (_, blows) = fire(1693.0, &[], false, 120.0);
    let harm: f64 = blows.iter().map(|own| own.1).sum();
    let dies = 120.0 * 100.0 / harm;
    assert!((20.0..=35.0).contains(&dies), "{dies}");
    assert!(fire(2900.0, &[], false, 60.0).1.len() > 5);
    assert!(fire(3100.0, &[], false, 20.0).1.is_empty());
}

/// "Всегда знает, где игрок": it shoots through the boards that hide them, and not at a wall.
#[test]
fn it_knows_where_somebody_hides() {
    let shoots = |bits: &'static str, has_window: bool| {
        // A closed house, and on the side of the helicopter a wall or boards.
        let front = [[60.0, -60.0, 0.0], [70.0, 60.0, 110.0]];
        let mut house: Boxes = vec![
            [[-70.0, -60.0, 0.0], [-60.0, 60.0, 110.0]],
            [[-60.0, -70.0, 0.0], [60.0, -60.0, 110.0]],
            [[-60.0, 60.0, 0.0], [60.0, 70.0, 110.0]],
            [[-70.0, -70.0, 110.0], [70.0, 70.0, 120.0]],
        ];
        if !has_window {
            house.push(front);
        }
        let mut things = vec![chopper(
            "600 0 200",
            &[("angles", "0 180 0"), ("spawnflags", bits)],
        )];
        if has_window {
            let boards = [
                ("model", "*1"),
                ("health", "5"),
                ("OnBreak", "log,Hurt,,0,-1"),
            ];
            things.push(thing("func_breakable", "0 0 0", &boards));
        }
        let mut play = play([0.0; 3], house, &[vec![front]], &things_with(&things));
        let log = endure(&mut play, 5.0);
        let has_hit = !blows(&log).is_empty();
        (
            sounds(&log, CHARGES).len(),
            play.count("log.hurt()"),
            has_hit,
        )
    };
    assert_eq!(shoots("1048576", true), (1, 1, true));
    assert_eq!(shoots("1048576", false), (0, 0, false));
    assert_eq!(shoots("0", true), (0, 0, false));
}

/// "Пистолет, SMG1, гранаты: искры и звон, урона нет".
#[test]
fn only_the_gun_of_the_boat_hurts_it() {
    let things = [chopper(
        "900 0 600",
        &[PEACE, ("OnDamaged", "log,Hurt,,0,-1")],
    )];
    let mut play = start([0.0; 3], Vec::new(), &things);
    play.wait(0.1);
    let id = only(&play, HELICOPTER);
    for kind in [harm::BULLET, harm::BLAST, harm::CRUSH, harm::DEADLY] {
        assert!(!hit(&mut play, id, 1e6, kind));
    }
    play.wait(0.1);
    assert_eq!(play.count("log.hurt()"), 0);
    assert!(!hit(&mut play, id, 3.0, harm::BULLET | harm::BOAT_GUN));
    play.wait(0.1);
    assert_eq!(play.count("log.hurt()"), 1);
}

// Bombs.

fn explosions(log: &Log) -> Vec<(f64, DVec3)> {
    let own = log.iter().filter_map(|(time, _, event)| match event {
        Event::Exploded { place, .. } => Some((*time, *place)),
        _ => None,
    });
    own.collect()
}

fn spot(place: &'static str) -> Pairs {
    thing("info_target", place, &[("targetname", "spot")])
}

const DROPS: &str = "NPC_AttackHelicopter.DropMine";
const PINGS: &str = "NPC_AttackHelicopterGrenade.Ping";

/// "Взрывается через 3 с после первого касания пола; писк за это время ускоряется втрое".
#[test]
fn a_bomb_falls_where_the_map_wants_it() {
    let things = [chopper("0 600 500", &[PEACE]), spot("400 600 0")];
    let mut play = start([0.0, -600.0, 0.0], Vec::new(), &things);
    play.wait(0.5);
    tell(&mut play, "bomb");
    let log = watch(&mut play, IDLE, 8.0);
    let (drops, bangs) = (sounds(&log, DROPS), explosions(&log));
    assert_eq!((drops.len(), bangs.len()), (1, 1), "{bangs:?}");
    // It falls 370 deep in 1.03 seconds.
    assert_near(bangs[0].0 - drops[0], 1.03 + 3.0, 0.15);
    let aside = (bangs[0].1 - dvec3(400.0, 600.0, 0.0)).truncate().length();
    assert!(aside < 250.0, "{bangs:?}");
    let pings = sounds(&log, PINGS);
    let pauses: Vec<_> = pings.windows(2).map(|own| own[1] - own[0]).collect();
    let ratio = pauses[0] / pauses[pauses.len() - 1];
    assert!((2.0..3.3).contains(&ratio), "{pauses:?}");
}

/// "Не бросать, если игрок ближе 200 к точке", but with `…Always`. Whom it touches it hurts at once.
#[test]
fn a_bomb_spares_whoever_could_not_get_away() {
    let things = [chopper("0 600 500", &[PEACE]), spot("0 0 0")];
    let bombs_at = |feet: f64, order: &str| {
        let mut play = start([feet, 0.0, 0.0], Vec::new(), &things);
        play.wait(0.5);
        tell(&mut play, order);
        let log = watch(&mut play, IDLE, 3.0);
        (
            sounds(&log, DROPS).len(),
            explosions(&log).len(),
            blows(&log),
        )
    };
    let bombs = |order: &str| bombs_at(0.0, order);
    assert_eq!(bombs("bomb"), (0, 0, Vec::new()));
    assert_eq!(bombs_at(260.0, "bomb").0, 0);
    assert_eq!(bombs_at(290.0, "bomb").0, 1);
    let (drops, bangs, hurts) = bombs("always bomb");
    assert_eq!((drops, bangs, hurts.len()), (1, 1, 1), "{hurts:?}");
    assert!((10.0..=30.0).contains(&hurts[0].1), "{hurts:?}");
}

/// "Живых бомб не больше 48, лишняя самая старая взрывается"; "`Kill`: бомбы и сенсор исчезли".
#[test]
fn there_are_never_too_many_bombs() {
    let things = [chopper("0 600 500", &[PEACE]), spot("900 600 0")];
    let mut play = start([0.0, -900.0, 0.0], Vec::new(), &things);
    play.wait(0.5);
    for _ in 0..60 {
        tell(&mut play, "bomb");
        play.wait(0.02);
    }
    let lies = |play: &Play| play.game.find("prop_physics").len();
    assert!((40..=48).contains(&lies(&play)), "{}", lies(&play));
    assert_eq!(play.game.find("npc_helicoptersensor").len(), 1);
    tell(&mut play, "Kill");
    play.wait(0.1);
    assert_eq!(
        (lies(&play), play.game.find("npc_helicoptersensor").len()),
        (0, 0)
    );
}

/// Triggers of `d1_canals_09` wait for it with bit 64 and a filter. A volume of the map forbids bombs.
#[test]
fn the_map_notices_where_it_flies() {
    let model: Boxes = vec![[[900.0, -200.0, 500.0], [1100.0, 200.0, 1000.0]]];
    let filter = [
        ("targetname", "only"),
        ("filterclass", "npc_helicoptersensor"),
    ];
    let notices = [
        ("model", "*1"),
        ("spawnflags", "64"),
        ("filtername", "only"),
        ("OnTrigger", "log,Notices,,0,-1"),
        ("OnTrigger", "bomb,Trigger,,0,-1"),
        ("wait", "3"),
    ];
    let bombs = |forbids: bool| {
        let mut things = vec![
            chopper("0 0 700", &[PEACE]),
            point("a", "2000 0 700", "", &[]),
            thing("trigger_multiple", "0 0 0", &notices),
            thing("filter_activator_class", "0 0 0", &filter),
            spot("1500 0 0"),
        ];
        if forbids {
            things.push(thing("npc_heli_nobomb", "0 0 0", &[("model", "*1")]));
        }
        let mut play = play(
            [-900.0, 0.0, 0.0],
            Vec::new(),
            std::slice::from_ref(&model),
            &things_with(&things),
        );
        play.game.kit.has_suit = false;
        play.wait(0.5);
        tell(&mut play, "track a");
        let log = watch(&mut play, IDLE, 6.0);
        (play.count("log.notices()"), sounds(&log, DROPS).len())
    };
    assert_eq!(bombs(false), (1, 1));
    assert_eq!(bombs(true), (1, 0));
}

/// "Держаться дальше `radius`", but not with its bit 524288.
#[test]
fn it_flies_around_what_the_map_wants_it_to_avoid() {
    let nearest = |flags: &'static str, before: &'static str| {
        let sphere = [("radius", "300"), ("spawnflags", "65536")];
        let things = [
            chopper("-1500 0 700", &[PEACE, ("spawnflags", flags)]),
            point("a", "1500 40 700", "", &[]),
            point("b", "-1500 40 700", before, &[]),
            thing("npc_heli_avoidsphere", "0 0 200", &sphere),
        ];
        let mut play = start([0.0, -900.0, 0.0], Vec::new(), &things);
        tell(&mut play, "track a");
        let mut nearest = f64::MAX;
        for _ in 0..1200 {
            play.wait(0.01);
            nearest = nearest.min(middle(&play).truncate().length());
        }
        assert_eq!(passes(&play), "a", "{}", middle(&play));
        nearest
    };
    assert!(nearest("0", "") > 240.0, "{}", nearest("0", ""));
    assert!(nearest("524288", "") < 60.0);
    // Its own path leads there.
    assert!(nearest("0", "a") < 60.0);
}

/// As at the start of d1_canals_10: a steep way down, a sphere behind its end, and back again.
#[test]
fn it_does_not_dive_below_its_path() {
    let things = [
        chopper("-400 0 900", &[PEACE]),
        point("a", "2000 0 300", "b", &[("radius", "256")]),
        point("b", "0 0 500", "", &[]),
        thing("npc_heli_avoidsphere", "2832 0 316", &[("radius", "576")]),
    ];
    let mut play = start([0.0, -900.0, 0.0], Vec::new(), &things);
    tell(&mut play, "track a");
    let mut lowest = f64::MAX;
    for _ in 0..1000 {
        play.wait(0.01);
        lowest = lowest.min(middle(&play).z);
    }
    assert_eq!(passes(&play), "ab");
    assert!((250.0..500.0).contains(&lowest), "{lowest}");
}

// Its health.

const CANNON: u32 = harm::BULLET | harm::BOAT_GUN;

const TELLS: [(&str, &str); 4] = [
    ("OnDeath", "log,Dead,,0,-1"),
    ("OnShotDown", "log,Down,,0,-1"),
    ("OnHealthChanged", "log,Changed,,0,-1"),
    PEACE,
];

/// Section 4: every wound, once in a step, with what is left in hundredths and not rounded. As on `d1_canals_08` the
/// map compares that with 80.
#[test]
fn the_map_hears_of_every_wound() {
    let compares = [
        ("targetname", "log"),
        ("CompareValue", "80"),
        ("OnLessThan", "flees,Trigger,x,0,1"),
    ];
    let things = [
        chopper(
            "0 1500 700",
            &[("OnHealthChanged", "log,SetValueCompare,,0,-1"), PEACE],
        ),
        thing("logic_compare", "0 0 0", &compares),
        thing("logic_relay", "0 0 0", &[("targetname", "flees")]),
    ];
    let mut play = start([0.0; 3], Vec::new(), &things);
    let id = only(&play, HELICOPTER);
    let mut wound = |amounts: &[f64]| {
        for amount in amounts {
            assert!(!hit(&mut play, id, *amount, CANNON));
        }
        play.wait(0.05);
        let told = play.notes_with("-> log.setvaluecompare(");
        let told: Vec<_> = told
            .iter()
            .map(|note| {
                let (_, own) = note.split_once("compare(").unwrap();
                own.split_once(')').unwrap().0.parse::<f64>().unwrap()
            })
            .collect();
        (
            told.len(),
            told.last().copied(),
            play.count("flees.trigger(x)"),
        )
    };
    // It has 3000 points, and a bullet of the boat takes three.
    assert_eq!(wound(&[3.0]), (1, Some(99.9), 0));
    let (told, left, _) = wound(&[3.0; 10]);
    assert_eq!(told, 2);
    assert_near(left.unwrap(), 98.9, 1e-9);
    let (told, left, flees) = wound(&[570.0]);
    assert_eq!((told, flees), (3, 1));
    assert_near(left.unwrap(), 79.9, 1e-9);
    // Its connection is used up.
    assert_eq!(wound(&[300.0]).2, 1);
}

/// Both signals come in the step of the last wound, that of the wound does not, and it comes down in three seconds.
#[test]
fn it_falls_and_leaves_pieces() {
    let things = [
        chopper("-2500 0 900", &TELLS),
        point("a", "2500 0 900", "", &[]),
    ];
    let mut play = start([0.0; 3], Vec::new(), &things);
    tell(&mut play, "track a");
    while middle(&play).x < -1900.0 {
        play.wait(0.01);
    }
    let id = only(&play, HELICOPTER);
    let told =
        |play: &Play| ["down", "dead", "changed"].map(|own| play.count(&format!("log.{own}()")));
    assert!(!hit(&mut play, id, 100.0, CANNON));
    assert!(hit(&mut play, id, 1e4, CANNON));
    let mut log = watch(&mut play, IDLE, 0.01);
    assert_eq!(told(&play), [1, 1, 0]);
    let order = play.notes_with("-> log.");
    assert!(
        order[0].contains("down()") && order[1].contains("dead()"),
        "{order:?}"
    );
    assert!(!hit(&mut play, id, 1e4, CANNON), "it is over already");
    log.extend(watch(&mut play, IDLE, 3.2));
    let bangs = explosions(&log);
    assert_eq!(bangs.len(), 1);
    assert!(bangs[0].1.z < 300.0, "{bangs:?}");
    assert!(bangs[0].1.truncate().length() > 480.0, "{bangs:?}");
    assert!(play.game.kit.health >= 70.0);
    assert!(play.game.find(HELICOPTER).is_empty());
    assert_eq!(play.game.find("prop_physics").len(), 6);
    // All of them burn while they are there.
    let burning = |play: &Play| {
        let all = play.game.flames(1.0);
        all.filter(|own| own.effect == PIECE).count()
    };
    assert_eq!(burning(&play), 6);
    assert_eq!(told(&play), [1, 1, 0]);
    play.wait(31.0);
    assert!(play.game.find("prop_physics").is_empty());
    assert_eq!(burning(&play), 0);
}

/// `d1_canals_13` saves half a second after its death: it goes on falling, and the map does not hear of that again.
#[test]
fn a_save_in_the_middle_of_its_fall_goes_on() {
    let things = [chopper("0 1500 900", &TELLS)];
    let mut play = start([0.0; 3], Vec::new(), &things);
    let id = only(&play, HELICOPTER);
    assert!(hit(&mut play, id, 1e4, CANNON));
    play.wait(0.5);
    let before = middle(&play);
    assert!(before.z < 900.0);
    // `Play` goes on from such a save every 16 steps, if there can be one.
    play.game.save(&play.player).unwrap();
    play.wait(0.5);
    assert!(middle(&play).z < before.z);
    let log = watch(&mut play, IDLE, 2.5);
    assert_eq!(explosions(&log).len(), 1);
    assert!(play.game.find(HELICOPTER).is_empty());
    assert_eq!([play.count("log.down()"), play.count("log.dead()")], [1, 1]);
}

/// "Сирена 3,27 с, потом 24 бомбы за 3 с, не чаще раза в 25 с".
#[test]
fn it_drops_a_flock_of_bombs() {
    let things = [chopper("0 1500 700", &[])];
    let mut play = start([0.0; 3], Vec::new(), &things);
    tell(&mut play, "GunOff");
    tell(&mut play, "StartBullrushBehavior");
    let log = watch(&mut play, IDLE, 24.0);
    let siren = sounds(&log, "NPC_AttackHelicopter.MegabombAlert");
    let drops = sounds(&log, DROPS);
    assert_eq!((siren.len(), drops.len()), (1, 24));
    assert_near(drops[0] - siren[0], 3.27, 0.02);
    assert_near(drops[23] - drops[0], 3.0, 0.2);
    assert_eq!(sounds(&watch(&mut play, IDLE, 8.0), DROPS).len(), 24);
    // From far away they would not even come near.
    let things = [chopper("0 4500 700", &[])];
    let mut play = start([0.0; 3], Vec::new(), &things);
    tell(&mut play, "StartBullrushBehavior");
    assert!(sounds(&watch(&mut play, IDLE, 8.0), DROPS).is_empty());
}
