//! Alyx leads through the prison, and the map is over without her. `docs/behaviour/enemies.md`, 16.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::DVec3;
use headwater_game::{Blow, harm};
use headwater_movement::Controls;
use headwater_world::arms::{Arsenal, Skill};
use headwater_world::timing::Pace;

use common::{Boxes, IDLE, Play, assert_near, walk};
use fights::{Pairs, ZOMBIE, only, sounds, thing, watch};

const ALYX: &str = "npc_alyx";
const SHOT: &str = "Weapon_Pistol.NPC_Single";

/// She looks along x, is to lead to (900, 0), and `signals` are sent at the start.
fn play(feet: [f64; 3], walls: Boxes, signals: &[&'static str], more: &[Pairs]) -> Play {
    let own = [
        ("targetname", "alyx"),
        ("additionalequipment", "weapon_alyxgun"),
        ("OnDeath", "log,Dead,,0,-1"),
        ("OnDeath", "lost,Reload,,0,-1"),
    ];
    let lead = [
        ("targetname", "lead"),
        ("actor", "alyx"),
        ("goal", "there"),
        ("Run", "1"),
        ("Retrieve", "1"),
        ("LeadDistance", "132"),
        ("RetrieveDistance", "180"),
        ("WaitDistance", "128"),
        ("OnArrival", "log,Arrived,,0,-1"),
    ];
    let lost = [("targetname", "lost"), ("loadtime", "6"), ("duration", "2")];
    let signals: Vec<_> = signals.iter().map(|own| ("OnMapSpawn", *own)).collect();
    let mut entities = vec![
        thing(ALYX, "0 0 1", &own),
        thing("ai_goal_lead", "0 0 0", &lead),
        thing("info_target", "900 0 1", &[("targetname", "there")]),
        thing("player_loadsaved", "0 0 0", &lost),
        thing("logic_auto", "0 0 0", &signals),
    ];
    entities.extend_from_slice(more);
    let map = fights::map(walls, &[], &entities);
    let number = map
        .entities
        .iter()
        .position(|own| own.class() == ALYX.as_bytes());
    let mut play = fights::play_map(feet, map);
    let pace = |loops, speed| Pace {
        seconds: 1.0,
        loops,
        speed,
        ..Pace::default()
    };
    let own = play
        .game
        .timing
        .movements
        .entry(number.unwrap())
        .or_default();
    let all = [
        ("run_holding_all", pace(true, 210.0)),
        ("run_aiming_all", pace(true, 210.0)),
        ("reload_smg1", pace(false, 0.0)),
        ("idle_smg1_aim", pace(true, 0.0)),
    ];
    own.extend(all.map(|(name, pace)| (name.to_owned(), pace)));
    play.game.arms = Arsenal {
        skill: Skill::read(b"sk_npc_dmg_alyxgun \"3\"\n"),
        ..Arsenal::default()
    }
    .into();
    play
}

fn place(play: &Play) -> DVec3 {
    let id = only(play, ALYX);
    let own = play.game.placed(1.0).find(|own| own.id == id).unwrap();
    own.origin
}

fn health(play: &Play) -> f64 {
    play.game.health_left(only(play, ALYX)).unwrap_or_default()
}

/// Something else than the player hurts her.
fn hurt(play: &mut Play, amount: f64) {
    let blow = Blow {
        amount,
        kind: harm::BULLET,
        from: None,
        at: None,
        by: only(play, "player_loadsaved"),
    };
    let id = only(play, ALYX);
    play.game.hurt(id, blow);
}

fn far_zombie() -> Pairs {
    thing(ZOMBIE, "300 900 1", &[])
}

#[test]
fn she_leads_and_only_fights_if_the_map_does_not_lead_her() {
    let leads = |signals: &[&'static str]| {
        let mut play = play([-60.0, 0.0, 0.0], Vec::new(), signals, &[far_zombie()]);
        let shots = sounds(&watch(&mut play, IDLE, 4.0), SHOT).len();
        // She waits for whoever stays behind.
        let waits = place(&play).x;
        for _ in 0..80 {
            let left = place(&play).x - play.player.feet().x;
            play.run(if left > 40.0 { walk(0.0) } else { IDLE }, 0.1);
        }
        (shots, waits, place(&play).x, play.count("log.arrived()"))
    };
    let (shots, waits, x, arrived) = leads(&["alyx,StartScripting,,0,-1", "lead,Activate,,0,-1"]);
    assert!(
        shots == 0 && (60.0..200.0).contains(&waits),
        "{shots} {waits}"
    );
    assert_near(x, 900.0, 40.0);
    assert_eq!(arrived, 1);
    assert!(leads(&["lead,Activate,,0,-1"]).0 > 1);
}

/// "Аликс 20 секунд не может дойти до лифта: она стоит в лифте, и сцена продолжается"
#[test]
fn she_is_put_where_the_player_waits_for_her() {
    let wall = |a: [f64; 2], b: [f64; 2]| [[a[0], a[1], -8.0], [b[0], b[1], 120.0]];
    let room = vec![
        wall([-80.0, -80.0], [-64.0, 80.0]),
        wall([64.0, -80.0], [80.0, 80.0]),
        wall([-80.0, -80.0], [80.0, -64.0]),
        wall([-80.0, 64.0], [80.0, 80.0]),
        common::floor(),
    ];
    let looks = |yaw: f32| Controls {
        look: [0.0, yaw],
        ..IDLE
    };
    let start = |feet| play(feet, room.clone(), &["lead,Activate,,0,-1"], &[]);
    // The player is there, and looks away.
    let mut own = start([960.0, 0.0, 0.0]);
    own.run(looks(0.0), 19.5);
    assert!(place(&own).length() < 60.0);
    own.run(looks(0.0), 1.0);
    assert_near(place(&own).x, 900.0, 60.0);
    assert_eq!(own.count("log.arrived()"), 1);
    // Whoever looks there sees it later.
    let mut own = start([1000.0, 0.0, 0.0]);
    own.run(looks(180.0), 39.0);
    assert!(place(&own).length() < 60.0);
    own.run(looks(180.0), 1.5);
    assert_near(place(&own).x, 900.0, 60.0);
    // Nobody waits there.
    let mut own = start([500.0, 500.0, 0.0]);
    own.run(looks(0.0), 45.0);
    assert!(place(&own).length() < 60.0);
}

#[test]
fn her_death_loads_a_save_once_and_no_story_ends_with_it() {
    let start =
        |signals: &[&'static str]| play([-60.0, 0.0, 0.0], Vec::new(), signals, &[far_zombie()]);
    let mut own = start(&["alyx,StartScripting,,0,-1"]);
    own.wait(0.1);
    hurt(&mut own, 1000.0);
    assert_eq!(health(&own), 100.0);
    // Under fire that never ends she lives for 100 / (20 - 5) seconds.
    let mut own = start(&[]);
    own.wait(0.1);
    let mut lives = 0.0;
    while own.count("log.dead()") == 0 && lives < 20.0 {
        hurt(&mut own, 30.0);
        own.wait(0.01);
        lives += 0.01;
    }
    assert_near(lives, 6.0, 1.0);
    own.wait(5.5);
    assert!(own.count("log.dead()") == 1 && !own.game.is_lost());
    own.wait(0.7);
    assert!(own.game.is_lost());
}

#[test]
fn she_gets_well_in_eighteen_seconds() {
    let mut own = play(
        [-60.0, 0.0, 0.0],
        Vec::new(),
        &["alyx,SetHealth,10,0,-1"],
        &[],
    );
    own.wait(17.0);
    assert!((90.0..99.0).contains(&health(&own)), "{}", health(&own));
    own.wait(1.5);
    assert_eq!(health(&own), 100.0);
}
