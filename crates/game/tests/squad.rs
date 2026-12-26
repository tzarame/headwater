//! The squad of the player. `docs/behaviour/enemies.md`, section 21, and `docs/behaviour/map-logic.md`, 3.9.1.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::DVec3;
use headwater_game::Id;
use headwater_world::timing::Pace;

use common::{IDLE, Play, look, walk};
use fights::*;

const CITIZEN: &str = "npc_citizen";
const ARMED: (&str, &str) = ("additionalequipment", "weapon_smg1");
/// He listens to nobody.
const DEAF: (&str, &str) = ("spawnflags", "1048576");

fn citizen(place: &'static str, more: &[(&'static str, &'static str)]) -> Pairs {
    let own = [
        ("targetname", "friend"),
        ("OnJoinedPlayerSquad", "log,Joined,,0,-1"),
        ("OnLeftPlayerSquad", "log,Left,,0,-1"),
        ("OnStationOrder", "log,Station,,0,-1"),
        ("OnFollowOrder", "log,Follow,,0,-1"),
    ];
    // The first of two equal keys counts.
    thing(CITIZEN, place, &[more, &own[..]].concat())
}

fn start(walls: Vec<[[f64; 3]; 2]>, things: &[Pairs]) -> Play {
    let mut play = play([0.0; 3], walls, &[], things);
    let run = Pace {
        seconds: 0.6,
        loops: true,
        speed: 200.0,
        ..Pace::default()
    };
    // Whoever gets a weapon has a text of his own.
    for number in 0..things.len() * 3 {
        let known = play.game.timing.movements.entry(number).or_default();
        known.insert("run_holding_all".to_owned(), run.clone());
    }
    play.game.kit.health = 100.0;
    play
}

fn count(play: &Play, what: &str) -> usize {
    play.count(&format!("log.{what}()"))
}

fn places(play: &Play) -> Vec<DVec3> {
    let all = play.game.find("friend").into_iter();
    all.map(|id| place(play, id)).collect()
}

fn place(play: &Play, id: Id) -> DVec3 {
    let [min, max] = play.game.whereabouts(id).unwrap().bounds;
    min.midpoint(max).with_z(min.z)
}

/// Presses the key for the squad, and looks down so far while that counts.
fn command(play: &mut Play, times: usize, [pitch, yaw]: [f32; 2]) {
    for _ in 0..times {
        play.game.wants.command = true;
        play.run(look(pitch, yaw, 0.0), 0.1);
    }
    play.run(look(pitch, yaw, 0.0), 0.4);
}

#[test]
fn five_join_follow_and_go_where_the_player_points() {
    let armed = |place| citizen(place, &[ARMED]);
    let things = [
        armed("-60 100 1"),
        armed("-60 170 1"),
        armed("-60 -100 1"),
        armed("-60 -170 1"),
        armed("-130 0 1"),
        armed("-130 80 1"),
        citizen("-130 -80 1", &[ARMED, DEAF]),
        citizen("-130 -160 1", &[]),
    ];
    let mut play = start(Vec::new(), &things);
    play.wait(0.5);
    assert_eq!(count(&play, "joined"), 5);
    assert_eq!(play.game.squad().mates.len(), 5);
    assert!(play.game.squad().mates.iter().all(|(_, heals)| !heals));
    play.run(walk(0.0), 4.0);
    let near = |play: &Play, there: DVec3, far: f64| {
        let all = places(play).into_iter();
        all.filter(|own| own.distance(there) < far).count()
    };
    play.wait(3.0);
    let feet = play.player.feet();
    assert!(feet.x > 500.0);
    assert_eq!(near(&play, feet, 200.0), 5);

    // 64 units above the floor, 20 degrees down: 176 units ahead.
    command(&mut play, 1, [20.0, 90.0]);
    assert_eq!((count(&play, "station"), count(&play, "follow")), (5, 0));
    assert!(play.game.squad().stands);
    let there = feet + DVec3::Y * 176.0;
    play.wait(3.0);
    assert_eq!(near(&play, there, 150.0), 5);
    let all: Vec<_> = places(&play)
        .into_iter()
        .filter(|own| own.distance(there) < 150.0)
        .collect();
    for (n, own) in all.iter().enumerate() {
        assert!(
            all[..n].iter().all(|other| own.distance(*other) > 30.0),
            "{all:?}"
        );
    }
    play.run(walk(-90.0), 3.0);
    play.wait(2.0);
    assert_eq!(near(&play, there, 150.0), 5, "they stay there");

    command(&mut play, 2, [0.0, 0.0]);
    assert_eq!((count(&play, "station"), count(&play, "follow")), (5, 5));
    assert!(!play.game.squad().stands);
    play.wait(4.0);
    assert_eq!(near(&play, play.player.feet(), 200.0), 5);
    // To the sky nobody goes.
    command(&mut play, 1, [-60.0, 0.0]);
    assert_eq!(count(&play, "station"), 5);
}

/// The map lets them go for ever, and death does so too.
#[test]
fn whom_the_map_lets_go_does_not_come_back() {
    let things = [
        citizen("-60 100 1", &[ARMED, ("targetname", "one")]),
        citizen("-60 -100 1", &[ARMED]),
        thing(
            "logic_relay",
            "0 0 0",
            &[("targetname", "end"), ("OnTrigger", "one,SetHealth,0,0,-1")],
        ),
        citizen(
            "900 900 1",
            &[
                ARMED,
                ("targetname", "third"),
                ("squadname", "player_squad"),
            ],
        ),
    ];
    let mut play = start(Vec::new(), &things);
    play.wait(0.5);
    assert_eq!(count(&play, "joined"), 3);
    play.game.signal("friend", "SetSquad");
    play.wait(1.0);
    assert_eq!((count(&play, "joined"), count(&play, "left")), (3, 1));
    play.game.signal("end", "Trigger");
    play.wait(0.1);
    assert_eq!(
        (count(&play, "left"), play.game.squad().mates.len()),
        (2, 1)
    );
}

/// Three are missing, two of them medics. Whoever was called just now is not called again.
#[test]
fn the_manager_calls_whom_the_squad_needs() {
    let manager = [
        ("targetname", "manager"),
        ("maxallies", "3"),
        ("maxmedics", "2"),
        ("SpawnAlly0", "log,First,,0,-1"),
        ("SpawnAlly1", "log,Second,,0,-1"),
        ("SpawnMedicAlly", "log,Medic,,0,-1"),
        ("OnZeroAllies", "log,Zero,,0,-1"),
    ];
    let manager = thing("ai_ally_manager", "0 0 0", &manager);
    let called = |play: &mut Play, times: usize| {
        for _ in 0..times {
            play.game.signal("manager", "Replenish");
            play.wait(0.3);
        }
        ["zero", "medic", "first", "second"].map(|what| count(play, what))
    };
    let mut alone = start(Vec::new(), std::slice::from_ref(&manager));
    assert_eq!(called(&mut alone, 2), [2, 2, 1, 0]);
    alone.wait(1.0);
    assert_eq!(called(&mut alone, 1), [3, 4, 2, 0]);
    let medic = ("spawnflags", "131072");
    let things = [manager, citizen("-60 100 1", &[ARMED, medic])];
    let mut play = start(Vec::new(), &things);
    play.wait(0.5);
    assert!(matches!(play.game.squad().mates[..], [(_, true)]));
    assert_eq!(called(&mut play, 1), [0, 1, 1, 0]);
}

/// Nobody finds a way out of a closed room: he is put on the way that the player has come, but only while nobody sees
/// it. Who is not so far away leaves the squad after 20 seconds.
#[test]
fn whoever_is_shut_in_catches_up_or_leaves() {
    let room = vec![
        [[-300.0, -100.0, 0.0], [-290.0, 100.0, 200.0]],
        [[-300.0, 90.0, 0.0], [-100.0, 100.0, 200.0]],
        [[-300.0, -100.0, 0.0], [-100.0, -90.0, 200.0]],
        // One can look over this one.
        [[-110.0, -100.0, 0.0], [-100.0, 100.0, 50.0]],
    ];
    let own = [citizen("-200 0 1", &[ARMED])];
    let mut play = start(room.clone(), &own);
    play.wait(0.5);
    assert_eq!(count(&play, "joined"), 1);
    // Backwards.
    play.run(look(0.0, 180.0, -1.0), 8.0);
    assert!(play.player.feet().x > 1000.0);
    assert!(places(&play)[0].x < -100.0, "the player looks there");
    play.run(IDLE, 6.0);
    let far = play.player.feet().x - places(&play)[0].x;
    assert!((60.0..500.0).contains(&far), "{far}");
    assert_eq!(count(&play, "left"), 0);

    let mut play = start(room, &own);
    play.wait(0.5);
    play.run(walk(0.0), 3.5);
    let far = play.player.feet().x - places(&play)[0].x;
    assert!((600.0..1000.0).contains(&far), "{far}");
    play.wait(15.0);
    assert_eq!(count(&play, "left"), 0);
    play.wait(6.0);
    assert_eq!((count(&play, "left"), count(&play, "joined")), (1, 1));
}

/// Who stands where one crosses comes along, and who has a way to the player from elsewhere does so from a point there.
/// They are as badly hurt as before. Nobody waits for the others.
#[test]
fn those_who_have_a_way_come_along_into_the_next_map() {
    let mark = |place| thing("info_landmark", place, &[("targetname", "mark")]);
    let point = |place| thing("info_node_hint", place, &[("hinttype", "902")]);
    let inside = [[100.0, -300.0, 0.0], [300.0, 300.0, 100.0]];
    let exit = [[80.0, -30.0, 0.0], [140.0, 30.0, 100.0]];
    let name = |name: &'static str| [ARMED, ("targetname", name)];
    let things = [
        thing(
            "trigger_changelevel",
            "0 0 0",
            &[("model", "*1"), ("map", "next"), ("landmark", "mark")],
        ),
        thing(
            "trigger_transition",
            "0 0 0",
            &[("model", "*2"), ("targetname", "mark")],
        ),
        mark("0 0 0"),
        point("200 0 1"),
        point("250 100 1"),
        point("-1000 0 1"),
        citizen("150 200 1", &name("inside")),
        citizen("-100 200 1", &name("outside")),
        citizen("-200 0 1", &name("shut_in")),
        citizen("150 -200 1", &[ARMED, DEAF, ("targetname", "deaf")]),
    ];
    // One can look over it.
    let room = vec![
        [[-300.0, -100.0, 0.0], [-290.0, 100.0, 50.0]],
        [[-300.0, 90.0, 0.0], [-100.0, 100.0, 50.0]],
        [[-300.0, -100.0, 0.0], [-100.0, -90.0, 50.0]],
        [[-110.0, -100.0, 0.0], [-100.0, 100.0, 50.0]],
    ];
    let mut play = play([0.0; 3], room, &[vec![exit], vec![inside]], &things);
    play.wait(0.05);
    let id = play.game.find("outside")[0];
    hit(&mut play, id, 15.0, headwater_game::harm::BLAST);
    while play.game.exit.is_none() {
        play.step(walk(0.0), false);
        assert!(play.game.time(1.0) < 2.0);
    }
    assert_eq!(play.game.squad().mates.len(), 3);
    let next = fights::map(
        Vec::new(),
        &[],
        &[mark("500 0 0"), citizen("0 900 1", &name("inside"))],
    );
    play.go_on(next).unwrap();
    play.wait(0.3);
    let there = |name: &str| {
        let all = play.game.find(name).into_iter();
        all.map(|id| place(&play, id).round().truncate().to_array())
            .collect::<Vec<_>>()
    };
    assert_eq!(there("inside"), [[0.0, 900.0], [650.0, 200.0]]);
    assert_eq!(there("outside"), [[750.0, 100.0]]);
    assert_eq!(there("deaf"), [[650.0, -200.0]]);
    assert!(there("shut_in").is_empty());
    assert_eq!(play.game.squad().mates.len(), 2);
}

/// On `d3_c17_03` three get their guns from the map.
#[test]
fn a_citizen_with_a_new_gun_joins_and_shoots() {
    let gives = thing(
        "logic_relay",
        "0 0 0",
        &[
            ("targetname", "arms"),
            ("OnTrigger", "friend,GiveWeapon,weapon_smg1,0,-1"),
        ],
    );
    let things = [
        citizen("-60 100 1", &[]),
        thing("npc_zombie", "500 100 1", &[]),
        gives,
    ];
    let mut play = start(Vec::new(), &things);
    play.wait(1.0);
    assert_eq!(count(&play, "joined"), 0);
    play.game.signal("arms", "Trigger");
    let log = watch(&mut play, IDLE, 3.0);
    assert_eq!(count(&play, "joined"), 1);
    assert!(!sounds(&log, "Weapon_SMG1.NPC_Single").is_empty());
}

/// One press while the player looks at an enemy: all shoot at that one first, though another one is nearer to them.
#[test]
fn they_fight_whom_the_player_points_at() {
    let first_dead = |times: usize| {
        let ends = |name: &'static str| [("targetname", name), ("OnDeath", "log,Dead,,0,-1")];
        let things = [
            citizen("-60 100 1", &[ARMED]),
            citizen("-60 -100 1", &[ARMED]),
            thing("npc_zombie", "900 -300 1", &ends("nearer")),
            thing("npc_zombie", "1100 0 1", &ends("wanted")),
        ];
        let mut play = start(Vec::new(), &things);
        play.wait(0.5);
        assert_eq!(play.game.squad().mates.len(), 2);
        // To its chest.
        command(&mut play, times, [1.5, 0.0]);
        assert_eq!(count(&play, "station"), 2 * times);
        while count(&play, "dead") == 0 {
            play.wait(0.1);
            assert!(play.game.time(1.0) < 30.0);
        }
        ["nearer", "wanted"].map(|name| is_alive(&play, name))
    };
    assert_eq!(first_dead(0), [false, true]);
    assert_eq!(first_dead(1), [true, false]);
}

fn is_alive(play: &Play, name: &str) -> bool {
    play.game
        .find(name)
        .into_iter()
        .any(|id| play.game.enemies().any(|own| own.0 == id))
}

/// In front of a player who comes he goes to a point for that, and also at once if the player presses the use key.
#[test]
fn they_make_way_to_points_of_the_map() {
    let point = |place| thing("info_node_hint", place, &[("hinttype", "950")]);
    let things = [
        citizen("100 0 1", &[ARMED]),
        point("100 150 1"),
        point("400 0 1"),
    ];
    let is_there = |play: &Play| places(play)[0].distance(DVec3::new(100.0, 150.0, 0.0)) < 30.0;
    let mut play = start(Vec::new(), &things);
    play.wait(0.5);
    play.run(walk(0.0), 0.5);
    play.wait(1.5);
    assert!(is_there(&play), "{:?}", places(&play));
    let mut play = start(Vec::new(), &things);
    play.wait(0.5);
    play.press(0.0, 0.0);
    play.wait(1.5);
    assert!(is_there(&play), "{:?}", places(&play));
}

/// While the player stands they wait where the map wants it, and come along again when the player goes on.
#[test]
fn they_wait_at_points_of_the_map() {
    let point = |place| thing("info_node_hint", place, &[("hinttype", "900")]);
    let things = [
        citizen("-60 100 1", &[ARMED]),
        point("-200 -150 1"),
        point("30 0 1"),
        point("-1000 0 1"),
    ];
    let mut play = start(Vec::new(), &things);
    play.wait(4.0);
    let own = places(&play)[0];
    assert!(
        own.distance(DVec3::new(-200.0, -150.0, 0.0)) < 30.0,
        "{own}"
    );
    play.run(walk(0.0), 3.0);
    play.wait(2.0);
    assert!(places(&play)[0].distance(play.player.feet()) < 200.0);
}
