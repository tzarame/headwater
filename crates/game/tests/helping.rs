//! What citizens with a gun do for the player. `docs/behaviour/enemies.md`, 15.1, 15.2 and 15.4.

mod common;
#[path = "common/fights.rs"]
mod fights;

use headwater_world::timing::Pace;

use common::{IDLE, Play, assert_near, walk};
use fights::*;

const CITIZEN: &str = "npc_citizen";

fn citizen(place: &'static str, more: &[(&'static str, &'static str)]) -> Pairs {
    let own = [
        ("targetname", "friend"),
        ("additionalequipment", "weapon_smg1"),
    ];
    thing(CITIZEN, place, &[&own[..], more].concat())
}

fn start(health: f64, things: &[Pairs]) -> Play {
    let mut play = play([0.0; 3], Vec::new(), &[], things);
    let id = play.game.find("friend")[0];
    let number = play.game.whereabouts(id).unwrap().entity;
    let run = Pace {
        seconds: 0.6,
        loops: true,
        speed: 200.0,
        ..Pace::default()
    };
    let walks = Pace {
        speed: 80.0,
        ..run.clone()
    };
    let heal = Pace {
        seconds: 1.7,
        events: vec![(1.0 / 1.7, "ae_citizen_heal".to_owned())],
        ..Pace::default()
    };
    let own = [("run_holding_all", run), ("walk", walks), ("heal", heal)];
    let own = own.map(|(name, pace)| (name.to_owned(), pace)).into();
    play.game.timing.movements.insert(number, own);
    play.game.kit.health = health;
    play
}

/// When the player has got better, in seconds after the start.
fn cures(play: &mut Play, seconds: f64) -> Vec<(f64, f64)> {
    let mut cures = Vec::new();
    let mut health = play.game.kit.health;
    for _ in 0..(seconds * 100.0) as usize {
        play.step(IDLE, false);
        if play.game.kit.health > health {
            cures.push((play.game.time(1.0), play.game.kit.health - health));
            // So he is needed again.
            play.game.kit.health = 30.0;
        }
        health = play.game.kit.health;
    }
    cures
}

/// "Игрок ниже 75, ближе 200, виден, врагов ближе 300 нет: +25, не чаще раза в 20 с".
#[test]
fn a_medic_comes_and_heals() {
    let medic = [("spawnflags", "131072")];
    let mut play = start(30.0, &[citizen("150 0 1", &medic)]);
    let all = cures(&mut play, 30.0);
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(all.iter().all(|own| own.1 == 25.0));
    assert!((1.0..4.0).contains(&all[0].0), "{all:?}");
    assert_near(all[1].0 - all[0].0, 21.0, 0.7);

    let none = |health: f64, things: &[Pairs]| {
        assert_eq!(cures(&mut start(health, things), 5.0), [], "{health}");
    };
    none(80.0, &[citizen("150 0 1", &medic)]);
    none(30.0, &[citizen("400 0 1", &medic)]);
    none(30.0, &[citizen("150 0 1", &[])]);
    let mut play = start(30.0, &[citizen("150 0 1", &[])]);
    play.game.signal("friend", "SetMedicOn");
    assert_eq!(cures(&mut play, 5.0).len(), 1);
    play.game.signal("friend", "SetMedicOff");
    assert_eq!(cures(&mut play, 25.0), []);
}

/// "Ракеты раз в 8 с, если у игрока их ноль", other rounds as long as there is room for them.
#[test]
fn he_hands_out_rounds() {
    let given = |kind: &'static str, amount: &'static str, own: u32, seconds: f64| {
        let keys = [
            ("spawnflags", "524288"),
            ("ammosupply", kind),
            ("ammoamount", amount),
        ];
        let mut play = start(100.0, &[citizen("100 0 1", &keys)]);
        let kind = kind.to_ascii_lowercase();
        play.game.kit.ammo.insert(kind.clone(), own);
        play.wait(seconds);
        play.game.kit.ammo(&kind)
    };
    assert_eq!(given("RPG_Round", "1", 0, 6.0), 1);
    assert_eq!(given("RPG_Round", "1", 1, 6.0), 1);
    assert_eq!(given("SMG1", "45", 100, 6.0), 145);
    assert_eq!(given("SMG1", "45", 100, 30.0), 190);
    let keys = [("spawnflags", "524288"), ("ammosupply", "RPG_Round")];
    let mut play = start(100.0, &[citizen("100 0 1", &keys)]);
    let mut shot = 0;
    for _ in 0..3000 {
        play.step(IDLE, false);
        let own = play
            .game
            .kit
            .ammo
            .entry("rpg_round".to_owned())
            .or_default();
        shot += std::mem::take(own);
    }
    assert!((3..=4).contains(&shot), "{shot}");
}

/// "Игрок упёрся в своего, тот уступает дорогу по `talk.md`, 3.2".
#[test]
fn he_makes_way_for_the_player() {
    let mut play = start(100.0, &[citizen("60 0 1", &[])]);
    let id = play.game.find("friend")[0];
    play.run(walk(0.0), 1.5);
    let [min, max] = play.game.whereabouts(id).unwrap().bounds;
    let place = min.midpoint(max);
    assert!(play.player.feet().x > 100.0, "{}", play.player.feet());
    assert!(place.y.abs() > 25.0, "{place}");
}
