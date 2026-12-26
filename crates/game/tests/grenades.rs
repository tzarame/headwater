//! The SMG1, grenades and explosions. The rules and numbers are those of `docs/behaviour/weapons.md`,
//! sections 4.4, 4.5 and 6.2.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::DVec3;
use headwater_game::{Event, Id};
use headwater_movement::Controls;

use common::{Boxes, IDLE, Play, assert_near, look};
use fights::*;

/// The player at 0 0 0 with this weapon in the hands, and more of its ammunition.
fn armed(class: &str, walls: Boxes, entities: &[Pairs], ammo: &[(&str, u32)]) -> Play {
    let mut play = play([0.0; 3], walls, &[], entities);
    let kit = &mut play.game.kit;
    kit.weapons.insert("weapon_crowbar".to_owned(), 0);
    kit.weapons.insert(
        class.to_owned(),
        if class == "weapon_smg1" { 45 } else { 0 },
    );
    kit.ammo = ammo
        .iter()
        .map(|(kind, n)| ((*kind).to_owned(), *n))
        .collect();
    kit.in_hands = Some(class.to_owned());
    play.wait(1.2);
    assert_eq!(play.game.weapon().unwrap().0.class, class);
    play
}

/// Steps with both keys like this, and tells what happened.
fn hold(play: &mut Play, controls: Controls, keys: [bool; 2], seconds: f64) -> Log {
    let mut log = Vec::new();
    for _ in 0..(seconds * 100.0).round() as usize {
        [play.game.wants.attack, play.game.wants.attack2] = keys;
        log.extend(watch(play, controls, 0.01));
    }
    log
}

fn explosions(log: &Log) -> Vec<(f64, DVec3)> {
    let place = |(time, _, event): &(f64, Id, Event)| match event {
        Event::Exploded { place, .. } => Some((*time, *place)),
        _ => None,
    };
    log.iter().filter_map(place).collect()
}

const FIRST: [bool; 2] = [true, false];
const SECOND: [bool; 2] = [false, true];
const NONE: [bool; 2] = [false; 2];

#[test]
fn an_smg_shoots_while_the_key_is_held() {
    let zombie = thing(ZOMBIE, "150 0 1", &[("OnDamaged", "log,Hurt,,0,-1")]);
    let mut play = armed("weapon_smg1", Vec::new(), &[zombie], &[("smg1", 100)]);
    let log = hold(&mut play, look(3.0, 0.0, 0.0), FIRST, 1.0);
    let shots = sounds(&log, "Smg.Shot");
    assert_eq!(shots.len(), 10);
    assert_near(shots[5] - shots[4], 0.1, 1e-6);
    // Three degrees are eight units there, so nearly all of them hit.
    let hits = play.count("log.hurt()");
    assert!((7..=10).contains(&hits), "{hits}");
    assert_eq!(play.game.weapon().unwrap().1, Some(35));
    // 35 more, and then it takes new rounds by itself.
    let log = hold(&mut play, look(3.0, 90.0, 0.0), FIRST, 4.5);
    assert_eq!(sounds(&log, "Smg.Shot").len(), 35);
    assert_eq!(sounds(&log, "Smg.Reload").len(), 1);
    play.wait(2.0);
    assert_eq!(play.game.weapon().unwrap().1, Some(45));
    assert_eq!(play.game.kit.ammo("smg1"), 55);
}

#[test]
fn the_other_key_shoots_a_grenade_that_explodes_at_the_wall() {
    let wall: Boxes = vec![[[400.0, -300.0, 0.0], [420.0, 300.0, 400.0]]];
    let ammo = [("smg1", 45), ("smg1_grenade", 2)];
    let mut play = armed("weapon_smg1", wall, &[], &ammo);
    let log = hold(&mut play, IDLE, SECOND, 4.0);
    // Not before the movement is over, and then there is nothing left.
    let shells = sounds(&log, "Smg.Shell");
    assert_eq!(shells.len(), 2);
    assert_near(shells[1] - shells[0], 0.53, 1e-6);
    assert!(!sounds(&log, "Smg.Click").is_empty());
    assert_eq!(play.game.kit.ammo("smg1_grenade"), 0);
    let blasts = explosions(&log);
    assert_eq!(blasts.len(), 2);
    let (time, place) = blasts[0];
    assert!((398.0..400.0).contains(&place.x), "{place}");
    assert!((0.3..0.5).contains(&(time - shells[0])), "{time}");
    // It is far enough away.
    assert!(blows(&log).is_empty());
    assert_eq!(play.game.weapon().unwrap().1, Some(45));
}

/// Ahead from the height of the eyes it comes down after about 430 units, nose first.
#[test]
fn a_shell_falls_on_its_way() {
    let mut play = armed("weapon_smg1", Vec::new(), &[], &[("smg1_grenade", 2)]);
    let mut log = hold(&mut play, IDLE, SECOND, 0.1);
    log.extend(hold(&mut play, IDLE, NONE, 0.2));
    let shell = |play: &Play| {
        let id = play.game.find("headwater_shell")[0];
        let own = play.game.placed(1.0).find(|own| own.id == id).unwrap();
        (own.origin, own.turn * DVec3::X)
    };
    let (first, _) = shell(&play);
    play.wait(0.05);
    let (second, ahead) = shell(&play);
    assert!((second - first).angle_between(ahead) < 0.03, "{ahead}");
    log.extend(hold(&mut play, IDLE, NONE, 1.0));
    let (_, place) = explosions(&log)[0];
    assert!(
        (410.0..450.0).contains(&place.x) && place.z < 2.0,
        "{place}"
    );
    // It shakes the ground for a second.
    let far = play.game.shaken(1.0).length();
    assert!(far > 0.0 && far < 12.0, "{far}");
    play.wait(1.0);
    assert_eq!(play.game.shaken(1.0), DVec3::ZERO);
}

/// The grenade leaves the hand when the key is let go, and explodes three seconds after that. The
/// nearer the player, the more it hurts.
#[test]
fn a_grenade_flies_when_the_key_is_let_go() {
    let mut play = armed("weapon_frag", Vec::new(), &[], &[("grenade", 3)]);
    let away = look(0.0, 90.0, 0.0);
    let log = hold(&mut play, away, FIRST, 2.0);
    assert!(play.game.find("headwater_grenade").is_empty());
    assert_eq!(play.game.kit.ammo("grenade"), 3);
    assert!(sounds(&log, "Grenade.Blip").is_empty());

    let log = hold(&mut play, away, NONE, 5.0);
    assert_eq!(play.game.kit.ammo("grenade"), 2);
    let blips = sounds(&log, "Grenade.Blip");
    let (time, place) = explosions(&log)[0];
    assert_eq!(explosions(&log).len(), 1);
    // It has left the hand a moment before the first blip.
    assert_near(time - blips[0], 3.0, 0.03);
    let pauses: Vec<_> = blips.windows(2).map(|pair| pair[1] - pair[0]).collect();
    assert_near(pauses[0], 0.8, 0.02);
    assert_near(pauses[pauses.len() - 1], 0.2, 0.02);
    assert_eq!(blips.len(), 9, "{blips:?}");
    assert!(
        (900.0..1700.0).contains(&place.y) && place.z < 8.0,
        "{place}"
    );
    assert!(blows(&log).is_empty());
    let sound = |event: &Event| matches!(event, Event::Exploded { floor: Some(floor), .. } if floor.leaves == Some("scorch"));
    assert_eq!(log.iter().filter(|(_, _, event)| sound(event)).count(), 1);

    // Lobbed at the feet with the other key.
    hold(&mut play, look(60.0, 90.0, 0.0), SECOND, 0.5);
    let log = hold(&mut play, look(60.0, 90.0, 0.0), NONE, 4.0);
    let (_, place) = explosions(&log)[0];
    let middle = play.player.feet() + DVec3::Z * play.player.body().height / 2.0;
    let wanted = 125.0 * (1.0 - middle.distance(place) / 250.0);
    assert!(wanted > 20.0, "{place}");
    let hits = blows(&log);
    assert_eq!(hits.len(), 1);
    assert_near(hits[0].1, wanted, 1e-6);
}

/// With the last grenade the weapon is gone, and the hands take the next best one.
#[test]
fn the_last_grenade_leaves_the_hands_empty() {
    let mut play = armed("weapon_frag", Vec::new(), &[], &[("grenade", 1)]);
    hold(&mut play, IDLE, FIRST, 0.5);
    hold(&mut play, IDLE, NONE, 2.5);
    assert!(!play.game.kit.weapons.contains_key("weapon_frag"));
    assert_eq!(play.game.weapon().unwrap().0.class, "weapon_crowbar");
}

/// A grenade that one lies in wait with is not lost when the weapon is changed.
#[test]
fn a_grenade_goes_back_into_the_pocket() {
    let mut play = armed("weapon_frag", Vec::new(), &[], &[("grenade", 1)]);
    hold(&mut play, IDLE, FIRST, 0.5);
    play.game.wants.slot = Some(0);
    hold(&mut play, IDLE, FIRST, 0.1);
    hold(&mut play, IDLE, NONE, 0.1);
    let log = hold(&mut play, IDLE, FIRST, 0.1);
    assert!(explosions(&log).is_empty());
    let log = hold(&mut play, IDLE, NONE, 5.0);
    assert!(explosions(&log).is_empty());
    assert_eq!(play.game.kit.ammo("grenade"), 1);
    assert!(play.game.kit.weapons.contains_key("weapon_frag"));
    // Also in the moment before it leaves the hand.
    let mut late = armed("weapon_frag", Vec::new(), &[], &[("grenade", 1)]);
    hold(&mut late, IDLE, FIRST, 0.5);
    hold(&mut late, IDLE, NONE, 0.03);
    late.game.wants.slot = Some(0);
    hold(&mut late, IDLE, NONE, 0.01);
    hold(&mut late, IDLE, FIRST, 0.01);
    let log = hold(&mut late, IDLE, NONE, 5.0);
    assert!(explosions(&log).is_empty());
    assert_eq!(late.game.kit.ammo("grenade"), 1);
}

/// Whoever crouches and looks down rolls it: it stays on the floor.
#[test]
fn a_grenade_can_be_rolled() {
    let mut play = armed("weapon_frag", Vec::new(), &[], &[("grenade", 1)]);
    let low = Controls {
        crouch: true,
        ..look(70.0, 0.0, 0.0)
    };
    hold(&mut play, low, SECOND, 0.6);
    hold(&mut play, low, NONE, 0.2);
    let mut highest = 0.0_f64;
    let mut last = 0.0;
    while let [id] = play.game.find("headwater_grenade")[..] {
        let place = play.game.whereabouts(id).unwrap().bounds[0];
        highest = highest.max(place.z);
        last = place.x;
        hold(&mut play, low, NONE, 0.01);
    }
    assert!(highest < 8.0, "{highest}");
    assert!((200.0..1000.0).contains(&last), "{last}");
}

/// Two zombies at the same distance, one of them behind a wall. A headcrab farther away than the radius.
#[test]
fn an_explosion_does_not_reach_through_walls() {
    let wall: Boxes = vec![[[330.0, 10.0, 0.0], [340.0, 200.0, 200.0]]];
    let hurt = |name| {
        [
            ("OnDamaged", name),
            ("angles", "0 0 0"),
            ("sleepstate", "3"),
        ]
    };
    let entities = [
        thing(ZOMBIE, "430 -90 1", &hurt("log,Open,,0,-1")),
        thing(ZOMBIE, "430 90 1", &hurt("log,Hidden,,0,-1")),
        thing(CRAB, "700 0 1", &hurt("log,Far,,0,-1")),
    ];
    let mut play = armed("weapon_smg1", wall, &entities, &[("smg1_grenade", 1)]);
    // Down to the floor in front of the corner of the wall.
    let aim = look(7.0, 0.0, 0.0);
    let mut log = hold(&mut play, aim, SECOND, 0.02);
    log.extend(hold(&mut play, aim, NONE, 1.5));
    let (_, place) = explosions(&log)[0];
    assert!(
        (250.0..330.0).contains(&place.x) && place.z < 8.0,
        "{place}"
    );
    let told = ["open", "hidden", "far"].map(|name| play.count(&format!("log.{name}()")));
    assert_eq!(told, [1, 0, 0]);
}

/// It pushes what is loose, also what lies there to be taken, and nothing behind a wall.
#[test]
fn an_explosion_pushes_loose_things() {
    let wall: Boxes = vec![[[330.0, 10.0, 0.0], [340.0, 200.0, 200.0]]];
    let entities = [
        thing("prop_physics", "380 -70 0", &[("targetname", "crate")]),
        thing("item_battery", "380 -30 2", &[("targetname", "battery")]),
        thing("prop_physics", "380 70 0", &[("targetname", "hidden")]),
        thing("prop_physics", "700 0 0", &[("targetname", "far")]),
    ];
    let mut play = armed("weapon_smg1", wall, &entities, &[("smg1_grenade", 1)]);
    let place = |play: &Play, name| {
        play.game
            .whereabouts(play.game.find(name)[0])
            .unwrap()
            .bounds[0]
    };
    let names = ["crate", "battery", "hidden", "far"];
    let before = names.map(|name| place(&play, name));
    let aim = look(7.0, 0.0, 0.0);
    hold(&mut play, aim, SECOND, 0.02);
    hold(&mut play, aim, NONE, 2.0);
    let ways = [0, 1, 2, 3].map(|n| place(&play, names[n]) - before[n]);
    assert!(ways[0].x > 20.0 && ways[0].y < -5.0, "{ways:?}");
    assert!(ways[1].x > 20.0, "{ways:?}");
    assert!(ways[2].length() < 0.5 && ways[3].length() < 0.5, "{ways:?}");
}

/// It gets nine units farther in each step, wherever it begins, and the wall is as thin as a sheet.
#[test]
fn a_grenade_does_not_get_through_a_thin_wall() {
    for n in 0..9 {
        let wall: Boxes = vec![[[300.0, -200.0, 0.0], [301.0, 200.0, 300.0]]];
        let mut play = armed("weapon_frag", wall, &[], &[("grenade", 1)]);
        play.run(common::walk(180.0), 0.005 * f64::from(n));
        hold(&mut play, IDLE, FIRST, 0.4);
        let log = hold(&mut play, IDLE, NONE, 4.0);
        let (_, place) = explosions(&log)[0];
        assert!(place.x < 300.0, "{place}");
    }
}

/// Thrown again and again in a small room: nothing leaves it, and nothing goes on for ever.
#[test]
fn grenades_stay_in_the_room() {
    // Thin ones: a grenade gets farther than that in one step.
    let walls: Boxes = vec![
        [[-186.0, -186.0, 0.0], [-184.0, 186.0, 186.0]],
        [[184.0, -186.0, 0.0], [186.0, 186.0, 186.0]],
        [[-186.0, -186.0, 0.0], [186.0, -184.0, 186.0]],
        [[-186.0, 184.0, 0.0], [186.0, 186.0, 186.0]],
        [[-186.0, -186.0, 184.0], [186.0, 186.0, 186.0]],
        [[60.0, 60.0, 0.0], [100.0, 100.0, 40.0]],
    ];
    let mut play = armed("weapon_frag", walls, &[], &[("grenade", 5)]);
    for n in 0..12 {
        play.game.kit.ammo.insert("grenade".to_owned(), 5);
        let aim = look(-60.0 + 11.0 * n as f32, 47.0 * n as f32, 0.0);
        hold(&mut play, aim, FIRST, 0.4);
        for _ in 0..120 {
            play.game.kit.health = 100.0;
            hold(&mut play, aim, NONE, 0.01);
            for id in play.game.find("headwater_grenade") {
                let [min, max] = play.game.whereabouts(id).unwrap().bounds;
                let place = min.midpoint(max);
                let is_in =
                    place.truncate().abs().max_element() < 184.0 && (0.0..184.0).contains(&place.z);
                assert!(is_in, "{place}");
            }
        }
    }
    for _ in 0..40 {
        play.game.kit.health = 100.0;
        hold(&mut play, IDLE, NONE, 0.1);
    }
    assert!(play.game.find("headwater_grenade").is_empty());
}

/// A grenade that is taken goes into the pocket, up to five.
#[test]
fn a_grenade_can_be_taken() {
    let lies = |place| thing("weapon_frag", place, &[]);
    let things = [lies("10 0 10"), lies("-10 0 10"), lies("0 10 10")];
    let mut play = play([0.0; 3], Vec::new(), &[], &things);
    play.game.kit.ammo.insert("grenade".to_owned(), 3);
    play.wait(0.5);
    assert_eq!(play.game.kit.ammo("grenade"), 5);
    assert_eq!(play.game.find("weapon_frag").len(), 1);
}

/// A policeman sees the grenade and runs. Without one he stands where he is.
#[test]
fn policemen_run_from_grenades() {
    let own = [
        ("angles", "0 180 0"),
        ("additionalequipment", "weapon_pistol"),
        ("weapondrawn", "1"),
        ("relationship", "!player D_LI 1"),
    ];
    let cop = thing(POLICE, "300 0 1", &own);
    let mut play = armed("weapon_frag", Vec::new(), &[cop], &[("grenade", 1)]);
    let start = feet(&play, POLICE);
    hold(&mut play, IDLE, SECOND, 0.6);
    // Lobbed with 300 units in a second it comes down before him.
    let mut log = hold(&mut play, IDLE, NONE, 1.5);
    let away = feet(&play, POLICE).distance(start);
    assert!(away > 100.0, "{away}");
    assert_in_the_open(&mut play);
    log.extend(hold(&mut play, IDLE, NONE, 3.0));
    assert_eq!(explosions(&log).len(), 1);
}

/// Of the kinds for which the player has a weapon the one that is missing most appears, and what others have given
/// counts already.
#[test]
fn supplies_are_for_the_weapon_that_needs_them_most() {
    let found = |ammo: &[(&str, u32)], count: usize| {
        let keys = [
            ("DesiredAmmoSMG1", "1"),
            ("DesiredAmmoSMG1_Grenade", "1"),
            ("DesiredAmmoPistol", "1"),
        ];
        let things = vec![thing("item_dynamic_resupply", "200 0 20", &keys); count];
        let mut play = armed("weapon_smg1", Vec::new(), &things, ammo);
        play.wait(0.1);
        let own = [
            "item_ammo_pistol",
            "item_ammo_smg1",
            "item_ammo_smg1_grenade",
            "weapon_frag",
        ];
        own.map(|class| play.game.find(class).len())
    };
    let full = [("smg1", 225), ("smg1_grenade", 3)];
    assert_eq!(found(&full, 1), [0, 0, 0, 0]);
    assert_eq!(
        found(&[("smg1", 100), ("smg1_grenade", 2)], 1),
        [0, 1, 0, 0]
    );
    assert_eq!(
        found(&[("smg1", 100), ("smg1_grenade", 1)], 1),
        [0, 0, 1, 0]
    );
    assert_eq!(
        found(&[("smg1", 100), ("smg1_grenade", 1)], 3),
        [0, 2, 1, 0]
    );
}
