//! Signals, triggers and things without a body. `docs/behaviour/map-logic.md`, sections 2, 3.1 to 3.3,
//! 3.9 and 7; scenarios of `openspec/changes/living-map/specs/map-logic/spec.md`.

mod common;

use common::{Boxes, IDLE, Play, assert_close, assert_near, people, walk};

const FAR: [f64; 3] = [-500.0, 0.0, 0.0];

/// A thin volume across the way of a player who walks along x.
fn gate(x: f64) -> Boxes {
    vec![[[x, -100.0, 0.0], [x + 1.0, 100.0, 100.0]]]
}

fn logic(entities: &[&[(&str, &str)]]) -> Play {
    Play::new(FAR, Vec::new(), &[], entities)
}

const AUTO: (&str, &str) = ("classname", "logic_auto");
const RELAY: (&str, &str) = ("classname", "logic_relay");

/// Scenario "Реле с задержкой".
#[test]
fn a_relay_with_a_delay_opens_a_door_after_two_seconds() {
    let door = vec![[[0.0, 300.0, 0.0], [10.0, 364.0, 100.0]]];
    let mut play = Play::new(
        [0.0; 3],
        Vec::new(),
        &[gate(50.0), door],
        &[
            &[
                ("classname", "trigger_once"),
                ("model", "*1"),
                ("spawnflags", "1"),
                ("OnTrigger", "relay,Trigger,,2,-1"),
            ],
            &[
                RELAY,
                ("targetname", "relay"),
                ("OnTrigger", "door,Open,,0,-1"),
            ],
            &[
                ("classname", "func_door"),
                ("targetname", "door"),
                ("model", "*2"),
                ("movedir", "0 90 0"),
                ("speed", "100"),
                ("wait", "-1"),
            ],
        ],
    );
    while play.count("relay.trigger()") == 0 {
        assert_eq!(play.shift(3).length(), 0.0);
        play.step(
            if play.player.feet().x < 60.0 {
                walk(0.0)
            } else {
                IDLE
            },
            false,
        );
    }
    let touched = play.heard("relay.trigger()")[0];
    // The delay counts from the touch, which is when the body reaches the volume.
    assert!((2.2..2.6).contains(&touched), "{touched}");
    assert_eq!(play.heard("door.open()"), [touched]);
    play.wait(0.5);
    assert_close(play.shift(3), [0.0, 50.0, 0.0], 0.01);
    play.wait(1.0);
    assert_close(play.shift(3), [0.0, 64.0, 0.0], 0.01);
}

#[test]
fn signals_arrive_in_order_of_time_and_then_of_the_text() {
    let mut play = logic(&[
        &[
            AUTO,
            ("OnMapSpawn", "c,Third,,0.05,-1"),
            ("OnMapSpawn", "a,First,one,0,-1"),
            ("OnMapSpawn", "b,Second,,0,-1"),
            ("OnMapSpawn", "d,Last,,0.051,-1"),
            ("OnMapSpawn", "c,Fourth,,0.05,-1"),
            // Not connections: a wrong number of fields, a time that is none, an unused output.
            ("OnMapSpawn", "a,Wrong,,0"),
            ("OnMapSpawn", "a,Wrong,,soon,-1"),
            ("OnMapSpawn", "a,Wrong,,-1,-1"),
            ("_OnMapSpawn", "a,Wrong,,0,-1"),
        ],
        &[RELAY, ("targetname", "a")],
    ]);
    play.wait(0.2);
    let all = play.notes_with(" -> ");
    let told: Vec<_> = all
        .iter()
        .map(|n| n.split(" -> ").nth(1).unwrap())
        .collect();
    let expected = [
        "a.first(one), receivers: 1",
        "b.second(), receivers: 0",
        "c.third(), receivers: 0",
        "c.fourth(), receivers: 0",
        "d.last(), receivers: 0",
    ];
    assert_eq!(told, expected);
    assert_eq!(play.heard("c.third()"), [0.05]);
    // Any delay takes time.
    assert_eq!(play.heard("d.last()"), [0.06]);
}

#[test]
fn targets_are_names_starts_of_names_classes_and_those_who_take_part() {
    let mut play = Play::new(
        [0.0; 3],
        Vec::new(),
        &[gate(50.0)],
        &[
            &[
                ("classname", "trigger_once"),
                ("model", "*1"),
                ("targetname", "Start"),
                ("spawnflags", "1"),
                ("OnTrigger", "TWIN,trigger,,0,-1"),
                ("OnTrigger", "tw*,Trigger,,0,-1"),
                ("OnTrigger", "logic_relay,Trigger,,0,-1"),
                ("OnTrigger", "nobody,Trigger,,0,-1"),
                ("OnTrigger", "!player,Wave,,0,-1"),
            ],
            &[
                RELAY,
                ("targetname", "twin"),
                ("OnTrigger", "a,Heard,,0,-1"),
                // Whoever began it all is still known here.
                ("OnTrigger", "!activator,Greet,,0,-1"),
                ("OnTrigger", "!self,FireUser2,,0,1"),
                ("OnUser2", "a,User,,0,-1"),
            ],
            &[
                RELAY,
                ("targetname", "Twin"),
                ("OnTrigger", "b,Heard,,0,-1"),
            ],
            &[
                RELAY,
                ("targetname", "twist"),
                ("OnTrigger", "c,Heard,,0,-1"),
            ],
        ],
    );
    play.run(walk(0.0), 1.0);
    let counts = ["a.heard()", "b.heard()", "c.heard()", "a.user()"].map(|s| play.count(s));
    assert_eq!(counts, [3, 3, 2, 1]);
    assert_eq!(play.notes_with("nobody.trigger(), receivers: 0").len(), 1);
    assert_eq!(play.notes_with("!activator.greet(), receivers: 1").len(), 3);
    // "nobody" and "a", "b", "c".
    let lost = play.notes_with("signals to things that are not in the map: 5");
    assert_eq!(lost.len(), 1);
}

/// Scenario "Неизвестный сигнал".
#[test]
fn unknown_signals_and_classes_are_noted_once() {
    let mut play = logic(&[
        &[
            ("classname", "logic_timer"),
            ("RefireTime", "0.1"),
            ("OnTimer", "thing,Dance,,0,-1"),
            ("OnTimer", "relay,Dance,,0,-1"),
            ("OnTimer", "decoration,Dance,,0,-1"),
        ],
        &[("classname", "npc_lantern"), ("targetname", "thing")],
        &[("classname", "npc_lantern")],
        &[RELAY, ("targetname", "relay")],
        &[
            ("classname", "env_tonemap_controller"),
            ("targetname", "decoration"),
        ],
        &[("classname", "logic_autosave")],
    ]);
    play.wait(1.0);
    assert!(play.count("thing.dance()") >= 9);
    assert_eq!(play.notes_with("does nothing yet: dance").len(), 2);
    let idle = play.notes_with("things that do nothing yet");
    assert_eq!(idle, ["things that do nothing yet: npc_lantern 2"]);
    assert_eq!(play.game.warnings, [""; 0]);
}

/// Scenario "Два реле по кругу", and worse ones.
#[test]
fn circles_without_delay_end_with_one_warning() {
    let circle = |outputs: &[(&'static str, &'static str)], flags: &'static str| {
        let mut relay = vec![RELAY, ("targetname", "a"), ("spawnflags", flags)];
        relay.extend(outputs);
        let mut play = logic(&[
            &[
                AUTO,
                ("OnMapSpawn", "a,Trigger,,0.1,-1"),
                ("OnMapSpawn", "clock,Tick,,0.3,-1"),
            ],
            &relay,
            &[RELAY, ("targetname", "b"), ("OnTrigger", "a,Trigger,,0,-1")],
        ]);
        play.wait(0.5);
        assert_eq!(play.game.warnings.len(), 1, "{:?}", play.game.warnings);
        assert!(play.game.warnings[0].contains("logic_relay"));
        // All others still hear what they should.
        assert_eq!(play.count("clock.tick()"), 1);
        play
    };
    let play = circle(&[("OnTrigger", "b,Trigger,,0,-1")], "0");
    assert!(play.count("a.trigger()") < 4096);
    assert_eq!(play.heard("clock.tick()"), [0.3]);
    let itself = ("OnTrigger", "a,Trigger,,0,-1");
    circle(&[itself], "0");
    // Each time twice as many.
    let play = circle(&[itself, itself], "0");
    assert!(play.count("a.trigger()") < 10_000);
    assert_eq!(play.game.counts()[1], 0, "nothing is left of it");
    // The same with a delay goes on, but does not grow for ever.
    let later = ("OnTrigger", "a,Trigger,,0.01,-1");
    let play = circle(&[later, later], "2");
    assert!(play.game.counts()[1] <= 65_536);
}

#[test]
fn connections_can_work_a_limited_number_of_times() {
    let mut play = logic(&[
        &[
            ("classname", "logic_timer"),
            ("RefireTime", "0.1"),
            ("OnTimer", "a,Once,,0,1"),
            ("OnTimer", "a,Thrice,,0.05,3"),
            ("OnTimer", "a,Always,,0,-1"),
        ],
        &[RELAY, ("targetname", "a")],
    ]);
    play.wait(1.05);
    let counts = ["a.once()", "a.thrice()", "a.always()"].map(|signal| play.count(signal));
    assert_eq!(counts, [1, 3, 10]);
}

#[test]
fn a_relay_waits_for_its_own_signals_unless_it_may_repeat() {
    for (flags, expected) in [("0", vec![0.51, 1.5]), ("2", vec![0.51, 0.7, 1.5])] {
        let mut play = logic(&[
            &[
                AUTO,
                ("OnMapSpawn", "relay,Trigger,,0,-1"),
                ("OnMapSpawn", "relay,Trigger,,0.2,-1"),
                ("OnMapSpawn", "relay,Trigger,,1,-1"),
                ("OnMapSpawn", "relay,Trigger,,2,-1"),
                ("OnMapSpawn", "relay,CancelPending,,2.2,-1"),
                ("OnMapSpawn", "relay,Disable,,2.3,-1"),
                ("OnMapSpawn", "relay,Trigger,,2.4,-1"),
            ],
            &[
                RELAY,
                ("targetname", "relay"),
                ("spawnflags", flags),
                ("OnTrigger", "a,Heard,,0.5,-1"),
            ],
        ]);
        play.wait(4.0);
        assert_eq!(play.heard("a.heard()"), expected);
    }
    // One whose last signal starts it again goes on, see question 3. One with bit 1 is gone.
    let mut play = logic(&[
        &[
            AUTO,
            ("OnMapSpawn", "loop,Trigger,,0,-1"),
            ("OnMapSpawn", "single,Trigger,,0,-1"),
            ("OnMapSpawn", "single,Trigger,,1,-1"),
        ],
        &[
            RELAY,
            ("targetname", "loop"),
            ("OnTrigger", "loop,Trigger,,0.5,-1"),
        ],
        &[
            RELAY,
            ("targetname", "single"),
            ("spawnflags", "1"),
            ("OnTrigger", "a,Single,,0.7,-1"),
        ],
    ]);
    play.wait(2.0);
    assert_eq!(play.count("loop.trigger()"), 4);
    assert_eq!(play.heard("a.single()"), [0.71]);
}

fn with_people(models: &[Boxes], entities: &[&[(&str, &str)]]) -> Play {
    Play::with_shapes(FAR, Vec::new(), models, entities, people, true)
}

#[test]
fn triggers_for_people_notice_those_who_stand_or_come_there() {
    let area = |y: f64| vec![[[-50.0, y - 50.0, 0.0], [50.0, y + 50.0, 80.0]]];
    let trigger = |model, flags, filter| {
        vec![
            ("classname", "trigger_multiple"),
            ("model", model),
            ("spawnflags", flags),
            ("filtername", filter),
            ("wait", "-1"),
        ]
    };
    let mut first = trigger("*1", "2", "");
    first.extend([
        ("OnStartTouch", "first,Start,,0,-1"),
        ("OnTrigger", "!activator,FireUser1,,0,-1"),
        ("OnEndTouch", "first,End,,0,-1"),
        ("OnEndTouchAll", "first,EndAll,,0,-1"),
    ]);
    let mut only_cops = trigger("*1", "2", "is_cop");
    only_cops.push(("OnTrigger", "cops,Trigger,,0,-1"));
    let mut only_player = trigger("*1", "1", "");
    only_player.push(("OnTrigger", "player,Trigger,,0,-1"));
    // Whoever comes here is taken to the first place.
    let mut gate = trigger("*2", "2", "");
    gate[0].1 = "trigger_teleport";
    gate.push(("target", "first_place"));
    let mut play = with_people(
        &[area(0.0), area(500.0)],
        &[
            &first,
            &only_cops,
            &only_player,
            &gate,
            &[
                ("classname", "npc_citizen"),
                ("targetname", "ann"),
                // Above the floor: people are put down.
                ("origin", "20 0 40"),
                ("OnUser1", "ann,Noticed,,0,-1"),
            ],
            &[
                ("classname", "npc_metropolice"),
                ("targetname", "cop"),
                ("origin", "0 500 0"),
            ],
            &[
                ("classname", "point_template"),
                ("targetname", "template"),
                ("Template01", "cop"),
                ("spawnflags", "2"),
            ],
            &[
                ("classname", "info_target"),
                ("targetname", "first_place"),
                ("origin", "-30 0 0"),
            ],
            &[
                ("classname", "filter_activator_class"),
                ("targetname", "is_cop"),
                ("filterclass", "npc_metropolice"),
            ],
            &[
                AUTO,
                ("OnMapSpawn", "template,ForceSpawn,,1,-1"),
                ("OnMapSpawn", "ann,Kill,,2,-1"),
                ("OnMapSpawn", "cop,Kill,,3,-1"),
            ],
        ],
    );
    play.wait(0.5);
    assert_near(play.seen(5)[0].origin.z, 0.0, 0.05);
    assert_eq!(play.count("ann.noticed()"), 1);
    assert_eq!(
        (play.count("first.start()"), play.count("cops.trigger()")),
        (1, 0)
    );
    play.wait(1.0);
    assert_close(play.seen(6)[0].origin, [-30.0, 0.0, 0.0], 0.05);
    assert_eq!(
        (play.count("first.start()"), play.count("cops.trigger()")),
        (2, 1)
    );
    assert_eq!(
        (play.count("first.end()"), play.count("first.endall()")),
        (0, 0)
    );
    play.wait(1.0);
    assert_eq!(
        (play.count("first.end()"), play.count("first.endall()")),
        (1, 0)
    );
    play.wait(1.0);
    assert_eq!(
        (play.count("first.end()"), play.count("first.endall()")),
        (2, 1)
    );
    assert_eq!(play.count("player.trigger()"), 0);
}

#[test]
fn only_people_with_the_bit_are_patterns_for_makers() {
    let seen = |flags: &'static str| {
        let mut play = with_people(
            &[],
            &[
                &[
                    ("classname", "npc_citizen"),
                    ("targetname", "pattern"),
                    ("spawnflags", flags),
                    ("origin", "0 0 0"),
                ],
                &[
                    ("classname", "npc_template_maker"),
                    ("TemplateName", "Pattern"),
                    ("origin", "200 0 0"),
                ],
                &[("classname", "npc_template_maker"), ("TemplateName", "")],
                &[("classname", "npc_citizen"), ("origin", "100 0 0")],
            ],
        );
        play.wait(0.1);
        assert_eq!(play.seen(4).len(), 1);
        let places = play.seen(1).into_iter().map(|own| own.origin.x);
        places.collect::<Vec<_>>()
    };
    assert_eq!(seen("2048"), [200.0]);
    // Without it somebody stands there from the start, and the maker does nothing.
    assert_eq!(seen("0"), [0.0]);
}

/// Scenario "Однократный триггер", and the pauses of the other kind.
#[test]
fn triggers_work_as_often_as_they_should() {
    let trigger = |class, wait, flags| {
        let mut play = Play::new(
            [0.0; 3],
            Vec::new(),
            &[vec![[[50.0, -50.0, 0.0], [150.0, 50.0, 80.0]]]],
            &[&[
                ("classname", class),
                ("model", "*1"),
                ("wait", wait),
                ("spawnflags", flags),
                ("OnStartTouch", "a,Start,,0,-1"),
                ("OnTrigger", "a,Trigger,,0,-1"),
                ("OnEndTouch", "a,End,,0,-1"),
                ("OnEndTouchAll", "a,EndAll,,0,-1"),
            ]],
        );
        // In, a rest inside, out, and the same back.
        for yaw in [0.0, 180.0] {
            play.run(walk(yaw), 0.65)
                .wait(2.0)
                .run(walk(yaw), 1.0)
                .wait(0.5);
        }
        ["start", "trigger", "end", "endall"].map(|name| play.count(&format!("a.{name}()")))
    };
    assert_eq!(trigger("trigger_once", "0", "1"), [1, 1, 0, 0]);
    // Once for everybody who comes in, however long that one stays.
    assert_eq!(trigger("trigger_multiple", "0", "1"), [2, 2, 2, 2]);
    let [start, seldom, end, _] = trigger("trigger_multiple", "1", "1");
    assert_eq!([start, end], [2, 2]);
    assert!((5..=6).contains(&seldom), "{seldom}");
    assert_eq!(trigger("trigger_multiple", "-1", "1"), [2, 1, 2, 2]);
    // Bit 2 is for people, who are not the player. Without any bit it notices nobody.
    for flags in ["2", "8", "0", "32"] {
        assert_eq!(trigger("trigger_multiple", "1", flags), [0; 4], "{flags}");
    }
    for flags in ["64", "512", "3"] {
        assert_eq!(trigger("trigger_once", "0", flags), [1, 1, 0, 0], "{flags}");
    }
}

#[test]
fn a_fast_player_does_not_miss_a_thin_trigger() {
    let entity: &[(&str, &str)] = &[
        ("classname", "trigger_once"),
        ("model", "*1"),
        ("spawnflags", "1"),
        ("OnTrigger", "a,Heard,,0,-1"),
    ];
    let thin = vec![[[0.0, -100.0, 0.0], [0.1, 100.0, 900.0]]];
    let mut play = Play::new([0.0; 3], Vec::new(), &[thin], &[entity]);
    // Three times its own width in a step, so that it stands before and then behind the trigger.
    let (feet, velocity) = ([-305.0, 0.0, 300.0], [9000.0, 0.0, 0.0]);
    play.player
        .teleport(feet.into(), velocity.into(), &play.game.world);
    for _ in 0..8 {
        play.step(IDLE, false);
        assert!(play.player.feet().x.abs() > 16.0, "it stops inside");
    }
    assert!(play.player.feet().x > 300.0);
    assert_eq!(play.count("a.heard()"), 1);
}

/// `docs/behaviour/map-logic.md`, 3.1: two crows that fly in together are both taken away.
#[test]
fn a_trigger_without_a_pause_tells_of_everybody() {
    let count = |wait: &str| {
        let trigger = [
            ("classname", "trigger_multiple"),
            ("model", "*1"),
            ("spawnflags", "8"),
            ("wait", wait),
            ("OnTrigger", "!activator,Kill,,0,-1"),
            ("OnTrigger", "a,Heard,,0,-1"),
        ];
        let thing = |model| [("classname", "func_physbox"), ("model", model)];
        let volume = vec![[[100.0, -40.0, 0.0], [140.0, 40.0, 40.0]]];
        let one = |y: f64| vec![[[110.0, y, 0.0], [120.0, y + 10.0, 10.0]]];
        let mut play = Play::new(
            [0.0; 3],
            Vec::new(),
            &[volume, one(-20.0), one(20.0)],
            &[&trigger[..], &thing("*2"), &thing("*3")],
        );
        play.wait(1.0);
        (
            play.count("a.heard()"),
            play.game.find("func_physbox").len(),
        )
    };
    assert_eq!((count("0"), count("-1")), ((2, 0), (1, 1)));
}

/// The plug of the laboratory lies in the volume that waits for it.
#[test]
fn triggers_for_things_notice_those_that_reach_into_them() {
    let volume: Boxes = vec![[[100.0, -20.0, 0.0], [140.0, 20.0, 40.0]]];
    let heard = |bits: &str, class: &str, thing: [[f64; 3]; 2]| {
        let trigger = [
            ("classname", "trigger_multiple"),
            ("model", "*1"),
            ("spawnflags", bits),
            ("OnStartTouch", "a,Start,,0,-1"),
        ];
        let thing_keys = [
            ("classname", class),
            ("model", "*2"),
            ("targetname", "plug"),
        ];
        let entities = [
            &trigger[..],
            &thing_keys,
            &[AUTO, ("OnMapSpawn", "plug,Kill,,0.5,-1")],
        ];
        let mut play = Play::new(
            [0.0; 3],
            Vec::new(),
            &[volume.clone(), vec![thing]],
            &entities,
        );
        play.wait(1.0);
        play.count("a.start()")
    };
    let inside = [[110.0, -5.0, 0.0], [120.0, 5.0, 10.0]];
    assert_eq!(heard("8", "func_physbox", inside), 1);
    // Neither the player nor a wall is a thing, and nobody else waits for things.
    assert_eq!(heard("8", "func_wall", inside), 0);
    assert_eq!(heard("1", "func_physbox", inside), 0);
    // A long one reaches in with its end, and one beside it does not.
    let long = |to: f64| [[20.0, 0.0, 0.0], [to, 4.0, 4.0]];
    let ends = [98.0, 104.0].map(|to| heard("8", "func_physbox", long(to)));
    assert_eq!(ends, [0, 1]);
}

#[test]
fn a_trigger_that_is_switched_on_notices_who_is_inside() {
    let mut play = Play::new(
        [0.0; 3],
        Vec::new(),
        &[vec![[[-50.0, -50.0, 0.0], [50.0, 50.0, 80.0]]]],
        &[
            &[
                ("classname", "trigger_multiple"),
                ("targetname", "trigger"),
                ("model", "*1"),
                ("StartDisabled", "1"),
                ("wait", "-1"),
                ("spawnflags", "1"),
                ("OnStartTouch", "a,Start,,0,-1"),
                ("OnTrigger", "a,Heard,,0,-1"),
                ("OnTouching", "a,Yes,,0,-1"),
                ("OnNotTouching", "a,No,,0,-1"),
            ],
            &[
                AUTO,
                ("OnMapSpawn", "trigger,TouchTest,,0.5,-1"),
                ("OnMapSpawn", "trigger,Enable,,1,-1"),
                ("OnMapSpawn", "trigger,TouchTest,,1.5,-1"),
                ("OnMapSpawn", "trigger,Disable,,2,-1"),
                ("OnMapSpawn", "trigger,Enable,,2.5,-1"),
            ],
        ],
    );
    play.wait(3.0);
    assert_eq!(play.heard("a.heard()"), [1.01]);
    assert_eq!(play.heard("a.start()"), [1.01, 2.51]);
    assert_eq!(
        (play.heard("a.no()"), play.heard("a.yes()")),
        (vec![0.5], vec![1.5])
    );
    // Who flies is not there.
    play.player.start_flying();
    play.wait(0.1);
    assert_eq!(play.count("a.start()"), 2);
}

#[test]
fn filters_look_at_names_and_classes_and_at_each_other() {
    let trigger = |filter: &'static str| -> usize {
        let mut play = Play::new(
            [0.0; 3],
            Vec::new(),
            &[vec![[[-50.0, -50.0, 0.0], [50.0, 50.0, 80.0]]]],
            &[
                &[
                    ("classname", "trigger_once"),
                    ("model", "*1"),
                    ("spawnflags", "1"),
                    ("filtername", filter),
                    ("OnTrigger", "a,Heard,,0,-1"),
                ],
                &[
                    ("classname", "filter_activator_name"),
                    ("targetname", "is_player"),
                    ("filtername", "!player"),
                    ("Negated", "Allow entities that match criteria"),
                ],
                &[
                    ("classname", "filter_activator_name"),
                    ("targetname", "is_not_player"),
                    ("filtername", "!player"),
                    ("Negated", "1"),
                ],
                &[
                    ("classname", "filter_activator_name"),
                    ("targetname", "is_nameless"),
                    ("filtername", ""),
                ],
                &[
                    ("classname", "filter_activator_class"),
                    ("targetname", "is_car"),
                    ("filterclass", "prop_vehicle_jeep"),
                    ("Negated", "No"),
                ],
                &[
                    ("classname", "filter_multi"),
                    ("targetname", "is_player_or_car"),
                    ("filtertype", "1"),
                    ("Filter01", "is_car"),
                    ("Filter02", "is_player"),
                ],
                &[
                    ("classname", "filter_multi"),
                    ("targetname", "is_player_and_car"),
                    ("filtertype", "0"),
                    ("Filter01", "is_player"),
                    ("Filter02", "is_car"),
                ],
                // If each of them could ask all the others, it would never end.
                &[
                    ("classname", "filter_multi"),
                    ("targetname", "is_circle"),
                    ("filtertype", "1"),
                    ("Filter01", "is_circle"),
                    ("Filter02", "is_circle"),
                    ("Filter03", "is_circle"),
                    ("Filter04", "is_circle"),
                    ("Filter05", "is_circle"),
                    ("Filter06", "is_circle"),
                    ("Filter07", "is_circle"),
                    ("Filter08", "is_circle"),
                ],
            ],
        );
        play.wait(0.1);
        play.count("a.heard()")
    };
    for (filter, expected) in [
        ("", 1),
        ("is_player", 1),
        ("is_not_player", 0),
        ("is_nameless", 1),
        ("is_car", 0),
        ("is_player_or_car", 1),
        ("is_player_and_car", 0),
        ("is_circle", 0),
        ("absent", 1),
    ] {
        assert_eq!(trigger(filter), expected, "{filter}");
    }
}

#[test]
fn a_counter_tells_its_value_and_reaches_its_limits() {
    let count = |inputs: &[&'static str]| {
        let mut auto = vec![AUTO];
        auto.extend(inputs.iter().map(|input| ("OnMapSpawn", *input)));
        let mut play = logic(&[
            &auto,
            &[
                ("classname", "math_counter"),
                ("targetname", "n"),
                ("min", "0"),
                ("max", "3"),
                ("startvalue", "1"),
                ("OutValue", "out,Value,,0,-1"),
                ("OutValue", "out,Fixed,own,0,-1"),
                ("OnHitMax", "out,Max,,0,-1"),
                ("OnHitMin", "out,Min,,0,-1"),
                ("OnGetValue", "out,Got,,0,-1"),
            ],
        ]);
        play.wait(0.1);
        let told = play.notes_with("-> out.");
        let word = |note: &&String| {
            let end = note.split("-> out.").nth(1).unwrap();
            end.split(',').next().unwrap().to_owned()
        };
        told.iter()
            .map(word)
            .filter(|w| w != "fixed(own)")
            .collect::<Vec<_>>()
            .join(" ")
    };
    // At the limit it stays silent until it has left it.
    let told = count(&[
        "n,Add,1.5,0,-1",
        "n,Add,5,0,-1",
        "n,Add,1,0,-1",
        "n,Subtract,1,0,-1",
        "n,Add,1,0,-1",
    ]);
    assert_eq!(told, "value(2.5) value(3) max() value(2) value(3) max()");
    let told = count(&[
        "n,SetValue,-7,0,-1",
        "n,SetValueNoFire,2,0,-1",
        "n,GetValue,,0,-1",
    ]);
    assert_eq!(told, "value(0) min() got(2)");
    let told = count(&[
        "n,Multiply,2,0,-1",
        "n,Divide,4,0,-1",
        "n,Divide,0,0,-1",
        "n,Add,many,0,-1",
    ]);
    assert_eq!(told, "value(2) value(0.5)");
    let told = count(&[
        "n,SetHitMax,9,0,-1",
        "n,Add,5,0,-1",
        "n,Disable,,0,-1",
        "n,Add,1,0,-1",
    ]);
    assert_eq!(told, "value(6)");
}

#[test]
fn cases_comparisons_and_branches_answer() {
    let mut play = logic(&[
        &[
            AUTO,
            ("OnMapSpawn", "case,InValue,two,0,-1"),
            ("OnMapSpawn", "case,InValue,three,0,-1"),
            ("OnMapSpawn", "compare,Compare,,0,-1"),
            ("OnMapSpawn", "compare,SetValue,9,0,-1"),
            ("OnMapSpawn", "compare,SetCompareValue,9,0,-1"),
            ("OnMapSpawn", "compare,SetValueCompare,9,0,-1"),
            ("OnMapSpawn", "branch,Test,,0,-1"),
            ("OnMapSpawn", "branch,SetValue,0,0,-1"),
            ("OnMapSpawn", "branch,ToggleTest,,0,-1"),
            ("OnMapSpawn", "branch,SetValueTest,0,0,-1"),
        ],
        &[
            ("classname", "logic_case"),
            ("targetname", "case"),
            ("Case01", "one"),
            ("Case02", "two"),
            ("OnCase01", "out,One,,0,-1"),
            ("OnCase02", "out,Two,,0,-1"),
            ("OnDefault", "out,Other,,0,-1"),
        ],
        &[
            ("classname", "logic_compare"),
            ("targetname", "compare"),
            ("InitialValue", "3"),
            ("CompareValue", "5"),
            ("OnEqualTo", "out,Equal,!self,0,-1"),
            ("OnNotEqualTo", "out,Unequal,,0,-1"),
            ("OnLessThan", "out,Less,,0,-1"),
            ("OnGreaterThan", "out,Greater,,0,-1"),
        ],
        &[
            ("classname", "logic_branch"),
            ("targetname", "branch"),
            ("InitialValue", "1"),
            ("OnTrue", "out,True,,0,-1"),
            ("OnFalse", "out,False,,0,-1"),
        ],
    ]);
    play.wait(0.1);
    let told = play.notes_with("-> out.");
    let told: Vec<_> = told
        .iter()
        .map(|n| n.split("-> out.").nth(1).unwrap())
        .collect();
    let told: Vec<_> = told
        .iter()
        .map(|n| n.split(['(', ',']).next().unwrap())
        .collect();
    let expected = [
        "two", "other", "unequal", "less", "equal", "true", "true", "false",
    ];
    assert_eq!(told, expected);
}

#[test]
fn a_random_choice_takes_only_outputs_in_use_and_repeats_from_run_to_run() {
    let run = || {
        let mut play = logic(&[
            &[
                ("classname", "logic_timer"),
                ("UseRandomTime", "1"),
                ("LowerRandomBound", "0.05"),
                ("UpperRandomBound", "0.25"),
                ("OnTimer", "case,PickRandom,,0,-1"),
            ],
            &[
                ("classname", "logic_case"),
                ("targetname", "case"),
                ("OnCase03", "out,Three,,0,-1"),
                ("OnCase07", "out,Seven,,0,-1"),
                ("OnCase11", "out,Eleven,,0,-1"),
            ],
        ]);
        play.wait(45.0);
        ["three", "seven", "eleven"].map(|name| play.heard(&format!("out.{name}()")))
    };
    let first = run();
    let all: usize = first.iter().map(Vec::len).sum();
    assert!((250..360).contains(&all), "{all}");
    for times in &first {
        assert!((60..160).contains(&times.len()), "{}", times.len());
    }
    assert_eq!(first, run());
}

#[test]
fn timers_wind_up_and_stop() {
    let mut play = logic(&[
        &[
            AUTO,
            ("OnMapSpawn", "timer,Enable,,1,-1"),
            ("OnMapSpawn", "timer,FireTimer,,1.2,-1"),
            ("OnMapSpawn", "timer,ResetTimer,,1.9,-1"),
            ("OnMapSpawn", "timer,RefireTime,2,2.6,-1"),
            ("OnMapSpawn", "timer,Disable,,5,-1"),
        ],
        &[
            ("classname", "logic_timer"),
            ("targetname", "timer"),
            ("RefireTime", "0.6"),
            ("StartDisabled", "1"),
            ("OnTimer", "a,Tick,,0,-1"),
        ],
    ]);
    play.wait(9.0);
    let expected = [1.21, 1.61, 2.51, 4.61];
    let heard = play.heard("a.tick()");
    assert_eq!(heard.len(), expected.len(), "{heard:?}");
    for (heard, expected) in heard.iter().zip(expected) {
        assert_near(*heard, expected, 0.011);
    }
}

/// As on `d1_canals_13`, where the boat gets its gun like that. Section 4.
#[test]
fn what_a_new_game_creates_hears_of_the_start_of_the_map() {
    let heard = |is_new: bool| {
        let mut play = Play::with_shapes(
            FAR,
            Vec::new(),
            &[],
            &[
                &[AUTO, ("OnMapSpawn", "boat,Trigger,,0,-1")],
                &[
                    AUTO,
                    ("OnMapSpawn", "boat,Trigger,,0,-1"),
                    ("OnNewGame", "pattern,ForceSpawn,,0,-1"),
                ],
                &[
                    ("classname", "point_template"),
                    ("targetname", "pattern"),
                    ("Template01", "boat"),
                ],
                &[
                    RELAY,
                    ("targetname", "boat"),
                    ("spawnflags", "2"),
                    ("OnTrigger", "a,Gun,,0,-1"),
                ],
            ],
            |_| Vec::new(),
            is_new,
        );
        play.wait(0.1);
        play.count("a.gun()")
    };
    assert_eq!([heard(true), heard(false)], [2, 0]);
}

#[test]
fn the_start_of_the_map_is_told_once_everything_is_there() {
    for is_new in [true, false] {
        let mut play = Play::with_shapes(
            FAR,
            Vec::new(),
            &[],
            &[
                &[
                    AUTO,
                    ("spawnflags", "1"),
                    ("targetname", "auto"),
                    ("OnMapSpawn", "late,Trigger,,0,-1"),
                    ("OnNewGame", "a,New,,0,-1"),
                    ("OnMapTransition", "a,Came,,0,-1"),
                ],
                &[
                    AUTO,
                    ("globalstate", "Night"),
                    ("OnMapSpawn", "a,Night,,0,-1"),
                ],
                &[AUTO, ("globalstate", "day"), ("OnMapSpawn", "a,Day,,0,-1")],
                &[
                    ("classname", "env_global"),
                    ("spawnflags", "1"),
                    ("globalstate", "night"),
                    ("initialstate", "1"),
                ],
                &[
                    RELAY,
                    ("targetname", "late"),
                    ("OnTrigger", "a,Heard,,0,-1"),
                ],
            ],
            |_| Vec::new(),
            is_new,
        );
        play.wait(0.1);
        let count = |name: &str| play.count(&format!("a.{name}()"));
        assert_eq!(
            ["heard", "new", "came"].map(count),
            [1, usize::from(is_new), 0]
        );
        assert_eq!(["night", "day"].map(count), [1, 0]);
    }
}

#[test]
fn templates_hold_things_back_and_copy_them() {
    let cube = |x: f64| vec![[[x, -20.0, 0.0], [x + 40.0, 20.0, 40.0]]];
    let models = [cube(100.0), cube(200.0)];
    let play = |flags: &'static str| {
        let mut play = Play::new(
            [0.0; 3],
            Vec::new(),
            &models,
            &[
                &[
                    ("classname", "func_brush"),
                    ("targetname", "box"),
                    ("model", "*1"),
                    ("OnUser1", "lid,FireUser1,,0,-1"),
                ],
                &[
                    ("classname", "func_brush"),
                    ("targetname", "lid"),
                    ("model", "*2"),
                    ("parentname", "box"),
                    ("OnUser1", "a,Lid,,0,-1"),
                ],
                &[
                    ("classname", "point_template"),
                    ("targetname", "template"),
                    ("spawnflags", flags),
                    ("Template01", "Box"),
                    ("Template02", "lid"),
                    ("OnEntitySpawned", "box*,FireUser1,,0,-1"),
                ],
                &[
                    AUTO,
                    ("OnMapSpawn", "box,FireUser1,,0,-1"),
                    ("OnMapSpawn", "template,ForceSpawn,,1,-1"),
                    ("OnMapSpawn", "maker,ForceSpawn,,2,-1"),
                    ("OnMapSpawn", "box*,KillHierarchy,,3,-1"),
                ],
                &[
                    ("classname", "env_entity_maker"),
                    ("targetname", "maker"),
                    ("EntityTemplate", "template"),
                    ("origin", "0 300 0"),
                    ("angles", "0 90 0"),
                ],
            ],
        );
        play.wait(0.5);
        play
    };
    let body = |play: &Play| play.player.body();
    for (flags, has_first) in [("0", false), ("2", false), ("3", true)] {
        let mut play = play(flags);
        let is_free =
            |play: &Play, place: [f64; 3]| play.game.world.is_free(body(play), place.into());
        assert_eq!(play.seen(1).len(), usize::from(has_first));
        assert_eq!(is_free(&play, [120.0, 0.0, 1.0]), !has_first);
        assert_eq!(play.count("a.lid()"), usize::from(has_first));
        play.wait(1.0);
        assert_eq!(play.seen(2).len(), 1 + usize::from(has_first));
        assert!(!is_free(&play, [120.0, 0.0, 1.0]));
        // Where the maker stands and as it is turned.
        play.wait(1.0);
        assert!(!is_free(&play, [0.0, 420.0, 1.0]) && !is_free(&play, [0.0, 520.0, 1.0]));
        let copy = play.seen(2).pop().unwrap();
        assert_close(copy.motion.translation, [0.0, 300.0, 0.0], 1e-9);
        // Copies that know each other by new names speak only to their own.
        let expected = if flags == "0" {
            1 + 2
        } else {
            play.count("a.lid()")
        };
        assert_eq!(play.count("a.lid()"), expected);
        play.wait(1.0);
        assert!(play.seen(1).is_empty() && play.seen(2).is_empty());
        assert!(is_free(&play, [120.0, 0.0, 1.0]) && is_free(&play, [0.0, 420.0, 1.0]));
    }
    let named = play("0").wait(1.0).notes_with("lid&0001.fireuser1").len();
    assert_eq!(named, 1);
}

#[test]
fn templates_that_never_stop_do_not_fill_the_memory() {
    let mut play = logic(&[
        &[
            ("classname", "logic_timer"),
            ("RefireTime", "0.01"),
            ("OnTimer", "template,ForceSpawn,,0,-1"),
            ("OnTimer", "template,ForceSpawn,,0,-1"),
            ("OnTimer", "template,ForceSpawn,,0,-1"),
        ],
        &[
            ("classname", "point_template"),
            ("targetname", "template"),
            ("Template01", "thing"),
        ],
        &[RELAY, ("targetname", "thing")],
    ]);
    play.wait(60.0);
    let [things, _] = play.game.counts();
    assert!((16_000..=16_384).contains(&things), "{things}");
    assert_eq!(play.game.warnings.len(), 1);
}

#[test]
fn teleports_carry_the_player_and_the_look() {
    let teleport = |extra: &[(&'static str, &'static str)]| {
        let mut trigger = vec![
            ("classname", "trigger_teleport"),
            ("model", "*1"),
            ("spawnflags", "1"),
            ("target", "there"),
            ("OnStartTouch", "a,Gone,,0,-1"),
        ];
        trigger.retain(|(key, _)| !extra.iter().any(|(other, _)| other == key));
        trigger.extend(extra);
        let mut play = Play::new(
            [0.0, 7.0, 0.0],
            Vec::new(),
            &[gate(50.0)],
            &[
                &trigger,
                &[
                    ("classname", "info_teleport_destination"),
                    ("targetname", "there"),
                    ("origin", "1000 500 0"),
                    ("angles", "10 90 0"),
                ],
                &[
                    ("classname", "info_target"),
                    ("targetname", "mark"),
                    ("origin", "50 0 0"),
                ],
            ],
        );
        while play.jumps.is_empty() {
            play.step(walk(0.0), false);
        }
        assert_eq!(play.count("a.gone()"), 1);
        play
    };
    let play = teleport(&[]);
    assert_close(play.player.feet(), [1000.0, 500.0, 0.0], 0.1);
    let look = play.jumps[0].look.unwrap();
    assert!((look[0] - 10.0).abs() < 1e-3 && (look[1] - 90.0).abs() < 1e-3);
    assert_eq!(play.player.velocity().length(), 0.0);
    // As far from the target as from the mark.
    let play = teleport(&[("landmark", "mark")]);
    assert_close(play.player.feet(), [1000.0 - 15.0, 507.0, 0.0], 2.0);
    assert_eq!(play.jumps[0].look, None);
    assert!(play.player.velocity().x > 100.0);
    assert_eq!(teleport(&[("spawnflags", "33")]).jumps[0].look, None);

    // `point_teleport` brings somebody to the place where it was itself.
    let mut play = Play::new(
        [0.0; 3],
        Vec::new(),
        &[vec![[[300.0, 0.0, 0.0], [310.0, 10.0, 10.0]]]],
        &[
            &[AUTO, ("OnMapSpawn", "point*,Teleport,,0.1,-1")],
            &[
                ("classname", "point_teleport"),
                ("targetname", "point_player"),
                ("target", "!player"),
                ("origin", "200 0 0"),
            ],
            &[
                ("classname", "point_teleport"),
                ("targetname", "point_thing"),
                ("target", "thing"),
                ("origin", "0 100 0"),
            ],
            &[
                ("classname", "func_brush"),
                ("targetname", "thing"),
                ("model", "*1"),
            ],
        ],
    );
    play.wait(0.2);
    assert_close(play.player.feet(), [200.0, 0.0, 0.0], 0.1);
    assert_close(play.shift(4), [0.0, 100.0, 0.0], 1e-9);
}

#[test]
fn a_look_has_to_last_and_pain_comes_twice_a_second() {
    let area = vec![[[-50.0, -50.0, 0.0], [50.0, 50.0, 80.0]]];
    let mut play = Play::new(
        [0.0; 3],
        Vec::new(),
        &[area.clone(), area],
        &[
            &[
                ("classname", "trigger_look"),
                ("model", "*1"),
                ("spawnflags", "129"),
                ("target", "star"),
                ("LookTime", "0.5"),
                ("FieldOfView", "0.9"),
                ("OnTrigger", "a,Seen,,0,-1"),
            ],
            &[
                ("classname", "info_target"),
                ("targetname", "star"),
                ("origin", "0 300 60"),
            ],
            &[
                ("classname", "trigger_hurt"),
                ("model", "*2"),
                ("spawnflags", "1"),
                ("OnHurtPlayer", "a,Pain,,0,-1"),
            ],
        ],
    );
    play.run(common::look(0.0, 120.0, 0.0), 2.0);
    play.run(common::look(0.0, 110.0, 0.0), 0.4);
    play.run(common::look(0.0, 60.0, 0.0), 0.4);
    assert_eq!(play.count("a.seen()"), 0);
    play.run(common::look(0.0, 110.0, 0.0), 2.0);
    assert_eq!(play.count("a.seen()"), 1);
    assert!((9..=10).contains(&play.count("a.pain()")));
}

#[test]
fn whoever_does_not_look_in_time_is_not_waited_for() {
    let area = vec![[[-50.0, -50.0, 0.0], [50.0, 50.0, 80.0]]];
    let door = |start: [f64; 3], flags: &'static str| {
        let look: &[_] = &[
            ("classname", "trigger_look"),
            ("model", "*1"),
            ("spawnflags", flags),
            ("target", "star"),
            ("LookTime", "0.5"),
            ("Timeout", "3"),
            ("FieldOfView", "0.9"),
            ("OnTrigger", "a,Seen,,0,-1"),
            ("OnTimeout", "a,Late,,0,-1"),
        ];
        let star: &[_] = &[
            ("classname", "info_target"),
            ("targetname", "star"),
            ("origin", "0 300 60"),
        ];
        Play::new(
            start,
            Vec::new(),
            std::slice::from_ref(&area),
            &[look, star],
        )
    };
    let told = |play: &Play| [play.count("a.seen()"), play.count("a.late()")];
    let (away, there) = (common::look(0.0, 0.0, 0.0), common::look(0.0, 90.0, 0.0));
    let mut play = door([0.0; 3], "1");
    play.run(away, 2.9);
    assert_eq!(told(&play), [0, 0]);
    // Only one of both comes as long as the player stays, and both again when they come back.
    play.run(away, 1.0);
    play.run(there, 1.0);
    assert_eq!(told(&play), [0, 1]);
    for (look, expected) in [(away, [0, 2]), (there, [1, 2])] {
        play.player
            .teleport(glam::DVec3::X * 200.0, glam::DVec3::ZERO, &play.game.world);
        play.run(away, 0.1);
        play.player
            .teleport(glam::DVec3::ZERO, glam::DVec3::ZERO, &play.game.world);
        play.run(look, 4.0);
        assert_eq!(told(&play), expected);
    }

    // With bit 128 it is gone after the first of them.
    for (look, expected) in [(away, [0, 1]), (there, [1, 0])] {
        let mut play = door([0.0; 3], "129");
        play.run(look, 3.5);
        play.player
            .teleport(glam::DVec3::X * 200.0, glam::DVec3::ZERO, &play.game.world);
        play.run(away, 0.1);
        play.player
            .teleport(glam::DVec3::ZERO, glam::DVec3::ZERO, &play.game.world);
        play.run(away, 4.0);
        assert_eq!(told(&play), expected);
    }

    // Outside nobody counts.
    let mut play = door([200.0, 0.0, 0.0], "1");
    play.run(away, 5.0);
    assert_eq!(told(&play), [0, 0]);
}

#[test]
fn lamps_remember_their_state() {
    let mut play = logic(&[
        &[
            ("classname", "light"),
            ("targetname", "one"),
            ("style", "32"),
            ("spawnflags", "1"),
        ],
        &[
            ("classname", "light_spot"),
            ("targetname", "two"),
            ("style", "33"),
        ],
        &[("classname", "light"), ("style", "34")],
        // Two with one style: it shines as long as one of them does.
        &[
            ("classname", "light"),
            ("targetname", "three"),
            ("style", "35"),
        ],
        &[
            ("classname", "light"),
            ("targetname", "four"),
            ("style", "35"),
            ("spawnflags", "1"),
        ],
        &[
            AUTO,
            ("OnMapSpawn", "one,Toggle,,0.1,-1"),
            ("OnMapSpawn", "two,SetPattern,azz,0.1,-1"),
            ("OnMapSpawn", "two,TurnOff,,0.2,-1"),
        ],
    ]);
    let state = |play: &Play| {
        let lamps = play.game.lamps();
        let lamp = |style: u8| (lamps[&style].0, lamps[&style].1.to_owned());
        assert_eq!(lamps.len(), 3);
        assert!(lamps[&35].0);
        [lamp(32), lamp(33)]
    };
    let of = |is_on: bool, pattern: &str| (is_on, pattern.to_owned());
    assert_eq!(state(&play), [of(false, ""), of(true, "")]);
    play.wait(0.15);
    assert_eq!(state(&play), [of(true, ""), of(true, "azz")]);
    play.wait(0.15);
    assert_eq!(state(&play)[1], of(false, "azz"));
}

#[test]
fn a_signal_that_a_timer_does_not_know_changes_nothing() {
    let timer = &[
        ("classname", "logic_timer"),
        ("targetname", "clock"),
        ("RefireTime", "1"),
        ("OnTimer", "log,Alarm,,0,-1"),
    ];
    let auto = &[
        ("classname", "logic_auto"),
        ("OnMapSpawn", "clock,Unknown,,0.9,-1"),
        ("OnMapSpawn", "clock,Enable,,2.5,-1"),
    ];
    let mut play = common::Play::new([0.0; 3], vec![], &[], &[timer, auto]);
    play.wait(4.0);
    assert_eq!(play.heard("log.alarm()"), [1.0, 2.0, 3.5]);
}

#[test]
fn pictures_between_two_steps_have_their_own_time() {
    let mut play = logic(&[]);
    assert_eq!(play.game.time(0.5), 0.0, "nothing is before the start");
    play.run(IDLE, 0.3);
    for (share, time) in [(0.0, 0.29), (0.5, 0.295), (1.0, 0.3)] {
        assert_near(play.game.time(share), time, 1e-9);
    }
}
