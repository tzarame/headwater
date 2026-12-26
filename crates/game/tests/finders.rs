//! Whom hidden eyes look for. `docs/behaviour/enemies.md`, 2.4.

mod common;
#[path = "common/fights.rs"]
mod fights;

use common::Play;
use fights::*;

const ZOMBIE: &str = "npc_zombie";

/// It is of this squad, and tells whom it names: only the player and things with a name hear that.
fn eyes(squad: &'static str) -> Pairs {
    let own = [
        ("targetname", "eyes"),
        ("squadname", squad),
        ("StartOn", "1"),
        ("OnFoundEnemy", "log,Found,,0,-1"),
        ("OnFoundEnemy", "!activator,Kill,,0,1"),
        ("OnFoundPlayer", "log,Player,,0,-1"),
    ];
    thing("npc_enemyfinder", "0 0 100", &own)
}

fn found(play: &Play) -> [usize; 2] {
    [play.count("log.found()"), play.count("log.player()")]
}

/// As on `d1_town_02`: another zombie is nearer than the player, and nobody of the squad hates that one.
#[test]
fn they_look_for_whom_their_squad_hates() {
    let mate = [("targetname", "mate"), ("squadname", "pack")];
    let things = [
        eyes("pack"),
        thing(ZOMBIE, "0 1500 1", &mate),
        thing(ZOMBIE, "300 0 1", &[("targetname", "other")]),
    ];
    let mut play = play([-1500.0, 0.0, 0.0], Vec::new(), &[], &things);
    play.wait(1.0);
    assert_eq!(found(&play), [1, 1]);
    assert!(!play.game.find("other").is_empty());
}

/// As on `d2_prison_06`, where they serve Alyx: they do not name the player.
#[test]
fn those_of_a_friend_do_not_look_for_the_player() {
    let gun = ("additionalequipment", "weapon_alyxgun");
    let mate = [("targetname", "mate"), ("squadname", "friends"), gun];
    let things = [
        eyes("friends"),
        thing("npc_alyx", "0 1500 1", &mate),
        thing(SOLDIER, "900 0 1", &[("targetname", "foe")]),
    ];
    let mut play = play([-300.0, 0.0, 0.0], Vec::new(), &[], &things);
    play.wait(1.0);
    assert_eq!(found(&play), [1, 0]);
    assert!(play.game.find("foe").is_empty(), "that one it named");
}

const GUN: (&str, &str) = ("additionalequipment", "weapon_smg1");

/// Nobody of their squad lives: they are silent. Without a squad they look only for the player.
#[test]
fn they_need_somebody_to_tell() {
    let alone = [
        eyes("gone"),
        thing(ZOMBIE, "300 0 1", &[("targetname", "other")]),
    ];
    let mut own = play([-1500.0, 0.0, 0.0], Vec::new(), &[], &alone);
    own.wait(1.0);
    assert_eq!(found(&own), [0, 0]);

    let free = [eyes(""), alone[1].clone()];
    let mut own = play([-1500.0, 0.0, 0.0], Vec::new(), &[], &free);
    own.wait(1.0);
    assert_eq!(found(&own), [1, 1]);
    assert!(!own.game.find("other").is_empty());
}

/// As on `d3_c17_05`: a friend of the player is nearer and is named, and the player counts as found all the same.
#[test]
fn the_player_is_found_beside_somebody_else() {
    let mate = [("targetname", "mate"), ("squadname", "cops"), GUN];
    let friend = [("targetname", "friend"), GUN];
    let things = [
        eyes("cops"),
        thing(SOLDIER, "0 1500 1", &mate),
        thing("npc_citizen", "300 0 1", &friend),
    ];
    let mut play = play([-1500.0, 0.0, 0.0], Vec::new(), &[], &things);
    play.wait(0.7);
    assert_eq!(found(&play), [1, 1]);
    assert!(play.game.find("friend").is_empty(), "that one it named");
}

/// `npc_*` is a class unless something has such a name (`docs/behaviour/map-logic.md`, 2.2). On `d3_c17_09` the eyes for
/// the snipers are told so.
#[test]
fn a_star_after_a_class_means_all_of_them() {
    let things = |name| {
        let tell = [
            ("targetname", "tell"),
            ("OnTrigger", "eyes,SetRelationship,npc_* D_HT 5,0,-1"),
        ];
        [
            eyes(""),
            thing(ZOMBIE, "300 0 1", &[("targetname", "other")]),
            thing("npc_bullseye", "0 600 100", &[("targetname", name)]),
            thing("logic_relay", "0 0 0", &tell),
        ]
    };
    for (name, is_other) in [("point", true), ("npc_point", false)] {
        // The player is out of its reach.
        let mut play = play([-1990.0, 1990.0, 0.0], Vec::new(), &[], &things(name));
        play.game.signal("tell", "Trigger");
        play.wait(1.0);
        assert_eq!(play.game.find("other").is_empty(), is_other, "{name}");
    }
}
