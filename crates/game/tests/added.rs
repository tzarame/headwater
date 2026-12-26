//! Connections that a map adds while it is played: `docs/behaviour/map-logic.md`, 2.7.

mod common;

use common::Play;

type Keys<'a> = &'a [(&'a str, &'a str)];

const RELAY: (&str, &str) = ("classname", "logic_relay");
/// It can be used again and again, and tells the second one of it.
const FIRST: Keys = &[
    RELAY,
    ("targetname", "first"),
    ("spawnflags", "2"),
    ("OnTrigger", "own,Told,,0,-1"),
];
const SECOND: Keys = &[RELAY, ("targetname", "second"), ("spawnflags", "2")];

/// `text` is what the relay `adds` gives to the first one each time.
fn logic(text: &str, more: &[Keys]) -> Play {
    let adds = format!("first,AddOutput,{text},0,-1");
    let adds = [
        RELAY,
        ("targetname", "adds"),
        ("spawnflags", "2"),
        ("OnTrigger", &adds),
    ];
    let entities = [&[FIRST, SECOND, &adds], more].concat();
    let mut play = Play::new([0.0; 3], Vec::new(), &[], &entities);
    play.wait(0.1);
    play
}

fn use_relay(play: &mut Play, name: &str) {
    play.game.signal(name, "Trigger");
    play.wait(0.05);
}

fn trigger(play: &mut Play, times: usize) {
    for _ in 0..times {
        use_relay(play, "first");
    }
}

/// How often the second relay hears of three uses of the first one.
fn heard(text: &str) -> usize {
    let mut play = logic(text, &[]);
    use_relay(&mut play, "adds");
    trigger(&mut play, 3);
    play.count("second.trigger()")
}

#[test]
fn the_last_field_tells_how_often_it_works() {
    for (last, times) in [
        (":1", 1),
        (":2", 2),
        (":-1", 3),
        (":0", 3),
        (":", 3),
        ("", 3),
        (":x", 3),
    ] {
        assert_eq!(
            heard(&format!("OnTrigger second:Trigger::0{last}")),
            times,
            "{last}"
        );
    }
    // Neither a delay nor a parameter has to be there.
    for text in ["OnTrigger second:Trigger", "ontrigger SECOND:trigger:::1"] {
        assert!(heard(text) > 0, "{text}");
    }
}

#[test]
fn whatever_is_no_connection_changes_nothing_and_is_noted_once() {
    for text in [
        "",
        "OnTrigger",
        "OnTrigger ",
        "OnTrigger second",
        "OnTrigger second:",
        "OnTrigger :Trigger::0:1",
        "OnTrigger second:Trigger::-1:1",
        "OnTrigger second:Trigger::soon:1",
        "OnTrigger second:Trigger::0:1:2",
        "second:Trigger::0:1",
        "targetname other",
    ] {
        let mut play = logic(text, &[]);
        use_relay(&mut play, "adds");
        use_relay(&mut play, "adds");
        trigger(&mut play, 1);
        assert_eq!(play.count("second.trigger()"), 0, "{text}");
        assert_eq!(play.count("own.told()"), 1, "{text}");
        assert_eq!(
            play.notes_with("does not tell a connection").len(),
            1,
            "{text}"
        );
    }
}

#[test]
fn it_hands_on_its_parameter_after_its_own_delay() {
    const COUNTER: Keys = &[
        ("classname", "math_counter"),
        ("targetname", "counter"),
        ("max", "100"),
        ("OnHitMax", "own,Full,,0,-1"),
    ];
    let mut play = logic("OnTrigger counter:SetValue:100:0.5:1", &[COUNTER]);
    use_relay(&mut play, "adds");
    trigger(&mut play, 1);
    play.wait(0.3);
    assert_eq!(play.count("own.full()"), 0);
    play.wait(0.3);
    assert_eq!(play.count("counter.setvalue(100)"), 1);
    assert_eq!(play.count("own.full()"), 1);
}

/// `!self` is whoever has got it, and `!activator` whoever has begun it all when it works.
#[test]
fn the_names_inside_are_looked_up_when_it_works() {
    const RECEIVER: Keys = &[
        RELAY,
        ("targetname", "receiver"),
        ("OnUser2", "own,Self,,0,-1"),
        ("OnUser3", "own,Wrong,,0,-1"),
    ];
    // Whoever walks into it is the one who begins it.
    const DOOR: Keys = &[
        ("classname", "trigger_once"),
        ("model", "*1"),
        ("spawnflags", "1"),
        ("OnTrigger", "receiver,FireUser1,,0,-1"),
    ];
    const SENDS: Keys = &[
        RELAY,
        ("targetname", "sends"),
        (
            "OnTrigger",
            "receiver,AddOutput,OnUser1 !self:FireUser2::0:1,0,-1",
        ),
        (
            "OnTrigger",
            "receiver,AddOutput,OnUser1 !activator:SetHealth:40:0:1,0,-1",
        ),
    ];
    let volume = vec![[[100.0, -50.0, 0.0], [140.0, 50.0, 100.0]]];
    let entities = [RECEIVER, DOOR, SENDS];
    let mut play = Play::new([0.0; 3], Vec::new(), &[volume], &entities);
    use_relay(&mut play, "sends");
    assert_eq!(play.count("own.self()"), 0);
    play.run(common::walk(0.0), 1.0);
    assert_eq!(play.count("own.self()"), 1);
    assert_eq!(play.count("own.wrong()"), 0);
    assert_eq!(play.game.kit.health, 40.0);
}

#[test]
fn two_of_the_same_both_work_and_every_receiver_has_its_own() {
    // Two things have the name of the receiver.
    let mut play = logic("OnTrigger second:Trigger::0:1", &[FIRST]);
    use_relay(&mut play, "adds");
    use_relay(&mut play, "adds");
    trigger(&mut play, 1);
    assert_eq!(play.count("second.trigger()"), 4);
    trigger(&mut play, 2);
    assert_eq!(play.count("second.trigger()"), 4);
}

/// Those of the map come first, and what goes on right now does not hear of a new one.
#[test]
fn it_comes_last_and_begins_with_the_next_time() {
    const GROWS: Keys = &[
        RELAY,
        ("targetname", "grows"),
        ("spawnflags", "2"),
        ("OnTrigger", "!self,AddOutput,OnTrigger own:Late::0:-1,0,1"),
        ("OnTrigger", "own,Early,,0,-1"),
    ];
    let mut play = logic("", &[GROWS]);
    use_relay(&mut play, "grows");
    assert_eq!(
        [play.count("own.early()"), play.count("own.late()")],
        [1, 0]
    );
    use_relay(&mut play, "grows");
    assert_eq!(
        [play.count("own.early()"), play.count("own.late()")],
        [2, 1]
    );
    let order: Vec<_> = play
        .notes_with("-> own.")
        .iter()
        .map(|note| note.contains("late"))
        .collect();
    assert_eq!(order, [false, false, true]);
}

/// [`Play`] goes on from a save every 16 steps: here longer than that passes before each use.
#[test]
fn a_save_keeps_it_with_the_number_of_times_that_are_left() {
    let mut play = logic("OnTrigger second:Trigger::0:2", &[]);
    use_relay(&mut play, "adds");
    for expected in [1, 2, 2] {
        play.wait(0.5);
        trigger(&mut play, 1);
        assert_eq!(play.count("second.trigger()"), expected);
    }
}
