//! What enemies look like, loaded from a small game of its own.

use glam::{DAffine3, DQuat, DVec3, Vec3, Vec4};
use headwater_files::Game;
use headwater_formats::bsp::{Entity, Map};
use headwater_test_game::arms::arm;
use headwater_test_game::beasts::{
    BARNACLE as BARNACLE_FILE, BARNACLE_BODY, CRAB, TONGUE_AT_REST, TONGUE_BONES, ZOMBIE_SPEED,
    beasts,
};
use headwater_test_game::{GAME, MAP, TempDir, map, temporary, write_file};
use headwater_world::enemies::{
    BARE_TORSO, LEGS, TORSO, WITHOUT_CRAB, crabs_on_back, half_of, is_sample, sample_of,
};
use headwater_world::figures::{Figure, Figures, Placed, Told};
use headwater_world::geometry::Geometry;
use headwater_world::items::{add_patterns, is_plain_pattern};
use headwater_world::materials::Materials;
use headwater_world::models::Models;
use headwater_world::solid::Solids;
use headwater_world::timing::Timing;

type Pairs = [(&'static str, &'static str)];

struct Loaded {
    dir: TempDir,
    game: Game,
    map: Map,
    /// Number of the first entity of the test.
    first: usize,
}

fn load(entities: &[&Pairs]) -> Loaded {
    let dir = temporary();
    arm(dir.path());
    beasts(dir.path());
    let mut file = map();
    file.embedded.clear();
    let first = Map::read(&file.encode()).unwrap().entities.len();
    let text = &mut file.lumps[0];
    text.pop();
    for entity in entities {
        let pairs = entity
            .iter()
            .map(|(key, value)| format!("\"{key}\" \"{value}\"\n"));
        text.extend(format!("{{\n{}}}\n", pairs.collect::<String>()).into_bytes());
    }
    text.push(0);
    let path = dir.path().join(format!("{GAME}/maps/{MAP}.bsp"));
    write_file(&path, file.encode());
    let mut game = Game::open(dir.path(), GAME).unwrap();
    let mut map = game.open_map(MAP.as_ref()).unwrap();
    add_patterns(&mut map);
    Loaded {
        dir,
        game,
        map,
        first,
    }
}

impl Loaded {
    /// One figure for each thing: entity, movement, and what the logic has made of it.
    fn show(&self, things: &[(usize, &str, Told)]) -> (Vec<Figure>, Vec<(Vec3, f32)>) {
        let models = Models::load(&self.game, &self.map);
        let materials = Materials::load(&self.game, &self.map, &models);
        let geometry = Geometry::new(&self.map, &models, &materials);
        let mut figures = Figures::new(&self.map, models, &geometry);
        let placed = things
            .iter()
            .zip(0..)
            .map(|((entity, movement, told), id)| Placed {
                id,
                entity: self.first + entity,
                turn: DQuat::IDENTITY,
                origin: DVec3::new(100.0, 200.0, 300.0),
                motion: DAffine3::IDENTITY,
                skin: None,
                since: 0.0,
                movement: Some((movement, 0.0)),
                idle_movement: None,
                stance: None,
                holds: None,
                hangs: None,
                limp: None,
                dials: Vec::new(),
                told: *told,
            });
        let asked = std::cell::RefCell::new(Vec::new());
        let is_seen = |center, radius| {
            asked.borrow_mut().push((center, radius));
            true
        };
        let frame = figures.frame(placed, 0.3, is_seen);
        (frame.figures, asked.into_inner())
    }
}

const BARNACLE: &Pairs = &[("classname", "npc_barnacle"), ("origin", "100 200 300")];
const ZOMBIE: &Pairs = &[
    ("classname", "npc_zombie"),
    ("origin", "100 200 0"),
    ("targetname", "walker"),
];

/// It has no file with bodies. Without them no blow would meet it.
#[test]
fn a_barnacle_has_the_boxes_for_blows_as_its_body() {
    let loaded = load(&[BARNACLE]);
    let models = Models::load(&loaded.game, &loaded.map);
    assert_eq!(models.warnings, [""; 0]);
    let solids = Solids::new(&loaded.map, &models);
    let own = solids
        .entities
        .iter()
        .find(|own| own.entity == loaded.first);
    let own = own.expect("it has a body");
    assert!(own.is_solid && !own.stands, "it hangs where the map has it");
    let corners = own.pieces.iter().flatten().copied();
    let min = corners.clone().reduce(DVec3::min).unwrap();
    let max = corners.reduce(DVec3::max).unwrap();
    assert_eq!([min, max], BARNACLE_BODY.map(DVec3::from));
    assert_eq!(models.arsenal.groups[&loaded.first], [0]);
}

/// The bodies and what part of the enemy each of them is are found by the same number.
#[test]
fn a_box_without_its_bone_costs_only_itself() {
    let loaded = load(&[BARNACLE]);
    let path = loaded.dir.path().join(GAME).join(BARNACLE_FILE);
    let mut data = std::fs::read(&path).unwrap();
    let number = |data: &[u8], at: usize| {
        let bytes = data[at..at + 4].try_into().unwrap();
        i32::from_le_bytes(bytes) as usize
    };
    // A second box behind the file: the first one on a bone that is not there, both with a part.
    let set = number(&data, 176);
    let old = set + number(&data, set + 8);
    let boxes = data.len();
    for (bone, part) in [(200_i32, 1_i32), (0, 2)] {
        let own = [bone.to_le_bytes(), part.to_le_bytes()].concat();
        data.extend([&own[..], &data[old + 8..old + 68]].concat());
    }
    let length = data.len() as i32;
    data[76..80].copy_from_slice(&length.to_le_bytes());
    data[set + 4..set + 8].copy_from_slice(&2_i32.to_le_bytes());
    data[set + 8..set + 12].copy_from_slice(&((boxes - set) as i32).to_le_bytes());
    write_file(&path, data);

    let models = Models::load(&loaded.game, &loaded.map);
    let solids = Solids::new(&loaded.map, &models);
    let mut entities = solids.entities.iter();
    let own = entities.find(|own| own.entity == loaded.first).unwrap();
    assert_eq!(own.pieces.len(), 1);
    assert_eq!(models.arsenal.groups[&loaded.first], [2]);
}

/// The copies of materials that a map brings along name only what is different in them.
#[test]
fn a_changed_material_can_be_sand() {
    const LION: &Pairs = &[("classname", "npc_antlion"), ("origin", "100 200 0")];
    let loaded = load(&[LION]);
    let has_sand = |surface: &str| {
        let text = format!(
            "patch {{ include materials/lantern/brick.vmt insert {{ $surfaceprop {surface} }} }}"
        );
        let folder = loaded.dir.path().join(GAME).join("Materials/lantern");
        write_file(&folder.join("floor.vmt"), text);
        let models = Models::load(&loaded.game, &loaded.map);
        !Solids::new(&loaded.map, &models).sand.is_empty()
    };
    assert!(has_sand("AntlionSand"));
    assert!(!has_sand("concrete"));
}

/// The renderer gets the tongue as long as the logic says, and does not leave it out.
#[test]
fn the_tongue_hangs_down_as_far_as_the_logic_says() {
    let loaded = load(&[BARNACLE]);
    let long = Told {
        tongue: Some(250.0),
        ..Told::default()
    };
    let things = [(0, "idle01", long), (0, "idle01", Told::default())];
    let (figures, asked) = loaded.show(&things);
    let heights = |figure: &Figure| -> Vec<f32> {
        let pose = figure.pose.as_ref().expect("it moves");
        // The last one is for the eyes.
        assert_eq!(pose.len(), 1 + TONGUE_BONES + 1);
        let place = |n: usize| {
            // Where the file has the bone.
            let rest = -(TONGUE_AT_REST as f32) * n as f32 / (TONGUE_BONES - 1) as f32;
            let rest = Vec4::new(0.0, 0.0, rest, 1.0);
            pose[1 + n].map(|row| Vec4::from(row).dot(rest))
        };
        let places: Vec<_> = (0..TONGUE_BONES).map(place).collect();
        for [x, y, _] in &places {
            assert!((x - 100.0).abs() < 0.1 && (y - 200.0).abs() < 0.1);
        }
        places.iter().map(|[.., z]| 300.0 - z).collect()
    };
    let near = |own: &[f32], length: f32| {
        let steps = own.iter().zip(0..);
        let is_near = |(z, n): (&f32, i32)| (z - length * n as f32 / 7.0).abs() < 0.2;
        steps.into_iter().all(is_near)
    };
    let mut all: Vec<_> = figures.iter().map(heights).collect();
    all.sort_by(|a, b| a[7].total_cmp(&b[7]));
    assert!(near(&all[0], TONGUE_AT_REST as f32), "{all:?}");
    assert!(near(&all[1], 250.0), "{all:?}");
    // The ball around it reaches down to its end.
    let (center, radius) = asked[0];
    assert!(center.z - radius <= 50.0, "{center} {radius}");
}

#[test]
fn a_zombie_wears_its_headcrab_until_it_loses_it() {
    let loaded = load(&[ZOMBIE]);
    let models = Models::load(&loaded.game, &loaded.map);
    let own = |own: &&headwater_world::objects::Object| own.entity == loaded.first;
    let object = models.objects.iter().find(own).unwrap();
    let highest = |number: usize| {
        let model = models.models[number].as_ref().unwrap();
        model.bounds[1].z
    };
    let mut others = object.movements.iter();
    let without = others.find(|(own, _)| own == WITHOUT_CRAB.as_bytes());
    let crab = CRAB[1][2] as f32;
    assert_eq!(highest(object.model), crab);
    assert!(highest(without.unwrap().1) < crab);
    // Everything that it does it does with these two.
    assert_eq!(object.movements.len(), 1);
    // The files list the head first.
    assert_eq!(models.arsenal.groups[&loaded.first], [1, 2]);

    let timing = Timing::load(&loaded.game, &loaded.map, &models);
    let paces = &timing.movements[&loaded.first];
    assert!((paces["walk"].speed - ZOMBIE_SPEED).abs() < 0.1);
    let blow = &paces["attacka"].events;
    let names: Vec<_> = blow.iter().map(|(_, name)| &name[..]).collect();
    assert_eq!(names, ["ae_zombie_attack_scream", "ae_zombie_attack_right"]);
    let second = blow[1].0 * paces["attacka"].seconds;
    assert!((second - 0.8).abs() < 1e-3, "{blow:?}");
    // The model has only some of the movements, and that is no reason to complain about each.
    assert!(!paces.contains_key("attackb"));
    // That the test game has no halves of it is something else.
    let is_about_it = |warning: &&String| warning.contains("zombie/classic.mdl");
    assert_eq!(models.warnings.iter().find(is_about_it), None);
}

/// Whatever can appear later is loaded with the map.
#[test]
fn everything_that_can_come_out_of_an_enemy_gets_a_pattern() {
    let loaded = load(&[
        ZOMBIE,
        &[
            ("classname", "npc_metropolice"),
            ("additionalequipment", "weapon_pistol"),
            ("spawnflags", "2056"),
            ("targetname", "guard"),
        ],
        &[
            ("classname", "npc_template_maker"),
            ("TemplateName", "Guard"),
        ],
        &[
            ("classname", "npc_maker"),
            ("NPCType", "npc_manhack"),
            ("NPCTargetname", "swarm"),
            ("NPCSquadName", "bees"),
        ],
        &[("classname", "npc_maker"), ("NPCType", "npc_citizen")],
    ]);
    let entities = &loaded.map.entities;
    let class = |own: &Entity| String::from_utf8(own.class().to_vec()).unwrap();
    let plain = entities.iter().filter(|own| is_plain_pattern(own));
    let plain: Vec<_> = plain.map(class).collect();
    for wanted in ["npc_headcrab", "weapon_pistol", "item_healthvial"] {
        assert!(plain.iter().any(|own| own == wanted), "{plain:?}");
    }
    let samples: Vec<_> = entities.iter().map(is_sample).collect();
    let samples = samples.iter().filter(|own| **own).count();
    assert_eq!((samples, is_sample(&entities[loaded.first + 1])), (1, true));

    let made = |maker: usize| sample_of(loaded.first + maker, entities);
    assert_eq!(made(2), Some(loaded.first + 1));
    let swarm = &entities[made(3).unwrap()];
    let text = |key: &str| swarm.get(key).unwrap();
    assert_eq!(
        (text("classname"), text("targetname"), text("squadname")),
        (&b"npc_manhack"[..], &b"swarm"[..], &b"bees"[..])
    );
    assert!(!is_plain_pattern(swarm));
    assert_eq!(entities[made(4).unwrap()].class(), b"npc_citizen");
    // All of them get a model, also those that only makers know.
    let models = Models::load(&loaded.game, &loaded.map);
    let shown: Vec<_> = models.objects.iter().map(|own| own.entity).collect();
    assert!(shown.contains(&(loaded.first + 1)) && shown.contains(&made(3).unwrap()));
    drop(loaded.dir);
}

/// What is left of zombies and what sits on them is loaded with the map, each once.
#[test]
fn zombies_bring_their_headcrabs_and_halves() {
    let loaded = load(&[
        ZOMBIE,
        ZOMBIE,
        &[("classname", "npc_fastzombie")],
        &[("classname", "npc_maker"), ("NPCType", "npc_poisonzombie")],
    ]);
    let entities = &loaded.map.entities;
    let class = |own: &Entity| String::from_utf8(own.class().to_vec()).unwrap();
    let plain = entities.iter().filter(|own| is_plain_pattern(own));
    let plain: Vec<_> = plain.map(class).collect();
    for wanted in [
        "npc_headcrab",
        "npc_headcrab_fast",
        "npc_headcrab_poison",
        "npc_zombie_torso",
    ] {
        let count = plain.iter().filter(|own| *own == wanted).count();
        assert_eq!(count, 1, "{wanted}: {plain:?}");
    }
    let half = |class: &str, which: &str| {
        let own = &entities[half_of(class, which, entities)?];
        let text = |key: &str| String::from_utf8(own.get(key).unwrap().to_vec()).unwrap();
        assert_eq!(text("classname"), "prop_ragdoll");
        Some((text("model"), text("body")))
    };
    let of = |name: &str, body: &str| Some((format!("models/{name}.mdl"), body.to_owned()));
    assert_eq!(half("npc_zombie", LEGS), of("zombie/classic_legs", "0"));
    assert_eq!(half("npc_zombie", TORSO), of("zombie/classic_torso", "1"));
    assert_eq!(
        half("npc_zombie", BARE_TORSO),
        of("zombie/classic_torso", "0")
    );
    assert_eq!(
        half("npc_fastzombie", LEGS),
        of("gibs/fast_zombie_legs", "0")
    );
    assert_eq!(half("npc_fastzombie", BARE_TORSO), None);
    assert_eq!(half("npc_poisonzombie", LEGS), None);
    let halves = entities.iter().filter(|own| own.class() == b"prop_ragdoll");
    assert_eq!(halves.count(), 5);
}

/// The head and each place on the back have a part of their own.
#[test]
fn a_poison_zombie_shows_how_many_headcrabs_it_carries() {
    let carries = |count: Option<&str>| {
        let pairs = count.map(|count| (b"crabcount".to_vec(), count.as_bytes().to_vec()));
        crabs_on_back(&Entity {
            pairs: pairs.into_iter().collect(),
            model: None,
        })
    };
    let all = [
        None,
        Some("1"),
        Some("3"),
        Some("0"),
        Some("99"),
        Some("-2"),
    ];
    assert_eq!(all.map(carries), [3, 1, 3, 0, 3, 3]);
}
