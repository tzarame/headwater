//! Scenes: whole, damaged and random. `docs/behaviour/acting.md`, section 1, and
//! `docs/behaviour/map-logic.md`, 6.2.

use headwater_formats::scenes::{Action, Event, Scene, Scenes};
use headwater_test_game::scenes::{
    CurveFile, END, EventFile, FACE, GESTURE, GRIMACE, HOLDS, LOOK, LOOP, ORDER, PAUSE, SEQUENCE,
    SIGNAL, SPEAK, SceneFile, WALK, event, moment, play, scene, scenes_image,
};

fn everything() -> Vec<EventFile> {
    let mut walk = event("Ann", WALK, 1.0, 3.0, "Mark");
    walk.parameters[1] = "Walk_All Maintain_Distance".to_owned();
    (walk.flags, walk.near) = (HOLDS | 4, 48.0);
    let mut words = event("Ann", SPEAK, 0.25, 2.0, "Ann.Hello01");
    words.parameters[1] = "75dB".to_owned();
    let mut titled = event("ann", SPEAK, 2.0, 3.0, "Ann.Bye");
    titled.caption = "Ann.Bye_Text".to_owned();
    let mut gesture = event("Ann", GESTURE, 0.5, 2.5, "Wave");
    gesture.ramp = vec![(0.5, 255), (1.5, 51)];
    gesture.tags = vec![("apex".into(), 1024, 2048), ("end".into(), 3072, 3072)];
    let mut late = gesture.clone();
    late.tags.swap(0, 1);
    late.start = 0.6;
    let mut hidden = event("Ann", LOOK, 0.0, 3.0, "door");
    hidden.is_off = true;
    let mut heard = event("Ann", SIGNAL, 2.75, -1.0, "5");
    heard.is_off = true;
    let mut circle = moment(LOOP, 4.0, "1.5");
    circle.times = 3;
    let mut grimace = event("Bob", GRIMACE, 0.0, 3.0, "");
    let curve = |control, flags, limits, points: &[_]| CurveFile {
        control,
        flags,
        limits,
        points: points.to_vec(),
    };
    grimace.face = vec![
        curve("Smile", 1 | 2, [0.0, 1.0], &[(1.0, 0), (2.0, 255)]),
        curve("off", 2, [0.0, 1.0], &[(1.0, 0)]),
        curve("empty", 1, [0.0, 1.0], &[]),
        curve("damaged", 1, [0.0, 1.0], &[(2.0, 0), (1.0, 0)]),
        curve("head_tilt", 1, [-15.0, 15.0], &[(0.5, 51)]),
    ];
    let mut waits = moment(PAUSE, 3.5, "automate");
    waits.parameters[1] = "Resume 2.0".to_owned();
    vec![
        walk,
        words,
        titled,
        gesture,
        late,
        hidden,
        heard,
        circle,
        waits,
        grimace,
        event("Bob", ORDER, 1.0, 1.5, "AI_BLINK"),
        event("Bob", ORDER, 1.0, 1.5, "AI_HOLSTER"),
        event("Bob", LOOK, -0.1, 3.0, "!Player"),
        event("Bob", FACE, 1.0, 1.5, "Ann"),
        event("Bob", SEQUENCE, 1.0, 2.0, "Open_Door"),
        moment(PAUSE, 2.9, "noaction"),
        moment(END, 4.5, "noaction"),
    ]
}

fn files() -> Vec<SceneFile> {
    let mut signals_after_the_end =
        scene("scenes\\late.vcd", 5000, &[(4.5, 2), (0.5, 1)], Some(4.0));
    signals_after_the_end.is_packed = true;
    vec![
        scene(
            "scenes\\yard\\door.vcd",
            9590,
            &[(0.25, 1), (4.35, 2), (7.0, 16)],
            None,
        ),
        signals_after_the_end,
        scene("scenes\\nothing.vcd", 0, &[], None),
        play("scenes\\play.vcd", 5000, &everything()),
    ]
}

fn get(file: &[SceneFile], path: &str) -> Result<Option<Scene>, String> {
    Scenes::read(scenes_image(file))
        .unwrap()
        .get(path.as_bytes())
}

fn signals(scene: &Scene) -> Vec<(f64, u8)> {
    scene.signals().collect()
}

#[test]
fn scenes_are_found_by_their_path_and_tell_their_times() {
    let door = get(&files(), "Scenes/yard\\Door.VCD").unwrap().unwrap();
    assert!((door.length - 9.59).abs() < 1e-6);
    let times = [(0.25, 1), (f64::from(4.35_f32), 2), (7.0, 16)];
    assert_eq!(signals(&door), times);
    assert_eq!((door.completion(), &door.damage), (None, &None));

    // Packed, and with its marks in another order.
    let late = get(&files(), "scenes/late.vcd").unwrap().unwrap();
    assert_eq!(signals(&late), [(0.5, 1), (4.5, 2)]);
    assert_eq!((late.length, late.completion()), (5.0, Some(4.0)));

    let nothing = get(&files(), "scenes/nothing.vcd").unwrap().unwrap();
    // Only the ghost is there.
    assert_eq!((nothing.length, nothing.events.len()), (0.0, 1));
    assert_eq!(get(&files(), "scenes/door.vcd"), Ok(None));
    assert_eq!(get(&[], "scenes/door.vcd"), Ok(None));
    let all = Scenes::read(scenes_image(&files())).unwrap();
    assert_eq!((all.len(), all.all().filter(Result::is_ok).count()), (4, 4));
}

#[test]
fn everything_that_people_do_is_read() {
    let scene = get(&files(), "scenes/play.vcd").unwrap().unwrap();
    assert_eq!(scene.damage, None);
    let is_sorted = scene.events.is_sorted_by(|a, b| a.start <= b.start);
    // The names are told apart by their case, as in the file: finding people is not done here.
    assert_eq!(scene.actors, ["ann", "ann", "bob", "ghost"]);
    let found = |wanted: fn(&Action) -> bool| -> &Event {
        let mut events = scene.events.iter();
        events.find(|event| wanted(&event.action)).unwrap()
    };
    // Rows and actors that are switched off are played like all others.
    assert!(is_sorted && scene.events.len() == everything().len() + 1);
    let hidden = found(|action| *action == Action::Look("door".into()));
    assert_eq!((hidden.start, hidden.end), (0.0, Some(3.0)));
    assert_eq!(signals(&scene), [(2.75, 5)]);
    assert!(scene.events.iter().any(|event| event.actor == Some(3)));

    let walk = found(|action| matches!(action, Action::Walk { .. }));
    let expected = Action::Walk {
        to: "mark".into(),
        how: "walk_all".into(),
        distance: 48.0,
    };
    assert_eq!(
        (&walk.action, walk.actor, walk.holds),
        (&expected, Some(0), true)
    );
    assert_eq!((walk.start, walk.end), (1.0, Some(3.0)));
    let words = found(|action| matches!(action, Action::Speak { .. }));
    let speak = |sound: &str, volume: &str, caption: &str| Action::Speak {
        sound: sound.into(),
        volume: volume.into(),
        caption: caption.into(),
    };
    assert_eq!(words.action, speak("ann.hello01", "75db", "ann.hello01"));
    let titled = found(|a| matches!(a, Action::Speak { sound, .. } if sound == "ann.bye"));
    assert_eq!(titled.action, speak("ann.bye", "", "ann.bye_text"));
    assert!(!words.holds);

    let gestures: Vec<_> = scene
        .events
        .iter()
        .filter_map(|event| match &event.action {
            Action::Gesture { name, tags } => Some((name.as_str(), tags.clone())),
            _ => None,
        })
        .collect();
    // Tags that go back are worth nothing.
    let tags = vec![[0.25, 0.5], [0.75, 0.75]];
    assert_eq!(gestures, [("wave", tags), ("wave", vec![])]);

    // It begins a little before the scene.
    let look = found(|action| *action == Action::Look("!player".into()));
    assert_eq!(
        (look.start, &look.action),
        (0.0, &Action::Look("!player".into()))
    );
    let face = found(|action| matches!(action, Action::Face(_)));
    assert_eq!(
        (face.actor, &face.action),
        (Some(2), &Action::Face("ann".into()))
    );
    let sequence = found(|action| matches!(action, Action::Sequence(_)));
    assert_eq!(sequence.action, Action::Sequence("open_door".into()));
    let pauses = scene.events.iter().filter_map(|event| match event.action {
        Action::Pause(wait) => Some((event.actor, wait)),
        _ => None,
    });
    assert_eq!(
        pauses.collect::<Vec<_>>(),
        [(None, None), (None, Some(2.0))]
    );
    let grimace = found(|action| matches!(action, Action::Grimace(_)));
    let Action::Grimace(curves) = &grimace.action else {
        unreachable!();
    };
    let [smile, tilt] = &curves[..] else {
        panic!("{curves:?}");
    };
    // The ends are held.
    assert_eq!(smile.control, "smile");
    assert_eq!(
        [0.0, 1.0, 1.25, 2.0, 2.9].map(|t| smile.at(t)),
        [0.0, 0.0, 0.25, 1.0, 1.0]
    );
    assert_eq!(
        (&tilt.control[..], tilt.at(0.0), tilt.at(9.0)),
        ("head_tilt", -9.0, -9.0)
    );
    let orders = scene.events.iter().map(|event| &event.action);
    let orders: Vec<_> = orders
        .filter(|action| matches!(action, Action::Blink | Action::Other(_)))
        .collect();
    assert_eq!(orders, [&Action::Blink, &Action::Other(ORDER)]);
    let circle = found(|action| matches!(action, Action::Loop { .. }));
    let expected = Action::Loop {
        to: 1.5,
        times: Some(3),
    };
    assert_eq!(circle.action, expected);
    assert_eq!(scene.completion(), Some(4.5));
}

/// `docs/behaviour/acting.md`, 3.2.
#[test]
fn a_curve_tells_how_much_an_event_counts() {
    let scene = get(&files(), "scenes/play.vcd").unwrap().unwrap();
    let mut events = scene.events.iter();
    // From 0.5 on for two seconds, with points at 0.5 and at 1.5 seconds.
    let wave = events.find(|event| matches!(event.action, Action::Gesture { .. }));
    let wave = wave.unwrap();
    for (seconds, share) in [
        (-0.01, 0.0),
        (0.0, 0.0),
        // Gently from nothing, since there is no point at the start.
        (0.125, 0.15625),
        (0.25, 0.5),
        (0.5, 1.0),
        (1.0, 0.6),
        (1.5, 0.2),
        (1.75, 0.1),
        (2.0, 0.0),
        (2.01, 0.0),
    ] {
        let seen = wave.share(seconds);
        assert!((seen - share).abs() < 1e-6, "{seconds}: {seen}");
    }
    let plain = Event {
        ramp: Vec::new(),
        ..wave.clone()
    };
    assert_eq!(
        [-0.1, 0.0, 2.0, 2.1].map(|t| plain.share(t)),
        [0.0, 1.0, 1.0, 0.0]
    );
    let whole = Event {
        ramp: vec![[0.0, 1.0], [2.0, 1.0]],
        ..wave.clone()
    };
    assert_eq!([0.0, 0.7, 2.0].map(|t| whole.share(t)), [1.0; 3]);
}

#[test]
fn marks_that_mean_nothing_are_left_out() {
    let mut file = scene("a", 1000, &[(0.5, 1), (0.6, 0), (0.7, 17)], None);
    for (kind, time) in [(SIGNAL, 0.8), (END, 0.9), (END, 0.95)] {
        file.events.push(moment(kind, time, "noaction"));
    }
    // They are the same if all else cannot be read: then they are found by their look.
    for is_damaged in [false, true] {
        file.is_damaged = is_damaged;
        let read = get(&[file.clone()], "a").unwrap().unwrap();
        assert_eq!(read.damage.is_some(), is_damaged);
        assert_eq!(signals(&read), [(0.5, 1)]);
        // The first end counts.
        assert_eq!(read.completion(), Some(f64::from(0.9_f32)));
    }
}

#[test]
fn damaged_files_are_refused_with_a_reason() {
    let whole = scenes_image(&files());
    let refused = |at: usize, bytes: &[u8]| {
        let mut data = whole.clone();
        data[at..at + bytes.len()].copy_from_slice(bytes);
        Scenes::read(data).err().unwrap_or_default()
    };
    assert!(refused(0, b"VSIG").contains("signature"));
    assert!(refused(4, &[3]).contains("version 3"));
    for at in [8, 12, 16] {
        assert!(refused(at, &[0xff; 4]).contains("cut off"), "{at}");
    }
    for length in [0, 19, 40] {
        assert!(Scenes::read(whole[..length].to_vec()).is_err());
    }

    for time in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e9] {
        let file = scene("a", 1000, &[(time, 1)], None);
        assert!(get(&[file], "a").unwrap_err().contains("seconds"), "{time}");
    }
    let endless = scene("a", u32::MAX, &[], None);
    assert!(get(&[endless], "a").unwrap_err().contains("seconds"));
    // An entry whose data or summary lie elsewhere, one that is no scene, and a damaged packed one.
    let table = u32::from_le_bytes(whole[16..20].try_into().unwrap()) as usize;
    for (n, file) in files().iter().enumerate() {
        for (field, value) in [(4, u32::MAX), (8, u32::MAX), (12, u32::MAX), (4, 0)] {
            let mut data = whole.clone();
            for entry in 0..files().len() {
                data[table + 16 * entry + field..][..4].copy_from_slice(&value.to_le_bytes());
            }
            let scenes = Scenes::read(data).unwrap();
            assert!(scenes.get(file.path.as_bytes()).is_err(), "{n} {field}");
        }
    }
}

/// Cut anywhere, a scene still has the marks that are left.
#[test]
fn a_scene_that_is_cut_off_only_keeps_its_times() {
    let mut file = play("a", 5000, &everything());
    file.events.insert(0, moment(SIGNAL, 0.5, "4"));
    let whole = scenes_image(&[file]);
    let table = u32::from_le_bytes(whole[16..20].try_into().unwrap()) as usize;
    let length = u32::from_le_bytes(whole[table + 8..][..4].try_into().unwrap());
    let mut with_signal = 0;
    for cut in 5..length {
        let mut data = whole.clone();
        data[table + 8..][..4].copy_from_slice(&cut.to_le_bytes());
        let scene = Scenes::read(data).unwrap().get(b"a").unwrap().unwrap();
        assert!(scene.damage.is_some(), "{cut}");
        with_signal += usize::from(signals(&scene).contains(&(0.5, 4)));
        let is_mark = |event: &Event| matches!(event.action, Action::Signal(_) | Action::End);
        assert!(scene.events.iter().all(is_mark));
    }
    assert_eq!(with_signal, length as usize - 9 - 1 - 29);
}

#[test]
fn random_damage_never_panics() {
    let whole = scenes_image(&files());
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut below = |limit: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 16) as usize % limit
    };
    let (mut read, mut refused, mut partly) = (0, 0, 0);
    for _ in 0..3000 {
        let mut data = whole.clone();
        for _ in 0..=below(4) {
            let at = below(data.len());
            data[at] = [0, 0xff, 0x7f, below(256) as u8][below(4)];
        }
        data.truncate(data.len() - below(3) * below(40));
        let Ok(scenes) = Scenes::read(data) else {
            refused += 1;
            continue;
        };
        for file in files() {
            match scenes.get(file.path.as_bytes()) {
                Ok(found) => {
                    for event in found.iter().flat_map(|scene| &scene.events) {
                        assert!(event.start.is_finite() && event.start >= 0.0);
                        let ends = [0.0, 0.3, 1.0, 1e9].map(|time| event.share(time));
                        assert!(ends.iter().all(|share| (0.0..=1.0).contains(share)));
                    }
                    let is_partly = found.iter().any(|scene| scene.damage.is_some());
                    partly += usize::from(is_partly);
                    read += usize::from(found.is_some());
                }
                Err(_) => refused += 1,
            }
        }
    }
    let counts = [read, refused, partly];
    assert!(counts.iter().all(|count| *count > 300), "{counts:?}");
}
