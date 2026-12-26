//! Fire that is made of particles: `docs/formats/particles.md`, sections 2, 5 and 7.

use glam::{DAffine3, DVec3, Vec3, dvec3};
use headwater_files::Game;
use headwater_formats::bsp::Map;
use headwater_test_game::particles::{ParticleFile, SystemFile, Told, flame};
use headwater_test_game::{Encoding, GAME, MAP, TempDir, TextureFile, map, temporary, write_file};
use headwater_world::figures::{Figures, Frame};
use headwater_world::geometry::Geometry;
use headwater_world::materials::Materials;
use headwater_world::models::Models;
use headwater_world::particles::{LION_COMES, LION_GOES, PUFFS, SOMEBODY, Source, THING, THUMPS};
use headwater_world::placement::View;

const FIRE: DVec3 = dvec3(100.0, 40.0, 8.0);
const VIEW: View = View {
    position: Vec3::new(0.0, 40.0, 40.0),
    angles: [0.0; 3],
};

/// A map with a small fire, and what `change` makes of the files.
fn load(change: impl FnOnce(&TempDir)) -> (Figures<'static>, Vec<String>) {
    load_with(&[], change)
}

/// The same with one thing of each of these classes.
fn load_with(classes: &[&str], change: impl FnOnce(&TempDir)) -> (Figures<'static>, Vec<String>) {
    let dir = temporary();
    let write = |name: &str, data: &[u8]| write_file(&dir.path().join(GAME).join(name), data);
    let list = b"particles_manifest { \"file\" \"particles/fire.pcf\" }";
    write("particles/particles_manifest.txt", list);
    let mut sparks = flame("sparks");
    sparks.actions[0] = ("emitters", "emit_instantaneously", Vec::new());
    let own = SystemFile {
        children: vec![(1, 0.0)],
        ..flame(THING)
    };
    let systems = vec![own, sparks];
    write("particles/fire.pcf", &ParticleFile { systems }.encode());
    let material = b"SpriteCard { $basetexture particle/lantern/flame $addself 1 $maxsize .6 }";
    write("materials/particle/lantern/flame.vmt", material);
    let mut picture = TextureFile::paint(16, Encoding::Dxt5, |_, _| [255; 4]);
    picture.minor_version = 4;
    let halves = vec![[0.0, 0.0, 0.5, 1.0], [0.5, 0.0, 1.0, 1.0]];
    picture.sequences = vec![(1, halves)];
    write("materials/particle/lantern/flame.vtf", &picture.encode());
    change(&dir);
    let mut file = map();
    file.lumps[0].pop();
    let text = "{\n\"classname\" \"env_fire\"\n\"firesize\" \"32\"\n\"spawnflags\" \"2\"\n}\n";
    file.lumps[0].extend(text.as_bytes());
    for class in classes {
        let text = format!("{{\n\"classname\" \"{class}\"\n}}\n");
        file.lumps[0].extend(text.as_bytes());
    }
    file.lumps[0].push(0);
    let path = dir.path().join(format!("{GAME}/maps/{MAP}.bsp"));
    write_file(&path, file.encode());
    let mut game = Game::open(dir.path(), GAME).unwrap();
    // Small, and there is one for each test.
    let map: &'static Map = Box::leak(Box::new(game.open_map(MAP.as_ref()).unwrap()));
    let models = Models::load(&game, map);
    let materials = Materials::load(&game, map, &models);
    let geometry = Geometry::new(map, &models, &materials);
    let warnings = [
        &models.warnings[..],
        &materials.warnings,
        &geometry.warnings,
    ]
    .concat();
    (Figures::new(map, models, &geometry), warnings)
}

fn source(place: DVec3) -> Source<'static> {
    Source {
        id: 7,
        ..Source::new(THING, DAffine3::from_translation(place), 0.0)
    }
}

fn show(figures: &mut Figures, sources: &[Source<'static>], now: f64) -> Frame {
    let mut frame = Frame::default();
    let sources = sources.iter().cloned();
    figures.move_particles(sources, VIEW.position, now);
    figures.add_particles(&mut frame, &VIEW, |_, _| true);
    frame
}

#[test]
fn a_fire_goes_on_as_evenly_as_its_file_says() {
    let (mut figures, warnings) = load(|_| {});
    assert!(
        !warnings.iter().any(|own| own.contains("flame")),
        "{warnings:?}"
    );
    let fire = [source(FIRE)];
    for step in 0..=100 {
        show(&mut figures, &fire, f64::from(step) * 0.05);
    }
    // Ten in a second that live for two.
    let count = figures.particles.len();
    assert!((19..=21).contains(&count), "{count}");
    let frame = show(&mut figures, &fire, 5.0);
    let [strip] = &frame.strips.list[..] else {
        panic!("{:?}", frame.strips.list);
    };
    // It hides what is behind it, and with `$addself` 1 it is twice as bright.
    assert!(!strip.is_added && strip.has_alpha);
    assert_eq!(strip.vertices.len(), 6 * count);
    let vertices = &frame.strips.vertices;
    assert!(
        vertices
            .iter()
            .all(|own| own.position.iter().all(|v| v.is_finite()))
    );
    // The color comes from the file, and both pictures are shown.
    assert!(
        vertices
            .iter()
            .all(|own| own.normal == [2.0, 256.0 / 255.0, 0.0])
    );
    for side in [0.0, 1.0] {
        assert!(vertices.iter().any(|own| own.uv[0] == side));
    }
    // They rise: some have got 0.5 · 10 · 2² units high, and none is below.
    let heights = vertices.iter().map(|own| own.position[2]);
    let highest = heights.clone().fold(f32::MIN, f32::max);
    let lowest = heights.fold(f32::MAX, f32::min);
    assert!(
        (30.0..=37.0).contains(&highest) && lowest >= 0.0,
        "{lowest} {highest}"
    );
}

/// Whoever comes later, or from a save, sees the fire as it burns.
#[test]
fn a_fire_that_has_burnt_for_long_is_there_at_once() {
    let (mut figures, _) = load(|_| {});
    show(&mut figures, &[source(FIRE)], 100.0);
    let count = figures.particles.len();
    assert!((19..=21).contains(&count), "{count}");
    // Back to an earlier moment, and to a later one.
    for now in [30.0, 60.0] {
        show(&mut figures, &[source(FIRE)], now);
        assert!(figures.particles.len().abs_diff(count) <= 1);
    }
    // One that has just begun has nothing yet.
    let new = Source {
        since: 60.0,
        id: 8,
        ..source(FIRE)
    };
    show(&mut figures, &[new], 60.01);
    assert!(figures.particles.len() <= count);
}

#[test]
fn the_last_flames_burn_out_when_the_fire_is_gone() {
    let (mut figures, _) = load(|_| {});
    show(&mut figures, &[source(FIRE)], 10.0);
    show(&mut figures, &[], 11.0);
    let left = figures.particles.len();
    assert!((8..=12).contains(&left), "{left}");
    show(&mut figures, &[], 12.1);
    assert!(figures.particles.is_empty());
}

#[test]
fn a_map_has_no_more_particles_than_fit_into_it() {
    let (mut figures, _) = load(|_| {});
    let place = |n: u64| FIRE + dvec3(n as f64 * 10.0, 0.0, 0.0);
    let all = (0..400).map(|n| Source {
        id: n,
        ..source(place(n))
    });
    let all: Vec<_> = all.collect();
    for step in 0..50 {
        show(&mut figures, &all, 50.0 + f64::from(step) * 0.1);
        assert!(figures.particles.len() <= 2048);
    }
    assert!(figures.particles.len() > 1500);
}

/// A radius of 8 is a tenth of the picture, 1.535 times as wide as it is far away, at 52 units.
#[test]
fn a_particle_before_the_face_fades_and_none_gets_larger_than_its_material_allows() {
    let seen = |keys: &str, far: f32| {
        let text =
            format!("SpriteCard {{ $basetexture particle/lantern/flame $addself 1 {keys} }}");
        let (mut figures, _) = load(|dir| {
            let name = "materials/particle/lantern/flame.vmt";
            write_file(&dir.path().join(GAME).join(name), &text);
        });
        let view = View {
            position: FIRE.as_vec3() - Vec3::X * far,
            ..VIEW
        };
        let sources = [source(FIRE)];
        for now in [0.0, 0.11] {
            figures.move_particles(sources.iter().cloned(), view.position, now);
        }
        let mut frame = Frame::default();
        figures.add_particles(&mut frame, &view, |_, _| true);
        let corners = &frame.strips.vertices;
        let sides = corners.iter().map(|own| own.position[1]);
        let width = sides.clone().fold(f32::MIN, f32::max) - sides.fold(f32::MAX, f32::min);
        corners.first().map(|own| (width / 2.0, 1.0 - own.blend))
    };
    let fades = "$startfadesize .1 $endfadesize .2";
    let (radius, opacity) = seen(fades, 53.0).unwrap();
    assert!(
        (radius - 8.0).abs() < 0.1 && opacity > 0.99,
        "{radius} {opacity}"
    );
    let (_, opacity) = seen(fades, 34.75).unwrap();
    assert!((opacity - 0.5).abs() < 0.02, "{opacity}");
    assert_eq!(seen(fades, 25.0), None);
    let (radius, _) = seen("$maxsize .05", 52.1).unwrap();
    assert!((radius - 4.0).abs() < 0.1, "{radius}");
    let (radius, _) = seen("$minsize .2", 52.1).unwrap();
    assert!((radius - 16.0).abs() < 0.2, "{radius}");
}

/// Blood and splashes: nobody has to tell of them again.
#[test]
fn what_happens_once_ends_by_itself() {
    let (mut figures, _) = load(|_| {});
    let place = DAffine3::from_translation(FIRE);
    let mut highest = |size: f32, start: f64| {
        show(&mut figures, &[], start);
        figures.particles.burst(Source {
            size,
            ..Source::new(THING, place, start)
        });
        for step in 1..=10 {
            show(&mut figures, &[], start + f64::from(step) * 0.1);
        }
        let count = figures.particles.len();
        assert!((8..=11).contains(&count), "{count}");
        let frame = show(&mut figures, &[], start + 2.0);
        for step in 21..=32 {
            show(&mut figures, &[], start + f64::from(step) * 0.1);
        }
        assert!(figures.particles.is_empty());
        let corners = frame.strips.vertices.iter();
        let sides = corners.map(|own| (own.position[1] - FIRE.y as f32).abs());
        sides.fold(0.0, f32::max)
    };
    let whole = highest(1.0, 10.0);
    let half = highest(0.5, 20.0);
    assert!((half / whole - 0.5).abs() < 0.05, "{half} {whole}");
}

/// The dust of thumpers and antlions, by the numbers of `docs/behaviour/enemies.md`, 13.9.
#[test]
fn dust_spreads_and_is_gone() {
    let more = |dir: &TempDir| {
        let write = |name: &str, data: &[u8]| write_file(&dir.path().join(GAME).join(name), data);
        let material = b"SpriteCard { $basetexture particle/particle_smokegrenade }";
        write("materials/particle/particle_smokegrenade.vmt", material);
        let picture = TextureFile::paint(16, Encoding::Dxt5, |_, _| [255; 4]);
        write(
            "materials/particle/particle_smokegrenade.vtf",
            &picture.encode(),
        );
    };
    let classes = ["npc_antlion", "prop_thumper", "env_dustpuff"];
    let (mut figures, warnings) = load_with(&classes, more);
    let about = warnings.iter().filter(|own| own.contains("dust"));
    assert_eq!(about.count(), 0, "{warnings:?}");
    // How many there are, how far to the side and up the middle of them is, and how wide they are.
    let mut at = |effect, begins: f64, seconds: f64| {
        let place = DAffine3::from_translation(FIRE);
        show(&mut figures, &[], begins);
        figures.particles.burst(Source::new(effect, place, begins));
        for step in 1..=(seconds * 20.0) as u32 {
            show(&mut figures, &[], begins + f64::from(step) * 0.05);
        }
        let frame = show(&mut figures, &[], begins + seconds);
        let corners = frame.strips.vertices.iter();
        let corners: Vec<_> = corners.map(|own| Vec3::from(own.position)).collect();
        let count = figures.particles.len();
        if count == 0 {
            return (0, Vec3::ZERO, 0.0);
        }
        let middle = corners.iter().sum::<Vec3>() / corners.len() as f32 - FIRE.as_vec3();
        // The first four are the corners of the first one, across which it is wider than at its sides.
        let wide = (0..4).flat_map(|a| (0..a).map(move |b| (a, b)));
        let wide = wide.map(|(a, b)| corners[a].distance(corners[b]));
        (count, middle, wide.fold(0.0, f32::max) / 2.0_f32.sqrt())
    };
    // From a quarter of the reach to all of it, where it stays, and half as wide again in the end.
    let (count, middle, wide) = at(THUMPS, 10.0, 0.05);
    assert!(
        count == 1 && (64.0..110.0).contains(&middle.x),
        "{count} {middle}"
    );
    assert!((63.9..68.0).contains(&wide), "{wide}");
    let (_, middle, _) = at(THUMPS, 20.0, 1.0);
    // Twenty steps in a second fall a little short of the way.
    assert!((230.0..260.0).contains(&middle.x), "{middle}");
    assert!((26.0..36.0).contains(&middle.z), "{middle}");
    let (_, middle, wide) = at(THUMPS, 30.0, 2.4);
    assert!(
        (230.0..262.0).contains(&middle.x) && (93.0..97.0).contains(&wide),
        "{wide}"
    );
    assert_eq!(at(THUMPS, 40.0, 2.6).0, 0);
    let (count, middle, wide) = at(LION_COMES, 50.0, 1.2);
    assert!(count == 8 && (30.0..42.0).contains(&middle.z), "{middle}");
    assert!((72.0..80.0).contains(&wide), "{wide}");
    assert_eq!(at(LION_COMES, 60.0, 1.4).0, 0);
    // One after another while it digs, and none after that.
    assert!((4..=7).contains(&at(LION_GOES, 70.0, 0.6).0));
    assert_eq!(at(LION_GOES, 80.0, 1.8).0, 0);
    assert_eq!(at(PUFFS[0], 90.0, 1.0).0, 8);
}

/// A falling helicopter once had an effect of which the game lacks the only picture, and burnt no more.
/// Whatever is called for has to have something to show, or the log tells of it.
#[test]
fn effects_without_anything_to_show_are_noticed() {
    let about = |warnings: &[String], what: &str| {
        let own = warnings.iter().filter(|own| own.contains(what));
        own.cloned().collect::<Vec<_>>()
    };
    let (_, warnings) = load(|_| {});
    assert_eq!(about(&warnings, THING), [""; 0]);
    // The file of this test does not know people who burn.
    assert_eq!(about(&warnings, SOMEBODY).len(), 1, "{warnings:?}");
    let write = |dir: &TempDir, systems| {
        let path = dir.path().join(GAME).join("particles/fire.pcf");
        write_file(&path, ParticleFile { systems }.encode());
    };
    let bare = |name: &str| {
        let mut system = flame(name);
        let nothing = Told::Text("particle/nothing.vmt".to_owned());
        system.values[0] = ("material", nothing);
        system
    };
    let (_, warnings) = load(|dir| write(dir, vec![bare(THING)]));
    let own = about(&warnings, THING);
    assert!(own.len() == 1 && own[0].contains("no pictures"), "{own:?}");
    // It is enough if a child has one.
    let own = SystemFile {
        children: vec![(1, 0.0)],
        ..bare(THING)
    };
    let (_, warnings) = load(|dir| write(dir, vec![own, flame("sparks")]));
    assert_eq!(about(&warnings, THING), [""; 0]);
}

/// The game goes on without the pictures.
#[test]
fn damaged_files_cost_only_the_picture() {
    let broken: [fn(&TempDir); 3] = [
        |dir| std::fs::remove_file(dir.path().join(GAME).join("particles/fire.pcf")).unwrap(),
        |dir| write_file(&dir.path().join(GAME).join("particles/fire.pcf"), "<!--"),
        |dir| {
            let name = "materials/particle/lantern/flame.vmt";
            std::fs::remove_file(dir.path().join(GAME).join(name)).unwrap();
        },
    ];
    for change in broken {
        let (mut figures, warnings) = load(change);
        assert!(!warnings.is_empty());
        let frame = show(&mut figures, &[source(FIRE)], 10.0);
        assert!(frame.strips.vertices.is_empty());
    }
    let (_, warnings) = load(|dir| {
        std::fs::remove_dir_all(dir.path().join(GAME).join("particles")).unwrap();
    });
    assert!(!warnings.iter().any(|own| own.contains("particles")));
}

/// "Место новой частицы брать между прошлым и нынешним местом ракеты, иначе след рвётся на кучки по кадрам".
#[test]
fn what_flies_fast_leaves_an_even_trail() {
    let (mut figures, _) = load(|_| {});
    let mut frame = Frame::default();
    // Three particles in the time of one picture, and about 40 units from each to the next one.
    for step in 0..=6 {
        let now = f64::from(step) * 0.3;
        frame = show(&mut figures, &[source(FIRE + DVec3::Y * 400.0 * now)], now);
    }
    let middles = frame.strips.vertices.chunks(6).map(|own| {
        let sides = own.iter().map(|corner| corner.position[1]);
        let nothing = [f32::INFINITY, f32::NEG_INFINITY];
        let [min, max] = sides.fold(nothing, |[min, max], y| [min.min(y), max.max(y)]);
        min.midpoint(max)
    });
    let mut middles: Vec<_> = middles.collect();
    middles.sort_by(f32::total_cmp);
    assert!(middles.len() > 15, "{middles:?}");
    let gaps = middles.windows(2).map(|two| two[1] - two[0]);
    assert!(
        gaps.clone().all(|gap| (15.0..80.0).contains(&gap)),
        "{middles:?}"
    );
}

/// The map has lamps beside its own fires, so with rays only the others shine.
#[test]
fn only_a_fire_that_somebody_has_lit_shines() {
    let (mut figures, _) = load(|_| {});
    let lit = Source {
        id: 1 << 32,
        ..source(FIRE)
    };
    let frame = show(&mut figures, &[source(FIRE), lit], 0.0);
    assert_eq!(frame.shining.len(), 1);
    assert!(show(&mut figures, &[source(FIRE)], 0.1).shining.is_empty());
}

/// `docs/formats/particles.md`, 5.6: ten in a second for each of its points, and it runs from the first one.
#[test]
fn a_field_of_fire_spreads_over_its_points() {
    let field = |dir: &TempDir| {
        let mut system = flame(THING);
        let yes = || Told::Whole(1);
        system.actions[0]
            .2
            .push(("scale emission to used control points", yes()));
        let spread = vec![
            (
                "randomly distribute to highest supplied Control Point",
                yes(),
            ),
            ("randomly distribution growth time", Told::Number(2.0)),
        ];
        let sphere = ("initializers", "Position Within Sphere Random", spread);
        system.actions.push(sphere);
        let path = dir.path().join(GAME).join("particles/fire.pcf");
        write_file(
            &path,
            ParticleFile {
                systems: vec![system],
            }
            .encode(),
        );
    };
    let (mut figures, _) = load(field);
    let points = (0..4).map(|n| FIRE.as_vec3() + Vec3::Y * 100.0 * n as f32);
    let own = Source {
        points: points.collect(),
        ..source(FIRE)
    };
    // How many are at each point after so many seconds.
    let mut seen = |until: f64| {
        let mut frame = Frame::default();
        for step in 0..=(until * 20.0) as i32 {
            frame = show(
                &mut figures,
                std::slice::from_ref(&own),
                f64::from(step) * 0.05,
            );
        }
        let mut counts = [0; 4];
        for corners in frame.strips.vertices.as_chunks::<6>().0 {
            let middle = corners.iter().map(|own| own.position[1]).sum::<f32>() / 6.0;
            counts[((middle - FIRE.y as f32) / 100.0).round() as usize] += 1;
        }
        counts
    };
    let [first, rest @ ..] = seen(0.4);
    assert!(
        (13..=17).contains(&first) && rest == [0; 3],
        "{first} {rest:?}"
    );
    // All that may live at once are there, from everywhere.
    let all = seen(6.0);
    assert!((70..=90).contains(&all.iter().sum()), "{all:?}");
    assert!(all.iter().all(|count| *count > 8), "{all:?}");
}

/// `docs/formats/particles.md`, 6.1: the key multiplies light, which is 2.2 times steeper than the screen.
#[test]
fn a_bright_material_is_not_as_much_brighter_on_the_screen() {
    let red = |keys: &str| {
        let text = format!("SpriteCard {{ $basetexture particle/lantern/flame {keys} }}");
        let (mut figures, _) = load(|dir| {
            let name = "materials/particle/lantern/flame.vmt";
            write_file(&dir.path().join(GAME).join(name), &text);
        });
        let frame = show(&mut figures, &[source(FIRE)], 1.0);
        frame.strips.vertices[0].normal[0]
    };
    assert_eq!(red(""), 1.0);
    assert!((red("$overbrightfactor 2.15") - 1.416).abs() < 0.01);
    assert!((red("$overbrightfactor 2.15 $addself .5") - 2.124).abs() < 0.015);
    // What only adds itself takes no share of that.
    assert!((red("$overbrightfactor 15 $additive 1 $addself 1") - 3.424).abs() < 0.02);
}
