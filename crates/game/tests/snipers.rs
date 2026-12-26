//! Snipers, and points at which signals let somebody shoot. The rules and numbers are those of
//! `docs/behaviour/enemies.md`, sections 20 and 2.4.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::DVec3;
use headwater_game::Event;
use headwater_movement::Controls;

use common::{Boxes, IDLE, Play, assert_near, walk};
use fights::*;

const FIRES: &str = "NPC_Sniper.FireBullet";
const PASSES: &str = "NPC_Sniper.SonicBoom";
const DIES: &str = "NPC_Sniper.Die";

fn sniper(more: &[(&'static str, &'static str)]) -> Pairs {
    let own = [
        ("targetname", "sniper"),
        ("PaintInterval", "1"),
        ("OnDeath", "log,Dead,,0,-1"),
    ];
    thing("npc_sniper", "-1500 0 300", &[&own[..], more].concat())
}

fn start(feet: [f64; 3], walls: Boxes, things: &[Pairs]) -> Play {
    let mut play = play(feet, walls, &[], things);
    play.game.kit.health = 10_000.0;
    play
}

/// The other end of the only beam.
fn beam(play: &Play) -> Option<DVec3> {
    let beams: Vec<_> = play.game.beams().collect();
    assert!(beams.len() < 2);
    beams.first().map(|ends| ends[1])
}

/// How often he hits somebody who does this for so long, and how often he shoots.
fn hits(from: [f64; 3], seconds: f64, moves: impl Fn(f64) -> Controls) -> (usize, usize) {
    let mut play = start(from, Vec::new(), &[sniper(&[])]);
    let mut log = Vec::new();
    for step in 0..(seconds * 100.0) as usize {
        log.extend(watch(&mut play, moves(step as f64 / 100.0), 0.01));
    }
    (blows(&log).len(), sounds(&log, FIRES).len())
}

/// The beam comes to the player, a second later the bullet leaves, and it needs its time.
#[test]
fn he_warns_and_then_hits() {
    let mut play = start([0.0; 3], Vec::new(), &[sniper(&[])]);
    let mut log = watch(&mut play, IDLE, 1.2);
    let end = beam(&play).unwrap();
    // It leads through where the player stands to the floor behind.
    let from = DVec3::new(-1500.0, 0.0, 300.0);
    let chest = play.player.feet() + DVec3::Z * play.player.body().height / 2.0;
    assert!((end - from).angle_between(chest - from) < 0.01, "{end}");
    log.extend(watch(&mut play, IDLE, 1.3));
    let shots = sounds(&log, FIRES);
    let blows = blows(&log);
    // As long as anybody needs to notice somebody, and a second more.
    assert!((1.4..1.65).contains(&shots[0]), "{shots:?}");
    assert_eq!((shots.len(), blows.len()), (1, 1));
    assert_eq!(blows[0].1, 100.0);
    assert!(sounds(&log, PASSES).is_empty(), "it has not passed");
    let far = chest.distance(from);
    assert_near(blows[0].0 - shots[0], far / 8000.0, 0.02);
    // Meanwhile he loads, and there is no beam.
    assert!(beam(&play).is_none());
    play.wait(1.0);
    assert!(beam(&play).is_some());
}

/// "Стоял за углом: ни раны; бежал прямо 2000 единиц поперёк: попал хотя бы раз из трёх; рывки
/// влево-вправо: попадает не чаще, чем в бегущего прямо".
#[test]
fn one_can_get_away_from_him() {
    let wall: Boxes = vec![[[-60.0, -100.0, 0.0], [-40.0, 100.0, 200.0]]];
    let mut play = start([0.0; 3], wall, &[sniper(&[])]);
    let log = watch(&mut play, IDLE, 8.0);
    assert!(blows(&log).is_empty() && sounds(&log, FIRES).is_empty());

    let run = |yaw| Controls {
        is_fast: true,
        ..walk(yaw)
    };
    let (straight, shots) = hits([0.0, -1300.0, 0.0], 9.0, |_| run(90.0));
    assert!(straight >= 1 && shots >= 3, "{straight} of {shots}");
    let aside = |time: f64| {
        // Not in step with his shots.
        run(if ((time / 0.4) as usize).is_multiple_of(2) {
            90.0
        } else {
            -90.0
        })
    };
    let (dodging, shots) = hits([0.0; 3], 9.0, aside);
    assert!(dodging <= straight && shots >= 3, "{dodging} of {shots}");

    // He aims at the middle of that way, not at where it would lead.
    let mut play = start([0.0; 3], Vec::new(), &[sniper(&[])]);
    let (mut ways, mut misses) = (Vec::new(), Vec::new());
    for step in 0..1500 {
        let log = watch(&mut play, aside(f64::from(step) / 100.0), 0.01);
        ways.push(play.player.feet().y);
        misses.extend(log.iter().filter_map(|(.., event)| match event {
            Event::Struck(strike) if strike.is_bullet => Some(strike.place.y),
            _ => None,
        }));
    }
    let [left, right] = [f64::min, f64::max].map(|pick| ways.iter().copied().fold(0.0, pick));
    let is_inside = |place: &f64| (left..right).contains(place);
    assert!(
        misses.len() >= 3 && misses.iter().all(is_inside),
        "{misses:?}"
    );
}

/// "Граната в окно: смерть, `OnDeath` один". Small ones, those behind a wall and bullets do nothing.
#[test]
fn only_an_explosion_at_his_window_kills_him() {
    let dies = |origin, harm, more: &[(&'static str, &'static str)], walls: Boxes| {
        let mine = thing(
            "env_explosion",
            origin,
            &[
                ("targetname", "mine"),
                ("iMagnitude", harm),
                ("iRadiusOverride", "250"),
            ],
        );
        let mut play = start([0.0, -900.0, 0.0], walls, &[sniper(more), mine]);
        play.wait(0.5);
        play.game.signal("mine", "Explode");
        let log = watch(&mut play, IDLE, 0.5);
        play.game.signal("mine", "Explode");
        play.wait(0.5);
        let is_over = beam(&play).is_none();
        assert_eq!(sounds(&log, DIES).len(), play.count("log.dead()"));
        (play.count("log.dead()"), is_over)
    };
    assert_eq!(dies("-1400 0 300", "75", &[], Vec::new()), (1, true));
    assert_eq!(dies("-1400 0 300", "20", &[], Vec::new()).0, 0);
    assert_eq!(dies("-1300 0 300", "75", &[], Vec::new()).0, 0);
    let wall = vec![[[-1460.0, -300.0, 0.0], [-1450.0, 300.0, 600.0]]];
    assert_eq!(dies("-1400 0 300", "75", &[], wall).0, 0);
    // Who is not there yet cannot die, and has no beam.
    let off = [("spawnflags", "524288")];
    assert_eq!(dies("-1400 0 300", "75", &off, Vec::new()), (0, true));
}

/// "`DisableSniper` посреди выстрела: пуля долетает, луч гаснет".
#[test]
fn a_signal_switches_him_off_but_not_his_bullet() {
    let mut play = start([0.0; 3], Vec::new(), &[sniper(&[])]);
    let mut waited = 0;
    while sounds(&watch(&mut play, IDLE, 0.01), FIRES).is_empty() {
        waited += 1;
        assert!(waited < 300, "he never shoots");
    }
    play.game.signal("sniper", "DisableSniper");
    let log = watch(&mut play, IDLE, 6.0);
    assert_eq!(blows(&log).len(), 1);
    assert!(sounds(&log, FIRES).is_empty() && beam(&play).is_none());
    play.game.signal("sniper", "EnableSniper");
    assert!(!sounds(&watch(&mut play, IDLE, 3.0), FIRES).is_empty());
}

/// While he sees nobody his beam goes to the points of his group, in the time that they tell.
#[test]
fn his_beam_goes_from_point_to_point() {
    let wall: Boxes = vec![[[-200.0, -3000.0, 0.0], [-180.0, 3000.0, 900.0]]];
    let point = |origin, group| {
        thing(
            "info_snipertarget",
            origin,
            &[("groupname", group), ("speed", "2")],
        )
    };
    let things = [
        sniper(&[]),
        point("-200 400 100", "road"),
        point("-200 -900 100", "other"),
        thing(
            "logic_auto",
            "0 0 0",
            &[("OnMapSpawn", "sniper,SweepGroupRandomly,Road,0,-1")],
        ),
    ];
    let mut play = start([0.0; 3], wall, &things);
    let far = |play: &Play| {
        beam(play)
            .unwrap()
            .distance(DVec3::new(-200.0, 400.0, 100.0))
    };
    play.wait(0.1);
    let before = far(&play);
    play.wait(1.0);
    let between = far(&play);
    assert!(
        between < before * 0.7 && between > 50.0,
        "{before} {between}"
    );
    play.wait(1.1);
    assert!(far(&play) < 2.0, "{}", far(&play));
}

/// A bullet that passes near the ears is heard, once.
#[test]
fn a_bullet_is_heard_when_it_passes() {
    let mut play = start([0.0; 3], Vec::new(), &[sniper(&[])]);
    let mut log = Vec::new();
    while sounds(&log, FIRES).is_empty() {
        log.extend(watch(&mut play, IDLE, 0.01));
    }
    let aside = DVec3::new(0.0, 45.0, 0.0);
    play.player.teleport(aside, DVec3::ZERO, &play.game.world);
    let log = watch(&mut play, IDLE, 0.5);
    assert_eq!((blows(&log).len(), sounds(&log, PASSES).len()), (0, 1));
}

/// Nobody shoots at a point of the map until a signal wants that. Then its health counts.
#[test]
fn a_signal_lets_somebody_shoot_at_a_point() {
    let shots = |flags, wants: &'static str| {
        let own = [
            ("additionalequipment", "weapon_ar2"),
            ("spawnflags", "0"),
            ("targetname", "red"),
        ];
        let target = [
            ("targetname", "point"),
            ("health", "15"),
            ("spawnflags", flags),
            ("OnDeath", "log,Dead,,0,-1"),
        ];
        let things = [
            thing(SOLDIER, "0 0 1", &own),
            // So near that at least every third bullet meets it.
            thing("npc_bullseye", "150 0 60", &target),
            thing("logic_auto", "0 0 0", &[("OnMapSpawn", wants)]),
        ];
        let mut play = start([-900.0, 0.0, 0.0], Vec::new(), &things);
        let log = watch(&mut play, IDLE, 20.0);
        let count = sounds(&log, "Weapon_AR2.NPC_Single").len();
        (
            count > 0,
            play.count("log.dead()"),
            play.game.find("point").len(),
        )
    };
    const HATES: &str = "red,SetRelationship,point D_HT 1,0,-1";
    assert_eq!(shots("0", "red,Nothing,,0,-1"), (false, 0, 1));
    assert_eq!(shots("0", HATES), (true, 1, 0));
    assert_eq!(shots("131072", HATES), (true, 0, 1));
}
