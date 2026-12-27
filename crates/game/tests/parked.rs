//! People go around what can be driven, and do not move it when the map holds it: `docs/behaviour/acting.md`, 5.2.

mod common;
#[path = "common/stage.rs"]
mod stage;

use std::rc::Rc;

use glam::{DAffine3, DVec3, dvec3};
use headwater_formats::graph::Graph;
use headwater_world::matter::Matter;
use headwater_world::models::Models;
use headwater_world::placement;
use headwater_world::solid::{EntityShape, Solids};
use headwater_world::vehicles::{JEEP, Vehicle};

use common::{Play, assert_close};
use stage::{FAR, Stage, auto, citizen, script};

const BUGGY: usize = 1;
const ANN: usize = 2;
const LOW: DVec3 = dvec3(-30.0, -100.0, 16.0);
const HIGH: DVec3 = dvec3(30.0, 62.0, 56.0);

/// Ann walks 100 units in a second from (0, 0) to (500, 0). The buggy is across that, in the middle. Nodes lead
/// around it, and a link through it.
fn play(buggy: &'static str, ann: &'static str, signals: &[&'static str]) -> Play {
    let jeep = vec![
        ("classname", JEEP),
        ("targetname", "jeep"),
        ("model", "models/buggy.mdl"),
        ("origin", buggy),
    ];
    let hold = vec![
        ("classname", "phys_constraint"),
        ("targetname", "hold"),
        ("attach2", "jeep"),
        ("origin", buggy),
    ];
    let there = script("script", "ann", "500 0 0", &[]);
    let pushes = [("m_iszPlay", "push"), ("m_fMoveTo", "0")];
    let pushes = script("pushes", "ann", "0 0 0", &pushes);
    let entities = [
        jeep,
        citizen("ann", ann),
        hold,
        auto(signals),
        there,
        pushes,
    ];
    let nodes = [
        [180.0, 0.0, 0.0],
        [180.0, -200.0, 0.0],
        [420.0, -200.0, 0.0],
        [420.0, 0.0, 0.0],
    ];
    let stage = Stage {
        graph: Some(Graph {
            nodes: nodes.map(Some).into(),
            links: vec![[0, 3], [0, 1], [1, 2], [2, 3]],
        }),
        ..Stage::default()
    };
    let map = stage.map(&entities);
    let mut solids = Solids::new(&map, &Models::default());
    solids.entities.extend(common::people(&map));
    let corner = |n: usize| {
        let pick = |axis: usize| [LOW, HIGH][n >> axis & 1][axis];
        dvec3(pick(0), pick(1), pick(2))
    };
    solids.entities.push(EntityShape {
        entity: BUGGY,
        pieces: vec![(0..8).map(corner).collect()],
        place: placement::exact(&map.entities[BUGGY]),
        is_solid: true,
        stands: false,
    });
    let matter = Matter {
        mass: 1000.0,
        inertia: 1.0,
        damping: 0.0,
        spin_damping: 0.0,
        friction: 0.8,
        elasticity: 0.25,
        density: 2700.0,
    };
    solids.matter.insert(BUGGY, matter);
    solids.vehicles.insert(BUGGY, Rc::new(Vehicle::buggy()));
    let mut play = Play::of_solids(map, solids, FAR);
    play.game.timing = stage.timing(&entities);
    play
}

fn place(play: &Play, entity: usize) -> DAffine3 {
    let own = play.seen(entity).remove(0);
    DAffine3::from_rotation_translation(own.turn, own.origin)
}

/// Lets her go there. She never is inside of the buggy.
fn arrives(play: &mut Play) {
    for _ in 0..1200 {
        play.wait(0.01);
        let ann = place(play, ANN).translation + DVec3::Z * 35.0;
        let ann = place(play, BUGGY).inverse().transform_point3(ann);
        let is_inside = ann.cmpgt(LOW).all() && ann.cmplt(HIGH).all();
        assert!(!is_inside, "{ann}");
    }
    assert_close(place(play, ANN).translation, [500.0, 0.0, 0.0], 1.0);
    let stuck = ["does not get on", "finds no way"].map(|note| play.notes_with(note).len());
    assert_eq!(stuck, [0, 0]);
}

#[test]
fn people_go_around_a_buggy() {
    let mut play = play("300 0 5", "0 0 0", &["script,BeginSequence,,0.1,-1"]);
    arrives(&mut play);
    assert_close(place(&play, BUGGY).translation, [300.0, 0.0, 5.0], 0.5);
}

/// It hangs above when she sets out, and comes down before she is there.
#[test]
fn people_look_for_another_way_if_a_buggy_comes_into_theirs() {
    let signals = ["script,BeginSequence,,0.1,-1", "hold,Kill,,0.8,-1"];
    let mut play = play("300 0 400", "0 0 0", &signals);
    play.wait(0.5);
    assert!(place(&play, BUGGY).translation.z > 390.0);
    arrives(&mut play);
    // She does not push it along either.
    let lies = place(&play, BUGGY).translation;
    assert_close(lies.with_z(5.0), [300.0, 0.0, 5.0], 5.0);
    assert!(lies.z < 20.0, "{lies}");
}

/// As the car of `d2_coast_01`, which the map holds until the crane has it. Both would push without end, and
/// whatever is tied to the car would get faster and faster.
#[test]
fn nobody_moves_what_the_map_holds_fast() {
    // Her movement carries her 30 units ahead, into its side.
    let mut play = play("300 0 5", "255 0 0", &["pushes,BeginSequence,,0.1,-1"]);
    play.wait(3.0);
    assert!(place(&play, ANN).translation.x > 280.0);
    let car = place(&play, BUGGY);
    assert_close(car.translation, [300.0, 0.0, 5.0], 0.5);
    let up = car.transform_vector3(DVec3::Z).z;
    assert!(up > 0.9999, "{up}");
}
