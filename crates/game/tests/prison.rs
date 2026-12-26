//! The way through the prison: walls that hold not everybody, what stands in for enemies that are missing, its
//! fan, its tripmines and the walls that close. `docs/behaviour/way-prison.md`, 2.1, 2.2, 2.5, 3.2.1 and 3.4.1.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::DVec3;
use headwater_game::Event;

use common::{Boxes, IDLE, Play, look, walk};
use fights::*;

const LION: &str = "npc_antlion";
const LIKES: (&str, &str) = ("relationship", "!player D_LI 1");
const FOR_THE_PLAYER: u32 = 0x10000;
const FOR_PEOPLE: u32 = 0x20000;

/// A corridor along x with a wall across it at x = 200, made of this. The player is at its start.
fn corridor(contents: u32, excluded: &'static str, entities: &[Pairs]) -> Play {
    corridor_of(contents, excluded, &[], entities)
}

/// The same with more models of one box each, which begin at `*2`.
fn corridor_of(contents: u32, excluded: &'static str, more: &[Boxes], entities: &[Pairs]) -> Play {
    let walls: Boxes = vec![
        [[-60.0, -110.0, 0.0], [900.0, -100.0, 120.0]],
        [[-60.0, 100.0, 0.0], [900.0, 110.0, 120.0]],
        [[-70.0, -110.0, 0.0], [-60.0, 110.0, 120.0]],
        [[900.0, -110.0, 0.0], [910.0, 110.0, 120.0]],
        [[-70.0, -110.0, 120.0], [910.0, 110.0, 130.0]],
    ];
    let brush = thing(
        "func_brush",
        "0 0 0",
        &[
            ("targetname", "field"),
            ("model", "*1"),
            ("Solidity", "2"),
            ("excludednpc", excluded),
        ],
    );
    let field = vec![[[200.0, -100.0, 0.0], [204.0, 100.0, 120.0]]];
    let models = [&[field][..], more].concat();
    let all: Vec<_> = [brush]
        .into_iter()
        .chain(entities.iter().cloned())
        .collect();
    let mut map = map(walls, &models, &all);
    let last = map.brushes.len() - models.len();
    map.brushes[last].contents = contents;
    play_map([0.0; 3], map)
}

fn soldier() -> [Pairs; 4] {
    [
        thing(
            SOLDIER,
            "600 0 1",
            &[
                ("targetname", "man"),
                ("additionalequipment", "weapon_smg1"),
                ("angles", "0 180 0"),
                LIKES,
            ],
        ),
        thing(
            "ai_goal_assault",
            "0 0 0",
            &[
                ("actor", "man"),
                ("rallypoint", "rally"),
                ("assaultcue", "3"),
                ("StartActive", "1"),
            ],
        ),
        thing(
            "assault_rallypoint",
            "500 0 30",
            &[("targetname", "rally"), ("assaultpoint", "end")],
        ),
        thing(
            "assault_assaultpoint",
            "80 40 20",
            &[("targetname", "end"), ("nevertimeout", "1")],
        ),
    ]
}

/// Who gets to the other side: the player, a soldier and an antlion.
fn who_passes(contents: u32, excluded: &'static str) -> [bool; 3] {
    let mut play = corridor(contents, excluded, &soldier());
    play.wait(6.0);
    let has_soldier = feet(&play, SOLDIER).x < 200.0;
    let mut play = corridor(contents, excluded, &[thing(LION, "600 0 1", &[])]);
    let log = endure(&mut play, 6.0);
    let has_lion = feet(&play, LION).x < 200.0;
    assert_eq!(!blows(&log).is_empty(), has_lion);
    let mut play = corridor(contents, excluded, &[]);
    play.run(walk(0.0), 2.0);
    [play.player.feet().x > 204.0, has_soldier, has_lion]
}

#[test]
fn a_field_lets_soldiers_through_and_no_antlions() {
    let both = FOR_THE_PLAYER | FOR_PEOPLE;
    assert_eq!(who_passes(both, SOLDIER), [false, true, false]);
    assert_eq!(who_passes(both, ""), [false, false, false]);
    assert_eq!(who_passes(FOR_PEOPLE, LION), [true, false, true]);
    assert_eq!(who_passes(FOR_THE_PLAYER, ""), [false, true, true]);
}

#[test]
fn shots_and_grenades_go_through_a_field() {
    let zombie = thing(ZOMBIE, "500 0 1", &[("OnDamaged", "log,Hurt,,0,-1")]);
    let armed = |weapon: &str, entities: &[Pairs]| {
        let mut play = corridor(FOR_THE_PLAYER | FOR_PEOPLE, SOLDIER, entities);
        let kit = &mut play.game.kit;
        kit.weapons.insert(weapon.to_owned(), 18);
        kit.ammo.insert("grenade".to_owned(), 1);
        kit.in_hands = Some(weapon.to_owned());
        play.wait(1.2);
        play
    };
    let mut play = armed("weapon_pistol", &[zombie]);
    play.game.wants.attack = true;
    watch(&mut play, look(2.0, 0.0, 0.0), 0.05);
    assert_eq!(play.count("log.hurt()"), 1);

    let mut play = armed("weapon_frag", &[]);
    play.game.wants.attack = true;
    play.wait(1.0);
    play.game.wants.attack = false;
    let log = endure(&mut play, 5.0);
    let place = log.iter().find_map(|(_, _, event)| match event {
        Event::Exploded { place, .. } => Some(*place),
        _ => None,
    });
    assert!(
        place.is_some_and(|place: DVec3| place.x > 204.0),
        "{place:?}"
    );
}

/// The map waits for four dead soldiers and for an antlion guard that breaks a door.
#[test]
fn the_showers_open_without_their_enemies() {
    let auto = |signal: &'static str| vec![("classname", "logic_auto"), ("OnMapSpawn", signal)];
    let entities = [
        auto("way,Trigger,,1,1"),
        vec![
            ("classname", "logic_relay"),
            ("targetname", "way"),
            ("OnTrigger", "showers_guard,Wake,,0,1"),
            ("OnTrigger", "soldier_group_1_spawner,ForceSpawn,,0,1"),
        ],
        vec![
            ("classname", "logic_relay"),
            ("targetname", "relay_breakdoor"),
            ("spawnflags", "1"),
            ("OnTrigger", "log,Door,,0,-1"),
        ],
        vec![
            ("classname", "math_counter"),
            ("targetname", "combine_death_counter"),
            ("max", "4"),
            ("OnHitMax", "log,Dead,,0,-1"),
        ],
        // Somebody has done it before.
        auto("combine_death_counter,Add,4,3,1"),
    ];
    for (name, is_there) in [("d2_prison_03", 1), ("d2_prison_04", 0)] {
        for count in [4, 5] {
            let mut map = map(Vec::new(), &[], &entities[..count]);
            map.name = name.to_owned();
            let mut play = play_map([0.0; 3], map);
            play.run(IDLE, 5.0);
            let early = usize::from(count == 5);
            assert_eq!(play.count("log.door()"), 0);
            assert_eq!(play.count("log.dead()"), early);
            play.run(IDLE, 7.0);
            assert_eq!(play.count("log.door()"), is_there);
            assert_eq!(play.count("log.dead()"), early.max(is_there));
            assert_eq!(play.notes_with("temporary stand-in Т").len(), 2 * is_there);
        }
    }
}

/// The walls that close on `d2_prison_05` (3.4.1) push whoever has room, and in each step take health from
/// whoever has none. No thing stops them.
#[test]
fn a_closing_wall_crushes_whoever_has_no_room() {
    let wall = |crushes: &'static str| {
        let keys = [
            ("model", "*1"),
            ("targetname", "wall"),
            ("movedir", "0 180 0"),
            ("movedistance", "110"),
            ("speed", "72"),
            ("blockdamage", crushes),
            ("OnFullyOpen", "log,Shut,,0,-1"),
        ];
        let auto = vec![
            ("classname", "logic_auto"),
            ("OnMapSpawn", "wall,Open,,0.5,1"),
        ];
        [thing("func_movelinear", "0 0 0", &keys), auto]
    };
    let slab: Boxes = vec![[[100.0, -60.0, 0.0], [110.0, 60.0, 100.0]]];
    let behind: Boxes = vec![[[-30.0, -60.0, 0.0], [-20.0, 60.0, 100.0]]];
    let close = |crushes, walls: Boxes| {
        let mut play = play([0.0; 3], walls, std::slice::from_ref(&slab), &wall(crushes));
        play.game.kit.has_suit = false;
        let log = watch(&mut play, IDLE, 4.0);
        (blows(&log), play.game.is_dead(), play.player.feet().x)
    };
    // There is room: nobody is hurt.
    let (harm, is_dead, x) = close("25", Vec::new());
    assert!(harm.is_empty() && !is_dead && x < -20.0, "{harm:?} {x}");
    let (harm, is_dead, _) = close("25", behind.clone());
    assert!(is_dead);
    assert_eq!(harm.len(), 4);
    assert!(harm.windows(2).all(|two| two[1].0 - two[0].0 < 0.011));
    let (harm, is_dead, x) = close("0", behind.clone());
    assert!(harm.is_empty() && !is_dead && x > -5.0, "{harm:?} {x}");

    let block = thing("func_physbox", "0 0 20", &[("model", "*2")]);
    let cube: Boxes = vec![[[-19.0, -20.0, -20.0], [19.0, 20.0, 20.0]]];
    let shut = |crushes| {
        let models = [(slab.clone(), 100.0), (cube.clone(), 50.0)];
        let things = [&wall(crushes)[..], std::slice::from_ref(&block)].concat();
        let mut play = weighed([0.0, 300.0, 0.0], behind.clone(), &models, &things);
        play.wait(4.0);
        play.count("log.shut()")
    };
    assert_eq!([shut("0"), shut("25")], [0, 1]);
}

#[test]
fn wind_takes_things_along_and_not_the_player() {
    let wind = thing(
        "trigger_wind",
        "0 0 0",
        &[
            ("model", "*1"),
            ("spawnflags", "12"),
            ("Speed", "400"),
            ("SpeedNoise", "50"),
            ("DirectionNoise", "12"),
        ],
    );
    let block = |origin| thing("func_physbox", origin, &[("model", "*2")]);
    let models = [
        (vec![[[-50.0, -200.0, 0.0], [150.0, 200.0, 100.0]]], 1.0),
        (vec![[[-10.0; 3], [10.0; 3]]], 40.0),
    ];
    let things = [
        wind,
        block("0 100 10"),
        block("0 -100 10"),
        block("0 400 10"),
    ];
    let mut play = weighed([0.0; 3], Vec::new(), &models, &things);
    play.wait(0.2);
    // Two of them are in it. At most 450 a second.
    let far: Vec<_> = (2..5).map(|entity| play.shift(entity)).collect();
    assert!(
        (50.0..95.0).contains(&far[0].x) && (50.0..95.0).contains(&far[1].x),
        "{far:?}"
    );
    assert!(far[0] != far[1] && far[2].length() < 1.0, "{far:?}");
    play.wait(2.0);
    // Out of it they only slide on.
    let far = play.shift(2).x;
    assert!((150.0..500.0).contains(&far), "{far}");
    assert!(play.player.feet().truncate().length() < 0.1);
}

/// The fan of `d2_prison_03`: four blades in a pipe, 75 long.
fn fan(more: &[Pairs]) -> Play {
    let turns = [("attach1", "fan"), ("spawnflags", "1")];
    let axis = |class, name, key| {
        let own = [("targetname", name), (key, "310 0 80")];
        thing(class, "300 0 80", &[&own[..], &turns[..1]].concat())
    };
    let mut motor = axis("phys_motor", "fan_motor", "axis");
    motor.push(("speed", "1500"));
    let mut hinge = axis("phys_hinge", "hinge", "hingeaxis");
    hinge.push(turns[1]);
    let sensor = [
        ("target", "fan"),
        ("threshold", "1400"),
        ("fireinterval", "0.2"),
        ("OnGreaterThan", "log,Fast,,0,-1"),
        ("OnLessThan", "log,Slow,,0,-1"),
    ];
    let things = [
        thing(
            "func_physbox",
            "300 0 80",
            &[("model", "*1"), ("targetname", "fan"), ("Damagetype", "1")],
        ),
        motor,
        hinge,
        thing("point_angularvelocitysensor", "300 0 10", &sensor),
        thing(
            "logic_relay",
            "0 0 0",
            &[
                ("targetname", "start"),
                ("OnTrigger", "fan_motor,TurnOn,,0,-1"),
            ],
        ),
        vec![
            ("classname", "logic_auto"),
            ("OnMapSpawn", "start,Trigger,,1,1"),
        ],
    ];
    let blades: Boxes = vec![
        [[-2.5, -75.0, -8.0], [2.5, 75.0, 8.0]],
        [[-2.5, -8.0, -75.0], [2.5, 8.0, 75.0]],
    ];
    let block: Boxes = vec![[[-15.0, -15.0, -10.0], [15.0, 15.0, 10.0]]];
    let mut file = headwater_test_game::map_of_boxes(
        &[vec![common::floor()], blades, block],
        &common::text(
            &[&things[..], more]
                .concat()
                .iter()
                .map(Vec::as_slice)
                .collect::<Vec<_>>(),
        ),
    );
    file.weigh(&[(1, 150.0, "metal"), (2, 3000.0, "metal")]);
    let mut map = headwater_formats::bsp::Map::read(&file.encode()).unwrap();
    map.name = "d2_prison_03".to_owned();
    play_map([0.0; 3], map)
}

/// Nobody gets through it, and it throws whoever tries that back, until its motor gives up after a minute.
#[test]
fn a_fan_throws_the_player_back_for_a_minute() {
    let mut play = fan(&[]);
    play.game.kit.has_suit = false;
    let mut log = Vec::new();
    let mut slowest = 0.0_f64;
    for _ in 0..600 {
        play.game.kit.health = 1000.0;
        log.extend(watch(&mut play, walk(0.0), 0.1));
        assert!(play.player.feet().x < 285.0, "{}", play.player.feet());
        slowest = slowest.min(play.player.velocity().x);
    }
    // Slow before it began, and not a second time however often somebody ran into it.
    let count = |play: &Play| ["log.fast()", "log.slow()"].map(|own| play.count(own));
    assert_eq!(count(&play), [1, 1]);
    let harm = blows(&log);
    assert!(
        harm.len() > 20 && harm.iter().all(|(_, amount)| *amount == 100.0),
        "{harm:?}"
    );
    assert!(harm.windows(2).all(|two| two[1].0 - two[0].0 >= 0.29));
    assert!((-230.0..-150.0).contains(&slowest), "{slowest}");
    play.player
        .teleport(DVec3::ZERO, DVec3::ZERO, &play.game.world);
    play.wait(20.0);
    assert_eq!(count(&play), [1, 2]);
    let log = watch(&mut play, walk(0.0), 3.0);
    assert!(blows(&log).is_empty());
}

/// A thing between the blades stops them, and without it they turn again.
#[test]
fn a_heavy_thing_blocks_a_fan() {
    // It is wedged in.
    let block = [
        ("model", "*2"),
        ("targetname", "block"),
        ("spawnflags", "32768"),
    ];
    let block = thing("func_physbox", "300 30 10", &block);
    let mut play = fan(&[block]);
    play.wait(8.0);
    assert_eq!(play.count("log.fast()"), 0);
    play.game.signal("block", "Kill");
    play.wait(4.0);
    assert_eq!(play.count("log.fast()"), 1);
}

/// A beam across the corridor, with its box and what that sets off (2.2).
fn mine() -> Vec<Pairs> {
    let beam = [
        ("model", "*2"),
        ("targetname", "beam"),
        ("spawnflags", "11"),
        ("OnStartTouch", "slam,Break,,0,-1"),
    ];
    let slam = [
        ("model", "*3"),
        ("targetname", "slam"),
        ("health", "1"),
        ("OnBreak", "blast,Explode,,0,1"),
        ("OnBreak", "beam,Kill,,0,1"),
        ("OnBreak", "field,Kill,,0,1"),
        ("OnBreak", "log,Boom,,0,-1"),
    ];
    let blast = [("targetname", "blast"), ("iMagnitude", "100")];
    vec![
        thing("trigger_once", "0 0 0", &beam),
        thing("func_breakable", "0 0 0", &slam),
        thing("env_explosion", "250 90 25", &blast),
    ]
}

/// Whoever crosses the beam sets it off, and what falls into it. A soldier does not go there.
#[test]
fn everything_sets_off_a_tripmine_but_soldiers() {
    let start = |more: &[Pairs]| {
        let all = [&mine()[..], more].concat();
        corridor_of(
            FOR_PEOPLE,
            LION,
            &[
                vec![[[249.0, -100.0, 24.0], [251.0, 100.0, 26.0]]],
                vec![[[247.0, 94.0, 22.0], [253.0, 99.0, 28.0]]],
            ],
            &all,
        )
    };
    let mut play = start(&[]);
    play.wait(1.0);
    assert_eq!(play.count("log.boom()"), 0);
    let log = watch(&mut play, walk(0.0), 2.0);
    assert_eq!(play.count("log.boom()"), 1);
    assert!(!blows(&log).is_empty());

    let mut play = start(&[thing(LION, "600 0 1", &[])]);
    endure(&mut play, 5.0);
    assert_eq!(play.count("log.boom()"), 1);

    let mut play = start(&soldier());
    play.wait(6.0);
    assert_eq!(play.count("log.boom()"), 0);
    assert!(feet(&play, SOLDIER).x > 204.0);

    // Above the beam, and the player is far away.
    let falls = [
        ("model", "*3"),
        ("targetname", "crate"),
        ("spawnflags", "32768"),
    ];
    let falls = thing("func_physbox", "250 0 80", &falls);
    let models = [
        (vec![[[249.0, -100.0, 24.0], [251.0, 100.0, 26.0]]], 1.0),
        (vec![[[247.0, 94.0, 22.0], [253.0, 99.0, 28.0]]], 5.0),
        (vec![[[-10.0; 3], [10.0; 3]]], 20.0),
    ];
    let mut things = mine();
    things[0][2].1 = "*1";
    things[1][2].1 = "*2";
    things.push(falls);
    let mut play = weighed([-300.0, 0.0, 0.0], Vec::new(), &models, &things);
    play.game.signal("crate", "EnableMotion");
    let log = watch(&mut play, IDLE, 1.0);
    assert_eq!(play.count("log.boom()"), 1);
    assert!(blows(&log).is_empty());
}
