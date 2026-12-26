//! Those who die fall. Rules, numbers and what has to hold: `docs/behaviour/map-physics.md`, 3.8.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::{DAffine3, DVec3, dvec3};
use headwater_files::Game as Files;
use headwater_game::{Blow, Event, Id, PLAYER, harm};
use headwater_test_game::limp::{FALLER, HEAD, KNEE, RUN, faller, tie};
use headwater_test_game::{
    CRATE, GAME, ModelFile, crate_model, map_of_boxes, temporary, write_file,
};
use headwater_world::items::add_patterns;
use headwater_world::models::Models;
use headwater_world::solid::Solids;
use headwater_world::timing::Timing;
use headwater_world::vehicles::AIRBOAT;

use common::{Boxes, IDLE, Play, assert_near, floor, look, text, walk};
use fights::{POLICE, Pairs, arsenal, only, thing, watch};

const FAR: [f64; 3] = [-500.0, 0.0, 0.0];

/// A floor, walls, things and people with files, as a map is loaded.
fn play_with(
    model: &ModelFile,
    feet: [f64; 3],
    walls: Boxes,
    models: &[Boxes],
    entities: &[Pairs],
) -> Play {
    let (mut play, timing) = unlearned(model, feet, walls, models, entities);
    play.game.learn(timing);
    play
}

/// The same before the times of the files are known.
fn unlearned(
    model: &ModelFile,
    feet: [f64; 3],
    walls: Boxes,
    models: &[Boxes],
    entities: &[Pairs],
) -> (Play, Timing) {
    let dir = temporary();
    headwater_test_game::limp::write(dir.path(), model);
    let mut heavy = crate_model();
    heavy.matter = Some((500.0, String::new()));
    heavy.write(dir.path(), CRATE);
    let mut all = vec![walls];
    all[0].push(floor());
    all.extend(models.iter().cloned());
    let entities: Vec<_> = entities.iter().map(Vec::as_slice).collect();
    let mut file = map_of_boxes(&all, &text(&entities));
    file.weigh(&vec![(1, 50.0, "wood"); models.len()]);
    write_file(
        &dir.path().join(format!("{GAME}/maps/fall.bsp")),
        file.encode(),
    );
    let mut files = Files::open(dir.path(), GAME).unwrap();
    let mut map = files.open_map("fall".as_ref()).unwrap();
    add_patterns(&mut map);
    let models = Models::load(&files, &map);
    let solids = Solids::new(&map, &models);
    let arms = arsenal(&map);
    let timing = Timing::load(&files, &map, &models);
    let mut play = Play::of_solids(map, solids, feet);
    play.game.arms = arms;
    (play, timing)
}

fn play(feet: [f64; 3], walls: Boxes, models: &[Boxes], entities: &[Pairs]) -> Play {
    play_with(&faller(), feet, walls, models, entities)
}

/// He does not see the player.
fn police(origin: &'static str, more: &[(&'static str, &'static str)]) -> Pairs {
    thing(POLICE, origin, more)
}

fn parts(play: &Play, id: Id) -> Vec<DAffine3> {
    let own = play.game.placed(1.0).find(|own| own.id == id);
    let own = own.unwrap_or_else(|| panic!("{id} is gone"));
    own.limp.expect("he has fallen").parts
}

/// The middle of all parts, which weigh the same.
fn middle(places: &[DAffine3]) -> DVec3 {
    let own = [1.0, 7.0, 5.0, -8.5, -9.0, -8.5, -9.0];
    let all = places.iter().zip(own);
    let all = all.map(|(place, up)| place.transform_point3(DVec3::Z * up));
    all.sum::<DVec3>() / places.len() as f64
}

/// Kills without a push.
fn kill(play: &mut Play, id: Id) {
    assert!(play.game.hurt(
        id,
        Blow {
            amount: 1000.0,
            kind: harm::FALL,
            from: None,
            at: None,
            by: PLAYER
        }
    ));
}

/// The seconds until nothing of him moves, at most ten.
fn settle(play: &mut Play, id: Id) -> f64 {
    let mut last = parts(play, id);
    let mut since = 0;
    for step in 1..=1000 {
        play.step(IDLE, false);
        let now = parts(play, id);
        if now != last {
            since = step;
        }
        last = now;
    }
    f64::from(since) / 100.0
}

/// By how many degrees each joint is beyond its limits, for each axis. All bones are at rest without
/// a turn.
fn beyond(places: &[DAffine3]) -> Vec<[f64; 3]> {
    let turn = |part: usize| places[part].to_scale_rotation_translation().1;
    let still = [0.0; 2];
    let hip = |side: f64| {
        [
            [-25.0 - 15.0 * side, 25.0 - 15.0 * side],
            [-97.0, 25.0],
            [-20.0, 20.0],
        ]
    };
    let all = [
        (0, 1, [[-25.0, 25.0], [-30.0, 50.0], [-40.0, 40.0]]),
        (1, 2, [[-20.0, 20.0], [-25.0, 30.0], [-20.0, 20.0]]),
        (0, 3, hip(-1.0)),
        (3, 4, [still, KNEE, still]),
        (0, 5, hip(1.0)),
        (5, 6, [still, KNEE, still]),
    ];
    let all = all.map(|(parent, child, limits)| {
        let bend = turn(parent).inverse() * turn(child);
        let bend = if bend.w < 0.0 { -bend } else { bend };
        let bend = bend.to_scaled_axis().to_array().map(f64::to_degrees);
        [0, 1, 2].map(|axis| (limits[axis][0] - bend[axis]).max(bend[axis] - limits[axis][1]))
    });
    all.into()
}

#[track_caller]
fn assert_lies_well(places: &[DAffine3], floor: f64) {
    let worst = beyond(places).concat().into_iter().fold(0.0, f64::max);
    assert!(worst < 10.0, "a joint is {worst} degrees beyond its limits");
    // The thinnest part is 3 around its bone.
    let lowest = places
        .iter()
        .map(|own| own.translation.z)
        .fold(f64::MAX, f64::min);
    assert!(lowest > floor + 1.0, "a part is at {lowest}");
}

#[test]
fn who_dies_falls_to_the_floor_and_lies_still() {
    let mut play = play(FAR, Vec::new(), &[], &[police("0 0 1", &[])]);
    play.wait(0.1);
    let id = only(&play, POLICE);
    let was = play.seen(1)[0].motion.translation;
    kill(&mut play, id);
    // No jump: the parts are where the bones were.
    let [hips, .., shin] = parts(&play, id)[..] else {
        panic!("too few parts");
    };
    assert!(
        (hips.translation - was - dvec3(0.0, 0.0, 36.0)).length() < 2.0,
        "{was} {hips}"
    );
    assert_near(shin.translation.z - was.z, 17.0, 1.0);
    let seconds = settle(&mut play, id);
    assert!((0.5..3.0).contains(&seconds), "{seconds}");
    let places = parts(&play, id);
    assert_lies_well(&places, 0.0);
    assert!(places[HEAD].translation.z < 20.0, "{}", places[HEAD]);
}

/// Killed while running he keeps his speed, and nobody else is there to push him.
#[test]
fn who_runs_falls_on_in_the_same_way() {
    const PISTOL: (&str, &str) = ("additionalequipment", "weapon_pistol");
    let looks = ("angles", "0 180 0");
    let mut play = play(
        [-1500.0, 0.0, 0.0],
        Vec::new(),
        &[],
        &[police("0 0 1", &[looks, PISTOL, ("weapondrawn", "1")])],
    );
    play.game.kit.has_suit = true;
    play.wait(2.0);
    let id = only(&play, POLICE);
    let feet = |play: &Play| play.seen(1)[0].motion.translation;
    let from = feet(&play);
    play.step(IDLE, false);
    let speed = (feet(&play) - from) * 100.0;
    assert_near(speed.length(), RUN, 2.0);
    kill(&mut play, id);
    let was = parts(&play, id);
    play.step(IDLE, false);
    let now = parts(&play, id);
    let falls = (middle(&now) - middle(&was)) * 100.0;
    assert!(
        (falls - speed).with_z(0.0).length() < RUN * 0.1,
        "{falls} {speed}"
    );
    // One leg was on its way to the front and the other one to the back.
    let [left, right] = [4, 6].map(|shin| (now[shin].translation - was[shin].translation) * 100.0);
    assert!((left - right).length() > 60.0, "{left} {right}");
}

/// Movements bend joints farther than the files allow. That does not tear at anybody, but soon it is
/// gone.
#[test]
fn joints_bend_back_into_their_limits() {
    // Standing, the head is 40 degrees away from where it may be.
    let nods = [[-5.0, 5.0], [40.0, 60.0], [-5.0, 5.0]];
    let mut model = faller();
    model.rig.as_mut().unwrap().ties = tie(0, 1, [[-20.0, 20.0]; 3]) + &tie(1, HEAD, nods);
    let mut play = play_with(&model, FAR, Vec::new(), &[], &[police("0 0 1", &[])]);
    play.wait(0.1);
    let id = only(&play, POLICE);
    kill(&mut play, id);
    let nod = |play: &Play| {
        let places = parts(play, id);
        let turn = |part: usize| places[part].to_scale_rotation_translation().1;
        let bend = (turn(1).inverse() * turn(HEAD)).to_scaled_axis();
        bend.y.to_degrees()
    };
    play.wait(0.06);
    assert!(nod(&play).abs() < 10.0, "{}", nod(&play));
    play.wait(0.25);
    assert!((38.0..65.0).contains(&nod(&play)), "{}", nod(&play));
}

/// Knees give way to the side only for a moment, even when somebody falls down a high staircase.
#[test]
fn joints_hold_on_the_way_down() {
    let steps: Boxes = (0..12)
        .map(|n| {
            let [x, z] = [f64::from(n) * 16.0, 200.0 - f64::from(n) * 16.0];
            [[x, -100.0, 0.0], [x + 16.0, 100.0, z]]
        })
        .chain([[[-300.0, -100.0, 0.0], [0.0, 100.0, 200.0]]])
        .collect();
    for push in [150.0, 300.0] {
        let mut play = play(
            [-1000.0, 0.0, 0.0],
            steps.clone(),
            &[],
            &[police("-10 0 201", &[])],
        );
        play.wait(0.1);
        let id = only(&play, POLICE);
        let was = parts_at_rest(&play);
        let blow = Blow {
            amount: push,
            kind: harm::CLUB,
            from: Some(was - DVec3::X * 50.0),
            at: Some(was),
            by: PLAYER,
        };
        assert!(play.game.hurt(id, blow));
        let to_the_side = |play: &Play| {
            let all = beyond(&parts(play, id));
            let knees = [3, 5].map(|knee| all[knee][0].max(all[knee][2]));
            knees[0].max(knees[1])
        };
        let mut bends: Vec<_> = (0..500)
            .map(|_| {
                play.step(IDLE, false);
                to_the_side(&play)
            })
            .collect();
        bends.sort_by(f64::total_cmp);
        // Beginnings that differ by a thousandth of a unit give 5 to 13 and 11 to 37.
        assert!(
            bends[475] < 14.0 && bends[499] < 45.0,
            "{:?}",
            &bends[475..]
        );
        let rest = to_the_side(&play);
        assert!(
            rest < 5.0,
            "a knee stays bent by {rest} degrees to the side"
        );
        let places = parts(&play, id);
        assert_lies_well(&places, 0.0);
        assert!(
            places[0].translation.x > 10.0,
            "he has not left the landing"
        );
    }
}

/// Where the hips are of somebody who stands.
fn parts_at_rest(play: &Play) -> DVec3 {
    play.seen(1)[0].motion.translation + DVec3::Z * 36.0
}

/// A bullet throws nobody, an explosion does, and up.
#[test]
fn what_kills_pushes() {
    let pushed = |amount: f64, kind: u32| {
        let mut play = play(FAR, Vec::new(), &[], &[police("0 0 1", &[])]);
        play.wait(0.1);
        let id = only(&play, POLICE);
        // This leaves him almost nothing and pushes nobody.
        let blow = Blow {
            amount: 39.0,
            kind: harm::FALL,
            from: None,
            at: None,
            by: PLAYER,
        };
        assert!(!play.game.hurt(id, blow));
        let hips = parts_at_rest(&play);
        let blow = Blow {
            amount,
            kind,
            from: Some(hips - DVec3::Y * 100.0),
            at: Some(hips),
            by: PLAYER,
        };
        assert!(play.game.hurt(id, blow));
        let was = parts(&play, id);
        play.step(IDLE, false);
        let now = parts(&play, id);
        let hips = (now[0].translation - was[0].translation) * 100.0;
        ((middle(&now) - middle(&was)) * 100.0, hips)
    };
    // 150 for each point of harm, shared by 70 kg.
    let (all, hips) = pushed(28.0, harm::BULLET);
    assert_near(all.y, 60.0, 8.0);
    assert!(hips.y > all.y * 1.2, "{hips} {all}");
    let (all, _) = pushed(56.0, harm::BLAST);
    assert_near(all.y, 120.0, 10.0);
    assert_near(all.z, 40.0 - 6.0, 10.0);
    let (all, _) = pushed(56.0, harm::POISON);
    assert!(all.length() < 15.0, "{all}");
}

/// What kills somebody by flying there takes the body along (`docs/behaviour/weapons.md`, 4.6).
#[test]
fn a_thing_that_kills_pushes_the_body() {
    let own = [
        ("model", "*1"),
        ("targetname", "cube"),
        ("spawnflags", "32768"),
    ];
    let blast = [
        ("targetname", "blast"),
        ("targetentityname", "cube"),
        ("magnitude", "60"),
        ("spawnflags", "1"),
    ];
    let signals = [
        ("OnMapSpawn", "cube,EnableMotion,,0.1,-1"),
        ("OnMapSpawn", "blast,Explode,,0.1,-1"),
    ];
    let things = [
        police("100 0 1", &[]),
        thing("func_physbox", "0 0 45", &own),
        thing("env_physexplosion", "-40 0 45", &blast),
        thing("logic_auto", "0 0 0", &signals),
    ];
    let cube = vec![[[-8.0; 3], [8.0; 3]]];
    let mut play = play(FAR, Vec::new(), &[cube], &things);
    while play.game.fallen() == [0, 0] {
        assert!(play.game.time(1.0) < 1.0, "it does not kill him");
        play.step(IDLE, false);
    }
    let id = play.seen(1)[0].id;
    let was = middle(&parts(&play, id));
    play.wait(0.1);
    let way = middle(&parts(&play, id)) - was;
    // 50 kg with 300 units a second, for 70 kg.
    assert!((10.0..25.0).contains(&way.x), "{way}");
}

/// Many who die at once: only six of them fall in parts. The others topple over in one piece, and nobody
/// hangs in the air.
#[test]
fn only_a_few_move() {
    const PLACES: [&str; 8] = [
        "0 -350 1", "0 -250 1", "0 -150 1", "0 -50 1", "0 50 1", "0 150 1", "0 250 1", "0 350 1",
    ];
    let all: Vec<_> = PLACES.iter().map(|at| police(at, &[])).collect();
    let mut play = play(FAR, Vec::new(), &[], &all);
    play.wait(0.1);
    let ids = play.game.find(POLICE);
    for id in &ids {
        kill(&mut play, *id);
    }
    play.step(IDLE, false);
    assert_eq!(play.game.fallen(), [6, 6]);
    play.wait(5.0);
    assert_eq!(play.game.fallen(), [6, 0]);
    let all = play.game.placed(1.0).filter(|own| ids.contains(&own.id));
    for own in all {
        match &own.limp {
            Some(limp) => assert!(limp.parts[0].translation.z < 15.0),
            None => assert!((own.turn * DVec3::Z).z.abs() < 0.3 && own.origin.z < 15.0),
        }
    }
    assert_eq!(play.seen(1).len(), 1);
}

/// One who lies already stops for the next one who dies, although the parts still tremble.
#[test]
fn who_lies_makes_room_for_the_next_one() {
    let places = [
        "0 -300 1", "0 -200 1", "0 -100 1", "0 0 1", "0 100 1", "0 200 1", "0 300 1",
    ];
    let all: Vec<_> = places.iter().map(|at| police(at, &[])).collect();
    let mut play = play(FAR, Vec::new(), &[], &all);
    play.wait(0.1);
    for (n, id) in play.game.find(POLICE).into_iter().enumerate() {
        if n == 6 {
            play.wait(0.9);
            assert_eq!(play.game.fallen(), [6, 6]);
        }
        kill(&mut play, id);
        play.wait(0.1);
    }
    assert_eq!(play.game.fallen(), [7, 6]);
}

/// Whoever is in a wall cannot get out and does not go on trying.
#[test]
fn who_dies_in_a_wall_comes_to_rest() {
    let walls = vec![[[-40.0, -40.0, 0.0], [40.0, 40.0, 30.0]]];
    let mut play = play(FAR, walls, &[], &[police("0 0 1", &[])]);
    play.wait(0.1);
    let id = only(&play, POLICE);
    kill(&mut play, id);
    play.wait(11.0);
    assert_eq!(play.game.fallen(), [1, 0]);
    let place = parts(&play, id)[0].translation;
    assert!(place.length() < 100.0 && place.z > 0.0, "{place}");
}

/// Somebody lies across a doorway: the player walks over him, and the door closes.
#[test]
fn who_has_fallen_is_in_nobodys_way() {
    let walls = vec![
        [[-4.0, -300.0, 0.0], [4.0, -24.0, 200.0]],
        [[-4.0, 24.0, 0.0], [4.0, 300.0, 200.0]],
    ];
    let leaf = vec![[[-2.0, -24.0, 0.0], [2.0, 24.0, 100.0]]];
    let door = [
        ("model", "*1"),
        ("targetname", "door"),
        ("movedir", "0 90 0"),
        ("speed", "50"),
        ("wait", "-1"),
        ("lip", "0"),
        // It is open at first.
        ("spawnflags", "1"),
    ];
    let mut play = play(
        [-60.0, 0.0, 0.0],
        walls,
        &[leaf],
        &[
            police("0 0 1", &[("angles", "0 90 0")]),
            thing("func_door", "0 0 0", &door),
            thing(
                "logic_timer",
                "0 0 0",
                &[("RefireTime", "6"), ("OnTimer", "door,Close,,0,1")],
            ),
        ],
    );
    play.wait(0.1);
    let id = only(&play, POLICE);
    kill(&mut play, id);
    play.wait(3.0);
    let hips = parts(&play, id)[0].translation;
    assert!(hips.x.abs() < 40.0 && hips.y.abs() < 24.0, "{hips}");
    let was = parts(&play, id);
    play.run(walk(0.0), 1.0);
    assert!(play.player.feet().x > 60.0, "{}", play.player.feet());
    assert_eq!(parts(&play, id), was, "the player does not wake him");
    let open = play.shift(2).y;
    play.wait(5.0);
    assert_near((play.shift(2).y - open).abs(), 48.0, 0.5);
    let lowest = |places: &[DAffine3]| {
        places
            .iter()
            .map(|own| own.translation.z)
            .fold(9.0, f64::min)
    };
    assert!(lowest(&parts(&play, id)) > 1.0);
}

/// `phys_ragdollmagnet` pulls those who die near it, once, if it is meant for them.
#[test]
fn magnets_pull_those_who_die() {
    let speed = |keys: &[(&'static str, &'static str)]| {
        let magnet = thing("phys_ragdollmagnet", "100 0 30", keys);
        let own = police("0 0 1", &[("targetname", "one")]);
        let mut play = play(FAR, Vec::new(), &[], &[own, magnet]);
        play.wait(0.1);
        let id = only(&play, POLICE);
        kill(&mut play, id);
        let was = parts(&play, id);
        play.step(IDLE, false);
        (middle(&parts(&play, id)) - middle(&was)) * 100.0
    };
    const NEAR: (&str, &str) = ("radius", "200");
    // Twice its force, for 70 kg. The feet rub on the floor.
    assert_near(speed(&[NEAR, ("force", "3500")]).x, 95.0, 6.0);
    assert_near(speed(&[NEAR, ("force", "-3500")]).x, -95.0, 6.0);
    assert_near(
        speed(&[NEAR, ("force", "3500"), ("target", "one")]).x,
        95.0,
        6.0,
    );
    // To the nearest point of a line.
    let line = [
        NEAR,
        ("force", "3500"),
        ("spawnflags", "2"),
        ("axis", "-100 100 30"),
    ];
    let along = speed(&line);
    assert!(along.y > 60.0, "{along}");
    for keys in [
        [NEAR, ("force", "3500"), ("target", "two")],
        [NEAR, ("force", "3500"), ("StartDisabled", "1")],
        [("radius", "50"), ("force", "3500"), NEAR],
        [NEAR, ("force", "much"), NEAR],
    ] {
        // The first of two equal keys counts.
        assert!(speed(&keys).length() < 10.0, "{keys:?}");
    }
}

/// The player shoots a grenade at a wall behind him.
#[test]
fn explosions_move_those_who_lie() {
    for (origin, is_moved) in [("0 60 1", true), ("0 300 1", false)] {
        let wall: Boxes = vec![[[40.0, -400.0, 0.0], [60.0, 400.0, 400.0]]];
        let mut play = play([-400.0, 0.0, 0.0], wall, &[], &[police(origin, &[])]);
        play.wait(0.1);
        let id = only(&play, POLICE);
        kill(&mut play, id);
        let kit = &mut play.game.kit;
        kit.weapons.insert("weapon_smg1".to_owned(), 45);
        kit.ammo.insert("smg1_grenade".to_owned(), 1);
        kit.in_hands = Some("weapon_smg1".to_owned());
        play.wait(4.0);
        let was = parts(&play, id);
        play.wait(0.5);
        assert_eq!(parts(&play, id), was, "he lies still");
        let mut log = Vec::new();
        for step in 0..300 {
            play.game.wants.attack2 = step < 50;
            log.extend(watch(&mut play, IDLE, 0.01));
        }
        let explodes = |event: &Event| matches!(event, Event::Exploded { .. });
        assert!(log.iter().any(|(_, _, event)| explodes(event)));
        let way = parts(&play, id)[0].translation - was[0].translation;
        if is_moved {
            // Away from the wall.
            assert!(way.x < -10.0, "{way}");
        } else {
            assert_eq!(parts(&play, id), was, "nothing has woken him");
        }
    }
}

/// Bit 512: he begins to fade ten seconds after his death if nobody looks (`docs/behaviour/map-physics.md`, 3.8).
#[test]
fn some_go_soon() {
    let mut play = play(
        FAR,
        Vec::new(),
        &[],
        &[police("0 0 1", &[("spawnflags", "512")])],
    );
    play.wait(0.1);
    let id = only(&play, POLICE);
    kill(&mut play, id);
    // The player looks at him for longer than that.
    play.wait(12.0);
    assert_eq!(play.seen(1)[0].told.alpha, None);
    play.run(look(0.0, 180.0, 0.0), 1.0);
    assert!(matches!(play.seen(1)[0].told.alpha, Some(alpha) if alpha < 1.0));
    play.run(look(0.0, 180.0, 0.0), 1.5);
    assert!(play.seen(1).is_empty());
}

/// A body that the map puts there has fallen before anybody sees it, and one walks through it. A car
/// of the same class stays as it is and stops the player, but not if the map says that it is small.
#[test]
fn bodies_of_the_map_lie_from_the_start() {
    for (surface, flags, falls) in [
        ("flesh", "0", true),
        ("metalvehicle", "4", true),
        ("metalvehicle", "0", false),
    ] {
        let mut model = faller();
        model.rig.as_mut().unwrap().surface = surface.to_owned();
        let keys = [("model", FALLER), ("spawnflags", flags)];
        let own = thing("prop_ragdoll", "0 0 10", &keys);
        let mut play = play_with(&model, [-60.0, 0.0, 0.0], Vec::new(), &[], &[own]);
        play.step(IDLE, false);
        let lies = |play: &Play| {
            let seen = &play.seen(1)[0];
            seen.limp.as_ref().map(|limp| limp.parts.clone())
        };
        let was = lies(&play);
        play.run(walk(0.0), 1.0);
        assert_eq!(lies(&play), was, "nothing moves any more");
        assert_eq!(play.player.feet().x > 60.0, falls);
        assert_eq!(was.is_some(), falls);
        if let Some(was) = was {
            assert_lies_well(&was, 0.0);
        }
    }
}

/// `docs/behaviour/map-physics.md`, 2.12: a signal of the map throws a body as a whole, however strong it is.
#[test]
fn a_blast_throws_a_body_of_the_map() {
    let body = [("model", FALLER), ("targetname", "body")];
    let blast = [
        ("targetname", "blast"),
        ("targetentityname", "body"),
        ("magnitude", "50000"),
    ];
    let signals = [("OnMapSpawn", "blast,Explode,,1,-1")];
    let things = [
        thing("prop_ragdoll", "0 0 10", &body),
        thing("env_physexplosion", "0 0 -50", &blast),
        thing("logic_auto", "0 0 0", &signals),
    ];
    let mut play = play(FAR, Vec::new(), &[], &things);
    play.wait(0.9);
    let id = play.seen(1)[0].id;
    let was = parts(&play, id);
    play.wait(0.2);
    let now = parts(&play, id);
    let ways = now
        .iter()
        .zip(&was)
        .map(|(now, was)| now.translation - was.translation);
    // For a tenth of a second 300 units a second up, less what gravity takes.
    for way in ways {
        assert!((15.0..35.0).contains(&way.z), "{way}");
    }
}

/// `docs/behaviour/vehicles.md`, 10.1: whoever a boat runs over flies ahead of it, and up. The boat looks like a
/// crate here and is pushed by a thruster.
#[test]
fn a_boat_throws_whom_it_runs_over() {
    let boat = thing(
        AIRBOAT,
        "-200 0 0",
        &[("model", CRATE), ("targetname", "boat")],
    );
    let thruster = thing(
        "phys_thruster",
        "-200 0 16",
        &[
            ("targetname", "thruster"),
            ("attach1", "boat"),
            ("force", "4000"),
            ("forcetime", ".2"),
            ("spawnflags", "18"),
        ],
    );
    let entities = [police("0 0 0", &[]), boat, thruster];
    let mut play = play([-500.0, 300.0, 0.0], Vec::new(), &[], &entities);
    let id = play.game.find(POLICE)[0];
    play.wait(0.5);
    play.game.signal("thruster", "Activate");
    let mut thrown = None;
    for step in 0..100 {
        play.wait(0.01);
        let own = play.game.placed(1.0).find(|own| own.id == id).unwrap();
        if own.limp.is_some() {
            thrown.get_or_insert(step);
        }
        if thrown.is_some_and(|begun| step == begun + 20) {
            break;
        }
    }
    assert!(thrown.is_some(), "it has run over nobody");
    let there = middle(&parts(&play, id));
    assert!(there.x > 60.0 && there.z > 50.0, "{there}");
}

/// Such bodies fall as soon as the times of their files are known. What flies at that moment waits, and goes
/// on as if nothing had been.
#[test]
fn what_flies_does_not_fly_on_while_bodies_of_the_map_fall() {
    let body = thing("prop_ragdoll", "0 0 10", &[("model", FALLER)]);
    let block = thing(
        "func_physbox",
        "200 0 0",
        &[("model", "*1"), ("targetname", "a")],
    );
    let cube = vec![[[-8.0, -8.0, 0.0], [8.0, 8.0, 16.0]]];
    let (mut play, timing) = unlearned(&faller(), FAR, Vec::new(), &[cube], &[body, block]);
    let id = play.game.find("a")[0];
    let blow = Blow {
        amount: 60.0,
        kind: harm::BULLET,
        from: Some(dvec3(200.0, -200.0, 8.0)),
        at: None,
        by: PLAYER,
    };
    play.game.hurt(id, blow);
    play.wait(0.05);
    let place = |play: &Play| play.game.whereabouts(id).unwrap().bounds[0];
    let places = |play: &mut Play| {
        [0.0, 0.01].map(|time| {
            play.wait(time);
            place(play)
        })
    };
    let [first, second] = places(&mut play);
    assert!(first.distance(second) > 0.2, "{first} {second}");
    play.game.learn(timing);
    assert_near(place(&play).distance(second), 0.0, 1e-6);
    let [_, third] = places(&mut play);
    let ways = [second - first, third - second];
    assert_near(ways[0].distance(ways[1]) / ways[0].length(), 0.0, 0.2);
}

/// What is wrong in the file about the parts costs a joint or lets him topple as a whole.
#[test]
fn damaged_joints_do_no_harm() {
    let free = [[-60.0, 60.0]; 3];
    let ties = [
        tie(0, 9, free),
        tie(0, 0, free),
        tie(1, 0, free),
        tie(0, 1, [[60.0, -60.0]; 3]),
        "ragdollconstraint {\n\"parent\" \"x\"\n}\n".into(),
        "ragdollconstraint {".into(),
        String::new(),
    ];
    for ties in ties {
        let mut model = faller();
        let all = tie(0, 1, free) + &tie(1, 2, free) + &ties;
        model.rig.as_mut().unwrap().ties = all;
        let mut play = play_with(&model, FAR, Vec::new(), &[], &[police("0 0 1", &[])]);
        play.wait(0.1);
        let id = only(&play, POLICE);
        kill(&mut play, id);
        play.wait(4.0);
        for part in parts(&play, id) {
            let place = part.translation;
            assert!(place.z > 0.5 && place.length() < 200.0, "{ties}: {place}");
        }
    }
    // Without parts he falls over in one piece.
    let mut model = faller();
    model.rig.as_mut().unwrap().solids.truncate(1);
    let mut play = play_with(&model, FAR, Vec::new(), &[], &[police("0 0 1", &[])]);
    play.wait(0.1);
    let id = only(&play, POLICE);
    kill(&mut play, id);
    play.wait(3.0);
    let own = &play.seen(1)[0];
    assert!(own.limp.is_none());
    let up = own.turn * DVec3::Z;
    assert!(up.z.abs() < 0.3, "{up}");
}

/// A bolt carries whom it kills to a wall behind, and there he hangs with the part that it has hit.
#[test]
fn a_bolt_pins_the_dead_to_a_wall() {
    let highest_and_nearest = |wall: f64| {
        let walls = vec![[[wall, -500.0, 0.0], [wall + 16.0, 500.0, 500.0]]];
        let mut play = play([0.0; 3], walls, &[], &[police("300 0 1", &[])]);
        let kit = &mut play.game.kit;
        kit.weapons = [("weapon_crossbow".to_owned(), 1)].into();
        kit.in_hands = Some("weapon_crossbow".to_owned());
        play.wait(1.2);
        let id = only(&play, POLICE);
        let [min, max] = play.game.whereabouts(id).unwrap().bounds;
        let way = min.midpoint(max) + DVec3::Z * 10.0 - play.player.eyes();
        let pitch = -way.z.atan2(way.x).to_degrees() as f32;
        let aim = look(pitch, way.y.atan2(way.x).to_degrees() as f32, 0.0);
        play.game.wants.attack = true;
        play.step(aim, false);
        play.run(aim, 0.3);
        play.wait(4.0);
        let places = parts(&play, id);
        let heights = places.iter().map(|place| place.translation.z);
        let near = places.iter().map(|place| wall - place.translation.x);
        (heights.fold(0.0, f64::max), near.fold(f64::MAX, f64::min))
    };
    let (highest, near) = highest_and_nearest(380.0);
    assert!(highest > 30.0 && near < 25.0, "{highest} {near}");
    let (highest, near) = highest_and_nearest(650.0);
    assert!(highest > 20.0 && near < 25.0, "{highest} {near}");
    // This wall is too far away, so he falls like anybody else.
    let (highest, _) = highest_and_nearest(760.0);
    assert!(highest < 25.0, "{highest}");
}

/// "Стена или пол": shot from above he lies there, and not below the floor.
#[test]
fn a_bolt_pins_the_dead_to_the_floor() {
    let stand = vec![[[-40.0, -40.0, 0.0], [40.0, 40.0, 250.0]]];
    let mut play = play([0.0, 0.0, 250.0], stand, &[], &[police("300 0 1", &[])]);
    let kit = &mut play.game.kit;
    kit.weapons = [("weapon_crossbow".to_owned(), 1)].into();
    kit.in_hands = Some("weapon_crossbow".to_owned());
    play.wait(1.2);
    let id = only(&play, POLICE);
    let [min, max] = play.game.whereabouts(id).unwrap().bounds;
    let way = min.midpoint(max) + DVec3::Z * 10.0 - play.player.eyes();
    let pitch = -way.z.atan2(way.truncate().length()).to_degrees() as f32;
    let aim = look(pitch, way.y.atan2(way.x).to_degrees() as f32, 0.0);
    play.game.wants.attack = true;
    play.step(aim, false);
    play.run(aim, 0.3);
    play.wait(4.0);
    let heights: Vec<_> = parts(&play, id)
        .iter()
        .map(|own| own.translation.z)
        .collect();
    assert!(!heights.is_empty());
    assert!(
        heights.iter().all(|own| (-2.0..60.0).contains(own)),
        "{heights:?}"
    );
}
