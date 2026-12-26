//! Mines that jump. `docs/behaviour/enemies.md`, section 19.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::{DVec3, dvec3};
use headwater_game::{Blow, Event, Id, harm};
use headwater_world::matter::Matter;

use common::{Boxes, IDLE, Play, look, walk};
use fights::*;

const MINE: &str = "combine_mine";
const HOPS: &str = "NPC_CombineMine.Hop";
const WARNS: &str = "NPC_CombineMine.ActiveLoop";
const CLOSES: &str = "NPC_CombineMine.CloseHooks";
const OPENS: &str = "NPC_CombineMine.OpenHooks";
const TURNS_ON: &str = "NPC_CombineMine.TurnOn";
const TURNS_OFF: &str = "NPC_CombineMine.TurnOff";
const TURNS_OVER: &str = "NPC_CombineMine.FlipOver";
const ASLEEP: (&str, &str) = ("startdisarmed", "1");
const RED: [f32; 3] = [1.0, 0.0, 0.0];
const GREEN: [f32; 3] = [0.0, 1.0, 0.0];
const WHITE: [f32; 3] = [1.0; 3];
const POLICE: &str = "npc_metropolice";

fn mine(origin: &'static str, more: &[(&'static str, &'static str)]) -> Pairs {
    let own = [("OnPulledUp", "log,Pulled,,0,-1"), ("targetname", "mine")];
    thing(MINE, origin, &[more, &own[..]].concat())
}

/// Mines of the size and weight of those of the game. The player has the gravity gun.
fn start(feet: [f64; 3], walls: Boxes, things: &[Pairs]) -> Play {
    start_with(feet, walls, &[], things)
}

fn start_with(feet: [f64; 3], walls: Boxes, models: &[Boxes], things: &[Pairs]) -> Play {
    let map = map(walls, models, things);
    let all = map.entities.iter().enumerate();
    let mines = all.filter(|(_, own)| own.class() == MINE.as_bytes());
    let mines: Vec<_> = mines.map(|(number, _)| number).collect();
    let mut play = play_changed(feet, map, |solids| {
        let corner = |n: usize| {
            let pick = |axis: usize, ends: [f64; 2]| ends[n >> axis & 1];
            dvec3(
                pick(0, [-12.0, 12.0]),
                pick(1, [-12.0, 12.0]),
                pick(2, [0.0, 10.0]),
            )
        };
        for shape in &mut solids.entities {
            if mines.contains(&shape.entity) {
                shape.pieces = vec![(0..8).map(corner).collect()];
                shape.stands = false;
            }
        }
        let matter = Matter {
            mass: 10.0,
            inertia: 1.0,
            damping: 0.0,
            spin_damping: 0.0,
            friction: 0.8,
            elasticity: 0.25,
            density: 2700.0,
        };
        solids.matter.extend(mines.iter().map(|own| (*own, matter)));
    });
    let gun = "weapon_physcannon".to_owned();
    play.game.kit.weapons.insert(gun.clone(), 0);
    play.game.kit.in_hands = Some(gun);
    play
}

/// The same a second later.
fn started(feet: [f64; 3], walls: Boxes, things: &[Pairs]) -> Play {
    let mut play = start(feet, walls, things);
    play.wait(1.0);
    play
}

fn mines(play: &Play) -> Vec<Id> {
    play.game.find(MINE)
}

fn place(play: &Play, id: Id) -> DVec3 {
    let [min, max] = play.game.whereabouts(id).unwrap().bounds;
    min.midpoint(max)
}

fn booms(log: &Log) -> Vec<f64> {
    let booms = log
        .iter()
        .filter(|(_, _, event)| matches!(event, Event::Exploded { .. }));
    booms.map(|(now, ..)| *now).collect()
}

/// An explosion right beside one.
fn blast(play: &mut Play, id: Id) {
    let from = place(play, id) - DVec3::X * 40.0;
    let blow = Blow {
        amount: 50.0,
        kind: harm::BLAST,
        from: Some(from),
        at: None,
        by: 0,
    };
    play.game.hurt(id, blow);
}

/// Looks at a place and holds the keys of the gravity gun.
fn aim(play: &mut Play, there: DVec3, keys: [bool; 2], seconds: f64) -> Log {
    let way = there - play.player.eyes();
    let pitch = -way.z.atan2(way.truncate().length()).to_degrees();
    let yaw = way.y.atan2(way.x).to_degrees();
    let mut log = Vec::new();
    for _ in 0..(seconds * 100.0) as usize {
        [play.game.wants.attack, play.game.wants.attack2] = keys;
        log.extend(watch(play, look(pitch as f32, yaw as f32, 0.0), 0.01));
    }
    log
}

/// What the lamp of one tells: color, strength and width of the glow. The circle has the same color.
#[track_caller]
fn lamp(play: &Play, id: Id) -> ([f32; 3], f32, f32) {
    let own = place(play, id);
    let is_part = |part: &u32| play.game.find("env_sprite").contains(part);
    let parts = play.game.placed(1.0).filter(|part| is_part(&part.id));
    let parts = parts.filter(|part| part.origin.distance(own) < 12.0);
    let [glow, circle] = parts.map(|part| part.told).collect::<Vec<_>>()[..] else {
        panic!("not two parts at {own}");
    };
    let (color, strength) = (glow.color.unwrap(), glow.alpha.unwrap());
    let shown = color.map(|part| part * strength.max(0.125));
    assert_eq!((circle.color.unwrap(), circle.alpha), (shown, Some(1.0)));
    (color, strength, glow.scale.unwrap() * 64.0)
}

/// Color and width of the lamp, and for how many steps in turn it was strong and not, while this happens. The first
/// and the last number are only parts.
fn rhythm(play: &mut Play, id: Id, seconds: f64) -> ([f32; 3], f32, Vec<(f32, usize)>) {
    let (color, _, width) = lamp(play, id);
    let mut turns: Vec<(f32, usize)> = Vec::new();
    for _ in 0..(seconds * 100.0) as usize {
        let now = lamp(play, id);
        assert_eq!((now.0, now.2), (color, width));
        match turns.last_mut() {
            Some((strength, count)) if *strength == now.1 => *count += 1,
            _ => turns.push((now.1, 1)),
        }
        play.step(IDLE, false);
    }
    (color, width, turns)
}

/// Whether its hooks are open, from 0 to 65.
fn legs(play: &Play, id: Id) -> f64 {
    let mut placed = play.game.placed(1.0);
    placed.find(|own| own.id == id).unwrap().dials[0].1
}

/// Lets go of what the gravity gun holds.
fn drop(play: &mut Play, there: DVec3) -> Log {
    let log = aim(play, there, [false, true], 0.05);
    assert!(!play.game.is_holding());
    log
}

/// The player pulls it until it is in the gun.
fn take(play: &mut Play, id: Id) -> Log {
    let mut log = Vec::new();
    while !play.game.is_holding() {
        let there = place(play, id);
        log.extend(aim(play, there, [false, true], 0.05));
        assert!(play.game.time(1.0) < 10.0, "{there}");
    }
    log.extend(aim(
        play,
        play.player.eyes() + DVec3::X * 100.0,
        [false; 2],
        0.8,
    ));
    log
}

/// It warns from 200 and jumps from 100, but only at whom it sees. Another one has numbers of its own.
#[test]
fn it_warns_and_then_it_jumps() {
    let hums = |log: &Log| {
        let hums = |event: &Event| matches!(event, Event::Hums(name) if name == WARNS);
        log.iter().filter(|(_, _, event)| hums(event)).count()
    };
    let mut play = started([-230.0, 0.0, 0.0], Vec::new(), &[mine("0 0 8", &[])]);
    assert_eq!(hums(&watch(&mut play, IDLE, 1.0)), 0);
    let log = watch(&mut play, walk(0.0), 0.35);
    let log = [log, watch(&mut play, IDLE, 1.0)].concat();
    assert_eq!((hums(&log), sounds(&log, HOPS).len()), (1, 0));
    play.game.kit.health = 200.0;
    let log = watch(&mut play, walk(0.0), 0.6);
    let log = [log, watch(&mut play, IDLE, 1.0)].concat();
    let (hop, boom) = (sounds(&log, HOPS)[0], booms(&log)[0]);
    // 60 units up at 600 units a second in a second.
    assert!((0.3..0.6).contains(&(boom - hop)), "{hop} {boom}");
    assert!(blows(&log)[0].1 > 20.0, "{:?}", blows(&log));
    assert!(mines(&play).is_empty());

    let wall = vec![[[-50.0, -200.0, 0.0], [-40.0, 200.0, 200.0]]];
    let mut play = started([-90.0, 0.0, 0.0], wall, &[mine("0 0 8", &[])]);
    assert_eq!(booms(&watch(&mut play, IDLE, 2.0)).len(), 0);
    let near = [("warnradius", "90"), ("detonateradius", "65")];
    let left = |more: &[(&'static str, &'static str)]| {
        let mut play = started([-95.0, 0.0, 0.0], Vec::new(), &[mine("0 0 8", more)]);
        play.wait(1.0);
        mines(&play).len()
    };
    assert_eq!((left(&near), left(&[])), (1, 0));
}

/// As on `d3_c17_04`: they lie in a hole, and the gravity gun takes them out one after another. Thrown at a policeman
/// one ends him and not the player.
#[test]
fn the_gravity_gun_pulls_them_out_and_throws_them() {
    // The player stands 123 units higher.
    let edge = vec![[[-600.0, -300.0, 0.0], [-100.0, 300.0, 123.0]]];
    let things = [
        mine("0 0 8", &[]),
        mine("0 60 8", &[]),
        mine("60 0 8", &[]),
        thing(
            POLICE,
            "700 0 1",
            &[("additionalequipment", "weapon_stunstick")],
        ),
    ];
    let mut play = started([-120.0, 0.0, 124.0], edge, &things);
    let all = mines(&play);
    let from = place(&play, all[0]);
    let log = aim(&mut play, from, [false, true], 0.2);
    assert!(
        place(&play, all[0]).distance(from) < 1.0,
        "its hooks hold it"
    );
    assert_eq!(sounds(&log, OPENS).len(), 1);
    // It is the player's from the moment when it comes loose.
    assert_eq!(
        (lamp(&play, all[0]).0, play.count("log.pulled()")),
        (RED, 0)
    );
    aim(&mut play, from, [false, true], 0.06);
    assert_eq!(
        (lamp(&play, all[0]).0, play.count("log.pulled()")),
        (GREEN, 1)
    );
    let log = take(&mut play, all[0]);
    assert_eq!(play.count("log.pulled()"), 1);
    assert_eq!((blows(&log), booms(&log)), (vec![], vec![]));
    let police = only(&play, POLICE);
    let there = place(&play, police);
    let log = [
        aim(&mut play, there, [true, false], 0.05),
        aim(&mut play, there, [false; 2], 1.5),
    ];
    let log = log.concat();
    assert_eq!((booms(&log).len(), blows(&log)), (1, vec![]));
    assert!(play.game.enemies().all(|own| own.0 != police));
    assert_eq!(mines(&play).len(), 2);
}

/// The player has taken one from the map: it holds on to the floor there and waits for enemies. The player and friends
/// walk over it.
#[test]
fn one_of_the_player_waits_for_enemies() {
    let near = |class: &'static str, more: &[(&'static str, &'static str)]| {
        let things = [mine("60 0 8", &[ASLEEP]), thing(class, "260 0 1", more)];
        let mut play = started([-60.0, 0.0, 0.0], Vec::new(), &things);
        let id = mines(&play)[0];
        take(&mut play, id);
        let there = play.player.eyes() + dvec3(100.0, 0.0, -60.0);
        let log = [drop(&mut play, there), watch(&mut play, IDLE, 2.0)].concat();
        (play, log, id)
    };
    let (mut play, log, id) = near("npc_alyx", &[]);
    let [closed, on] = [CLOSES, TURNS_ON].map(|name| sounds(&log, name)[0]);
    assert!((on - closed - 0.11).abs() < 0.02, "{closed} {on}");
    assert_eq!((booms(&log), legs(&play, id)), (vec![], 0.0));
    let own = place(&play, id);
    assert!(
        own.z < 8.0 && own.distance(play.player.feet()) < 200.0,
        "{own}"
    );
    let log = watch(&mut play, walk(0.0), 2.0);
    assert_eq!((booms(&log), blows(&log)), (vec![], vec![]));
    assert!(
        !log.iter()
            .any(|(_, _, event)| matches!(event, Event::Hums(name) if name == WARNS))
    );
    assert_eq!(place(&play, id), own);
    // It went off as soon as it was awake: the policeman comes to the player.
    let stick = [("additionalequipment", "weapon_stunstick")];
    let (mut play, log, _) = near(POLICE, &stick);
    let log = [log, watch(&mut play, IDLE, 5.0)].concat();
    assert_eq!(booms(&log).len(), 1);
}

/// Those of the map fight whom the Combine fights.
#[test]
fn one_of_the_map_waits_for_all_enemies_of_the_combine() {
    let left = |class: &'static str| {
        let gun = [("additionalequipment", "weapon_smg1")];
        let things = [mine("0 0 8", &[]), thing(class, "60 0 1", &gun)];
        let mut play = start([-900.0, 0.0, 0.0], Vec::new(), &things);
        play.wait(2.0);
        mines(&play).len()
    };
    assert_eq!(["npc_zombie", "npc_citizen", POLICE].map(left), [0, 0, 1]);
}

/// Maps have them 4 to 24 units above the floor, and those that are awake hold on to it at once and without a sound.
#[test]
fn it_stands_on_the_floor_from_the_start() {
    let table = vec![[[300.0, -50.0, 0.0], [400.0, 50.0, 40.0]]];
    let things = [mine("0 0 24", &[]), mine("350 0 50", &[ASLEEP])];
    let mut play = start([-900.0, 0.0, 0.0], table, &things);
    let [awake, asleep] = mines(&play)[..] else {
        panic!("{:?}", mines(&play));
    };
    let log = watch(&mut play, IDLE, 0.02);
    assert!(
        (place(&play, awake).z - 5.0).abs() < 0.2,
        "{}",
        place(&play, awake)
    );
    assert_eq!([awake, asleep].map(|id| legs(&play, id)), [0.0, 65.0]);
    let log = [log, watch(&mut play, IDLE, 1.0)].concat();
    let is_sound = |event: &Event| matches!(event, Event::Plays(_) | Event::Hums(_));
    assert!(!log.iter().any(|(_, _, event)| is_sound(event)), "{log:?}");
    // This one is a thing like others.
    assert!(
        (place(&play, asleep).z - 45.0).abs() < 0.5,
        "{}",
        place(&play, asleep)
    );
}

/// Nobody has to fear one that sleeps. Hands can take it, and whoever lets it go has a mine that is awake.
#[test]
fn one_that_sleeps_harms_nobody_until_the_player_has_had_it() {
    let mut play = started([-40.0, 0.0, 0.0], Vec::new(), &[mine("0 0 8", &[ASLEEP])]);
    let id = mines(&play)[0];
    let from = place(&play, id);
    blast(&mut play, id);
    hit(&mut play, id, 20.0, harm::BULLET);
    let log = watch(&mut play, IDLE, 2.0);
    assert_eq!((booms(&log), sounds(&log, CLOSES)), (vec![], vec![]));
    assert!(place(&play, id).distance(from) > 1.0, "blows only move it");
    assert_eq!(rhythm(&mut play, id, 1.0), (WHITE, 16.0, vec![(0.25, 100)]));

    let mut play = started([0.0; 3], Vec::new(), &[mine("50 0 8", &[ASLEEP])]);
    let id = mines(&play)[0];
    let way = place(&play, id) - play.player.eyes();
    let pitch = -way.z.atan2(way.truncate().length()).to_degrees();
    let yaw = way.y.atan2(way.x).to_degrees();
    play.press(pitch as f32, yaw as f32);
    assert!(play.game.is_holding());
    play.wait(0.1);
    let (color, _, width) = lamp(&play, id);
    assert_eq!((color, width, legs(&play, id)), (GREEN, 16.0, 65.0));
    play.press(20.0, 0.0);
    assert!(!play.game.is_holding());
    // It was still on its way up into the hand, so it may fall on its side and has to turn over.
    let log = watch(&mut play, IDLE, 5.0);
    let (over, closed) = (sounds(&log, TURNS_OVER), sounds(&log, CLOSES));
    println!("turned over at {over:?}, holds on at {closed:?}");
    assert_eq!((closed.len(), booms(&log)), (1, vec![]), "{over:?}");
    assert_eq!(play.count("log.pulled()"), 0, "no hook held it");
    // Now its hooks do, and hands are not enough.
    let there = place(&play, id);
    let way = there - play.player.eyes();
    let pitch = -way.z.atan2(way.truncate().length()).to_degrees();
    play.press(pitch as f32, way.y.atan2(way.x).to_degrees() as f32);
    assert!(!play.game.is_holding());
    take(&mut play, id);
    assert_eq!(play.count("log.pulled()"), 1);
}

/// It holds on once it has been slow for 0.2 s, and is awake 0.52 s later. Nothing that can go away holds one.
#[test]
fn it_holds_on_to_the_map_alone() {
    let table = vec![[[40.0, -60.0, 0.0], [160.0, 60.0, 30.0]]];
    let things = [
        thing(
            "func_brush",
            "0 0 0",
            &[("model", "*1"), ("targetname", "table")],
        ),
        mine("80 0 32", &[ASLEEP]),
    ];
    let mut play = start_with([10.0, 0.0, 0.0], Vec::new(), &[table], &things);
    play.wait(1.0);
    let id = mines(&play)[0];
    take(&mut play, id);
    let there = play.player.eyes() + dvec3(100.0, 0.0, -10.0);
    drop(&mut play, there);
    let log = watch(&mut play, IDLE, 3.0);
    let own = place(&play, id);
    assert!(own.z > 30.0, "it lies on the table: {own}");
    assert_eq!((sounds(&log, CLOSES), legs(&play, id)), (vec![], 65.0));
    let (color, width, turns) = rhythm(&mut play, id, 1.2);
    assert_eq!((color, width), (GREEN, 32.0));
    let whole = &turns[1..turns.len() - 1];
    assert!(whole.iter().all(|(_, count)| *count == 20), "{turns:?}");

    // On the floor below it does.
    play.game.signal("table", "Kill");
    let log = watch(&mut play, IDLE, 2.0);
    assert_eq!(sounds(&log, CLOSES).len(), 1);
    assert!(place(&play, id).z < 8.0);
}

/// Thrown upside down it jumps up, turns over and holds on.
#[test]
fn it_turns_over() {
    for angles in ["180 0 0", "90 0 0", "0 45 100"] {
        let things = [mine("60 0 30", &[ASLEEP, ("angles", angles)])];
        let mut play = start([-60.0, 0.0, 0.0], Vec::new(), &things);
        let id = mines(&play)[0];
        take(&mut play, id);
        let there = play.player.eyes() + dvec3(100.0, 0.0, -60.0);
        let log = [drop(&mut play, there), watch(&mut play, IDLE, 5.0)].concat();
        let (over, closed) = (sounds(&log, TURNS_OVER), sounds(&log, CLOSES));
        assert_eq!(closed.len(), 1, "{angles}: {over:?}");
        assert!(over.len() <= 2 && (angles != "180 0 0" || !over.is_empty()));
        let mut placed = play.game.placed(1.0);
        let turn = placed.find(|own| own.id == id).unwrap().turn;
        assert!((turn * DVec3::Z).z > 0.95, "{angles}: {turn}");
    }
}

/// `Disarm` is for those of the map: one lets go of the floor and sleeps, and the player walks over it.
#[test]
fn the_map_lets_them_sleep() {
    let things = [mine("0 0 8", &[]), mine("0 200 8", &[ASLEEP])];
    let mut play = started([-400.0, 200.0, 0.0], Vec::new(), &things);
    let all = mines(&play);
    take(&mut play, all[1]);
    let ahead = play.player.eyes() + dvec3(100.0, 0.0, -60.0);
    drop(&mut play, ahead);
    play.wait(2.0);
    play.game.signal("mine", "Disarm");
    let log = watch(&mut play, IDLE, 2.0);
    let [open, off] = [OPENS, TURNS_OFF].map(|name| sounds(&log, name));
    assert_eq!((open.len(), off.len()), (1, 1));
    assert!((off[0] - open[0] - 0.23).abs() < 0.02, "{open:?} {off:?}");
    let told = all.iter().map(|id| (lamp(&play, *id).0, legs(&play, *id)));
    assert_eq!(told.collect::<Vec<_>>(), [(WHITE, 65.0), (GREEN, 0.0)]);
    play.game.signal("mine", "Disarm");
    let log = watch(&mut play, IDLE, 1.0);
    assert_eq!(
        (sounds(&log, OPENS).len(), sounds(&log, TURNS_OFF).len()),
        (0, 0)
    );

    // Too late for one that jumps.
    let mut play = start([-60.0, 0.0, 0.0], Vec::new(), &[mine("0 0 8", &[])]);
    while sounds(&watch(&mut play, IDLE, 0.01), HOPS).is_empty() {
        assert!(play.game.time(1.0) < 2.0);
    }
    play.game.signal("mine", "Disarm");
    assert_eq!(booms(&watch(&mut play, IDLE, 1.0)).len(), 1);
}

/// `docs/behaviour/enemies.md`, 19.1: the color tells whose it is, and the rhythm what it does.
#[test]
fn its_lamp_tells_whose_it_is_and_what_it_does() {
    let mut play = started([-320.0, 0.0, 0.0], Vec::new(), &[mine("0 0 8", &[])]);
    let id = mines(&play)[0];
    assert_eq!(rhythm(&mut play, id, 2.0), (RED, 32.0, vec![(1.0, 200)]));
    // It warns with its sound.
    let mut since = None;
    while since.is_none() {
        let log = watch(&mut play, walk(0.0), 0.01);
        let hums = |event: &Event| matches!(event, Event::Hums(name) if name == WARNS);
        since = log.iter().find(|own| hums(&own.2)).map(|own| own.0);
        assert!(play.game.time(1.0) < 10.0, "nobody is near");
    }
    let since = since.unwrap();
    let beats = |at: f64| (0.0..0.25).contains(&at) || (0.7..0.85).contains(&at);
    for _ in 0..300 {
        play.step(IDLE, false);
        let at = ((play.game.time(1.0) - since) * 100.0).round() % 145.0;
        let strength = if beats((at + 0.5) / 100.0) { 1.0 } else { 0.25 };
        assert_eq!(lamp(&play, id), (RED, strength, 48.0), "{at}");
    }
    play.game.kit.health = 500.0;
    let mut turns = Vec::new();
    while !mines(&play).is_empty() {
        turns.push(lamp(&play, id));
        play.step(walk(0.0), false);
    }
    let jumps = turns.iter().filter(|own| **own == (RED, 1.0, 64.0)).count();
    assert!((40..90).contains(&jumps), "{jumps}");

    let mut play = started([-60.0, 0.0, 0.0], Vec::new(), &[mine("60 0 8", &[ASLEEP])]);
    let id = mines(&play)[0];
    take(&mut play, id);
    let there = play.player.eyes() + dvec3(100.0, 0.0, -60.0);
    let (color, width, turns) = rhythm(&mut play, id, 1.2);
    assert_eq!((color, width), (GREEN, 16.0));
    assert!(turns[1..turns.len() - 1].iter().all(|own| own.1 == 20));
    drop(&mut play, there);
    play.wait(2.0);
    let (color, width, turns) = rhythm(&mut play, id, 6.0);
    assert_eq!((color, width), (GREEN, 32.0));
    let whole = &turns[1..turns.len() - 1];
    let is_wink = |own: &(f32, usize)| [(1.0, 125), (0.0, 20)].contains(own);
    assert!(whole.len() > 5 && whole.iter().all(is_wink), "{turns:?}");
}

/// An explosion is the end of one, and so of all others near it, but not of all in the same step.
#[test]
fn they_go_off_one_after_another() {
    let all = ["0 0 8", "30 0 8", "60 0 8", "0 30 8", "30 30 8", "60 30 8"];
    let mut play = started(
        [-900.0, 0.0, 0.0],
        Vec::new(),
        &all.map(|own| mine(own, &[])),
    );
    let id = mines(&play)[0];
    (0..20).for_each(|_| assert!(!hit(&mut play, id, 50.0, harm::BULLET)));
    play.wait(1.0);
    assert_eq!(mines(&play).len(), 6);
    // Too far away.
    hit(&mut play, id, 10.0, harm::BLAST);
    play.wait(1.0);
    assert_eq!(mines(&play).len(), 6);
    blast(&mut play, id);
    let booms = booms(&watch(&mut play, IDLE, 2.0));
    assert_eq!(booms.len(), 6);
    let same = |now: &f64| booms.iter().filter(|own| *own == now).count();
    assert!(booms.iter().all(|now| same(now) <= 4), "{booms:?}");
}

/// A scanner lets one fall when the map says so, or when somebody shoots it down.
#[test]
fn a_scanner_carries_one() {
    for input in ["DeployMine", "Break"] {
        let scanner = thing("npc_cscanner", "0 0 200", &[("targetname", "eye")]);
        // The pattern of the mine comes with the signal.
        let auto = thing(
            "logic_auto",
            "0 0 0",
            &[("OnMapSpawn", "eye,EquipMine,,0,-1")],
        );
        let mut play = started([-900.0, 0.0, 0.0], Vec::new(), &[scanner, auto]);
        let id = mines(&play)[0];
        assert!(place(&play, id).z > 100.0, "{}", place(&play, id));
        if input == "Break" {
            let eye = only(&play, "npc_cscanner");
            hit(&mut play, eye, 500.0, harm::BULLET);
        } else {
            play.game.signal("eye", input);
        }
        let log = watch(&mut play, IDLE, 2.0);
        assert!(place(&play, id).z < 8.0, "{input} {}", place(&play, id));
        assert_eq!(sounds(&log, CLOSES).len(), 1);
    }
}
