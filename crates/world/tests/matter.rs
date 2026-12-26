//! What loose things are made of: `docs/behaviour/map-physics.md`, sections 1.2, 1.3, 2 and 6.3.

use headwater_files::Game;
use headwater_formats::bsp::Map;
use headwater_test_game::{CRATE, GAME, MAP, crate_model, map_of_boxes, temporary, write_file};
use headwater_world::matter::Matter;
use headwater_world::models::Models;
use headwater_world::solid::Solids;

type Keys<'a> = &'a [(&'a str, &'a str)];

/// Models 1 to 4 of the map weigh what the lump says; the last one is not in it.
fn loaded(entities: &[Keys], strength: &str) -> (Models, Solids) {
    let dir = temporary();
    let mut text = "{\n\"classname\" \"worldspawn\"\n}\n".to_owned();
    for pairs in entities {
        let pairs = pairs
            .iter()
            .map(|(key, value)| format!("\"{key}\" \"{value}\"\n"));
        text += &format!("{{\n{}}}\n", pairs.collect::<String>());
    }
    let cube = vec![[[0.0; 3], [10.0; 3]]];
    let mut file = map_of_boxes(&vec![cube; 5], &text);
    file.weigh(&[
        (1, 12.5, "RUBBER"),
        (2, 40.0, "nothing"),
        (3, -5.0, "wood"),
        (0, 9.0, "wood"),
    ]);
    write_file(
        &dir.path().join(format!("{GAME}/maps/{MAP}.bsp")),
        file.encode(),
    );
    let mut model = crate_model();
    model.matter = Some((30.0, strength.to_owned()));
    model.write(dir.path(), CRATE);
    let mut game = Game::open(dir.path(), GAME).unwrap();
    let map: Map = game.open_map(MAP.as_ref()).unwrap();
    assert_eq!(map.warnings, [""; 0]);
    let models = Models::load(&game, &map);
    let solids = Solids::new(&map, &models);
    assert_eq!([&models.warnings[..], &solids.warnings].concat(), [""; 0]);
    (models, solids)
}

fn matter_of(entities: &[Keys], strength: &str) -> Vec<Matter> {
    loaded(entities, strength).1.matter.into_values().collect()
}

const BOX: (&str, &str) = ("classname", "func_physbox");
const PROP: (&str, &str) = ("classname", "prop_physics");
const OWN: (&str, &str) = ("classname", "prop_physics_override");
const MODEL: (&str, &str) = ("model", CRATE);

#[test]
fn brushes_weigh_what_the_map_says() {
    let entities: [Keys; 6] = [
        &[BOX, ("model", "*1")],
        &[
            BOX,
            ("model", "*2"),
            ("massscale", "2"),
            ("inertiascale", "3"),
        ],
        &[BOX, ("model", "*3"), ("massscale", "0")],
        &[BOX, ("model", "*4")],
        &[("classname", "func_brush"), ("model", "*1")],
        &[BOX, ("model", "*1"), ("health", "nan"), ("massscale", "-1")],
    ];
    let matter = matter_of(&entities, "");
    let masses: Vec<_> = matter.iter().map(|matter| matter.mass).collect();
    // The third has an impossible mass, the fourth none: its box is 0.0164 cubic metres large.
    let expected = [12.5, 80.0, 1.0, 1000.0 * 0.0254_f64.powi(3) * 1500.0, 12.5];
    assert_eq!(masses.len(), expected.len());
    for (mass, expected) in masses.iter().zip(expected) {
        assert!((mass - expected).abs() < 1e-4, "{masses:?}");
    }
    // The second file replaces the kind of the first, and keeps what it does not name.
    assert_eq!((matter[0].friction, matter[0].elasticity), (0.5, 1.0));
    // A kind that is not in the table counts as `default`.
    assert_eq!((matter[1].friction, matter[1].elasticity), (0.7, 0.2));
    assert_eq!([matter[0].inertia, matter[1].inertia], [1.0, 3.0]);
}

/// `docs/behaviour/map-logic.md`, 2.2: a signal names one, the start of several, or a class.
#[test]
fn whatever_a_signal_can_loosen_has_its_weight() {
    for (target, count) in [
        ("BRIDGE_1", 1),
        ("bridge*", 2),
        ("func_brush", 3),
        ("func_*", 0),
        ("", 0),
    ] {
        let brush = |name| [("classname", "func_brush"), ("model", "*1"), name];
        let matter = matter_of(
            &[
                &brush(("targetname", "bridge_1")),
                &brush(("targetname", "Bridge_2")),
                &brush(("health", "0")),
                &[("classname", "phys_convert"), ("target", target)],
            ],
            "",
        );
        assert_eq!(matter.len(), count, "{target}");
    }
}

#[test]
fn health_comes_from_the_model_and_from_the_table() {
    // 0 for what no blow breaks.
    let health = |keys: Keys, strength: &str| {
        let (models, _) = loaded(&[keys], strength);
        let tough = models.arsenal.toughness.get(&1);
        tough.map_or(0.0, |tough| tough.health)
    };
    let of_model = |strength: &str| health(&[PROP, MODEL], strength);
    assert_eq!(of_model("\"base\" \"Plank.Thick\""), 45.0);
    assert_eq!(
        of_model("\"base\" \"plank.thin\""),
        12.0,
        "from the base of its base"
    );
    assert_eq!(of_model("\"base\" \"Plank.Thick\" \"health\" \"0\""), 0.0);
    assert_eq!(of_model("\"base\" \"Round.One\""), 0.0);
    assert_eq!(of_model("\"base\" \"Unknown\""), 0.0);
    // The key counts only for the class that is made for it.
    let thick = "\"base\" \"Plank.Thick\"";
    assert_eq!(health(&[PROP, MODEL, ("health", "3")], thick), 45.0);
    assert_eq!(health(&[OWN, MODEL, ("health", "3")], thick), 3.0);
    assert_eq!(health(&[OWN, MODEL], thick), 45.0);
    // And for brushes, which can name a kind by its number.
    assert_eq!(health(&[BOX, ("model", "*1"), ("health", "3")], ""), 3.0);
    assert_eq!(health(&[BOX, ("model", "*1"), ("propdata", "7")], ""), 7.0);
    assert_eq!(health(&[BOX, ("model", "*1"), ("propdata", "99")], ""), 0.0);
}

#[test]
fn models_weigh_what_their_file_says_unless_the_map_changes_it() {
    let own = [PROP, MODEL];
    let changed = [
        PROP,
        MODEL,
        ("overridescript", "mass, 200,rotdamping,1.5,drag,9,mass"),
        ("massscale", "0.5"),
    ];
    let matter = matter_of(&[&own, &changed], "");
    assert_eq!([matter[0].mass, matter[1].mass], [30.0, 100.0]);
    assert_eq!([matter[0].spin_damping, matter[1].spin_damping], [0.0, 1.5]);
    assert_eq!(matter[0].friction, 0.5);
}

/// `docs/behaviour/map-physics.md`, 5.4: the test map has one invisible barrier for the player.
#[test]
fn barriers_for_the_player_come_last() {
    let mut map = Map::read(&headwater_test_game::map().encode()).unwrap();
    map.static_props = Default::default();
    let solids = Solids::new(&map, &Models::default());
    assert_eq!(solids.clips.into_iter().collect::<Vec<_>>(), [(0, 1)]);
    let last = solids.pieces.last().unwrap();
    let corners = |pick: fn(glam::DVec3, glam::DVec3) -> glam::DVec3| {
        last.iter()
            .copied()
            .reduce(pick)
            .unwrap()
            .round()
            .to_array()
    };
    assert_eq!(corners(glam::DVec3::min), [320.0, 200.0, 0.0]);
    assert_eq!(corners(glam::DVec3::max), [328.0, 296.0, 128.0]);
}
