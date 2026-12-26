//! Dog takes, throws and catches, and doors that scripts lift. `docs/behaviour/way-eli-town.md`, 2.4 and
//! 3.

mod common;
#[path = "common/stage.rs"]
mod stage;

use glam::DVec3;
use headwater_formats::bsp::Map;
use headwater_game::Event;
use headwater_movement::PLACEHOLDERS;
use headwater_test_game::map_of_boxes;
use headwater_test_game::scenes::{EventFile, SEQUENCE, event, scene};
use headwater_world::objects::{CATCH, FETCH, HOLDING, THROW};
use headwater_world::solid::EntityShape;
use headwater_world::timing::Pace;

use common::{Boxes, IDLE, Play, assert_near, floor, look, text, walk};
use stage::{Pairs, Stage, auto, citizen, scene_entity, script};

/// Numbers of the entities.
const DOG: usize = 1;
const TOY: usize = 2;

const HERE: [f64; 3] = [0.0, -400.0, 0.0];

fn pace(seconds: f64, loops: bool, events: &[(f64, &str)]) -> Pace {
    Pace {
        seconds,
        loops,
        fades: [0.1; 2],
        events: events.iter().map(|(t, e)| (*t, (*e).to_owned())).collect(),
        ..Pace::default()
    }
}

/// Dog looks along x, and a box of 25 kg lies at `toy`. He runs 200 units a second.
fn play(toy: &'static str, walls: Boxes, signals: &[&'static str], more: &[Pairs]) -> Play {
    play_scene(Vec::new(), toy, walls, signals, more)
}

/// The same with a scene of six seconds.
fn play_scene(
    events: Vec<EventFile>,
    toy: &'static str,
    walls: Boxes,
    signals: &[&'static str],
    more: &[Pairs],
) -> Play {
    let mut dog = citizen("dog", "0 0 0");
    dog[0].1 = "npc_dog";
    dog.extend([
        ("OnDogPickup", "log,Pickup,,0,-1"),
        ("OnDogThrow", "log,Throw,,0,-1"),
        ("OnDogCatch", "log,Catch,,0,-1"),
    ]);
    let toy = vec![
        ("classname", "func_physbox"),
        ("targetname", "toy"),
        ("model", "*1"),
        ("origin", toy),
    ];
    let entities = [&[dog, toy, auto(signals)][..], more].concat();
    let mut acts = scene("scenes\\a.vcd", 6000, &[], None);
    acts.events.extend(events);
    let stage = Stage {
        can_act: true,
        scene: acts,
        ..Stage::default()
    };
    // It stands on its origin: his hand is where his feet are here, and nothing shall be in the floor.
    let cube: Boxes = vec![[[-8.0, -8.0, 0.1], [8.0, 8.0, 16.1]]];
    let mut all = vec![walls, cube];
    all[0].push(floor());
    let pairs: Vec<_> = entities.iter().map(Vec::as_slice).collect();
    let mut file = map_of_boxes(&all, &text(&pairs));
    file.weigh(&[(1, 25.0, "wood")]);
    let map = Map::read(&file.encode()).unwrap();
    let mut play = Play::with_map(map, HERE, common::people, true);
    play.game.timing = stage.timing(&entities);
    let own = play.game.timing.movements.get_mut(&DOG).unwrap();
    let picks = [(0.4, "ae_dog_pickup")];
    own.insert(FETCH.to_owned(), pace(2.5, false, &picks));
    own.insert(HOLDING.to_owned(), pace(2.0, true, &[]));
    own.insert(
        THROW.to_owned(),
        pace(1.5, false, &[(1.0 / 3.0, "ae_dog_throw")]),
    );
    own.insert(CATCH.to_owned(), pace(0.8, false, &[]));
    own.insert("dance".to_owned(), pace(5.0, false, &[]));
    let hurls = [(0.25, "ae_dog_pickup_noeffect"), (0.75, "ae_dog_throw")];
    own.insert("hurl".to_owned(), pace(4.0, false, &hurls));
    play
}

fn place(play: &Play, entity: usize) -> DVec3 {
    play.seen(entity)[0].origin
}

fn shows(play: &Play, name: &str) -> bool {
    let stance = play.seen(DOG)[0].stance.clone().unwrap();
    let mut layers = stance.layers.iter();
    layers.any(|show| show.name == name && show.share > 0.9)
}

/// Runs until this signal has come so often. Returns when.
fn until(play: &mut Play, signal: &str, times: usize, seconds: f64) -> f64 {
    for _ in 0..(seconds * 100.0) as usize {
        play.step(IDLE, false);
        if play.count(signal) == times {
            return play.heard(signal)[times - 1];
        }
    }
    panic!("no {signal}, {times} in {seconds} s");
}

const PICKUP: &str = "log.pickup()";
const THROWN: &str = "log.throw()";
const CAUGHT: &str = "log.catch()";

#[test]
fn he_fetches_and_throws_to_the_player() {
    let mut play = play(
        "400 0 8",
        Vec::new(),
        &["dog,SetPickupTarget,toy,1,-1"],
        &[],
    );
    let taken = until(&mut play, PICKUP, 1, 6.0);
    // 320 units with 200 a second, and the hand is there after one second.
    assert!((3.4..4.2).contains(&taken), "{taken}");
    let dog = place(&play, DOG);
    assert_near(dog.x, 320.0, 25.0);
    play.wait(1.45);
    assert_eq!(place(&play, TOY), dog, "it hangs on him");
    play.wait(0.5);
    assert_eq!(
        play.count(THROWN),
        0,
        "he shows for so long how he takes it"
    );
    let thrown = until(&mut play, THROWN, 1, 4.0);
    assert!(shows(&play, THROW));
    // 512 units: longer than the shortest time and shorter than the longest.
    let seconds = place(&play, TOY).distance(DVec3::from(HERE)) / 450.0;
    let mut arrives = None;
    for step in 0..200 {
        play.step(IDLE, false);
        let mut events = play.game.events().iter();
        let is_hurt = events.any(|(_, event)| matches!(event, Event::Hurt(_)));
        assert!(!is_hurt, "it is only a game");
        let chest = play.player.eyes() - DVec3::Z * 20.0;
        if arrives.is_none() && place(&play, TOY).distance(chest) < 40.0 {
            arrives = Some(f64::from(step) / 100.0);
        }
    }
    assert_near(arrives.unwrap(), seconds, 0.15);
    assert_near(play.yaw(DOG), (-400f64).atan2(-320.0).to_degrees(), 10.0);
    // Once is all he was told.
    play.wait(8.0);
    assert_eq!([play.count(PICKUP), play.count(THROWN)], [1, 1]);
    assert!(thrown > taken);
}

/// The map waits for his signals.
#[test]
fn what_he_cannot_reach_gets_into_his_hand() {
    let ledge = vec![[[350.0, -50.0, 0.0], [500.0, 50.0, 300.0]]];
    let order = ["dog,SetPickupTarget,toy,1,-1"];
    let mut play = play("430 0 308", ledge, &order, &[]);
    assert_near(until(&mut play, PICKUP, 1, 13.0), 11.0, 0.05);
    until(&mut play, THROWN, 1, 6.0);
}

/// He reaches for it in a scene from the second second on, and the scene ends after six.
#[test]
fn a_scene_puts_it_into_his_hand() {
    let ledge = vec![[[350.0, -50.0, 0.0], [500.0, 50.0, 300.0]]];
    let order = ["scene,Start,,0,-1", "dog,SetPickupTarget,toy,1,-1"];
    let reaches = event("dog", SEQUENCE, 2.0, 4.5, FETCH);
    let scene = scene_entity(&[]);
    let mut play = play_scene(vec![reaches], "430 0 308", ledge, &order, &[scene]);
    assert_near(until(&mut play, PICKUP, 1, 13.0), 3.0, 0.05);
    assert_eq!(place(&play, TOY), place(&play, DOG));
    // The scene leads him, then he turns and waits for a moment.
    let thrown = until(&mut play, THROWN, 1, 9.0);
    assert!((8.0..9.0).contains(&thrown), "{thrown}");
}

#[test]
fn he_throws_in_the_end_even_if_he_sees_nobody() {
    let wall = vec![[[-300.0, -210.0, 0.0], [600.0, -200.0, 300.0]]];
    let order = ["dog,SetPickupTarget,toy,0,-1"];
    let mut play = play("150 0 8", wall, &order, &[]);
    let taken = until(&mut play, PICKUP, 1, 6.0);
    assert_near(
        until(&mut play, THROWN, 1, 8.0) - taken,
        1.5 + 5.0 + 0.5,
        0.1,
    );
}

/// A scene or a script comes first.
#[test]
fn whoever_leads_him_comes_first() {
    let order = [
        "dog,SetPickupTarget,toy,0,-1",
        "script,BeginSequence,,2.5,-1",
    ];
    let idle = [("m_iszPlay", "dance"), ("m_fMoveTo", "0")];
    let script = script("script", "dog", "0 0 0", &idle);
    let mut play = play("150 0 8", Vec::new(), &order, &[script]);
    assert!(until(&mut play, PICKUP, 1, 3.0) < 2.5);
    let thrown = until(&mut play, THROWN, 1, 12.0);
    assert!((9.3..9.8).contains(&thrown), "{thrown}");
}

#[test]
fn he_plays_until_he_is_told_to_stop() {
    let order = [
        "dog,StartCatchThrowBehavior,toy,0,-1",
        "dog,StopCatchThrowBehavior,,20,-1",
    ];
    let mut play = play("150 0 8", Vec::new(), &order, &[]);
    until(&mut play, THROWN, 1, 8.0);
    until(&mut play, THROWN, 2, 12.0);
    play.wait(20.0);
    let count = play.count(THROWN);
    play.wait(10.0);
    assert_eq!(play.count(THROWN), count);
}

/// Throws the box in the hands of the player past him.
fn throw_at_him(order: &'static str) -> Play {
    let mut play = play("0 -340 60", Vec::new(), &[order], &[]);
    // It falls onto the floor.
    play.wait(0.5);
    play.press(45.0, 90.0);
    assert!(play.game.is_holding());
    play.wait(1.0);
    play.game.wants.attack = true;
    play.step(look(-35.0, 90.0, 0.0), false);
    play.run(look(-35.0, 90.0, 0.0), 2.0);
    assert!(!play.game.is_holding());
    play
}

#[test]
fn he_catches_what_the_player_throws() {
    let mut play = throw_at_him("dog,StartWaitAndCatch,,0,-1");
    assert_eq!([play.count(CAUGHT), play.count(PICKUP)], [1, 0]);
    // And back.
    until(&mut play, THROWN, 1, 5.0);
    let play = throw_at_him("dog,StopWaitAndCatch,,0,-1");
    assert_eq!(play.count(CAUGHT), 0);
}

#[test]
fn he_takes_nothing_out_of_the_hands_of_the_player() {
    let order = ["dog,StartCatchThrowBehavior,toy,0,-1"];
    let mut play = play("0 -340 60", Vec::new(), &order, &[]);
    play.wait(0.5);
    play.press(45.0, 90.0);
    play.wait(15.0);
    assert!(play.game.is_holding());
    assert_eq!(play.count(PICKUP), 0);
}

#[test]
fn he_drops_it_if_told_and_forgets_what_breaks() {
    let order = [
        "dog,SetPickupTarget,toy,0,-1",
        "dog,SetPickupTarget,,3,-1",
        "dog,SetPickupTarget,toy,6,-1",
        "toy,Break,,8.5,-1",
    ];
    let mut play = play("150 0 8", Vec::new(), &order, &[]);
    until(&mut play, PICKUP, 1, 3.0);
    play.wait(3.2 - play.heard(PICKUP)[0]);
    play.wait(1.0);
    assert!(!shows(&play, HOLDING));
    until(&mut play, PICKUP, 2, 4.0);
    play.wait(8.0);
    assert_eq!(play.count(THROWN), 0);
    assert!(play.seen(TOY).is_empty() && !shows(&play, HOLDING));
}

#[test]
fn he_throws_to_whom_the_map_names_and_higher() {
    let flight = |arc: &'static str| {
        let order = [
            "dog,SetThrowTarget,ann,0,-1",
            arc,
            "dog,SetPickupTarget,toy,0,-1",
        ];
        let ann = citizen("ann", "0 300 0");
        let mut play = play("100 0 8", Vec::new(), &order, &[ann]);
        until(&mut play, THROWN, 1, 8.0);
        let (mut highest, mut nearest) = (0f64, f64::INFINITY);
        for _ in 0..300 {
            play.step(IDLE, false);
            let toy = place(&play, TOY);
            highest = highest.max(toy.z);
            nearest = nearest.min(toy.distance(DVec3::new(0.0, 300.0, 35.0)));
        }
        assert!(nearest < 60.0, "{nearest}");
        highest
    };
    let usual = flight("dog,SetThrowArcModifier,1,0,-1");
    let high = flight("dog,SetThrowArcModifier,2,0,-1");
    assert!(high > 2.0 * usual, "{usual} {high}");
}

/// A car of City 17: he takes and throws it while a script leads him, and it flies fast and nearly straight.
#[test]
fn a_script_lets_him_hurl_a_car() {
    let order = [
        "dog,SetThrowTarget,ann,0,-1",
        "dog,SetThrowArcModifier,.04,0,-1",
        "dog,SetPickupTarget,toy,1.1,-1",
        "script,BeginSequence,,1,-1",
    ];
    let ann = citizen("ann", "0 720 0");
    let hurl = [("m_iszPlay", "hurl"), ("m_fMoveTo", "0")];
    let script = script("script", "dog", "0 0 0", &hurl);
    let mut play = play("150 0 8", Vec::new(), &order, &[ann, script]);
    assert_near(until(&mut play, PICKUP, 1, 3.0), 2.0, 0.05);
    let thrown = until(&mut play, THROWN, 1, 3.0);
    assert_near(thrown, 4.0, 0.05);
    let (mut highest, mut nearest) = (0f64, (f64::INFINITY, 0.0));
    for step in 0..150 {
        play.step(IDLE, false);
        let toy = place(&play, TOY);
        highest = highest.max(toy.z);
        let far = (toy + DVec3::Z * 8.0).distance(DVec3::new(0.0, 720.0, 35.0));
        if far < nearest.0 {
            nearest = (far, f64::from(step) / 100.0);
        }
    }
    assert!(nearest.0 < 60.0, "{nearest:?}");
    assert_near(nearest.1, 0.8, 0.1);
    // In a second and a half, as a toy flies, it would rise by 225.
    assert!(highest < 150.0, "{highest}");
    // He is done with it.
    assert_eq!(play.count(PICKUP), 1);
}

/// The next script begins before he has thrown it.
#[test]
fn a_car_does_not_stay_in_his_hand() {
    let order = [
        "dog,SetPickupTarget,toy,0,-1",
        "script,BeginSequence,,0,-1",
        "other,BeginSequence,,2,-1",
    ];
    let acts = |name, movement| {
        script(
            name,
            "dog",
            "0 0 0",
            &[("m_iszPlay", movement), ("m_fMoveTo", "0")],
        )
    };
    let scripts = [acts("script", "hurl"), acts("other", "dance")];
    let mut play = play("150 0 8", Vec::new(), &order, &scripts);
    assert_near(until(&mut play, PICKUP, 1, 3.0), 1.0, 0.05);
    assert_near(until(&mut play, THROWN, 1, 3.0), 2.0, 0.05);
}

/// A door of furniture, 100 units ahead, and what stops others when its movement is over.
fn door(ends_at: f64, signals: &[&'static str]) -> Play {
    let mut door = citizen("door", "100 0 0");
    door[0].1 = "npc_furniture";
    let lift = [
        ("m_iszPlay", "lift"),
        ("m_iszPostIdle", "hold"),
        ("m_fMoveTo", "0"),
    ];
    let drop = [("m_iszPlay", "drop"), ("m_fMoveTo", "0")];
    let entities = [
        door,
        auto(signals),
        script("lift", "door", "100 0 0", &lift),
        script("drop", "door", "100 0 0", &drop),
    ];
    let pieces = |low: f64| {
        let corner = |n: usize| {
            let pick = |axis: usize, half: f64| if n >> axis & 1 == 0 { -half } else { half };
            DVec3::new(pick(0, 4.0), pick(1, 90.0), low + 55.0 + pick(2, 55.0))
        };
        vec![(0..8).map(corner).collect::<Vec<_>>()]
    };
    let walls = vec![
        [[96.0, -400.0, 0.0], [104.0, -90.0, 200.0]],
        [[96.0, 90.0, 0.0], [104.0, 400.0, 200.0]],
    ];
    let stage = Stage {
        walls,
        ..Stage::default()
    };
    let shape = |_: &Map| {
        vec![EntityShape {
            entity: 1,
            pieces: pieces(0.0),
            place: glam::DAffine3::from_translation(DVec3::X * 100.0),
            is_solid: true,
            stands: false,
        }]
    };
    let mut play = Play::with_map(stage.map(&entities), [0.0; 3], shape, true);
    let mut timing = stage.timing(&entities);
    let moves = |low| Pace {
        bodies: Some(pieces(low).into()),
        ..pace(1.0, false, &[])
    };
    let own = timing.movements.get_mut(&1).unwrap();
    own.clear();
    own.insert("lift".to_owned(), moves(ends_at));
    own.insert("hold".to_owned(), moves(ends_at));
    own.insert("drop".to_owned(), moves(0.0));
    play.game.learn(timing);
    play
}

#[test]
fn a_door_that_is_lifted_lets_the_player_through() {
    // Others give way after a second.
    let mut play = door(
        96.0,
        &["lift,BeginSequence,,4,-1", "drop,BeginSequence,,8,-1"],
    );
    play.run(walk(0.0), 4.9);
    assert_near(play.player.feet().x, 96.0 - PLACEHOLDERS.width / 2.0, 0.5);
    play.run(walk(0.0), 2.0);
    assert!(play.player.feet().x > 150.0, "{}", play.player.feet());
    // It comes down behind the player.
    play.wait(3.0).run(walk(180.0), 5.0);
    assert_near(play.player.feet().x, 104.0 + PLACEHOLDERS.width / 2.0, 0.5);
}

/// The map has other walls for the door of the airlock, whose own body stays where it is.
#[test]
fn a_door_that_opens_without_its_body_stops_nobody() {
    let mut play = door(0.0, &[]);
    play.run(walk(0.0), 1.5);
    assert!(play.player.feet().x > 150.0, "{}", play.player.feet());
}
