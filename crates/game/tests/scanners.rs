//! Scanners. Rules and numbers: `docs/behaviour/enemies.md`, section 8, and `helicopter.md`, 8.2.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::{DVec3, dvec3};
use headwater_formats::graph::Graph;
use headwater_game::{Event, PLAYER, harm};

use common::{Boxes, IDLE, Play, assert_near};
use fights::*;

const SCANNER: &str = "npc_cscanner";
type Keys<'a> = &'a [(&'static str, &'static str)];

const LOOKS: (&str, &str) = ("ShouldInspect", "1");
const FAR: [f64; 3] = [-3000.0, 0.0, 0.0];

fn scanner(origin: &'static str, more: Keys) -> Pairs {
    let own = [
        ("targetname", "eye"),
        ("OnPhotographPlayer", "log,Photo,,0,-1"),
    ];
    thing(SCANNER, origin, &[more, &own].concat())
}

fn corner(name: &'static str, origin: &'static str, next: &'static str) -> Pairs {
    let passed = match name {
        "a" => "log,PassA,,0,-1",
        "b" => "log,PassB,,0,-1",
        _ => "log,PassC,,0,-1",
    };
    let keys = [("targetname", name), ("target", next), ("OnPass", passed)];
    thing("path_corner", origin, &keys)
}

/// Sends the scanner to a goal as soon as the map begins.
fn order(kind: &'static str, goal: &'static str) -> [Pairs; 2] {
    let keys = [
        ("targetname", "order"),
        ("m_iszEntity", "eye"),
        ("schedule", kind),
        ("goalent", goal),
    ];
    let start = [("OnMapSpawn", "order,StartSchedule,,0,-1")];
    [
        thing("aiscripted_schedule", "0 0 0", &keys),
        thing("logic_auto", "0 0 0", &start),
    ]
}

/// From its middle to the eyes of the player: aside and above.
fn distance(play: &Play) -> [f64; 2] {
    let way = middle(play) - play.player.eyes();
    [way.truncate().length(), way.z]
}

fn middle(play: &Play) -> DVec3 {
    feet(play, SCANNER) + DVec3::Z * 8.0
}

fn flashes(log: &Log) -> usize {
    let is_it = |(_, _, event): &&(f64, u32, Event)| matches!(event, Event::Dazzled);
    log.iter().filter(is_it).count()
}

/// Scenario "Сканер": it comes near, stays a little above, takes a picture now and then and harms nobody.
#[test]
fn it_comes_to_the_player_and_takes_pictures() {
    let own = scanner("600 0 100", &[LOOKS]);
    let mut play = play([0.0; 3], Vec::new(), &[], &[own]);
    let log = watch(&mut play, IDLE, 60.0);
    assert!(sounds(&log, "NPC_CScanner.DiveBomb").is_empty() && blows(&log).is_empty());
    let photos = sounds(&log, "NPC_CScanner.TakePhoto");
    // 400 units with 250 in a second, and its eye opens.
    assert!((1.8..4.0).contains(&photos[0]), "{photos:?}");
    let pauses = photos.windows(2).map(|pair| pair[1] - pair[0]);
    let pauses: Vec<_> = pauses.collect();
    assert!(
        pauses.iter().all(|pause| (9.9..10.6).contains(pause)),
        "{pauses:?}"
    );
    assert_eq!(play.count("log.photo()"), photos.len());
    assert_eq!(flashes(&log), photos.len());
    let [aside, above] = distance(&play);
    assert!((90.0..210.0).contains(&aside), "{aside}");
    assert!((10.0..80.0).contains(&above), "{above}");
    // It looks at whom it flies to.
    assert_near((play.yaw(1).rem_euclid(360.0) - 180.0).abs(), 0.0, 5.0);
}

/// At whom it looks by itself, told by keys. If it may choose, it takes the nearest one.
#[test]
fn keys_tell_at_whom_it_looks() {
    const NEAR_PLAYER: &str = "150 0 60";
    const NEAR_CITIZEN: &str = "350 200 60";
    let photos = |origin: &'static str, keys: Keys| {
        let things = [
            scanner(origin, keys),
            thing("npc_citizen", "400 300 1", &[]),
        ];
        let mut play = play([0.0; 3], Vec::new(), &[], &things);
        let log = watch(&mut play, IDLE, 8.0);
        let all = sounds(&log, "NPC_CScanner.TakePhoto").len();
        (all > 0, play.count("log.photo()") > 0)
    };
    assert_eq!(photos(NEAR_PLAYER, &[LOOKS]), (true, true));
    assert_eq!(photos(NEAR_CITIZEN, &[LOOKS]), (true, false));
    let only = [LOOKS, ("OnlyInspectPlayers", "1")];
    assert_eq!(photos(NEAR_CITIZEN, &only), (true, true));
    let never = [LOOKS, ("NeverInspectPlayers", "1")];
    assert_eq!(photos(NEAR_PLAYER, &never), (true, false));
    assert_eq!(photos(NEAR_PLAYER, &[]), (false, false));
}

/// On a path it flies from corner to corner without a stop, tells each of them, and looks at nobody by
/// itself.
#[test]
fn it_flies_along_a_path() {
    let path = [
        corner("a", "1000 0 300", "b"),
        corner("b", "1000 1000 300", "c"),
        corner("c", "0 1000 300", ""),
    ];
    let begins = |keys: Keys, more: &[Pairs]| {
        let mut things = vec![scanner("0 0 300", keys)];
        things.extend(path.iter().chain(more).cloned());
        let mut play = play([500.0, 0.0, 0.0], Vec::new(), &[], &things);
        play.wait(16.0);
        let times = ["passa", "passb", "passc"].map(|name| play.heard(&format!("log.{name}()")));
        let times = times.map(|own| {
            assert_eq!(own.len(), 1);
            own[0]
        });
        assert_eq!(play.count("log.photo()"), 0);
        let place = middle(&play);
        (times, place, play)
    };
    let [order, start] = order("5", "a");
    // 1000 units with 300 in a second.
    let (times, place, _) = begins(&[LOOKS], &[order.clone(), start.clone()]);
    assert_near(times[0], 3.4, 0.3);
    assert_near(times[1] - times[0], 3.4, 0.3);
    assert_near(times[2] - times[1], 3.4, 0.3);
    assert!(place.distance(dvec3(0.0, 1000.0, 300.0)) < 150.0, "{place}");
    // The key alone is enough.
    let (own, ..) = begins(&[LOOKS, ("target", "a")], &[]);
    assert_near(own[2], times[2], 0.3);
    let faster = [("OnMapSpawn", "eye,InputSetFlightSpeed,500,0,-1")];
    let faster = thing("logic_auto", "0 0 0", &faster);
    let (fast, ..) = begins(&[LOOKS], &[order, start, faster]);
    assert!(fast[2] < times[2] * 0.75, "{fast:?}");
}

/// A signal calls it from its path to somebody, and then it goes on.
#[test]
fn it_looks_at_whom_a_signal_names() {
    let [order, start] = order("4", "a");
    let calls = [("OnMapSpawn", "eye,InspectTargetPhoto,!player,2,-1")];
    let things = [
        scanner("0 0 200", &[LOOKS]),
        corner("a", "2000 0 200", ""),
        order,
        start,
        thing("logic_auto", "0 0 0", &calls),
    ];
    let mut play = play([500.0, 300.0, 0.0], Vec::new(), &[], &things);
    play.wait(8.0);
    assert_eq!(play.count("log.photo()"), 1);
    assert_eq!(play.count("log.passa()"), 0);
    play.wait(12.0);
    assert_eq!(play.count("log.photo()"), 1);
    assert_eq!(play.count("log.passa()"), 1);
}

/// `SetFollowTarget` and `SetDistanceOverride`, as at the window on `d1_trainstation_04`.
#[test]
fn it_stays_with_whom_a_signal_names() {
    let signals = [
        ("OnMapSpawn", "eye,SetDistanceOverride,16,0,-1"),
        ("OnMapSpawn", "eye,SetFollowTarget,spot,0,-1"),
        ("OnMapSpawn", "eye,SetFollowTarget,!player,6,-1"),
    ];
    let things = [
        scanner("0 0 300", &[]),
        thing("info_target", "600 0 200", &[("targetname", "spot")]),
        thing("logic_auto", "0 0 0", &signals),
    ];
    let mut play = play([0.0, 900.0, 0.0], Vec::new(), &[], &things);
    play.wait(5.0);
    let far = middle(&play).distance(dvec3(600.0, 0.0, 200.0));
    assert!(far < 40.0, "{far}");
    play.wait(8.0);
    let [aside, _] = distance(&play);
    assert!(aside < 40.0, "{aside}");
}

/// Kinds 2 and 6 bring it to the player, who is out of its sight, over the nodes in the air.
#[test]
fn a_script_brings_it_to_the_player() {
    let wall: Boxes = vec![[[-1010.0, -2000.0, 0.0], [-990.0, 300.0, 2000.0]]];
    for kind in ["2", "6"] {
        let [order, start] = order(kind, "!player");
        let own = scanner("0 0 100", &[LOOKS]);
        let mut play = play([-2000.0, 0.0, 0.0], wall.clone(), &[], &[own, order, start]);
        let node = |x: f32, y: f32| Some([x, y, 100.0]);
        play.game.timing.air = Some(Graph {
            nodes: vec![node(-50.0, 0.0), node(-1000.0, 400.0), node(-1950.0, 100.0)],
            links: vec![[0, 1], [1, 2]],
        });
        play.wait(16.0);
        let [aside, _] = distance(&play);
        assert!(aside < 210.0, "kind {kind}: {aside}");
        assert!(play.count("log.photo()") > 0);
    }
}

/// With less than a third of its health it warns, dives at whoever has hurt it, and does not survive that.
#[test]
fn badly_hurt_it_dives() {
    let dive = |amount: f64, by_player: bool| {
        let own = scanner("300 0 100", &[("OnDeath", "log,Dead,,0,-1")]);
        let mut play = play([0.0; 3], Vec::new(), &[], &[own]);
        play.wait(0.5);
        let id = only(&play, SCANNER);
        let blow = headwater_game::Blow {
            amount,
            kind: harm::BULLET,
            from: Some(play.player.eyes()),
            at: None,
            by: if by_player { PLAYER } else { id },
        };
        play.game.hurt(id, blow);
        let is_siren =
            |event: &Event| matches!(event, Event::Plays(own) if own == "NPC_CScanner.DiveBomb");
        let siren = play
            .game
            .events()
            .iter()
            .filter(|(_, own)| is_siren(own))
            .count();
        let log = watch(&mut play, IDLE, 2.0);
        (siren, blows(&log), play.count("log.dead()"))
    };
    let (siren, blows, deaths) = dive(21.0, true);
    assert_eq!((siren, deaths), (1, 1));
    let [(time, amount)] = blows[..] else {
        panic!("not one blow: {blows:?}");
    };
    assert_eq!(amount, 25.0);
    // Half a second later 600 units a second.
    assert_near(time, 0.5 + 0.5 + 280.0 / 600.0, 0.1);
    assert_eq!(dive(15.0, true), (0, vec![], 0));
    assert_eq!(dive(31.0, true), (0, vec![], 1));
}

/// What it dives into stops it for good, also a wall that is in between now.
#[test]
fn a_wall_ends_the_dive() {
    let wall: Boxes = vec![[[100.0, -300.0, 0.0], [120.0, 300.0, 300.0]]];
    let own = scanner("300 0 100", &[]);
    let mut play = play([0.0; 3], wall, &[], &[own]);
    play.wait(0.1);
    let id = only(&play, SCANNER);
    hit(&mut play, id, 25.0, harm::BULLET);
    let log = watch(&mut play, IDLE, 2.0);
    assert!(blows(&log).is_empty());
    assert_eq!(play.game.find(SCANNER), []);
    assert_eq!(sounds(&log, "NPC_CScanner.Die").len(), 1);
}

/// The policeman behind a wall sees nobody, but the scanner tells him.
#[test]
fn a_picture_betrays_the_player_to_policemen() {
    let finds = |keys: Keys| {
        let wall: Boxes = vec![[[300.0, -2000.0, 0.0], [320.0, 2000.0, 90.0]]];
        let things = [
            scanner("200 0 200", keys),
            thing(
                POLICE,
                "500 0 1",
                &[("additionalequipment", "weapon_pistol")],
            ),
        ];
        let mut play = play([0.0; 3], wall, &[], &things);
        play.wait(6.0);
        play.game.foe_of(only(&play, POLICE)).is_some()
    };
    assert!(finds(&[LOOKS]));
    assert!(!finds(&[]));
}

/// The lamp shines at whom it looks and goes out with the scanner. The map can deny it.
#[test]
fn it_has_a_lamp() {
    let lamp = |play: &Play| {
        let own = play.game.find("point_spotlight");
        let mut seen = play.game.placed(1.0).filter(|seen| own.contains(&seen.id));
        seen.next().map(|seen| (seen.origin, seen.turn * DVec3::X))
    };
    let own = scanner("300 0 100", &[LOOKS]);
    let mut lit = play([0.0; 3], Vec::new(), &[], &[own]);
    lit.wait(5.0);
    let (origin, ahead) = lamp(&lit).unwrap();
    assert!(origin.distance(feet(&lit, SCANNER)) < 1.0);
    let way = (lit.player.eyes() - origin).normalize();
    assert!(way.angle_between(ahead) < 0.05, "{ahead} {way}");
    let id = only(&lit, SCANNER);
    hit(&mut lit, id, 100.0, harm::BULLET);
    lit.wait(0.1);
    assert_eq!(lamp(&lit), None);
    let own = scanner("300 0 100", &[LOOKS, ("spotlightdisabled", "1")]);
    let mut dark = play([0.0; 3], Vec::new(), &[], &[own]);
    dark.wait(1.0);
    assert_eq!(lamp(&dark), None);
}

/// Whoever stands far away or behind something is not blinded.
#[test]
fn a_flash_far_away_blinds_nobody() {
    let things = [
        scanner("0 0 100", &[LOOKS, ("NeverInspectPlayers", "1")]),
        thing("npc_citizen", "100 0 1", &[]),
    ];
    let mut play = play(FAR, Vec::new(), &[], &things);
    let log = watch(&mut play, IDLE, 10.0);
    assert!(!sounds(&log, "NPC_CScanner.TakePhoto").is_empty());
    assert_eq!(flashes(&log), 0);
}
