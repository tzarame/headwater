//! What the level of the game changes and what not: `docs/behaviour/weapons.md`, 2.2.

mod common;
#[path = "common/fights.rs"]
mod fights;

use common::{IDLE, Play};
use fights::{ZOMBIE, only, play, thing, watch};
use headwater_game::{Blow, Difficulty, PLAYER, harm};

const LEVELS: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Usual, Difficulty::Hard];

fn blow(amount: f64, kind: u32, by: u32) -> Blow {
    Blow {
        amount,
        kind,
        from: None,
        at: None,
        by,
    }
}

/// With an enemy of 60 points that is far away.
fn with_enemy(difficulty: Difficulty) -> (Play, u32) {
    let mut play = play([0.0; 3], Vec::new(), &[], &[thing(ZOMBIE, "900 0 1", &[])]);
    play.game.difficulty = difficulty;
    play.wait(0.1);
    let zombie = only(&play, ZOMBIE);
    (play, zombie)
}

#[test]
fn the_player_takes_more_or_less_but_not_of_everything() {
    let left = |difficulty, kind| {
        let (mut play, zombie) = with_enemy(difficulty);
        play.game.kit.health = 100.0;
        play.game.hurt(PLAYER, blow(20.0, kind, zombie));
        100.0 - play.game.kit.health
    };
    assert_eq!(LEVELS.map(|own| left(own, harm::CLAWS)), [10.0, 20.0, 30.0]);
    assert_eq!(
        LEVELS.map(|own| left(own, harm::RADIATION)),
        [10.0, 20.0, 30.0]
    );
    for kind in [harm::FALL, harm::CRUSH, harm::DROWNING, harm::DEADLY] {
        assert_eq!(LEVELS.map(|own| left(own, kind)), [20.0; 3]);
    }
}

/// The suit takes its half of what is left after that.
#[test]
fn the_suit_comes_after_the_level() {
    let (mut play, zombie) = with_enemy(Difficulty::Hard);
    let kit = &mut play.game.kit;
    (kit.health, kit.armor, kit.has_suit) = (100.0, 100.0, true);
    play.game.hurt(PLAYER, blow(20.0, harm::CLAWS, zombie));
    assert_eq!((play.game.kit.health, play.game.kit.armor), (85.0, 85.0));
}

#[test]
fn enemies_stand_more_or_fewer_bullets_of_the_player() {
    let bullets = |difficulty, by| {
        let (mut play, zombie) = with_enemy(difficulty);
        // As many as those of 4 that a soldier with 50 points stands.
        (1..100).find(|_| play.game.hurt(zombie, blow(4.8, harm::BULLET, by)))
    };
    assert_eq!(
        LEVELS.map(|own| bullets(own, PLAYER)),
        [7, 13, 19].map(Some)
    );
    // Those of others count as they are.
    assert_eq!(LEVELS.map(|own| bullets(own, u32::MAX)), [Some(13); 3]);
    // A push with the gravity gun counts by itself.
    let left = |difficulty| {
        let (mut play, zombie) = with_enemy(difficulty);
        (1..100).find(|_| play.game.hurt(zombie, blow(10.0, harm::PULSE, PLAYER)))
    };
    assert_eq!(LEVELS.map(left), [Some(6); 3]);
}

#[test]
fn boxes_hold_more_or_fewer_rounds() {
    let found = |difficulty| {
        let classes = [
            "item_box_buckshot",
            "item_ammo_357",
            "item_ammo_ar2",
            "item_ammo_smg1_grenade",
        ];
        let things = classes.map(|class| thing(class, "20 0 10", &[]));
        let mut play = play([0.0; 3], Vec::new(), &[], &things);
        play.game.kit.ammo.clear();
        play.game.difficulty = difficulty;
        watch(&mut play, IDLE, 0.5);
        ["buckshot", "357", "ar2", "smg1_grenade"].map(|kind| play.game.kit.ammo(kind))
    };
    let expected = [[24, 7, 24, 1], [20, 6, 20, 1], [12, 3, 12, 1]];
    assert_eq!(LEVELS.map(found), expected);
}
