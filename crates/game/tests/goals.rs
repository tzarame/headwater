//! What a map makes policemen do together. `docs/behaviour/enemies.md`, sections 3.2 and 3.5.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::DVec3;
use headwater_formats::graph::Graph;
use headwater_game::{Id, harm};

use common::{Boxes, IDLE, Play, assert_near};
use fights::*;

const SHOT: &str = "Weapon_Pistol.NPC_Single";
const PEACE: (&str, &str) = ("relationship", "!player D_LI 1");

/// A policeman of the squad `blue` with a drawn pistol.
fn cop(name: &'static str, place: &'static str, more: &[(&'static str, &'static str)]) -> Pairs {
    let mut keys = vec![
        ("targetname", name),
        ("additionalequipment", "weapon_pistol"),
        ("weapondrawn", "1"),
    ];
    keys.extend(more);
    thing(POLICE, place, &keys)
}

fn rally(
    name: &'static str,
    place: &'static str,
    next: &'static str,
    output: &'static str,
) -> Pairs {
    let keys = [
        ("targetname", name),
        ("assaultpoint", next),
        ("OnArrival", output),
        ("angles", "0 90 0"),
        ("priority", "1"),
    ];
    thing("assault_rallypoint", place, &keys)
}

fn point(name: &'static str, place: &'static str, more: &[(&'static str, &'static str)]) -> Pairs {
    let mut keys = vec![("targetname", name), ("angles", "0 90 0")];
    keys.extend(more);
    thing("assault_assaultpoint", place, &keys)
}

fn assault(more: &[(&'static str, &'static str)]) -> Pairs {
    let mut keys = vec![
        ("targetname", "assault"),
        ("actor", "man*"),
        ("rallypoint", "rally*"),
    ];
    keys.extend(more);
    thing("ai_goal_assault", "0 0 0", &keys)
}

fn place_of(play: &Play, name: &str) -> DVec3 {
    let id = play.game.find(name)[0];
    let own = play.game.placed(1.0).find(|own| own.id == id).unwrap();
    own.origin
}

fn yaw_of(play: &Play, name: &str) -> f64 {
    let id = play.game.find(name)[0];
    let own = play.game.placed(1.0).find(|own| own.id == id).unwrap();
    let ahead = own.turn * DVec3::X;
    ahead.y.atan2(ahead.x).to_degrees()
}

#[track_caller]
fn assert_at(play: &Play, name: &str, x: f64, y: f64) {
    let own = place_of(play, name);
    let far = own.truncate().distance(DVec3::new(x, y, 0.0).truncate());
    assert!(far < 25.0, "{name} at {own}, not at {x} {y}");
}

/// The player is far away and their friend.
const AWAY: [f64; 3] = [-1500.0, 0.0, 0.0];

/// Each of them takes a point of his own, the nearest one that is free. They wait for the signal and
/// for the delay, and then follow their chains to the end. Points with bit 1 only are on the way.
#[test]
fn an_assault_gathers_waits_and_follows_its_points() {
    let things = [
        cop("man_1", "0 0 1", &[PEACE]),
        cop("man_2", "0 60 1", &[PEACE]),
        assault(&[("assaultcue", "1")]),
        rally("rally_1", "150 0 30", "first", "log,Rally1,,0,-1"),
        rally("rally_2", "150 200 30", "second", "log,Rally2,,0,-1"),
        point(
            "first",
            "400 0 20",
            &[
                ("nextassaultpoint", "last"),
                ("spawnflags", "1"),
                ("OnArrival", "log,First,,0,-1"),
            ],
        ),
        point(
            "last",
            "600 0 20",
            &[("nevertimeout", "1"), ("OnArrival", "log,Last,,0,-1")],
        ),
        point(
            "second",
            "400 200 20",
            &[
                ("assaulttimeout", "1"),
                // It counts only at the end of a chain.
                ("nevertimeout", "1"),
                ("nextassaultpoint", "third"),
                ("OnArrival", "log,Second,,0,-1"),
                ("OnAssaultClear", "log,Clear,,0,-1"),
            ],
        ),
        point(
            "third",
            "600 200 20",
            &[("nevertimeout", "1"), ("OnAssaultClear", "log,Left,,0,-1")],
        ),
    ];
    let mut play = play(AWAY, Vec::new(), &[], &things);
    play.wait(1.0);
    // It is not active yet.
    assert_at(&play, "man_1", 0.0, 0.0);
    play.game.signal("assault", "Activate");
    play.wait(4.0);
    assert_at(&play, "man_1", 150.0, 0.0);
    assert_at(&play, "man_2", 150.0, 200.0);
    assert_eq!(
        (play.count("log.rally1()"), play.count("log.rally2()")),
        (1, 1)
    );
    assert_near(yaw_of(&play, "man_1"), 90.0, 2.0);
    play.wait(3.0);
    assert_at(&play, "man_1", 150.0, 0.0);
    play.game.signal("assault", "BeginAssault");
    play.wait(6.0);
    assert_at(&play, "man_1", 600.0, 0.0);
    assert_at(&play, "man_2", 600.0, 200.0);
    let heard = |name: &str| play.heard(&format!("log.{name}()"));
    assert_eq!((heard("first").len(), heard("last").len()), (1, 1));
    // 250 units at 180 in a second, and then a second for the timeout.
    let stood = heard("clear")[0] - heard("second")[0];
    assert_near(stood, 1.0, 0.05);
    assert_eq!(heard("left").len(), 0);
}

/// As in both battles of `d2_prison_07` and the one of `d2_prison_08`: eyes tell the squad where the player is, whom
/// nobody sees from the last point. The map says whether they go there.
#[test]
fn whoever_is_told_of_a_foe_leaves_the_last_point_if_he_may() {
    let wall = vec![[[600.0, -300.0, 0.0], [620.0, 300.0, 200.0]]];
    let far_after = |more: &[(&'static str, &'static str)], is_told: bool| {
        let keys = [
            &[
                ("nevertimeout", "1"),
                ("assaulttimeout", "3"),
                ("OnAssaultClear", "log,Clear,,0,-1"),
            ],
            more,
        ]
        .concat();
        let squad = ("squadname", "squad");
        let eyes = [("StartOn", if is_told { "1" } else { "0" }), squad];
        let things = [
            cop(
                "man_1",
                "0 0 1",
                &[squad, ("additionalequipment", "weapon_pistol")],
            ),
            assault(&[("StartActive", "1"), ("assaultcue", "3")]),
            rally("rally_1", "150 0 30", "last", "log,Rally,,0,-1"),
            point("last", "400 0 20", &keys),
            thing("npc_enemyfinder", "700 0 100", &eyes),
        ];
        let mut play = play([1000.0, 0.0, 0.0], wall.clone(), &[], &things);
        // Around the end of the wall.
        let nodes = [[400.0, 0.0], [400.0, 400.0], [800.0, 400.0], [980.0, 60.0]];
        play.game.timing.graph = Some(Graph {
            nodes: nodes.map(|[x, y]| Some([x, y, 0.0])).to_vec(),
            links: vec![[0, 1], [1, 2], [2, 3]],
        });
        endure(&mut play, 14.0);
        let far = place_of(&play, "man_1").distance(DVec3::new(400.0, 0.0, 0.0));
        (far, play.count("log.clear()"))
    };
    let may = ("allowdiversion", "1");
    let (stays, _) = far_after(&[], true);
    let (knows_nobody, _) = far_after(&[may], false);
    assert!(
        stays < 60.0 && knows_nobody < 60.0,
        "{stays} {knows_nobody}"
    );
    let (goes, _) = far_after(&[may], true);
    assert!(goes > 150.0, "{goes}");
    // Bit 1: nobody stays there, whatever else it says.
    let (goes, clears) = far_after(&[("spawnflags", "1")], true);
    assert!(goes > 150.0 && clears == 1, "{goes} {clears}");
}

/// On his way he follows whom he sees, however far that leads him from the point, and comes back when he has not
/// seen them for as long as he would wait there. Without the key he goes on.
#[test]
fn whoever_may_leave_his_way_comes_back_to_it() {
    let run = |may: &'static str| {
        let things = [
            cop("man_1", "0 0 1", &[]),
            assault(&[("StartActive", "1"), ("assaultcue", "3")]),
            rally("rally_1", "60 0 30", "last", "log,Rally,,0,-1"),
            point(
                "last",
                "0 900 20",
                &[
                    ("allowdiversion", may),
                    ("assaulttimeout", "2"),
                    ("nevertimeout", "1"),
                ],
            ),
        ];
        // The player stands far beyond the reach of a pistol, and then is gone.
        let mut play = play([1900.0, 0.0, 0.0], Vec::new(), &[], &things);
        endure(&mut play, 4.0);
        let followed = place_of(&play, "man_1").x;
        let away = DVec3::new(-3000.0, 0.0, 0.0);
        play.player.teleport(away, DVec3::ZERO, &play.game.world);
        (followed, play)
    };
    let (followed, _) = run("0");
    assert!(followed < 200.0, "{followed}");
    let (followed, mut play) = run("1");
    assert!(followed > 350.0, "{followed}");
    endure(&mut play, 14.0);
    assert_at(&play, "man_1", 0.0, 900.0);
}

/// As on the upper floor of the second battle of `d2_prison_07`: over a rail he sees the player, and his gun is
/// behind it. He does not stand there for ever.
#[test]
fn whoever_cannot_shoot_from_his_way_goes_on() {
    let arrivals = |rail: f64| {
        let things = [
            cop("man_1", "0 0 1", &[]),
            assault(&[("StartActive", "1"), ("assaultcue", "3")]),
            rally("rally_1", "0 60 30", "last", "log,Rally,,0,-1"),
            point(
                "last",
                "0 900 20",
                &[
                    ("allowdiversion", "1"),
                    ("assaulttimeout", "2"),
                    ("nevertimeout", "1"),
                    ("OnArrival", "log,Last,,0,-1"),
                ],
            ),
        ];
        let rail = vec![[[60.0, -300.0, 0.0], [70.0, 1000.0, rail]]];
        let mut play = play([400.0, 400.0, 0.0], rail, &[], &things);
        endure(&mut play, 9.0);
        play.count("log.last()")
    };
    // Over a low one he stops and shoots.
    assert_eq!(arrivals(20.0), 0);
    assert_eq!(arrivals(57.0), 1);
}

/// As the last soldier of that battle: he runs to the player, of whom eyes tell him, and at a corner sees him over
/// something that is before his gun. He runs on until he can shoot, and not to and fro between him and his point.
#[test]
fn whoever_runs_to_a_foe_goes_on_until_his_gun_is_free() {
    let squad = ("squadname", "squad");
    let keys = [
        ("nevertimeout", "1"),
        ("assaulttimeout", "10"),
        ("allowdiversion", "1"),
    ];
    let things = [
        cop("man_1", "0 0 1", &[squad]),
        assault(&[("StartActive", "1"), ("assaultcue", "3")]),
        rally("rally_1", "150 0 30", "last", "log,Rally,,0,-1"),
        point("last", "400 0 20", &keys),
        thing(
            "npc_enemyfinder",
            "700 0 100",
            &[squad, ("targetname", "eyes")],
        ),
    ];
    let walls = vec![
        [[600.0, -300.0, 0.0], [620.0, 300.0, 200.0]],
        [[640.0, 200.0, 0.0], [650.0, 370.0, 57.0]],
    ];
    let mut play = play([800.0, 0.0, 0.0], walls, &[], &things);
    let nodes = [
        [400.0, 100.0],
        [400.0, 400.0],
        [800.0, 400.0],
        [790.0, 60.0],
    ];
    play.game.timing.graph = Some(Graph {
        nodes: nodes.map(|[x, y]| Some([x, y, 0.0])).to_vec(),
        links: vec![[0, 1], [1, 2], [2, 3]],
    });
    endure(&mut play, 3.0);
    assert_at(&play, "man_1", 400.0, 0.0);
    play.game.signal("eyes", "TurnOn");
    let log = endure(&mut play, 7.0);
    assert!(
        !sounds(&log, SHOT).is_empty(),
        "{}",
        place_of(&play, "man_1")
    );
}

/// Without the cue they go on after the delay of their point. Whoever comes later follows them, and
/// `Deactivate` lets all of them stop.
#[test]
fn an_assault_takes_those_who_come_later() {
    let maker = thing(
        "npc_maker",
        "0 200 1",
        &[
            ("targetname", "maker"),
            ("StartDisabled", "1"),
            ("NPCType", "npc_metropolice"),
            ("NPCTargetname", "man_2"),
            ("additionalequipment", "weapon_pistol"),
            ("MaxNPCCount", "1"),
        ],
    );
    let like = [
        ("subject", POLICE),
        ("target", "!player"),
        ("disposition", "3"),
        ("StartActive", "1"),
    ];
    let mut place = rally("rally", "150 0 30", "far", "log,Rally,,0,-1");
    place.push(("assaultdelay", "2"));
    let things = [
        cop("man_1", "0 0 1", &[]),
        maker,
        thing("ai_relationship", "0 0 0", &like),
        assault(&[("assaultcue", "3"), ("StartActive", "1")]),
        place,
        point("far", "1200 0 20", &[("nevertimeout", "1")]),
    ];
    let mut play = play(AWAY, Vec::new(), &[], &things);
    play.wait(2.5);
    assert_at(&play, "man_1", 150.0, 0.0);
    play.wait(2.0);
    assert!(place_of(&play, "man_1").x > 300.0);
    play.game.signal("maker", "Spawn");
    play.wait(5.0);
    assert!(
        place_of(&play, "man_2").x > 250.0,
        "{}",
        place_of(&play, "man_2")
    );
    play.game.signal("assault", "Deactivate");
    play.wait(0.5);
    let before = place_of(&play, "man_2");
    play.wait(1.0);
    assert!(place_of(&play, "man_2").distance(before) < 5.0);
}

/// He runs past the player and shoots without stopping, until he is there. Then he stays there, though the
/// player gets away, and shoots from there.
#[test]
fn whoever_attacks_shoots_on_the_way_and_stays_at_the_point() {
    let things = [
        cop("man", "0 -250 1", &[("angles", "0 0 0")]),
        assault(&[("assaultcue", "3"), ("StartActive", "1")]),
        rally("rally", "150 -250 30", "end", "log,Rally,,0,-1"),
        point("end", "900 -250 20", &[("nevertimeout", "1")]),
    ];
    let mut play = play([500.0, 100.0, 0.0], Vec::new(), &[], &things);
    let mut on_the_way = 0;
    for _ in 0..80 {
        play.game.kit.health = 100.0;
        let before = place_of(&play, "man");
        let log = watch(&mut play, IDLE, 0.1);
        let moved = place_of(&play, "man").distance(before);
        if moved > 15.0 {
            on_the_way += sounds(&log, SHOT).len();
        }
    }
    assert!(on_the_way > 0);
    assert_at(&play, "man", 900.0, -250.0);
    let run = |play: &mut Play| {
        let mut shots = 0;
        for _ in 0..60 {
            play.game.kit.health = 100.0;
            shots += sounds(&watch(play, IDLE, 0.1), SHOT).len();
        }
        shots
    };
    assert!(run(&mut play) > 0);
    // Anybody else would come nearer now.
    play.player.teleport(
        DVec3::new(-400.0, -250.0, 0.0),
        DVec3::ZERO,
        &play.game.world,
    );
    assert!(run(&mut play) > 0);
    assert_at(&play, "man", 900.0, -250.0);
}

/// A point can say that whoever meets an enemy on the way there need not go on, and another one that he
/// crouches there.
#[test]
fn points_have_their_own_rules() {
    let things = [
        cop("man", "0 0 1", &[]),
        assault(&[("assaultcue", "3"), ("StartActive", "1")]),
        rally("rally", "0 0 30", "way", "log,Rally,,0,-1"),
        point(
            "way",
            "1500 0 20",
            &[("clearoncontact", "1"), ("nextassaultpoint", "low")],
        ),
        point(
            "low",
            "0 300 20",
            &[("nevertimeout", "1"), ("forcecrouch", "1")],
        ),
    ];
    let mut play = play([1000.0, 0.0, 0.0], Vec::new(), &[], &things);
    let id = play.game.find("man")[0];
    let height = |play: &Play| {
        let [min, max] = play.game.whereabouts(id).unwrap().bounds;
        max.z - min.z
    };
    let upright = height(&play);
    for _ in 0..80 {
        play.game.kit.health = 100.0;
        play.wait(0.1);
    }
    assert_at(&play, "man", 0.0, 300.0);
    assert!(height(&play) < upright - 10.0);
    // He shoots and loads there, and stays low.
    let near = DVec3::new(400.0, 250.0, 0.0);
    play.player.teleport(near, DVec3::ZERO, &play.game.world);
    let mut shots = 0;
    for _ in 0..4500 {
        play.game.kit.health = 100.0;
        shots += sounds(&watch(&mut play, IDLE, 0.01), SHOT).len();
        assert!(height(&play) < upright - 10.0);
    }
    assert!(shots > 20, "{shots}");
}

/// The table in 3.5: how long bursts and pauses are.
#[test]
fn a_standoff_tells_how_boldly_they_fight() {
    const SMG_SHOT: &str = "Weapon_SMG1.NPC_Single";
    let shots = |gun: &'static str, sound, more: &[Pairs]| {
        let keys = [
            ("targetname", "man"),
            ("angles", "0 180 0"),
            ("additionalequipment", gun),
            ("weapondrawn", "1"),
        ];
        let mut things = vec![thing(POLICE, "300 0 1", &keys)];
        things.extend(more.iter().cloned());
        let mut play = play([0.0; 3], Vec::new(), &[], &things);
        let mut log = Vec::new();
        for _ in 0..400 {
            play.game.kit.health = 100.0;
            log.extend(watch(&mut play, IDLE, 0.1));
        }
        sounds(&log, sound)
    };
    let standoff = |number, active| {
        let keys = [
            ("targetname", "standoff"),
            ("actor", "man"),
            ("Aggressiveness", number),
            ("StartActive", active),
        ];
        thing("ai_goal_standoff", "0 0 0", &keys)
    };
    // How many shots follow each other so quickly, and the pauses between them. The last round of a
    // magazine cuts a burst off, and then he loads.
    let check =
        |shots: &[f64], (every, clip): (f64, usize), burst: fn(usize) -> bool, pause: [f64; 2]| {
            let mut bursts = Vec::new();
            let mut count = 1;
            for (number, pair) in (1..).zip(shots.windows(2)) {
                let time = pair[1] - pair[0];
                if number % clip == 0 {
                    count = 1;
                } else if time < every + 0.02 {
                    count += 1;
                } else {
                    let fits = (pause[0] - 0.01..pause[1] + 0.35).contains(&time);
                    assert!(fits, "{time} in {shots:?}");
                    bursts.push(count);
                    count = 1;
                }
            }
            let fits = |count: &usize| burst(*count);
            assert!(bursts.len() > 1 && bursts.iter().all(fits), "{bursts:?}");
        };
    let pistol = |more: &[Pairs]| shots("weapon_pistol", SHOT, more);
    let smg = |more: &[Pairs]| shots("weapon_smg1", SMG_SHOT, more);
    let few = |count| (1..=3).contains(&count);
    let some = |count| (3..=5).contains(&count);
    let usual = |count| (2..=7).contains(&count);
    let many = |count| (7..=15).contains(&count);
    // Two of them seem to be one after the shortest pause.
    let bold = |count| count % 10 == 0;
    const PISTOL: (f64, usize) = (0.3, 18);
    const SMG: (f64, usize) = (0.1, 45);
    check(&pistol(&[standoff("0", "1")]), PISTOL, few, [5.0, 9.0]);
    check(&pistol(&[standoff("1", "1")]), PISTOL, few, [2.0, 5.0]);
    check(&pistol(&[standoff("3", "1")]), PISTOL, some, [1.0, 2.0]);
    // Without a goal as at the middle step.
    check(&smg(&[standoff("0", "0")]), SMG, usual, [1.0, 2.0]);
    check(&smg(&[standoff("2", "1")]), SMG, usual, [1.0, 2.0]);
    check(&smg(&[standoff("3", "1")]), SMG, many, [1.0, 2.0]);
    check(&smg(&[standoff("4", "1")]), SMG, bold, [0.1, 1.0]);
    // A signal changes that later.
    let told = [("OnMapSpawn", "standoff,SetAggressiveness,4,0.2,-1")];
    let told = [standoff("0", "1"), thing("logic_auto", "0 0 0", &told)];
    check(&smg(&told), SMG, bold, [0.1, 1.0]);
}

/// He hangs in the air and does nothing until the signal comes. Then he slides down and fights.
#[test]
fn a_policeman_comes_down_on_a_rope() {
    let things = [cop(
        "man",
        "300 0 400",
        &[
            ("angles", "0 180 0"),
            ("waitingtorappel", "1"),
            ("OnRappelTouchdown", "log,Down,,0,-1"),
        ],
    )];
    let mut play = play([0.0; 3], Vec::new(), &[], &things);
    let log = watch(&mut play, IDLE, 3.0);
    assert_eq!(alerts(&log), 0);
    assert_near(place_of(&play, "man").z, 400.0, 1e-9);
    play.game.signal("man", "BeginRappel");
    play.wait(1.0);
    let height = place_of(&play, "man").z;
    assert!((50.0..350.0).contains(&height), "{height}");
    assert_eq!(play.count("log.down()"), 0);
    let log = watch(&mut play, IDLE, 5.0);
    assert_eq!(play.count("log.down()"), 1);
    assert_near(place_of(&play, "man").z, 0.0, 0.1);
    assert!(!sounds(&log, SHOT).is_empty());
    assert_in_the_open(&mut play);

    // Three of them at the same place, as makers create them. Nobody lands on somebody else.
    let hangs = |name| cop(name, "300 0 400", &[PEACE, ("waitingtorappel", "1")]);
    let names = ["one", "two", "three"];
    let mut squad = common_play(&names.map(hangs));
    for name in names {
        squad.game.signal(name, "BeginRappel");
        squad.wait(1.0);
    }
    squad.wait(5.0);
    for (a, b) in [(0, 1), (0, 2), (1, 2)] {
        let far = place_of(&squad, names[a]).distance(place_of(&squad, names[b]));
        assert!((30.0..100.0).contains(&far), "{far}");
    }
    assert_in_the_open(&mut squad);
}

fn common_play(things: &[Pairs]) -> Play {
    play([0.0; 3], Vec::new(), &[], things)
}

/// Somebody stands in the narrow part of the way. The attacker goes around, and through nobody.
#[test]
fn an_attacker_walks_around_a_friend_who_stands_in_the_way() {
    let things = [
        cop("man", "0 0 1", &[PEACE]),
        cop("friend", "150 0 1", &[PEACE]),
        assault(&[("assaultcue", "3"), ("StartActive", "1")]),
        rally("rally", "50 0 30", "end", "log,Rally,,0,-1"),
        point("end", "400 0 20", &[("nevertimeout", "1")]),
    ];
    let mut play = play(AWAY, Vec::new(), &[], &things);
    let node = |x: f32, y: f32| Some([x, y, 0.0]);
    play.game.timing.graph = Some(headwater_formats::graph::Graph {
        nodes: vec![node(80.0, 70.0), node(230.0, 70.0)],
        links: vec![[0, 1]],
    });
    let mut aside = 0.0_f64;
    for _ in 0..70 {
        play.wait(0.1);
        let own = place_of(&play, "man");
        aside = aside.max(own.y);
        let far = own.distance(place_of(&play, "friend"));
        assert!(far > 12.0, "{far}");
    }
    assert!(aside > 40.0, "{aside}");
    assert_at(&play, "man", 400.0, 0.0);
}

/// Whoever is killed in an attack leaves the point to the next one.
#[test]
fn a_point_is_free_again_when_its_owner_dies() {
    let wall: Boxes = Vec::new();
    let things = [
        cop("man_1", "0 0 1", &[PEACE]),
        cop("man_2", "0 100 1", &[PEACE]),
        assault(&[("assaultcue", "1"), ("StartActive", "1")]),
        rally("rally", "150 0 30", "end", "log,Rally,,0,-1"),
        point("end", "400 0 20", &[("nevertimeout", "1")]),
    ];
    let mut play = play(AWAY, wall, &[], &things);
    play.wait(3.0);
    let first: Id = play.game.find("man_1")[0];
    hit(&mut play, first, 100.0, harm::BULLET);
    play.wait(3.0);
    play.game.signal("assault", "BeginAssault");
    play.wait(5.0);
    assert_at(&play, "man_2", 400.0, 0.0);
}

/// A wall of the map that is none for policemen: they attack through it, and the player stays outside.
#[test]
fn policemen_walk_through_walls_that_leave_them_out() {
    let wall: Boxes = vec![[[200.0, -600.0, 0.0], [210.0, 600.0, 200.0]]];
    // Of the brush, and of a wall that never moves.
    let go = |excluded: &'static str, stops_only_player: [bool; 2]| {
        let brush = [
            ("model", "*1"),
            ("excludednpc", excluded),
            ("Solidity", "2"),
        ];
        let things = [
            thing("func_brush", "0 0 0", &brush),
            cop("man", "0 0 1", &[PEACE]),
            assault(&[("assaultcue", "3"), ("StartActive", "1")]),
            rally("rally", "50 0 30", "end", "log,Rally,,0,-1"),
            point("end", "500 0 20", &[("nevertimeout", "1")]),
        ];
        let models = std::slice::from_ref(&wall);
        let fixed: Boxes = vec![[[300.0, -600.0, 0.0], [310.0, 600.0, 200.0]]];
        let mut map = map(fixed, models, &things);
        // The first one is the lid that every map of these tests has.
        let last = map.brushes.len() - 1;
        for (number, own) in [last, 1].into_iter().zip(stops_only_player) {
            if own {
                map.brushes[number].contents = 0x10000;
            }
        }
        let mut play = play_map([100.0, 100.0, 0.0], map);
        play.wait(6.0);
        play.run(common::walk(0.0), 2.0);
        assert!(play.player.feet().x < 200.0);
        place_of(&play, "man").x
    };
    let x = go(POLICE, [false, true]);
    assert!(x > 475.0, "{x}");
    assert!(go("npc_zombie", [false, true]) < 200.0);
    let x = go("", [true, true]);
    assert!(x > 475.0, "{x}");
    assert!(go("", [true, false]) < 300.0);
}

/// Whatever a damaged map says about policemen, their goals and points: no number is broken, nobody gets
/// into a wall, and the player stays free.
#[test]
fn goals_that_make_no_sense_do_no_harm() {
    /// 3000 of them found nothing either.
    const MAPS: usize = 40;
    const CLASSES: [&str; 9] = [
        POLICE,
        POLICE,
        POLICE,
        ZOMBIE,
        "ai_goal_assault",
        "ai_goal_standoff",
        "assault_rallypoint",
        "assault_assaultpoint",
        "info_node_hint",
    ];
    const NAMES: [&str; 6] = ["a", "b", "a*", "", "!player", "npc_metropolice"];
    const NAME_KEYS: [&str; 9] = [
        "targetname",
        "actor",
        "rallypoint",
        "assaultpoint",
        "nextassaultpoint",
        "hintgroup",
        "group",
        "squadname",
        "relationship",
    ];
    const NUMBERS: [&str; 10] = ["0", "1", "1", "-1", "3", "100", "0.5", "1e30", "nan", "x"];
    const NUMBER_KEYS: [&str; 18] = [
        "StartActive",
        "StartActive",
        "assaultcue",
        "assaulttimeout",
        "assaultdelay",
        "nevertimeout",
        "clearoncontact",
        "allowdiversion",
        "allowdiversionradius",
        "forcecrouch",
        "Aggressiveness",
        "weapondrawn",
        "manhacks",
        "waitingtorappel",
        "hinttype",
        "priority",
        "spawnflags",
        "sleepstate",
    ];
    const WEAPONS: [&str; 5] = [
        "weapon_pistol",
        "weapon_smg1",
        "weapon_stunstick",
        "weapon_frag",
        "0",
    ];
    const PLACES: [&str; 8] = [
        "200 0 1",
        "0 250 1",
        "-200 60 1",
        "300 -200 200",
        "-90 -300 5",
        "1e6 0 0",
        "0 0 -500",
        "3e38 0 1",
    ];
    const INPUTS: [&str; 9] = [
        "Activate",
        "Deactivate",
        "BeginAssault",
        "BeginRappel",
        "EnableManhackToss",
        "SetHealth",
        "SetRelationship",
        "Wake",
        "Kill",
    ];
    const OUTPUTS: [&str; 5] = [
        "OnMapSpawn",
        "OnArrival",
        "OnAssaultClear",
        "OnFoundPlayer",
        "OnRappelTouchdown",
    ];
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut random = move |limit: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 16) as usize % limit
    };
    let (mut shots, mut told) = (0, 0);
    for _ in 0..MAPS {
        let things: Vec<Pairs> = (0..16)
            .map(|_| {
                let mut pairs = vec![
                    ("classname", CLASSES[random(CLASSES.len())]),
                    ("origin", PLACES[random(PLACES.len())]),
                    ("targetname", NAMES[random(2)]),
                    ("additionalequipment", WEAPONS[random(WEAPONS.len())]),
                ];
                for _ in 0..random(8) {
                    let name = random(2) == 0;
                    pairs.push(if name {
                        (NAME_KEYS[random(9)], NAMES[random(6)])
                    } else {
                        (NUMBER_KEYS[random(18)], NUMBERS[random(10)])
                    });
                }
                for _ in 0..random(4) {
                    let signal = format!(
                        "{},{},1,0.{},-1",
                        NAMES[random(6)],
                        INPUTS[random(9)],
                        random(9)
                    );
                    pairs.push((OUTPUTS[random(5)], signal.leak()));
                }
                pairs
            })
            .collect();
        let wall = vec![[
            [100.0, -100.0, 0.0],
            [116.0, 200.0, [60.0, 200.0][random(2)]],
        ]];
        let mut play = play([0.0; 3], wall, &[], &things);
        play.game.is_traced = false;
        for name in ["a", "b"] {
            play.game.signal(name, "Activate");
            play.game.signal(name, "BeginAssault");
        }
        for _ in 0..40 {
            play.game.kit.health = 100.0;
            let log = watch(&mut play, common::look(0.0, 40.0, 0.3), 0.1);
            shots += sounds(&log, SHOT).len();
            told += log.len();
            let enemies: Vec<_> = play.game.enemies().collect();
            for (_, class, feet, body) in enemies {
                assert!(!feet.is_nan(), "{class} at {feet}");
                // The map can put them anywhere, but nobody walks into the wall.
                let is_there = feet.is_finite() && feet.z.abs() < 1.0 && feet.length() < 1000.0;
                let is_free = play
                    .game
                    .without_people(|game| game.world.is_free(body, feet));
                assert!(!is_there || is_free, "{class} at {feet}");
            }
        }
    }
    // They did do something.
    assert!(shots > MAPS / 4 && told > MAPS, "{shots} {told}");
}

/// There is no way to the point, but the map waits for the signal from there.
#[test]
fn a_point_that_nobody_can_reach_counts_after_a_while() {
    let wall: Boxes = vec![[[200.0, -2000.0, 0.0], [210.0, 2000.0, 200.0]]];
    let things = [
        cop("man", "0 0 1", &[PEACE]),
        assault(&[("assaultcue", "3"), ("StartActive", "1")]),
        rally("rally", "50 0 30", "end", "log,Rally,,0,-1"),
        point("end", "500 0 20", &[("OnArrival", "log,End,,0,-1")]),
    ];
    let mut play = play(AWAY, wall, &[], &things);
    play.wait(9.0);
    assert_eq!((play.count("log.rally()"), play.count("log.end()")), (1, 0));
    play.wait(6.0);
    assert_eq!(play.count("log.end()"), 1);
    assert!(place_of(&play, "man").x < 200.0);
}

/// `docs/behaviour/enemies.md`, 3.6. The foe stands far away, out of the reach of his pistol, and the
/// points of the policeman are around him.
#[test]
fn points_hold_somebody_only_if_the_map_says_so() {
    let goes = |keys: &[(&'static str, &'static str)], more: &[Pairs]| {
        let hint = |place| thing("info_node_hint", place, &[("group", "home")]);
        let mut things = vec![
            cop("man", "0 0 1", keys),
            hint("0 0 1"),
            hint("0 100 1"),
            hint("60 -80 1"),
        ];
        things.extend(more.iter().cloned());
        let mut play = play([1600.0, 0.0, 0.0], Vec::new(), &[], &things);
        endure(&mut play, 6.0);
        place_of(&play, "man").x > 300.0
    };
    const LOOKS: (&str, &str) = ("angles", "0 0 0");
    const HOME: (&str, &str) = ("hintgroup", "home");
    const BOUND: (&str, &str) = ("hintlimiting", "1");
    assert!(goes(&[LOOKS], &[]));
    assert!(goes(&[LOOKS, HOME], &[]));
    assert!(!goes(&[LOOKS, HOME, BOUND], &[]));
    // Nobody freezes for points that the map does not have.
    assert!(goes(&[LOOKS, ("hintgroup", "nowhere"), BOUND], &[]));
    // A signal gives him other points, or sets him free.
    let change = |keys: &[(&'static str, &'static str)]| {
        let own = [("targetname", "change")];
        let start = [("OnMapSpawn", "change,Activate,,0.5,-1")];
        [
            thing("ai_changehintgroup", "0 0 0", &[&own, keys].concat()),
            thing("logic_auto", "0 0 0", &start),
        ]
    };
    let held = [LOOKS, HOME, BOUND];
    let by_name = ("searchname", "ma*");
    assert!(goes(&held, &change(&[by_name])));
    assert!(!goes(&held, &change(&[("searchname", "other")])));
    let by_class = [("searchtype", "1"), ("searchname", "npc_metropolice")];
    assert!(goes(&held, &change(&by_class)));
    let by_group = [("searchtype", "2"), ("searchname", "home")];
    assert!(goes(&held, &change(&by_group)));
    assert!(!goes(
        &held,
        &change(&[("searchtype", "2"), ("searchname", "away")])
    ));
    let far = [by_name, ("radius", "50"), ("origin", "300 0 0")];
    assert!(goes(&held, &change(&far)), "the first origin counts");
    let given = [by_name, ("newhintgroup", "home"), BOUND];
    assert!(!goes(&[LOOKS], &change(&given)));
}

/// `assaulttolerance`: so near counts as there, 36 units if the point does not say it. He makes the
/// last steps all the same. `assaultgroup` holds only as long as the attack.
#[test]
fn a_point_is_reached_before_he_stands_on_it() {
    let arrives = |more: &[(&'static str, &'static str)]| {
        let own = [("nevertimeout", "1"), ("OnArrival", "log,There,,0,-1")];
        let things = [
            cop("man", "0 0 1", &[PEACE]),
            assault(&[("assaultcue", "3"), ("StartActive", "1")]),
            rally("rally", "0 0 30", "way", "log,Rally,,0,-1"),
            point("way", "600 0 20", &[more, &own].concat()),
        ];
        let mut play = play(AWAY, Vec::new(), &[], &things);
        while play.count("log.there()") == 0 {
            assert!(play.game.time(1.0) < 20.0, "he does not come");
            play.wait(0.01);
        }
        let there = place_of(&play, "man").x;
        play.wait(2.0);
        assert_at(&play, "man", 600.0, 0.0);
        600.0 - there
    };
    assert_near(arrives(&[]), 34.0, 3.0);
    assert_near(arrives(&[("assaulttolerance", "100")]), 98.0, 3.0);
}

/// 3.7: how somebody in a standoff changes his place. One who may leave his cover comes nearer.
#[test]
fn in_a_standoff_they_come_nearer_unless_they_shall_stay() {
    let comes = |stays: &'static str| {
        let keys = [
            ("actor", "man"),
            // Three bursts of one to three shots.
            ("Aggressiveness", "1"),
            ("StartActive", "1"),
            ("stayatcover", stays),
        ];
        // Something to hide behind, 200 nearer to the player.
        let cover = [("hinttype", "100")];
        let things = [
            cop("man", "480 0 1", &[("angles", "0 180 0")]),
            thing("ai_goal_standoff", "0 0 0", &keys),
            thing("info_node_hint", "280 60 1", &cover),
        ];
        let wall: Boxes = vec![[[250.0, 30.0, 0.0], [260.0, 90.0, 60.0]]];
        let mut play = play([0.0; 3], wall, &[], &things);
        let mut shots = 0;
        // Before he has to load, for which he may hide too.
        while shots < 17 {
            shots += sounds(&endure(&mut play, 0.1), SHOT).len();
            assert!(play.game.time(1.0) < 60.0, "{shots}");
            if place_of(&play, "man").x < 320.0 {
                return true;
            }
        }
        false
    };
    assert!(!comes("1"), "stays");
    assert!(comes("0"), "comes");
}

/// 3.8: the rope is there while he slides, from 61 above where he hung to his back, and a loose end below.
/// Then it falls and is gone. He gets slower before the floor, and shoots on the way.
#[test]
fn a_rope_is_seen_while_somebody_comes_down() {
    let keys = [("angles", "0 180 0"), ("waitingtorappel", "1")];
    let mut play = play([0.0; 3], Vec::new(), &[], &[cop("man", "300 0 900", &keys)]);
    play.wait(0.5);
    let rope = |play: &Play| {
        let seen = play.game.placed(1.0).filter(|own| {
            let name = headwater_world::ropes::parts(1);
            name.iter().any(|name| play.game.find(name) == [own.id])
        });
        seen.count()
    };
    let end = |play: &Play, n: usize| {
        let [hook, _] = headwater_world::ropes::parts(1);
        let [belt, end] = headwater_world::ropes::ends(1);
        place_of(play, &[hook, belt, end][n])
    };
    assert_eq!(rope(&play), 0);
    play.game.signal("man", "BeginRappel");
    let log = watch(&mut play, IDLE, 1.5);
    assert_eq!(rope(&play), 2);
    let man = place_of(&play, "man");
    assert_eq!(end(&play, 0), DVec3::new(300.0, 0.0, 961.0));
    assert_near(end(&play, 1).z - man.z, 61.0, 1e-6);
    assert_near(end(&play, 1).z - end(&play, 2).z, 100.0, 1e-6);
    let mut log = log;
    let mut slowest = f64::MAX;
    let mut before = man.z;
    while place_of(&play, "man").z > 1.0 {
        log.extend(watch(&mut play, IDLE, 0.01));
        let now = place_of(&play, "man").z;
        if now > 2.0 {
            slowest = slowest.min((before - now) * 100.0);
        }
        before = now;
    }
    assert!((100.0..120.0).contains(&slowest), "{slowest}");
    assert!(!sounds(&log, SHOT).is_empty(), "he shoots on the way");
    play.wait(0.2);
    assert_eq!((rope(&play), end(&play, 0).z), (1, 961.0));
    play.wait(0.8);
    assert!(end(&play, 0).z < 900.0);
    play.wait(1.5);
    assert_eq!(rope(&play), 0);
}

/// Killed on the way he falls, and so does the rope.
#[test]
fn whoever_dies_on_a_rope_lets_it_go() {
    let keys = [("waitingtorappel", "1")];
    let mut play = play(AWAY, Vec::new(), &[], &[cop("man", "300 0 900", &keys)]);
    play.wait(0.1);
    play.game.signal("man", "BeginRappel");
    play.wait(1.0);
    let id = play.game.find("man")[0];
    hit(&mut play, id, 100.0, harm::BULLET);
    play.wait(2.5);
    let [above, below] = headwater_world::ropes::parts(1).map(|name| play.game.find(&name)[0]);
    let seen = play
        .game
        .placed(1.0)
        .filter(|own| [above, below].contains(&own.id));
    assert_eq!(seen.count(), 0);
}
