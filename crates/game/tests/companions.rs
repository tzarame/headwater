//! Barney, and citizens with other guns than an SMG1. `docs/behaviour/enemies.md`, 15.4 and 22.1.

mod common;
#[path = "common/fights.rs"]
mod fights;

use headwater_game::{Blow, harm};

use common::{Play, assert_near};
use fights::*;

const BARNEY: &str = "npc_barney";
const AR2: &str = "Weapon_AR2.NPC_Single";

fn start(class: &'static str, gun: &'static str, zombie: &'static str) -> Play {
    let friend = [
        ("targetname", "friend"),
        ("additionalequipment", gun),
        ("OnDeath", "log,Dead,,0,-1"),
    ];
    let things = [thing(class, "0 0 1", &friend), thing(ZOMBIE, zombie, &[])];
    play([-300.0, 0.0, 0.0], Vec::new(), &[], &things)
}

/// Each fights with what the map has given.
#[test]
fn they_shoot_with_their_guns() {
    for (class, gun, sound) in [
        ("npc_citizen", "weapon_ar2", AR2),
        ("npc_citizen", "weapon_shotgun", "Weapon_Shotgun.NPC_Single"),
        (BARNEY, "weapon_ar2", AR2),
    ] {
        let mut play = start(class, gun, "400 0 1");
        let log = watch(&mut play, common::IDLE, 12.0);
        let shots = sounds(&log, sound);
        assert!(shots.len() >= 3, "{class} {gun}: {}", shots.len());
        // A zombie has 60 here.
        let left = play.game.find(ZOMBIE).first().copied();
        let left = left.and_then(|id| play.game.health_left(id));
        assert!(
            left.is_none_or(|left| left < 45.0),
            "{class} {gun}: {left:?}"
        );
        assert_eq!(blows(&log), []);
    }
    // Without a gun he only stands there.
    let mut play = start("npc_citizen", "0", "400 0 1");
    watch(&mut play, common::IDLE, 2.0);
    assert!(play.game.enemies().any(|own| own.1 == ZOMBIE));
}

/// He has 35, and in a second no more than 5 of that are taken. He gets better when it is over.
#[test]
fn barney_lives_long_under_fire() {
    let mut play = start(BARNEY, "weapon_ar2", "0 1900 1");
    let id = play.game.find("friend")[0];
    let foe = play.game.find(ZOMBIE)[0];
    let blow = Blow {
        amount: 50.0,
        kind: harm::BULLET,
        from: None,
        at: None,
        by: foe,
    };
    let mut lasted = 0;
    while play.count("log.dead()") == 0 && lasted < 1000 {
        play.game.hurt(id, blow);
        play.wait(0.01);
        lasted += 1;
    }
    assert!((580..720).contains(&lasted), "{lasted}");

    let mut play = start(BARNEY, "weapon_ar2", "0 1900 1");
    let id = play.game.find("friend")[0];
    for _ in 0..400 {
        play.game.hurt(id, blow);
        play.wait(0.01);
    }
    let left = play.game.health_left(id).unwrap();
    assert!((10.0..20.0).contains(&left), "{left}");
    play.wait(12.0);
    assert_eq!(play.game.health_left(id), Some(35.0));
}

/// His rockets count half against a strider, and he sends none at whoever is too near.
#[test]
fn a_citizen_with_a_launcher_hurts_a_strider() {
    let own = [
        ("targetname", "friend"),
        ("additionalequipment", "weapon_rpg"),
    ];
    let strider = [("targetname", "strider"), ("OnDamaged", "log,Hurt,,0,-1")];
    let things = [
        thing("npc_citizen", "0 0 1", &own),
        thing("npc_strider", "900 0 512", &strider),
    ];
    let mut play = play([-300.0, 0.0, 0.0], Vec::new(), &[], &things);
    let id = play.game.find("strider")[0];
    let mut log = Vec::new();
    for _ in 0..60 {
        log.extend(watch(&mut play, common::IDLE, 0.1));
        if play.count("log.hurt()") > 0 {
            break;
        }
    }
    assert!(!sounds(&log, "Weapon_RPG.NPC_Single").is_empty());
    let left = play.game.health_left(id).unwrap();
    assert_near(left, 350.0 - 350.0 / 7.0 / 2.0, 12.0);

    let things = [
        thing("npc_citizen", "0 0 1", &own),
        thing(ZOMBIE, "150 0 1", &[("spawnflags", "16")]),
    ];
    let mut play = fights::play([-300.0, 0.0, 0.0], Vec::new(), &[], &things);
    let log = watch(&mut play, common::IDLE, 3.0);
    assert!(sounds(&log, "Weapon_RPG.NPC_Single").is_empty());
}
