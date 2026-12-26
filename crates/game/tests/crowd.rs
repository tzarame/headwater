//! People who queue, keep a post or walk along a path. `docs/behaviour/acting.md`, 7.3 to 7.5.

mod common;
#[path = "common/stage.rs"]
mod stage;

use common::{Play, assert_close, assert_near};
use glam::DVec3;
use headwater_game::Event;
use headwater_world::objects::{PACKAGE, SHOVE};
use headwater_world::occupations::Occupation;
use headwater_world::timing::Body;
use stage::{Pairs, Stage, auto, citizen, script};

fn point(class: &'static str, name: &'static str, origin: &'static str) -> Pairs {
    vec![
        ("classname", class),
        ("targetname", name),
        ("origin", origin),
    ]
}

fn with(mut entity: Pairs, more: &[(&'static str, &'static str)]) -> Pairs {
    entity.extend_from_slice(more);
    entity
}

/// Ann, Bob and Cem in this order, who become the first three of a queue 50 units apart. The front is
/// at 0 0 0, the exit to the left of it.
fn queue(signals: &[&'static str], more: &[(&'static str, &'static str)]) -> Play {
    let hint = |name, origin| {
        let more = [("hintactivity", "Sit"), ("angles", "0 90 0")];
        with(point("info_node_hint", name, origin), &more)
    };
    let mut start = vec![
        "line,Activate,,0,-1",
        "line,ForceNPCToActBusy,ann one,0,-1",
        "line,ForceNPCToActBusy,bob two,0.1,-1",
        "line,ForceNPCToActBusy,cem Three,0.2,-1",
        "line,ForceNPCToActBusy,nobody four,0.2,-1",
    ];
    start.extend(signals);
    let line = [
        ("node01", "one"),
        ("node02", "two"),
        ("node03", "three"),
        ("node04", "four"),
        ("node_exit", "exit"),
        ("OnNPCStartedLeavingQueue", "log,Goes,,0,-1"),
        ("OnNPCLeftQueue", "log,Left,,0,-1"),
        ("OnNPCLeftQueue", "!activator,FireUser1,,0,-1"),
        ("OnQueueMoved", "log,Moved,,0,-1"),
    ];
    Stage::default().play(&[
        auto(&start),
        with(citizen("ann", "-20 0 0"), &[("OnUser1", "log,Ann,,0,-1")]),
        citizen("bob", "-60 0 0"),
        citizen("cem", "-120 0 0"),
        hint("one", "0 0 8"),
        hint("two", "-50 0 8"),
        hint("three", "-100 0 8"),
        hint("four", "-150 0 8"),
        point("info_target", "exit", "0 100 8"),
        with(
            with(point("ai_goal_actbusy_queue", "line", "0 0 90"), &line),
            more,
        ),
    ])
}

fn at(play: &Play, entity: usize) -> f64 {
    play.seen(entity)[0].origin.x
}

fn shown(play: &Play, entity: usize) -> Option<&str> {
    play.seen(entity)[0].movement.map(|(name, _)| name)
}

#[test]
fn a_queue_moves_up_when_the_first_one_leaves() {
    let mut play = queue(&["line,MoveQueueUp,,3,-1", "line,MoveQueueUp,,8,-1"], &[]);
    play.wait(2.0);
    for (entity, x) in [(2, 0.0), (3, -50.0), (4, -100.0)] {
        assert_near(at(&play, entity), x, 0.05);
        // In their places they look where the map says, and do what it says.
        assert_near(play.yaw(entity), 90.0, 0.01);
        assert_eq!(shown(&play, entity), Some("sit"));
    }
    play.wait(3.0);
    // Both come when she has made a step, and tell who it is.
    let left = play.heard("log.left(ann)");
    assert_near(left[0], 3.1, 0.06);
    assert_eq!(play.heard("log.goes()"), left);
    assert_eq!(play.heard("log.ann()"), left);
    // Half a second later she is far enough away for the schedule of the station.
    assert_close(play.seen(2)[0].origin, [0.0, 100.0, 0.0], 0.05);
    assert_eq!(shown(&play, 2), None);
    for (entity, x) in [(3, 0.0), (4, -50.0)] {
        assert_near(at(&play, entity), x, 0.05);
        assert_eq!(shown(&play, entity), Some("sit"));
    }
    assert_eq!(play.count("log.moved(2)"), 1);
    // Ann still stands there and is in his way for a second.
    play.wait(6.0);
    assert_eq!(play.count("log.left(bob)"), 1);
    assert_near(at(&play, 4), 0.0, 0.05);
}

/// Scenario of the food on `d1_trainstation_02`.
#[test]
fn whoever_is_in_front_finishes_there_and_the_others_wait() {
    let more = [("mustreachfront", "1")];
    let signals = ["line,MoveQueueUp,,3,-1", "line,ForceThisNPCToLeave,,0,-1"];
    let mut play = queue(&signals[..1], &more);
    let desk = Occupation {
        stay: Some("wave".to_owned()),
        leave: Some("take".to_owned()),
        ..Occupation::default()
    };
    play.game.timing.occupations.insert("sit".to_owned(), desk);
    let mut body = Body::default();
    body.holds.push(PACKAGE.to_owned());
    play.game.timing.bodies.insert(2, body);
    play.wait(2.5);
    assert_eq!([2, 3].map(|n| shown(&play, n)), [Some("wave"); 2]);
    play.wait(1.9);
    assert_eq!(play.heard("log.goes()"), [3.01]);
    // What she takes is in her hand from its moment on, and has a name of its own.
    assert_eq!(shown(&play, 2), Some("take"));
    assert_eq!(
        (play.seen(2)[0].holds, play.game.find("ann_weapon").len()),
        (None, 0)
    );
    play.wait(0.2);
    assert_eq!(play.seen(2)[0].holds, Some(PACKAGE));
    assert_eq!(play.game.find("ann_weapon").len(), 1);
    // Nobody comes nearer before she sets out.
    assert_near(at(&play, 3), -50.0, 0.05);
    assert_eq!(play.count("log.left(ann)"), 0);
    play.wait(2.0);
    assert_near(play.heard("log.left(ann)")[0], 5.1, 0.06);
    assert_near(at(&play, 3), 0.0, 0.05);
}

#[test]
fn calls_wait_until_the_queue_stands() {
    let calls = ["line,MoveQueueUp,,3,-1"; 3];
    let mut play = queue(&calls, &[]);
    play.wait(3.3);
    assert_eq!(play.count("log.goes()"), 1);
    play.wait(8.0);
    let goes = play.heard("log.goes()");
    assert!(
        goes.len() == 3 && goes[1] - goes[0] > 0.5 && goes[2] - goes[1] > 0.5,
        "{goes:?}"
    );
    let moved = ["log.moved(2)", "log.moved(1)", "log.moved(0)"].map(|told| play.count(told));
    assert_eq!(moved, [1; 3]);
    // While nobody is in front one is enough.
    let calls = ["line,MoveQueueUp,,0.05,-1", "line,MoveQueueUp,,0.1,-1"];
    let mut play = queue(&calls, &[("mustreachfront", "1")]);
    play.wait(9.0);
    assert_eq!(play.count("log.goes()"), 1);
}

#[test]
fn nobody_goes_where_the_player_stands_in_a_queue() {
    let signals = [
        "line,PlayerStartedBlocking,2,2,-1",
        "line,MoveQueueUp,,3,-1",
        "line,PlayerStoppedBlocking,2,6,-1",
    ];
    let mut play = queue(&signals, &[]);
    play.wait(6.0);
    assert_near(at(&play, 3), 0.0, 0.05);
    assert_near(at(&play, 4), -100.0, 0.05);
    play.wait(2.0);
    assert_near(at(&play, 4), -50.0, 0.05);
}

#[test]
fn a_queue_can_wait_until_the_first_one_is_in_front() {
    let goes = |more: &[_]| {
        let mut play = queue(&["line,MoveQueueUp,,0.05,-1"], more);
        play.wait(4.0);
        play.heard("log.goes()")
    };
    assert_near(goes(&[])[0], 0.15, 0.06);
    let goes = goes(&[("mustreachfront", "1")]);
    assert!((0.5..1.5).contains(&goes[0]), "{goes:?}");
}

#[test]
fn whoever_is_led_away_or_gone_is_no_part_of_a_queue() {
    let act = "act,BeginSequence,,3,-1";
    let signals = ["ann,Kill,,2,-1", "line,MoveQueueUp,,2.5,-1", act];
    let mut play = queue(&signals, &[]);
    play.wait(2.4);
    // Everybody moves up without a word.
    assert!(at(&play, 3) > -45.0);
    play.wait(4.0);
    assert_eq!(play.count("log.goes()"), 1);
    assert_near(at(&play, 4), 0.0, 0.05);
}

/// Bob at his post, 200 units ahead of where he stands at first, and the player.
fn post(player: [f64; 3], signals: &[&'static str], keys: &[(&'static str, &'static str)]) -> Play {
    let goal = [
        ("policeradius", "120"),
        ("angles", "0 180 0"),
        ("OnFirstWarning", "log,First,,0,-1"),
        ("OnSecondWarning", "log,Second,,0,-1"),
        ("OnLastWarning", "log,Last,,0,-1"),
    ];
    Stage {
        feet: player,
        // Behind it nobody sees the player.
        walls: vec![[[180.0, 100.0, 0.0], [220.0, 110.0, 200.0]]],
        ..Stage::default()
    }
    .play(&[
        auto(signals),
        citizen("bob", "0 0 0"),
        with(
            with(point("ai_goal_police", "goal", "200 0 8"), &goal),
            keys,
        ),
        point("ai_goal_police", "other", "0 0 8"),
        script("act", "bob", "0 0 0", &[("spawnflags", "4")]),
    ])
}

#[test]
fn a_guard_goes_to_the_post_and_watches_the_player() {
    let mut play = post([400.0, 200.0, 0.0], &["bob,SetPoliceGoal,Goal,0,-1"], &[]);
    play.wait(3.0);
    assert_close(play.seen(2)[0].origin, [200.0, 0.0, 0.0], 0.05);
    assert_near(play.yaw(2), 45.0, 1.0);
    let mut play = post([200.0, 200.0, 0.0], &["bob,SetPoliceGoal,goal,0,-1"], &[]);
    play.wait(3.5);
    assert_near(play.yaw(2).abs(), 180.0, 0.1);
}

#[test]
fn a_guard_warns_whoever_comes_too_near() {
    let near = [200.0, -50.0, 0.0];
    let mut play = post(near, &["bob,SetPoliceGoal,goal,0,-1"], &[]);
    let warnings =
        |play: &Play| ["log.first()", "log.second()", "log.last()"].map(|s| play.heard(s));
    play.wait(2.0);
    assert_eq!(play.count("log.first()"), 0);
    play.wait(1.0);
    assert_eq!(shown(&play, 2), Some(SHOVE));
    play.wait(0.8);
    assert_eq!(shown(&play, 2), None);
    play.wait(6.0);
    let [first, second, last] = warnings(&play);
    assert_eq!([first.len(), second.len(), last.len()], [1, 1, 1]);
    assert_near(second[0] - first[0], 2.0, 0.011);
    assert_near(last[0] - second[0], 2.0, 0.011);
    // It begins anew when the player comes back.
    play.player.teleport(
        [200.0, -300.0, 0.0].into(),
        glam::DVec3::ZERO,
        &play.game.world,
    );
    play.wait(0.1);
    play.player
        .teleport(near.into(), glam::DVec3::ZERO, &play.game.world);
    play.wait(0.1);
    assert_eq!(warnings(&play).map(|heard| heard.len()), [2, 1, 1]);
}

#[test]
fn a_guard_pushes_the_player_away_without_harm() {
    let guard = |feet: [f64; 3], walls: common::Boxes, radius| {
        let goal = [("policeradius", radius), ("angles", "0 180 0")];
        let goal = with(point("ai_goal_police", "goal", "200 0 8"), &goal);
        let stage = Stage {
            feet,
            walls,
            ..Stage::default()
        };
        let set = auto(&["bob,SetPoliceGoal,goal,0,-1"]);
        stage.play(&[set, citizen("bob", "200 0 0"), goal])
    };
    let shoved = |player: [f64; 3], walls, radius| {
        let mut play = guard([170.0, -60.0, 0.0], walls, radius);
        // He looks at the player before.
        play.wait(1.0);
        play.player
            .teleport(player.into(), DVec3::ZERO, &play.game.world);
        let (mut sounds, mut since) = (Vec::new(), 0);
        for step in 0..180 {
            play.step(common::IDLE, false);
            if shown(&play, 2) != Some(SHOVE) {
                since = step;
            }
            let is_sound = |event: &&(u32, Event)| matches!(&event.1, Event::Plays(name) if name.ends_with("Shove"));
            sounds.extend(
                play.game
                    .events()
                    .iter()
                    .filter(is_sound)
                    .map(|_| step - since),
            );
        }
        let look = play.jumps.iter().filter_map(|jump| jump.look).next();
        assert_eq!(play.game.kit.health, 100.0);
        (play.player.feet(), sounds, look)
    };
    let (feet, sounds, look) = shoved([200.0, -50.0, 0.0], Vec::new(), "60");
    assert_close(feet, [200.0, -98.0, 0.0], 3.0);
    assert_eq!(look, Some([-3.0, 0.0]));
    // Not before the hand is there, after 0.37 seconds.
    assert!(
        sounds.len() == 1 && (30..=38).contains(&sounds[0]),
        "{sounds:?}"
    );
    // Not into a wall.
    let wall = vec![[[100.0, -100.0, 0.0], [300.0, -80.0, 100.0]]];
    let (feet, ..) = shoved([200.0, -50.0, 0.0], wall, "60");
    let half = headwater_movement::PLACEHOLDERS.width / 2.0;
    assert_close(feet, [200.0, -80.0 + half, 0.0], 0.1);
    // Whoever is only warned from farther away is not reached.
    let far = DVec3::new(200.0, -100.0, 0.0);
    let (feet, ..) = shoved(far.into(), Vec::new(), "120");
    assert_close(feet, far.into(), 0.1);
    // Nor is whoever stands at his side when he begins.
    let beside = [200.0, -50.0, 0.0];
    let mut play = guard(beside, Vec::new(), "60");
    play.wait(1.0);
    assert_eq!(shown(&play, 2), Some(SHOVE));
    assert_close(play.player.feet(), beside, 0.1);
}

#[test]
fn a_post_ends_with_another_one_and_some_are_never_left() {
    let place = |signals: &[_], keys: &[_]| {
        let mut play = post([200.0, -50.0, 0.0], signals, keys);
        play.wait(10.0);
        (at(&play, 2).round(), play.count("log.last()"))
    };
    let goal = "bob,SetPoliceGoal,goal,0,-1";
    assert_eq!(
        place(&[goal, "bob,SetPoliceGoal,other,4,-1"], &[]),
        (0.0, 0)
    );
    assert_eq!(place(&[goal, "bob,SetPoliceGoal,,4,-1"], &[]), (200.0, 0));
    // After the script he goes back only with bit 4.
    let act = "act,BeginSequence,,3,-1";
    assert_eq!(place(&[goal, act], &[]), (0.0, 0));
    assert_eq!(place(&[goal, act], &[("spawnflags", "4")]).0, 200.0);
}

#[test]
fn a_schedule_leads_somebody_along_a_path() {
    let corner = |name, origin, more: &[_]| with(point("path_corner", name, origin), more);
    let go = |kind: &'static str, radius: &'static str| {
        let order = [
            ("schedule", kind),
            ("m_iszEntity", "npc_citizen"),
            ("m_flRadius", radius),
            ("goalent", "first"),
        ];
        let mut play = Stage::default().play(&[
            auto(&["order,StartSchedule,,0,-1"]),
            citizen("ann", "0 0 0"),
            citizen("bob", "0 150 0"),
            corner(
                "first",
                "200 0 8",
                &[("target", "second"), ("OnPass", "log,One,,0,-1")],
            ),
            corner(
                "second",
                "200 200 8",
                &[
                    ("OnPass", "log,Two,,0,-1"),
                    ("OnPass", "!activator,Kill,,0,-1"),
                ],
            ),
            // Mappers hang it above the heads. The radius counts on the floor.
            with(point("aiscripted_schedule", "order", "0 40 60"), &order),
        ]);
        play.wait(6.0);
        let people = [2, 3].map(|entity| play.seen(entity).len());
        (play.heard("log.one()"), play.heard("log.two()"), people)
    };
    // The nearest one, and only she, walks or runs all the way and is taken away at its end.
    for (kind, seconds) in [("4", 2.2), ("5", 1.2)] {
        let (one, two, people) = go(kind, "68");
        assert_near(one[0], seconds, 0.1);
        assert_near(two[0], seconds * 2.0, 0.6);
        assert_eq!(people, [0, 1]);
    }
    assert_eq!(go("4", "30"), (vec![], vec![], [1, 1]));
    // This one only leads to the goal, and a fight leads nowhere.
    assert_eq!(go("1", "68"), (vec![], vec![], [1, 1]));
    assert_eq!(go("3", "68"), (vec![], vec![], [1, 1]));
}

/// `docs/behaviour/map-logic.md`, 3.9. On `d1_canals_05` such a maker creates the one who opens the
/// gate for the player.
#[test]
fn a_maker_creates_people_who_do_what_they_are_told() {
    // Lamarr is of the other class.
    for class in ["npc_citizen", "generic_actor"] {
        created_and_told(class);
    }
}

fn created_and_told(class: &'static str) {
    let mut sample = citizen("ann", "-900 -900 40");
    sample.retain(|(key, _)| *key != "classname");
    sample.push(("classname", class));
    sample.push(("spawnflags", "2048"));
    let maker = [
        ("classname", "npc_template_maker"),
        ("targetname", "maker"),
        ("origin", "100 0 30"),
        ("TemplateName", "Ann"),
        ("StartDisabled", "1"),
        ("MaxNPCCount", "1"),
        ("OnSpawnNPC", "ann,SetParent,,0,-1"),
        ("OnSpawnNPC", "go,BeginSequence,,0.1,-1"),
    ];
    let go = script("go", "ann", "300 0 0", &[]);
    let signals = ["maker,Spawn,,1,-1", "maker,Spawn,,6,-1"];
    let mut play = Stage::default().play(&[auto(&signals), sample, maker.to_vec(), go]);
    play.wait(0.9);
    assert!(play.seen(2).is_empty());
    play.wait(0.15);
    // There and not where the pattern is, and on the floor.
    assert_close(play.seen(2)[0].origin, [100.0, 0.0, 0.0], 0.5);
    assert_eq!(play.heard("ann.setparent()"), [1.01]);
    play.wait(5.0);
    assert_close(play.seen(2)[0].origin, [300.0, 0.0, 0.0], 0.5);
    assert_eq!(play.count("log.end()"), 1);
    // There is only one of her.
    play.wait(6.0);
    assert_eq!(play.seen(2).len(), 1);
}
