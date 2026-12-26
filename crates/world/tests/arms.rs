//! Weapons, things for the player and marks, loaded from a small game of its own.

use glam::{DAffine3, DVec3, Vec3, vec3};
use headwater_files::Game;
use headwater_formats::bsp::Map;
use headwater_test_game::arms::{MARK_SIDE, MOVEMENTS, arm};
use headwater_test_game::{CRATE, GAME, MAP, TempDir, map, temporary, write_file};
use headwater_world::effects::Strips;
use headwater_world::figures::{Figures, InHands};
use headwater_world::geometry::Geometry;
use headwater_world::items::{self, add_patterns};
use headwater_world::marks::Marks;
use headwater_world::materials::Materials;
use headwater_world::models::Models;
use headwater_world::placement::View;
use headwater_world::solid::{Part, Solids};

struct Loaded {
    _dir: TempDir,
    map: Map,
    models: Models,
    materials: Materials,
    geometry: Geometry,
    /// Number of the first entity of the test.
    first: usize,
}

fn load(entities: &[&[(&str, &str)]], change: impl FnOnce(&TempDir)) -> Loaded {
    let dir = temporary();
    arm(dir.path());
    change(&dir);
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
    write_file(
        &dir.path().join(format!("{GAME}/maps/{MAP}.bsp")),
        file.encode(),
    );
    let mut game = Game::open(dir.path(), GAME).unwrap();
    let mut map = game.open_map(MAP.as_ref()).unwrap();
    add_patterns(&mut map);
    let models = Models::load(&game, &map);
    let materials = Materials::load(&game, &map, &models);
    let geometry = Geometry::new(&map, &models, &materials);
    Loaded {
        _dir: dir,
        map,
        models,
        materials,
        geometry,
        first,
    }
}

#[test]
fn a_weapon_brings_its_script_and_its_movements() {
    let loaded = load(&[], |_| {});
    assert_eq!(loaded.models.warnings, [""; 0]);
    let arsenal = &loaded.models.arsenal;
    let classes: Vec<_> = arsenal
        .weapons
        .iter()
        .map(|weapon| &*weapon.class)
        .collect();
    assert_eq!(classes, ["weapon_crowbar", "weapon_pistol"]);
    assert_eq!(arsenal.skill.get("sk_max_pistol"), Some(150.0));
    let pistol = arsenal.weapon("weapon_pistol").unwrap();
    // Those that are not for the hands are left out.
    assert_eq!(pistol.movements.len(), MOVEMENTS.len() - 1);
    for (own, (name, activity, seconds)) in pistol.movements.iter().zip(MOVEMENTS) {
        assert_eq!(
            (&*own.name, &*own.activity),
            (name, &*activity.to_lowercase())
        );
        assert!(
            (own.seconds - seconds).abs() < 1e-3,
            "{name}: {}",
            own.seconds
        );
        assert_eq!(own.loops, name == "idle01");
    }
    let shot = &pistol.movements[2];
    let when = |name: &str| shot.events.iter().find(|event| event.1 == name).unwrap().0;
    assert!((when("ae_muzzleflash") - 0.1).abs() < 1e-3);
}

/// What is broken costs only itself.
/// The pictures of a shot belong to every weapon, and the light of its laser only to the launcher.
#[test]
fn the_launcher_brings_the_light_of_its_laser() {
    let write = |dir: &TempDir, name: &str, text: &str| {
        write_file(&dir.path().join(GAME).join(name), text);
    };
    let light = |dir: &TempDir| {
        let text = "\"Sprite\" { \"$basetexture\" \"effects/lantern_flash\" }";
        write(dir, "materials/sprites/laserdot.vmt", text);
    };
    assert_eq!(load(&[], light).geometry.laser, None);
    let armed = load(&[], |dir| {
        light(dir);
        let list =
            "list { \"file\" \"scripts/weapon_pistol.txt\" \"file\" \"scripts/weapon_rpg.txt\" }";
        write(dir, "scripts/weapon_manifest.txt", list);
        write(
            dir,
            "scripts/weapon_rpg.txt",
            "WeaponData { \"clip_size\" \"-1\" }",
        );
    });
    assert!(armed.models.arsenal.weapon("weapon_rpg").is_some());
    assert!(armed.geometry.laser.is_some());
}

#[test]
fn a_game_with_damaged_weapons_goes_on() {
    let write = |dir: &TempDir, name: &str, text: &str| {
        write_file(&dir.path().join(GAME).join(name), text);
    };
    let without_list = load(&[], |dir| {
        let list = dir.path().join(GAME).join("scripts/weapon_manifest.txt");
        std::fs::remove_file(list).unwrap();
    });
    assert!(without_list.models.arsenal.weapons.is_empty());
    let broken = load(&[], |dir| {
        write(dir, "scripts/weapon_pistol.txt", "WeaponData { \"clip");
        write(dir, "models/weapons/v_lantern.mdl", "IDST");
        write(dir, "scripts/decals_subrect.txt", "}");
        write(dir, "scripts/propdata.txt", "{");
        write(dir, "cfg/skill.cfg", "\u{0}\u{1}");
    });
    let arsenal = &broken.models.arsenal;
    assert_eq!(arsenal.weapons.len(), 1);
    assert!(arsenal.weapons[0].movements.is_empty());
    let warnings = &broken.models.warnings;
    let named = ["weapon_pistol", "v_lantern", "decals_subrect", "propdata"];
    for name in named {
        assert!(
            warnings.iter().any(|w| w.contains(name)),
            "{name}: {warnings:?}"
        );
    }
}

#[test]
fn things_for_the_player_get_their_looks_and_those_that_may_appear_too() {
    let loaded = load(
        &[
            &[("classname", "item_healthkit"), ("origin", "100 100 20")],
            &[("classname", "weapon_pistol"), ("origin", "100 100 20")],
            // Nobody can use it yet.
            &[("classname", "weapon_smg1"), ("origin", "100 100 20")],
            &[
                ("classname", "item_item_crate"),
                ("ItemClass", "item_dynamic_resupply"),
                ("origin", "100 100 20"),
            ],
        ],
        |_| {},
    );
    let object = |entity: usize| {
        let object = loaded.models.objects.iter().find(|o| o.entity == entity)?;
        Some(
            loaded.models.models[object.model]
                .as_ref()
                .unwrap()
                .name
                .as_str(),
        )
    };
    let first = loaded.first;
    assert_eq!(object(first), Some("models/items/healthkit.mdl"));
    assert_eq!(object(first + 1), Some(CRATE));
    assert_eq!(object(first + 2), None);
    let toughness = &loaded.models.arsenal.toughness;
    let wood = toughness[&(first + 3)];
    assert_eq!((wood.health, wood.club, wood.bullet), (24.0, 2.5, 0.6));
    assert!(!toughness.contains_key(&first));
    let patterns: Vec<_> = (first + 4..loaded.map.entities.len()).collect();
    let classes = patterns.iter().map(|n| loaded.map.entities[*n].class());
    let classes: Vec<_> = classes
        .map(|class| str::from_utf8(class).unwrap())
        .collect();
    // What the player may throw and shoot through the air comes first. This game has no such weapons, and
    // nothing to take for them.
    let mut expected = items::SUPPLIES;
    expected.sort_unstable();
    let in_the_air = [
        items::BAIT,
        items::BALL,
        items::BOLT,
        items::GRENADE,
        items::ROCKET,
        items::SHELL,
    ];
    assert_eq!(classes[..6], in_the_air);
    assert_eq!(classes[6..], expected);
    let is_there = |entity: &&usize| object(**entity).is_some();
    let there = patterns.iter().filter(is_there).count();
    assert_eq!(there, expected.len() - 1);
}

#[test]
fn bullets_go_through_grates_and_walls_for_the_player_only() {
    let loaded = load(&[], |_| {});
    let solids = Solids::new(&loaded.map, &loaded.models);
    let is_open = |x: f64| {
        let has_side = |piece: &Vec<DVec3>| {
            let at = |x: f64| piece.iter().any(|corner| (corner.x - x).abs() < 0.01);
            at(x)
                && piece
                    .iter()
                    .all(|corner| (190.0..300.0).contains(&corner.y))
        };
        let number = solids.pieces.iter().position(has_side).unwrap();
        assert!(matches!(solids.parts[number], Part::Brush(_)));
        solids.sieves.contains(&(None, number))
    };
    // The grate, the glass and the invisible barrier of the test map.
    assert_eq!([200.0, 260.0, 320.0].map(is_open), [true, false, true]);
}

fn marks_of(loaded: &mut Loaded) -> Marks {
    let geometry = std::mem::take(&mut loaded.geometry);
    Marks::new(
        geometry,
        &loaded.map,
        &loaded.materials,
        &loaded.models.arsenal,
    )
}

/// The corners of all marks now.
fn corners(marks: &mut Marks, place: Option<DAffine3>) -> Vec<(Vec3, [f32; 2])> {
    let mut strips = Strips::default();
    marks.show(&mut strips, |_| place);
    let total: usize = strips.list.iter().map(|strip| strip.vertices.len()).sum();
    assert_eq!(total, strips.vertices.len());
    assert!(strips.list.iter().all(|strip| strip.sticker.is_some()));
    let corner = |vertex: &headwater_world::geometry::Vertex| (vertex.position.into(), vertex.uv);
    strips.vertices.iter().map(corner).collect()
}

fn area(corners: &[(Vec3, [f32; 2])]) -> f32 {
    let triangles = corners.as_chunks::<3>().0.iter();
    let areas = triangles.map(|[a, b, c]| (b.0 - a.0).cross(c.0 - a.0).length() / 2.0);
    areas.sum()
}

/// The south wall of the test map lies at y = 0 and looks along y.
#[test]
fn a_mark_has_its_size_its_part_of_the_sheet_and_the_light_of_the_wall() {
    let mut loaded = load(&[], |_| {});
    let arsenal = loaded.models.arsenal.clone();
    let mut marks = marks_of(&mut loaded);
    let side = MARK_SIDE as f32;
    for (surface, part) in [("concrete", -0.001..=0.501), ("Wood", 0.499..=1.001)] {
        for turn in [0.0, 0.3, 0.77] {
            let mut own = Vec::new();
            let count = marks.len();
            marks.add(
                &arsenal,
                (vec3(300.0, 0.0, 120.0), Vec3::Y),
                None,
                surface,
                [0.2, turn],
            );
            assert_eq!(marks.len(), count + 1);
            own.extend(corners(&mut marks, None));
            let own = &own[own.len() - 6..];
            assert!((area(own) - side * side).abs() < 0.1, "{own:?}");
            for (place, [u, v]) in own {
                assert!(part.contains(u) && (-0.001..=0.501).contains(v), "{u} {v}");
                assert!(place.y > 0.0 && place.y < 0.2, "{place}");
                assert!(place.distance(vec3(300.0, 0.0, 120.0)) < side);
            }
        }
    }
    // No letter stands for it, or an empty one: like `default`.
    let count = marks.len();
    marks.add(
        &arsenal,
        (vec3(300.0, 0.0, 120.0), Vec3::Y),
        None,
        "metal",
        [0.0; 2],
    );
    assert_eq!(marks.len(), count);
    // An explosion leaves its own mark on concrete, and none where nothing leaves any.
    let wall = (vec3(300.0, 0.0, 120.0), Vec3::Y);
    marks.add_from(&arsenal, wall, None, ("metal", Some("scorch")), [0.0; 2]);
    assert_eq!(marks.len(), count);
    marks.add_from(&arsenal, wall, None, ("concrete", Some("scorch")), [0.0; 2]);
    let all = corners(&mut marks, None);
    let bright = 0.499..=1.001;
    assert_eq!(marks.len(), count + 1);
    assert!(
        all[all.len() - 6..]
            .iter()
            .all(|(_, [u, _])| bright.contains(u))
    );
}

#[test]
fn a_mark_ends_at_the_edge_of_its_wall_and_the_oldest_make_room() {
    let mut loaded = load(&[], |_| {});
    let arsenal = loaded.models.arsenal.clone();
    let mut marks = marks_of(&mut loaded);
    // Two units below the ceiling at 256, and as far from the wall that looks another way.
    marks.add(
        &arsenal,
        (vec3(300.0, 0.0, 254.0), Vec3::Y),
        None,
        "wood",
        [0.0; 2],
    );
    let own = corners(&mut marks, None);
    assert!(area(&own) < 0.8 * (MARK_SIDE * MARK_SIDE) as f32);
    assert!(
        own.iter()
            .all(|(place, _)| place.z <= 256.01 && place.y < 0.2)
    );
    // In the air there is nothing to lie on.
    marks.add(
        &arsenal,
        (vec3(300.0, 100.0, 120.0), Vec3::Y),
        None,
        "wood",
        [0.0; 2],
    );
    assert_eq!(marks.len(), 1);
    for number in 0..300 {
        let place = vec3(200.0 + number as f32, 0.0, 120.0);
        marks.add(&arsenal, (place, Vec3::Y), None, "wood", [0.0; 2]);
    }
    assert_eq!(marks.len(), headwater_world::decisions::MOST_MARKS);
    let west = corners(&mut marks, None)
        .iter()
        .map(|(p, _)| p.x)
        .fold(f32::MAX, f32::min);
    assert!(west > 238.0, "{west}");
}

/// The door of the closet of the test map goes up with the mark on it.
#[test]
fn a_mark_goes_where_its_thing_goes_and_ends_with_it() {
    let mut loaded = load(&[], |_| {});
    let arsenal = loaded.models.arsenal.clone();
    let door = loaded.map.entities.iter();
    let door = door
        .clone()
        .position(|e| e.class() == b"func_door")
        .unwrap();
    let surfaces = loaded.geometry.surfaces.iter();
    let own = surfaces.clone().find(|s| s.entity == Some(door)).unwrap();
    let corner = |n: usize| {
        let vertex = loaded.geometry.indices[own.indices.start + n] as usize;
        loaded.geometry.vertices[vertex]
    };
    let normal = Vec3::from(corner(0).normal);
    let middle = (0..3).map(|n| Vec3::from(corner(n).position)).sum::<Vec3>() / 3.0;
    let mut marks = marks_of(&mut loaded);
    let up = DAffine3::from_translation(DVec3::Z * 50.0);
    // Struck while it was 50 units higher.
    let wall = (middle + Vec3::Z * 50.0, normal);
    marks.add(&arsenal, wall, Some((9, door, up)), "wood", [0.0; 2]);
    assert_eq!(marks.len(), 1);
    let height = |marks: &mut Marks, place| {
        let own = corners(marks, Some(place));
        own.iter().map(|(place, _)| place.z).sum::<f32>() / own.len() as f32
    };
    let high = height(&mut marks, up);
    let low = height(&mut marks, DAffine3::IDENTITY);
    assert!((high - low - 50.0).abs() < 0.01);
    assert!((high - wall.0.z).abs() < MARK_SIDE as f32);
    // A save keeps it.
    let mut again = marks_of(&mut load(&[], |_| {}));
    again.resume(&arsenal, marks.kept());
    let [own, again] = [&mut marks, &mut again].map(|marks| corners(marks, Some(up)));
    assert_eq!(own, again);
    assert!(corners(&mut marks, None).is_empty() && marks.is_empty());
}

/// The hands are where the eyes are and look where these look.
#[test]
fn hands_follow_the_eyes_and_flash_at_the_barrel() {
    let loaded = load(&[], |_| {});
    let map = &loaded.map;
    let mut figures = Figures::new(map, loaded.models, &loaded.geometry);
    let view = View {
        position: vec3(300.0, 200.0, 60.0),
        angles: [0.0, 90.0, 0.0],
    };
    let mut at = |movement: usize, seconds: f64| {
        let held = InHands {
            weapon: 1,
            movement,
            seconds,
            claws: 0.0,
            pulls: None,
        };
        let mut frame = figures.frame(std::iter::empty(), 5.0, |_, _| true);
        figures.add_hands(&mut frame, held, &view, 5.0);
        frame
    };
    let calm = at(0, 0.5);
    assert_eq!(
        (calm.hands.len(), calm.glare, calm.strips.list.len()),
        (1, None, 0)
    );
    // The matrix of the only bone that vertices follow.
    let hand = calm.hands[0].pose.as_ref().unwrap()[0];
    let place = |[x, y, z]: [[f32; 4]; 3], point: Vec3| {
        vec3(x[0], x[1], x[2]).dot(point) + x[3]
            - (vec3(y[0], y[1], y[2]).dot(point) + y[3]) * 1000.0
            + (vec3(z[0], z[1], z[2]).dot(point) + z[3]) * 0.0
    };
    // Ten units ahead of eyes that look along y.
    let ahead = place(hand, Vec3::X * 10.0);
    assert!((ahead - (300.0 - 210.0 * 1000.0)).abs() < 1.0, "{ahead}");
    // The event comes after a quarter of 0.4 seconds.
    assert_eq!(at(2, 0.05).glare, None);
    let shot = at(2, 0.11);
    let glare = shot.glare.unwrap();
    // The end of the barrel, turned by 90 degrees.
    assert!(
        glare.place.distance(vec3(306.5, 230.0, 52.5)) < 0.01,
        "{glare:?}"
    );
    assert_eq!(shot.strips.list.len(), 1);
    // The picture is gone before the light.
    let later = at(2, 0.18);
    assert!(later.strips.list.is_empty() && later.glare.unwrap().strength < glare.strength);
    assert_eq!(at(2, 0.21).glare, None);
}
