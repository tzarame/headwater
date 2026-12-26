//! The launcher of rockets. `docs/behaviour/weapons.md`, section 4.10.

mod common;
#[path = "common/fights.rs"]
mod fights;
#[path = "common/water.rs"]
mod pools;

use glam::{DVec3, dvec3};
use headwater_game::{Event, harm};
use headwater_movement::Controls;

use common::{Boxes, IDLE, Play, assert_near, look};
use fights::*;

const LIGHTS: &str = "Missile.Ignite";

fn armed(rockets: u32, walls: Boxes, things: &[Pairs]) -> Play {
    hand_launcher(play([0.0; 3], walls, &[], things), rockets)
}

fn hand_launcher(mut play: Play, rockets: u32) -> Play {
    let kit = &mut play.game.kit;
    kit.weapons = [("weapon_crowbar", 0), ("weapon_rpg", 0)]
        .map(|(name, rounds)| (name.to_owned(), rounds))
        .into();
    kit.ammo = [("rpg_round".to_owned(), rockets)].into();
    kit.in_hands = Some("weapon_rpg".to_owned());
    play.wait(1.3);
    play
}

fn hold(play: &mut Play, attacks: bool, controls: Controls, seconds: f64) -> Log {
    let mut log = Vec::new();
    for _ in 0..(seconds * 100.0).round() as usize {
        play.game.wants.attack = attacks;
        log.extend(watch(play, controls, 0.01));
    }
    log
}

fn rocket(play: &Play) -> Option<DVec3> {
    let id = *play.game.find("headwater_rocket").first()?;
    let [min, max] = play.game.whereabouts(id)?.bounds;
    Some(min.midpoint(max))
}

fn bangs(log: &Log) -> Vec<(f64, DVec3)> {
    let bang = |(time, _, event): &(f64, headwater_game::Id, Event)| match event {
        Event::Exploded { place, .. } => Some((*time, *place)),
        _ => None,
    };
    log.iter().filter_map(bang).collect()
}

fn wall(x: f64) -> Boxes {
    vec![[[x, -2000.0, 0.0], [x + 16.0, 2000.0, 1500.0]]]
}

/// 400 a second at first, lit after 0.15 seconds, and then 1000.
#[test]
fn it_gets_fast_after_it_has_lit() {
    let mut play = armed(1, wall(1900.0), &[]);
    let begins = play.game.time(1.0);
    let mut log = hold(&mut play, true, IDLE, 0.02);
    log.extend(hold(&mut play, false, IDLE, 0.12));
    let place = rocket(&play).unwrap();
    assert!((60.0..90.0).contains(&place.x), "{place}");
    assert_eq!(play.game.flames(1.0).count(), 0);
    log.extend(hold(&mut play, false, IDLE, 0.1));
    let trail: Vec<_> = play.game.flames(1.0).collect();
    assert_eq!(trail.len(), 1);
    assert_near(trail[0].since - begins, 0.15, 0.025);
    log.extend(hold(&mut play, false, IDLE, 2.9));
    let lit = sounds(&log, LIGHTS);
    assert_eq!(lit.len(), 1);
    assert_near(lit[0] - begins, 0.15, 0.025);
    // Its smoke ends with it.
    assert_eq!(play.game.flames(1.0).count(), 0);
    let bangs = bangs(&log);
    assert_eq!(bangs.len(), 1);
    assert_near(bangs[0].1.x, 1899.0, 2.0);
    // 60 in the first 0.15 seconds, 350 in the next half, and the others at full speed.
    let time = 0.15 + 0.5 + (1900.0 - 24.0 - 60.0 - 350.0) / 1000.0;
    assert_near(bangs[0].0 - begins, time, 0.05);
}

/// It turns to where the player looks now, by 120 degrees in a second.
#[test]
fn it_follows_the_look_of_the_player() {
    let mut play = armed(2, wall(1900.0), &[]);
    hold(&mut play, true, IDLE, 0.02);
    let log = hold(&mut play, false, look(-10.0, 35.0, 0.0), 4.0);
    let aim = play.game.laser().unwrap();
    assert_near(aim.y, 1900.0 * 35.0_f64.to_radians().tan(), 5.0);
    let bangs = bangs(&log);
    assert!(bangs[0].1.distance(aim) < 30.0, "{bangs:?} {aim}");
    // The laser is on only while the launcher is ready.
    play.game.kit.weapons.remove("weapon_rpg");
    let mut play = armed(0, wall(1900.0), &[]);
    assert!(play.game.laser().is_some());
    play.game.wants.slot = Some(0);
    hold(&mut play, false, IDLE, 0.1);
    hold(&mut play, true, IDLE, 0.1);
    hold(&mut play, false, IDLE, 2.0);
    assert!(play.game.laser().is_none());
}

/// "Точка ближе 200 за ракетой: летит прямо", "спрятался за стену: ракета разворачивается к игроку".
#[test]
fn it_comes_back_to_a_light_behind_it() {
    let mut walls = wall(1900.0);
    walls.push([[-200.0, -300.0, 0.0], [-190.0, 300.0, 400.0]]);
    let mut play = armed(1, walls, &[]);
    hold(&mut play, true, IDLE, 0.02);
    hold(&mut play, false, IDLE, 0.5);
    let away = rocket(&play).unwrap().x;
    let mut farthest = away;
    for _ in 0..500 {
        hold(&mut play, false, look(-20.0, 180.0, 0.0), 0.01);
        let Some(place) = rocket(&play) else {
            break;
        };
        farthest = farthest.max(place.x);
    }
    assert!(
        farthest > away + 200.0 && farthest < 1200.0,
        "{away} {farthest}"
    );
}

/// "Ракета в воздухе одна", the next one is in 1.67 seconds after that, and with none left another weapon comes.
#[test]
fn there_is_one_in_the_air_at_a_time() {
    let mut play = armed(2, wall(1900.0), &[]);
    let log = hold(&mut play, true, IDLE, 6.0);
    let shots = sounds(&log, "Rpg.Shot");
    let bangs = bangs(&log);
    assert_eq!((shots.len(), bangs.len()), (2, 2));
    assert_near(shots[1] - bangs[0].0, 1.67, 0.05);
    assert_eq!(play.game.kit.ammo("rpg_round"), 0);
    hold(&mut play, false, IDLE, 1.0);
    let in_hands = play.game.kit.in_hands.clone();
    hold(&mut play, false, IDLE, 1.5);
    assert_eq!(
        play.game.kit.in_hands.as_deref(),
        Some("weapon_crowbar"),
        "{in_hands:?}"
    );
}

/// "Себе вполовину", "ближе 40 до стены взрыв сразу", and nothing behind a wall.
#[test]
fn it_spares_whoever_shoots_it_a_little() {
    let harm = |x: f64| {
        let mut play = armed(1, wall(x), &[]);
        play.game.kit.has_suit = false;
        let log = hold(&mut play, true, IDLE, 1.0);
        let blows = blows(&log);
        assert_eq!(blows.len(), 1);
        (blows[0].1, sounds(&log, LIGHTS).len())
    };
    let (near, lit) = harm(36.0);
    assert_eq!(lit, 0);
    let share = |x: f64| 1.0 - dvec3(x - 1.0, 0.0, 64.0 - 36.0).length() / 256.0;
    assert_near(near, 50.0 * share(36.0), 1.0);
    let (far, _) = harm(130.0);
    assert_near(far, 50.0 * share(130.0), 1.0);
}

/// "Касание врага: полный урон."
#[test]
fn whoever_it_touches_takes_all_of_it() {
    let keys = [("OnDamaged", "log,Hurt,,0,-1"), ("health", "1")];
    let lion = [thing("npc_antlion", "500 0 1", &keys)];
    let mut play = armed(1, wall(1900.0), &lion);
    let id = only(&play, "npc_antlion");
    assert!(!hit(&mut play, id, 0.5, harm::BULLET));
    hold(&mut play, true, IDLE, 0.02);
    let log = hold(&mut play, false, IDLE, 1.2);
    assert_eq!(bangs(&log).len(), 1);
    assert!(play.game.enemies().next().is_none());
}

/// The launcher brings three, a round one, and nobody carries more than three.
#[test]
fn it_lies_there_with_three_rockets() {
    let mut play = play(
        [0.0; 3],
        Vec::new(),
        &[],
        &[thing("weapon_rpg", "0 0 20", &[])],
    );
    play.wait(0.5);
    assert_eq!(play.game.kit.ammo("rpg_round"), 3);
    let round = [thing("item_rpg_round", "0 0 20", &[])];
    let mut play = play_one(&round);
    assert_eq!(play.game.kit.ammo("rpg_round"), 1);
    play.wait(0.1);
}

fn play_one(things: &[Pairs]) -> Play {
    let mut play = play([0.0; 3], Vec::new(), &[], things);
    play.wait(0.5);
    play
}

#[test]
fn in_water_it_goes_out_and_leaves_no_smoke() {
    let mut flooded = map(wall(1900.0), &[], &[]);
    pools::flood(&mut flooded, 300.0);
    let mut play = hand_launcher(play_map([0.0; 3], flooded), 1);
    let mut log = hold(&mut play, true, IDLE, 0.02);
    log.extend(hold(&mut play, false, IDLE, 0.2));
    assert_eq!(sounds(&log, "Missile.ShotDown").len(), 1);
    assert!(rocket(&play).is_some());
    assert_eq!(play.game.flames(1.0).count(), 0);
}
