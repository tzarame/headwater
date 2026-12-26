//! Guns on a stand. `docs/behaviour/helicopter.md`, section 7.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::DVec3;
use headwater_game::{Event, harm};

use common::{Boxes, IDLE, Play, look, walk};
use fights::*;

const OWN_GUN: &str = "Weapon_Pistol.NPC_Single";
const GOT: (&str, &str) = ("OnGotController", "log,A,,0,-1");
const LOST: (&str, &str) = ("OnLostController", "log,B,,0,-1");
const GOT_PLAYER: (&str, &str) = ("OnGotPlayerController", "log,C,,0,-1");
const LOST_PLAYER: (&str, &str) = ("OnLostPlayerController", "log,D,,0,-1");
const FIRES: (&str, &str) = ("OnFire", "log,Fire,,0,-1");

/// It points along x. Of two keys with the same name the first one counts. Whoever uses it stands behind it, at -40.
fn stand(
    class: &'static str,
    flags: &'static str,
    more: &[(&'static str, &'static str)],
) -> Vec<Pairs> {
    let own = [
        ("targetname", "gun"),
        ("model", "*1"),
        ("spawnflags", flags),
        ("yawrate", "200"),
        ("pitchrate", "120"),
        ("yawrange", "60"),
        ("pitchrange", "60"),
        ("maxRange", "2500"),
        ("persistence", "2"),
        ("barrel", "31"),
        ("bullet_damage", "26"),
        ("bullet_damage_vs_player", "5"),
        ("firerate", "15"),
        ("firespread", "1"),
        ("npc_man_point", "here"),
        ("control_volume", "volume"),
        GOT,
        LOST,
        GOT_PLAYER,
        LOST_PLAYER,
        FIRES,
    ];
    let volume = [
        ("targetname", "volume"),
        ("model", "*2"),
        ("spawnflags", "1"),
    ];
    vec![
        thing(class, "0 0 45", &[more, &own[..]].concat()),
        thing("trigger_multiple", "0 0 0", &volume),
        thing("info_target", "-40 0 0", &[("targetname", "here")]),
    ]
}

fn models() -> [Boxes; 2] {
    [
        vec![[[-6.0, -6.0, -6.0], [6.0, 6.0, 0.0]]],
        vec![[[-80.0, -40.0, 0.0], [-10.0, 40.0, 80.0]]],
    ]
}

fn start(player: [f64; 3], things: &[Pairs]) -> Play {
    play(player, Vec::new(), &models(), things)
}

fn policeman(place: &'static str, name: &'static str) -> Pairs {
    let own = [
        ("targetname", name),
        ("additionalequipment", "weapon_pistol"),
        ("weapondrawn", "1"),
    ];
    thing(POLICE, place, &own)
}

fn counts(play: &Play) -> [usize; 5] {
    ["a", "b", "c", "d", "fire"].map(|own| play.count(&format!("log.{own}()")))
}

/// "Ближайший свой", "очереди 1,5 с по 8 пуль в секунду, пауза 1 с", and what a bullet takes from the player.
#[test]
fn a_policeman_shoots_with_it() {
    let mut things = stand("func_tank", "1312", &[]);
    things.push(policeman("-150 60 1", "near"));
    things.push(policeman("-300 -60 1", "far"));
    let mut play = start([700.0, 0.0, 0.0], &things);
    let log = endure(&mut play, 4.0);
    let near = play.game.find("near")[0];
    let place = play.game.whereabouts(near).unwrap().bounds;
    let middle = place[0].midpoint(place[1]);
    assert!(
        middle
            .truncate()
            .distance(DVec3::new(-40.0, 0.0, 0.0).truncate())
            < 30.0,
        "{middle}"
    );
    assert_eq!(counts(&play)[..4], [1, 0, 0, 0]);
    assert_eq!(
        sounds(&log, "Weapon_functank.Single").len(),
        counts(&play)[4]
    );
    let from_gun: Vec<_> = blows(&log).into_iter().filter(|own| own.1 == 5.0).collect();
    assert!(!from_gun.is_empty());
    endure(&mut play, 6.0);
    let shots = play.heard("log.fire()");
    let pauses: Vec<_> = shots.windows(2).map(|own| own[1] - own[0]).collect();
    let is_fine = |own: &f64| (0.119..0.131).contains(own) || (1.0..1.2).contains(own);
    assert!(pauses.iter().all(is_fine), "{pauses:?}");
    assert!((30..45).contains(&shots.len()), "{}", shots.len());
}

/// "Убит или сошёл: турель свободна", and it looks for the next one until the map stops that.
#[test]
fn others_take_his_place() {
    let ends = |orders: &[&str]| {
        let mut things = stand("func_tank", "1312", &[]);
        things.push(policeman("-150 60 1", "near"));
        things.push(policeman("-300 -60 1", "far"));
        let mut play = start([190.0, 0.0, 0.0], &things);
        endure(&mut play, 4.0);
        for order in orders {
            play.game.signal("gun", order);
        }
        let near = play.game.find("near")[0];
        assert!(hit(&mut play, near, 1e3, harm::BULLET));
        endure(&mut play, 5.0);
        let [got, lost, ..] = counts(&play);
        (got, lost)
    };
    assert_eq!(ends(&[]), (2, 1));
    assert_eq!(ends(&["StopFindingNPCs"]), (1, 1));
}

/// As on d1_canals_01a: once the player is behind the gun, he is not called back to it.
#[test]
fn nobody_goes_to_a_gun_that_points_away_from_his_foe() {
    let mut things = stand("func_tank", "1312", &[]);
    let mut own = policeman("-150 60 1", "near");
    own.push(("angles", "0 180 0"));
    things.push(own);
    let mut play = start([-500.0, 0.0, 0.0], &things);
    let log = endure(&mut play, 6.0);
    assert_eq!(counts(&play)[0], 0);
    assert!(!sounds(&log, OWN_GUN).is_empty());
}

/// "Бросает турель и берёт своё оружие."
#[test]
fn he_goes_away_from_it() {
    let mut things = stand("func_tank", "1056", &[]);
    things.push(policeman("-150 60 1", "near"));
    let mut play = start([400.0, 0.0, 0.0], &things);
    endure(&mut play, 3.0);
    assert_eq!(counts(&play)[0], 0, "nobody has told it to look");
    play.game.signal("gun", "FindNPCToManTank");
    let log = endure(&mut play, 4.0);
    assert_eq!(counts(&play)[..2], [1, 0]);
    assert!(counts(&play)[4] > 0);
    assert!(sounds(&log, OWN_GUN).iter().all(|time| *time < 5.0));
    play.game.signal("gun", "StopFindingNPCs");
    play.game.signal("gun", "ForceNPCOff");
    let log = endure(&mut play, 5.0);
    assert_eq!(counts(&play)[..2], [1, 1]);
    assert!(!sounds(&log, OWN_GUN).is_empty());
}

/// "Клавиша действия берёт и отпускает, темп из ключа, ходить нельзя", with both signals of each kind.
#[test]
fn the_player_shoots_with_it() {
    let mut things = stand("func_tank", "1056", &[]);
    things.push(thing("npc_zombie", "500 0 1", &[("targetname", "victim")]));
    let mut play = start([-40.0, 0.0, 0.0], &things);
    play.press(0.0, 90.0);
    play.wait(1.3);
    assert_eq!(counts(&play), [1, 0, 1, 0, 0]);
    assert!(play.game.in_hands(1.0).is_none());
    let feet = play.player.feet();
    play.run(walk(0.0), 1.0);
    assert!(play.player.feet().distance(feet) < 0.1);
    // Towards the side as far as it goes, and then at the zombie.
    let shoot = |play: &mut Play, yaw: f32, seconds: f64| {
        for _ in 0..(seconds * 100.0) as usize {
            play.game.kit.health = 100.0;
            play.game.wants.attack = true;
            play.step(look(0.0, yaw, 0.0), false);
        }
    };
    shoot(&mut play, 0.0, 2.0);
    let shots = counts(&play)[4];
    assert!((29..=31).contains(&shots), "{shots}");
    assert!(play.game.find("victim").is_empty() || play.game.enemies().next().is_none());
    play.press(0.0, 0.0);
    assert_eq!(counts(&play)[..4], [1, 1, 1, 1]);
    play.run(walk(180.0), 0.5);
    assert!(play.player.feet().distance(feet) > 20.0);
}

/// "Отошёл дальше объёма или ранен сильнее 25: отпустить." Nor does anybody else take it from the player.
#[test]
fn a_hard_blow_throws_the_player_off() {
    let things = stand("func_tank", "1056", &[]);
    let mut play = start([-40.0, 0.0, 0.0], &things);
    play.press(0.0, 0.0);
    play.wait(0.1);
    hit(&mut play, 0, 25.0, harm::BULLET);
    play.wait(0.1);
    assert_eq!(counts(&play)[1], 0);
    hit(&mut play, 0, 26.0, harm::BULLET);
    play.wait(0.1);
    assert_eq!(counts(&play)[..4], [1, 1, 1, 1]);
    // And from outside of the volume nobody takes it.
    let mut play = start([-140.0, 0.0, 0.0], &things);
    play.press(0.0, 0.0);
    play.wait(0.1);
    assert_eq!(counts(&play), [0; 5]);
}

/// "Пуля турели снимает вертолёту 8", 66 of them in a second, and its sound goes on until the key is up.
#[test]
fn the_gun_of_a_boat_hurts_a_helicopter() {
    let keys = [
        ("firerate", "66"),
        ("bullet_damage", "250"),
        ("pitchrange", "30"),
    ];
    let mut things = stand("func_tankairboatgun", "32800", &keys);
    let peace = ("relationship", "!player D_NU 1");
    let tells = ("OnHealthChanged", "health,SetValueCompare,,0,-1");
    things.push(thing(
        "npc_helicopter",
        "900 0 140",
        &[peace, tells, ("angles", "0 90 0")],
    ));
    for (value, tells) in [("90", "log,Less90,x,0,1"), ("80", "log,Less80,x,0,1")] {
        let own = [
            ("targetname", "health"),
            ("CompareValue", value),
            ("OnLessThan", tells),
        ];
        things.push(thing("logic_compare", "0 0 0", &own));
    }
    let mut play = start([-40.0, 0.0, 0.0], &things);
    play.press(0.0, 0.0);
    play.wait(1.3);
    let mut log = Vec::new();
    for _ in 0..100 {
        play.game.wants.attack = true;
        play.step(look(0.0, 0.0, 0.0), false);
        log.extend(play.game.events().to_vec());
    }
    let shots = counts(&play)[4];
    assert!((65..=67).contains(&shots), "{shots}");
    // Nearly 66 times 8 of 3000 are gone.
    let less = ["log.less90(x)", "log.less80(x)"].map(|own| play.count(own));
    assert_eq!(less, [1, 0]);
    let hums = log
        .iter()
        .filter(|(_, own)| matches!(own, Event::Hums(own) if own.contains("Airboat")));
    assert_eq!(hums.count(), 1);
    play.step(IDLE, false);
    let is_over = |own: &Event| matches!(own, Event::Hushes);
    assert!(play.game.events().iter().any(|(_, own)| is_over(own)));
}

/// A pair of eyes at the gun tells it whom to shoot at. "Ещё `persistence` туда, где она была", and not from far away.
#[test]
fn one_with_eyes_shoots_by_itself() {
    let eyes = [
        ("starton", "1"),
        ("fieldofview", "0.2"),
        ("maxsearchdist", "3000"),
        ("spawnflags", "65540"),
        ("OnFoundEnemy", "gun,SetTargetEntity,,0,-1"),
        ("OnLostEnemy", "gun,ClearTargetEntity,,0,-1"),
    ];
    let wall = vec![[[300.0, -900.0, 0.0], [310.0, -200.0, 300.0]]];
    let shots = |feet: [f64; 3], flags: &'static str, signal: Option<&str>| {
        let mut things = stand("func_tank", flags, &[]);
        things.push(thing("npc_enemyfinder", "0 0 60", &eyes));
        let mut play = play(feet, wall.clone(), &models(), &things);
        endure(&mut play, 0.1);
        if let Some(input) = signal {
            play.game.signal("gun", input);
        }
        let log = endure(&mut play, 4.0);
        let hits = blows(&log).into_iter().filter(|own| own.1 == 5.0).count();
        assert_eq!(counts(&play)[..4], [0; 4]);
        (counts(&play)[4], hits)
    };
    let (fired, hits) = shots([700.0, 0.0, 0.0], "1", None);
    // From 0.4 s on, 12 in 2.5 s.
    assert!((14..=26).contains(&fired) && hits > 4, "{fired} {hits}");
    // The gun does not work, the gun is off, there is a wall, behind it, too far away.
    assert_eq!(shots([700.0, 0.0, 0.0], "0", None), (0, 0));
    assert_eq!(shots([700.0, 0.0, 0.0], "1", Some("Deactivate")), (0, 0));
    assert_eq!(shots([700.0, -800.0, 0.0], "1", None), (0, 0));
    assert_eq!(shots([-700.0, 0.0, 0.0], "1", None), (0, 0));
    assert_eq!(shots([1900.0, 1900.0, 0.0], "1", None), (0, 0));
}
