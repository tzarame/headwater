//! Cameras that take the view of the player, and `env_zoom`. Rules: `docs/behaviour/opening.md`, section 3.

mod common;

use common::{IDLE, Play, walk};
use glam::Vec3;
use headwater_game::Hindrance;

type Keys<'a> = &'a [(&'a str, &'a str)];

fn play(things: &[Keys], signals: &[&str]) -> Play {
    let mut start = vec![("classname", "logic_auto")];
    start.extend(signals.iter().map(|signal| ("OnMapSpawn", *signal)));
    let all: Vec<_> = things.iter().copied().chain([&start[..]]).collect();
    Play::new([0.0; 3], Vec::new(), &[], &all)
}

fn camera<'a>(name: &'a str, origin: &'a str, flags: &'a str) -> Vec<(&'a str, &'a str)> {
    vec![
        ("classname", "point_viewcontrol"),
        ("targetname", name),
        ("origin", origin),
        ("angles", "10 90 5"),
        ("spawnflags", flags),
        ("wait", "1"),
        ("OnEndFollow", "end,Trigger,,0,-1"),
    ]
}

/// The place and the angles, rounded.
fn seen(play: &Play) -> Option<([i32; 3], [i32; 3])> {
    let view = play.game.gaze(1.0)?;
    let round = |values: [f32; 3]| values.map(|value| value.round() as i32);
    Some((round(view.position.into()), round(view.angles)))
}

#[test]
fn a_camera_takes_the_view_until_the_map_gives_it_back() {
    let (one, mut two) = (
        camera("one", "300 0 50", "28"),
        camera("two", "0 300 60", "28"),
    );
    // It looks at something below.
    two.push(("target", "goal"));
    let goal = [
        ("classname", "info_target"),
        ("targetname", "goal"),
        ("origin", "0 400 -40"),
    ];
    let mut own = play(
        &[&one, &two, &goal],
        &[
            "one,Enable,,0.1,-1",
            "two,Enable,,0.5,-1",
            "one,Disable,,0.7,-1",
            "two,Disable,,0.9,-1",
        ],
    );
    let feet = |own: &Play| own.player.feet().truncate();
    let there = feet(&own);
    assert!(seen(&own).is_none() && own.game.save(&own.player).is_ok());
    own.run(walk(0.0), 0.2);
    assert_eq!(seen(&own), Some(([300, 0, 50], [10, 90, 5])));
    let forever = Hindrance::Passes(f64::INFINITY);
    assert_eq!(own.game.hindrance(&own.player), Some(forever));
    assert!(own.game.save(&own.player).is_err());
    // The ears are there too.
    let (ears, yaw) = own.game.ears(&own.player, 0.0);
    assert_eq!(
        (ears.as_vec3(), yaw.round()),
        (Vec3::new(300.0, 0.0, 50.0), 90.0)
    );
    let before = feet(&own);
    assert!(before.distance(there) > 1.0);
    // Only what is left of the walk.
    own.run(walk(0.0), 0.2);
    assert!(feet(&own).distance(before) < 15.0);

    // The next one takes it from the first, which has nothing to give back any more.
    own.run(walk(0.0), 0.2);
    let below = Some(([0, 300, 60], [45, 90, 0]));
    assert_eq!(seen(&own), below);
    let still = feet(&own);
    own.run(walk(0.0), 0.2);
    assert_eq!(seen(&own), below);
    assert!(feet(&own).distance(still) < 0.1);
    assert_eq!(own.count("end.trigger()"), 0);
    own.run(walk(0.0), 0.4);
    assert_eq!((seen(&own), own.count("end.trigger()")), (None, 1));
    assert!(feet(&own).distance(still) > 10.0);
    assert!(own.game.save(&own.player).is_ok());
}

#[test]
fn some_cameras_let_go_by_themselves() {
    // By a step of the player, after its time, and when it is gone.
    let killed = ["it,Enable,,0.1,-1", "it,Kill,,0.5,-1"];
    let cases: [(_, &[_], f64, f64); 3] = [
        ("88", &killed[..1], 0.4, 0.45),
        ("16", &killed[..1], 2.0, 1.15),
        ("8", &killed, 2.0, 0.55),
    ];
    for (flags, signals, walks_from, ends) in cases {
        let mut own = play(&[&camera("it", "300 0 50", flags)], signals);
        own.wait(0.2);
        assert!(seen(&own).is_some(), "{flags}");
        own.wait(walks_from.min(ends - 0.1) - 0.2);
        assert!(seen(&own).is_some(), "{flags}");
        if walks_from < ends {
            own.run(walk(0.0), 0.05);
        } else {
            own.wait(0.15);
        }
        own.wait(0.05);
        assert_eq!(
            (seen(&own), own.count("end.trigger()")),
            (None, 1),
            "{flags}"
        );
    }
}

/// The field stays through saves on the way, see `Play::step`.
#[test]
fn the_map_changes_how_much_is_seen() {
    let zoom = |name, field, rate| {
        [
            ("classname", "env_zoom"),
            ("targetname", name),
            ("fov", field),
            ("rate", rate),
        ]
    };
    let (snap, slow, usual) = (
        zoom("snap", "10", "0"),
        zoom("slow", "50", "2"),
        zoom("usual", "0", "1"),
    );
    let mut own = play(
        &[&snap, &slow, &usual],
        &[
            "snap,Zoom,,0.1,-1",
            "slow,Zoom,,1,-1",
            "usual,Zoom,,4,-1",
            "slow,Zoom,,6,-1",
            "slow,UnZoom,,7,-1",
        ],
    );
    let mut at = |seconds: f64| {
        own.wait(seconds - own.game.time(1.0));
        let zoom = own.game.zoom(1.0);
        // What the user sees otherwise is 90 here.
        90.0 + (zoom.field - 90.0) * zoom.share
    };
    let near = |a: f32, b: f32| assert!((a - b).abs() < 0.7, "{a} is not {b}");
    near(at(0.05), 90.0);
    near(at(0.5), 10.0);
    // Slowly at first: a quarter of the time, and less than a sixth of the way.
    near(at(1.5), 10.0 + 40.0 * 0.156);
    near(at(2.0), 30.0);
    near(at(3.5), 50.0);
    near(at(4.5), 70.0);
    near(at(5.5), 90.0);
    // Half way there, and from here back.
    near(at(7.0), 70.0);
    near(at(9.5), 90.0);
}

#[test]
fn some_let_the_glasses_of_the_suit_work() {
    for (flags, expected) in [("0", 0.0), ("1", 1.0)] {
        let zoom = [
            ("classname", "env_zoom"),
            ("targetname", "zoom"),
            ("fov", "60"),
            ("spawnflags", flags),
        ];
        let mut own = play(&[&zoom], &["zoom,Zoom,,0,-1"]);
        own.game.kit.has_suit = true;
        for _ in 0..150 {
            own.game.wants.zooms = true;
            own.step(IDLE, false);
        }
        assert_eq!(own.game.glasses(1.0), expected);
        // The glasses show 30.
        let field = if expected > 0.0 { 30.0 } else { 60.0 };
        let zoom = own.game.zoom(1.0);
        assert_eq!((zoom.field, zoom.share), (field, 1.0));
    }
}
