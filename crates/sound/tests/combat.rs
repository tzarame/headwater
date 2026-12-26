//! Shots, blows, what breaks and chargers. `docs/behaviour/weapons.md`, 2.3, 3 and 5.1.

mod common;

use std::collections::HashMap;
use std::rc::Rc;

use headwater_game::{Blow, PLAYER, Wants, harm};
use headwater_movement::PLACEHOLDERS;
use headwater_test_game::arms::{SURFACES, arm};
use headwater_test_game::{map, temporary};
use headwater_world::arms::Arsenal;
use headwater_world::toughness::Toughness;

use common::{IDLE, Play, assert_near, entity, look};

const SOUNDS: &str = r#"
"Test.Swing" { "wave" "once.wav" }
"Test.Wall" { "wave" "once.wav" }
"Test.Shot" { "wave" "once.wav" "soundlevel" "SNDLVL_NORM" }
"Any.Hit" { "wave" "loop.wav" "soundlevel" "SNDLVL_70dB" }
"Wood.Hit" { "wave" "once.wav" }
"Wood.Break" { "wave" "once.wav" }
"Breakable.MatWood" { "wave" "once.wav" }
"Breakable.Crate" { "wave" "once.wav" }
"WallHealth.Start" { "wave" "step.wav" }
"WallHealth.LoopingContinueCharge" { "wave" "loop.wav" "soundlevel" "SNDLVL_NONE" }
"NPC_Manhack.EngineSound1" { "channel" "CHAN_ITEM" "wave" "loop.wav" "soundlevel" "SNDLVL_70dB" }
"NPC_Manhack.BladeSound" { "channel" "CHAN_BODY" "wave" "loop.wav" "soundlevel" "SNDLVL_70dB" }
"NPC_Manhack.Die" { "channel" "CHAN_VOICE" "wave" "once.wav" "soundlevel" "SNDLVL_70dB" }
"#;

/// The test map with these entities, the weapons of the test game, and a player who has them.
fn armed(entities: &str, feet: [f64; 3], tough: HashMap<usize, Toughness>) -> Play {
    let mut file = map();
    file.lumps[0].pop();
    file.lumps[0].extend(entities.bytes().chain([0]));
    // The scripts are those that `arm` writes.
    let dir = temporary();
    arm(dir.path());
    let game = dir.path().join(headwater_test_game::GAME);
    let read = |name: &str| std::fs::read(game.join(name)).unwrap();
    let names = [
        "scripts/weapon_manifest.txt",
        "scripts/weapon_crowbar.txt",
        "scripts/weapon_pistol.txt",
        "cfg/skill.cfg",
    ];
    let mut extra: Vec<_> = names.map(|name| (name, read(name))).into();
    let sounds = common::SCRIPT.to_owned() + SOUNDS;
    extra.push(("scripts/sounds.txt", sounds.into_bytes()));
    extra.push(("scripts/surfaces.txt", SURFACES.as_bytes().to_vec()));
    let mut play = Play::of_map(&file, feet, PLACEHOLDERS, &extra);
    let weapons = &play.game.arms.weapons;
    assert_eq!(weapons.len(), 2);
    let arsenal = Arsenal {
        weapons: weapons.iter().map(copy).collect(),
        toughness: tough,
        ..Arsenal::default()
    };
    play.game.arms = Rc::new(arsenal);
    let kit = &mut play.game.kit;
    kit.weapons = [
        ("weapon_crowbar".to_owned(), 0),
        ("weapon_pistol".to_owned(), 18),
    ]
    .into();
    play
}

fn copy(weapon: &headwater_world::arms::Weapon) -> headwater_world::arms::Weapon {
    let mut copy = headwater_world::arms::Weapon::default();
    copy.class.clone_from(&weapon.class);
    copy.script = weapon.script.clone();
    copy
}

fn hold(play: &mut Play, class: &str) {
    play.game.kit.in_hands = Some(class.to_owned());
    play.wait(1.0);
    play.started.clear();
}

fn hit(play: &mut Play, yaw: f32) {
    play.game.wants = Wants {
        attack: true,
        ..Wants::default()
    };
    play.step(look(yaw), false);
}

/// The west wall of the test map is `lantern/wall`, of concrete, at x = 0.
#[test]
fn a_shot_is_heard_at_the_player_and_its_hit_where_that_is() {
    let mut play = armed("", [300.0, 300.0, 0.0], HashMap::new());
    hold(&mut play, "weapon_pistol");
    hit(&mut play, 180.0);
    assert_eq!(play.names(), ["test.shot", "any.hit"]);
    // The shot takes half a second, the other sound goes on and on.
    play.run(look(180.0), 0.7);
    let far = play.loudness()[0];
    play.go([100.0, 300.0, 0.0]).run(look(180.0), 0.1);
    let near = play.loudness()[0];
    assert_near(far / near, 140.0 / 300.0, 0.03);
}

/// The crate is of wood and has its own sounds for a blow and for its end.
#[test]
fn a_crate_sounds_like_wood_and_says_when_it_breaks() {
    let prop = entity(&[
        ("classname", "prop_physics"),
        ("model", headwater_test_game::CRATE),
        ("origin", "340 300 40"),
        // It would fall out of the way of the blows.
        ("spawnflags", "8"),
    ]);
    let number = {
        let file = headwater_formats::bsp::Map::read(&map().encode()).unwrap();
        file.entities.len()
    };
    let wood = Toughness {
        health: 15.0,
        ..Toughness::default()
    };
    let mut play = armed(&prop, [300.0, 300.0, 0.0], [(number, wood)].into());
    hold(&mut play, "weapon_crowbar");
    hit(&mut play, 0.0);
    play.wait(0.6);
    assert_eq!(play.names(), ["test.swing", "test.wall", "wood.hit"]);
    play.started.clear();
    hit(&mut play, 0.0);
    assert_eq!(
        play.names(),
        ["test.swing", "test.wall", "wood.hit", "wood.break"]
    );
    play.wait(0.7);
    play.started.clear();
    // Nothing is there any more.
    hit(&mut play, 0.0);
    assert_eq!(play.names(), ["test.swing"]);
}

/// Brushes that break have sounds by their `material`, whatever is painted on them.
#[test]
fn a_board_sounds_by_its_material() {
    let board = entity(&[
        ("classname", "func_breakable"),
        ("targetname", "board"),
        ("model", "*1"),
        ("material", "1"),
    ]);
    let number = {
        let file = headwater_formats::bsp::Map::read(&map().encode()).unwrap();
        file.entities.len()
    };
    let wood = Toughness {
        health: 15.0,
        ..Toughness::default()
    };
    let mut play = armed(&board, [300.0, 300.0, 0.0], [(number, wood)].into());
    play.wait(0.1);
    play.started.clear();
    let id = play.game.find("board")[0];
    let mut hurt = |kind| {
        let blow = Blow {
            amount: 10.0,
            kind,
            from: None,
            at: None,
            by: PLAYER,
        };
        play.game.hurt(id, blow);
        // The step forgets what it was told before it, so ask as the step does.
        play.sounds.tick(&play.game, &play.player, 0.0);
        let names = play.sounds.started().iter();
        names.map(|name| name.to_string()).collect::<Vec<_>>()
    };
    assert_eq!(hurt(harm::CLUB), ["breakable.matwood"]);
    assert_eq!(hurt(harm::CLUB).last().unwrap(), "breakable.crate");
}

#[test]
fn a_charger_hums_as_long_as_it_gives() {
    let charger = entity(&[
        ("classname", "item_healthcharger"),
        ("model", headwater_test_game::CRATE),
        ("origin", "340 300 40"),
    ]);
    let mut play = armed(&charger, [300.0, 300.0, 0.0], HashMap::new());
    play.wait(0.5);
    play.game.kit.health = 50.0;
    play.started.clear();
    for _ in 0..100 {
        play.step(IDLE, true);
    }
    assert_eq!(
        play.names(),
        ["wallhealth.start", "wallhealth.loopingcontinuecharge"]
    );
    assert!(play.loudness()[0] > 0.1);
    play.wait(0.2);
    assert_eq!(play.loudness(), [0.0; 2]);
}

/// It hums from where it flies until it dies, and that is heard from there too.
#[test]
fn a_manhack_is_heard_where_it_is_until_it_dies() {
    let hums = ["npc_manhack.enginesound1", "npc_manhack.bladesound"];
    // Folded, it is silent. It looks away from the player.
    let own = |flags| {
        let keys = [
            ("classname", "npc_manhack"),
            ("targetname", "one"),
            ("origin", "200 300 90"),
            ("angles", "0 180 0"),
            ("spawnflags", flags),
        ];
        let end = [
            ("classname", "logic_auto"),
            ("OnMapSpawn", "one,SetHealth,0,1,-1"),
        ];
        let entities = entity(&keys) + &entity(&end);
        armed(&entities, [500.0, 300.0, 0.0], HashMap::new())
    };
    assert_eq!(own("65536").wait(0.3).names(), [""; 0]);
    let mut play = own("0");
    play.wait(0.9);
    assert_eq!(play.names(), hums);
    assert_eq!(play.sounds.count(), 2);
    // A save does not silence it.
    let mut play = play.save_and_load();
    play.wait(0.05);
    assert_eq!(play.names(), [hums[1], hums[0]]);
    assert_eq!(play.sounds.count(), 2);
    play.started.clear();
    play.wait(0.2);
    assert_eq!(play.names(), ["npc_manhack.die"]);
    play.wait(3.0);
    assert_eq!(play.sounds.count(), 0);
}
