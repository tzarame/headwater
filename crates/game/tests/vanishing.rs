//! Whoever fights somebody remembers that one from one step to the next. The map, a blade or an explosion can
//! take the foe away at any time, and then nobody may ask any more where it is.

mod common;
#[path = "common/fights.rs"]
mod fights;

use headwater_game::{Id, harm};

use common::{IDLE, Play};
use fights::*;

const LION: &str = "npc_antlion";

type Keys = &'static [(&'static str, &'static str)];

/// Everybody who fights others than the player: class, place and keys.
const FIGHTERS: [(&str, &str, Keys); 24] = [
    (POLICE, "0 0 1", &[("additionalequipment", "weapon_pistol")]),
    // On a rope.
    (
        POLICE,
        "0 0 400",
        &[
            ("additionalequipment", "weapon_pistol"),
            ("waitingtorappel", "1"),
        ],
    ),
    // With the gun in the hand he shoots on his way down.
    (
        POLICE,
        "0 0 900",
        &[
            ("additionalequipment", "weapon_pistol"),
            ("weapondrawn", "1"),
            ("waitingtorappel", "1"),
        ],
    ),
    (
        SOLDIER,
        "0 0 900",
        &[
            ("additionalequipment", "weapon_smg1"),
            ("waitingtorappel", "1"),
        ],
    ),
    (
        POLICE,
        "0 0 1",
        &[("additionalequipment", "weapon_stunstick")],
    ),
    (SOLDIER, "0 0 1", &[("additionalequipment", "weapon_smg1")]),
    (
        SOLDIER,
        "0 0 1",
        &[("additionalequipment", "weapon_shotgun")],
    ),
    (ZOMBIE, "0 0 1", &[]),
    ("npc_fastzombie", "0 0 1", &[]),
    ("npc_poisonzombie", "0 0 1", &[]),
    ("npc_zombie_torso", "0 0 1", &[]),
    (CRAB, "0 0 1", &[]),
    ("npc_headcrab_fast", "0 0 1", &[]),
    ("npc_headcrab_black", "0 0 1", &[]),
    (MANHACK, "0 0 60", &[]),
    ("npc_sniper", "0 0 60", &[]),
    ("npc_strider", "0 0 500", &[]),
    ("npc_combinegunship", "0 0 500", &[]),
    ("npc_helicopter", "0 0 500", &[]),
    ("npc_antlionguard", "0 0 1", &[]),
    ("npc_rollermine", "0 0 20", &[]),
    ("npc_cscanner", "0 0 100", &[]),
    (
        "npc_monk",
        "0 0 1",
        &[("additionalequipment", "weapon_annabelle")],
    ),
    (
        "npc_citizen",
        "0 0 1",
        &[("additionalequipment", "weapon_smg1")],
    ),
];

#[derive(Clone, Copy, Debug)]
enum Way {
    Signal,
    Explosion,
    /// A ball of the AR2. What a blade cuts in two goes the same way.
    Ball,
}

/// The fighter and an antlion that hate each other, once the fighter sees it.
fn fight(class: &'static str, place: &'static str, keys: Keys) -> Option<(Play, Id)> {
    let hates = |subject, target| {
        let own = [
            ("subject", subject),
            ("target", target),
            ("disposition", "1"),
            ("StartActive", "1"),
            ("rank", "99"),
        ];
        thing("ai_relationship", "0 0 0", &own)
    };
    let things = [
        thing(class, place, &[keys, &[("targetname", "fighter")]].concat()),
        thing(
            LION,
            "400 0 1",
            &[("targetname", "lion"), ("health", "9999")],
        ),
        hates("fighter", "lion"),
        hates("lion", "fighter"),
    ];
    let mut play = play([-1900.0, 0.0, 0.0], Vec::new(), &[], &things);
    play.wait(0.05);
    let id = *play.game.find("fighter").first()?;
    play.game.signal("fighter", "BeginRappel");
    for step in 0..300 {
        play.wait(0.01);
        let lion = *play.game.find("lion").first()?;
        // A rollermine does not tell whom it hunts, but by then it rolls.
        let hunts = class == "npc_rollermine" && step == 100;
        if hunts || play.game.foe_of(id) == Some(lion) {
            return Some((play, lion));
        }
    }
    None
}

#[test]
fn a_foe_can_vanish_at_any_time() {
    let mut calm = Vec::new();
    for (class, place, keys) in FIGHTERS {
        // In the step in which they look and between two looks, and after they have come nearer.
        for later in [0, 1, 4, 7, 40, 153] {
            for way in [Way::Signal, Way::Explosion, Way::Ball] {
                let Some((mut play, lion)) = fight(class, place, keys) else {
                    calm.push(class);
                    continue;
                };
                play.wait(f64::from(later) * 0.01);
                // Some have eaten it by then.
                if play.game.find("lion").is_empty() {
                    continue;
                }
                println!("{class} {keys:?}, {later} steps later, {way:?}");
                match way {
                    Way::Signal => play.game.signal("lion", "Kill"),
                    Way::Explosion => _ = hit(&mut play, lion, 1e6, harm::BLAST),
                    Way::Ball => _ = hit(&mut play, lion, 1e6, harm::DISSOLVE),
                }
                watch(&mut play, IDLE, 1.5);
                assert!(play.game.find("lion").is_empty());
            }
        }
    }
    calm.dedup();
    assert_eq!(calm, [""; 0], "they fight nobody but the player");
}
