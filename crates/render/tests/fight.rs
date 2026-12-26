//! Pictures with a weapon in the hands, marks, a shot and signs over it all. Every Vulkan call is
//! checked by the validation layer. Scenarios of `openspec/changes/combat/specs/`.

use std::rc::Rc;

use glam::{DAffine3, Vec3, dvec3, vec3};
use headwater_files::Game;
use headwater_formats::bsp::Map;
use headwater_render::{Gpu, Options, PictureRenderer, pixel, sees, validation_errors};
use headwater_test_game::arms::{BARREL, HAND, arm};
use headwater_test_game::{
    CRATE, GAME, MAP, Prop, TempDir, map, static_props, temporary, write_file,
};
use headwater_world::arms::Arsenal;
use headwater_world::decisions::GLARE_RADIUS;
use headwater_world::figures::{Beam, Figures, Frame, Glare, InHands};
use headwater_world::geometry::Geometry;
use headwater_world::marks::Marks;
use headwater_world::materials::Materials;
use headwater_world::models::Models;
use headwater_world::overlay::{Corner, Overlay, Sheet};
use headwater_world::panes::{CLASS, Pane, Teeth};
use headwater_world::placement::View;

type Color = [u8; 3];

const SIZE: [u32; 2] = [160, 120];
/// Of everything that the hands hold. Nothing else has it.
const HANDS: Color = [250, 10, 240];
const WALL: Color = [200, 150, 40];
const GLASS: Color = [40, 220, 230];
const GLASS_ALPHA: u8 = 102;
const CALM: InHands = InHands {
    weapon: 1,
    movement: 0,
    seconds: 0.5,
    claws: 0.0,
    pulls: None,
};

struct Studio {
    _dir: TempDir,
    map: Rc<Map>,
    arsenal: Rc<Arsenal>,
    materials: Materials,
    geometry: Geometry,
    models: Option<Models>,
}

/// The armed test game with walls and hands of one plain color. The light of the map falls on the
/// walls if `is_lit`.
fn studio(is_lit: bool) -> Studio {
    studio_with(is_lit, &[], "UnlitGeneric", false)
}

/// The same with these models, and with this shader for them and for the hands. The door at the west
/// wall is a pane that breaks cell by cell if `has_pane`.
fn studio_with(is_lit: bool, props: &[Prop], shader: &str, has_pane: bool) -> Studio {
    let dir = temporary();
    arm(dir.path());
    let write = |name: &str, data: &[u8]| {
        write_file(&dir.path().join(GAME).join("Materials").join(name), data);
    };
    let kind = if is_lit {
        "LightmappedGeneric"
    } else {
        "UnlitGeneric"
    };
    let texture = |[r, g, b]: Color| {
        let paint = |_: f64, _: f64| [r, g, b, GLASS_ALPHA];
        let encoding = if [r, g, b] == GLASS {
            headwater_test_game::Encoding::Bgra8888
        } else {
            headwater_test_game::Encoding::Bgr888
        };
        headwater_test_game::TextureFile::paint(16, encoding, paint).encode()
    };
    write("test/plain.vtf", &texture(WALL));
    write("test/hands.vtf", &texture(HANDS));
    let wall = format!("{kind} {{ $basetexture test/plain }}");
    write("lantern/wall.vmt", wall.as_bytes());
    write(
        "models/lantern/crate.vmt",
        format!("{shader} {{ $basetexture test/hands $flashlightnolambert 1 }}").as_bytes(),
    );
    let mut file = map();
    file.embedded.clear();
    file.static_props = static_props(props);
    if has_pane {
        write("test/glass.vtf", &texture(GLASS));
        write(
            "lantern/brick.vmt",
            b"UnlitGeneric { $basetexture test/glass $translucent 1 $nocull 1 }",
        );
        let text = String::from_utf8(file.lumps[0].clone()).unwrap();
        let text = text.replacen("func_door", CLASS, 1);
        file.lumps[0] = text.into_bytes();
    }
    write_file(
        &dir.path().join(format!("{GAME}/maps/{MAP}.bsp")),
        file.encode(),
    );
    let mut game = Game::open(dir.path(), GAME).unwrap();
    let map = game.open_map(MAP.as_ref()).unwrap();
    let models = Models::load(&game, &map);
    let materials = Materials::load(&game, &map, &models);
    let geometry = Geometry::new(&map, &models, &materials);
    Studio {
        _dir: dir,
        map: map.into(),
        arsenal: models.arsenal.clone(),
        materials,
        geometry,
        models: Some(models),
    }
}

impl Studio {
    fn marks(&self) -> Marks {
        let walls = Geometry {
            vertices: self.geometry.vertices.clone(),
            indices: self.geometry.indices.clone(),
            surfaces: self.geometry.surfaces.clone(),
            ..Geometry::default()
        };
        Marks::new(walls, &self.map, &self.materials, &self.arsenal)
    }

    /// One picture for each view, with what `change` adds to its frame.
    fn draw(
        &mut self,
        options: Options,
        views: &[View],
        mut change: impl FnMut(usize, &mut Figures, &mut Frame),
    ) -> Vec<Picture> {
        let options = Options {
            validate: true,
            ..options
        };
        let gpu = Rc::new(Gpu::open(options, None).unwrap());
        let (geometry, materials) = (&self.geometry, &self.materials);
        let mut renderer = PictureRenderer::new(&gpu, geometry, materials, SIZE).unwrap();
        let models = self.models.take().expect("a studio is used once");
        let mut figures = Figures::new(&self.map, models, geometry);
        let pictures = views.iter().enumerate().map(|(number, view)| {
            let is_seen = |center, radius| sees(view, SIZE, center, radius);
            let mut frame = figures.frame(std::iter::empty(), 0.0, is_seen);
            figures.add_air(&mut frame, None, view, pixel(SIZE), 0.0, |_, _, _| false);
            change(number, &mut figures, &mut frame);
            Picture(renderer.draw(view, frame).unwrap())
        });
        let pictures = pictures.collect();
        drop((renderer, gpu));
        assert_eq!(validation_errors(), 0, "see the messages above");
        pictures
    }
}

struct Picture(Vec<u8>);

impl Picture {
    fn colors(&self) -> &[Color] {
        self.0.as_chunks::<3>().0
    }

    /// Distance from the middle to the right and down, as a share of half of the height.
    fn at(&self, right: f32, down: f32) -> Color {
        let half = SIZE[1] as f32 / 2.0;
        let x = SIZE[0] as f32 / 2.0 + right * half;
        self.colors()[(half + down * half) as usize * SIZE[0] as usize + x as usize]
    }

    /// Numbers of the pixels that show the hands.
    fn hands(&self) -> Vec<usize> {
        let near = |color: &Color| color.iter().zip(HANDS).all(|(a, b)| a.abs_diff(b) < 6);
        let colors = self.colors().iter().enumerate();
        colors
            .filter(|(_, color)| near(color))
            .map(|(n, _)| n)
            .collect()
    }
}

fn view(position: [f32; 3], pitch: f32, yaw: f32) -> View {
    View {
        position: position.into(),
        angles: [pitch, yaw, 0.0],
    }
}

/// "Оружие в руках не входит в стену вплотную", and it has a field of view of its own.
#[test]
fn hands_are_in_front_of_every_wall_and_as_large_as_their_own_camera_shows_them() {
    for baseline in [false, true] {
        // Eight units before the west wall, in the middle of the room, and before the glass.
        let places = [
            [8.0, 300.0, 60.0],
            [400.0, 300.0, 60.0],
            [268.0, 250.0, 60.0],
        ];
        let views: Vec<_> = places.map(|place| view(place, 0.0, 180.0)).into();
        let options = Options {
            baseline,
            ..Options::default()
        };
        let all = views.clone();
        let pictures = studio(false).draw(options, &views, |number, figures, frame| {
            figures.add_hands(frame, CALM, &all[number], 0.0);
        });
        let hands = pictures[0].hands();
        assert!(hands.len() > 200, "{}", hands.len());
        for picture in &pictures[1..] {
            assert_eq!(picture.hands(), hands);
        }
        // How far the sides are from the middle of the picture, by their corners in the model.
        let half = (25.0_f32.to_radians().tan() * 0.75) as f64;
        let edge = |corner: usize, side: usize| {
            [HAND, BARREL]
                .into_iter()
                .flat_map(move |own| own.map(|depth| -own[corner][side] / depth[0] / half))
        };
        let [columns, rows] = [
            hands
                .iter()
                .map(|n| n % SIZE[0] as usize)
                .collect::<Vec<_>>(),
            hands
                .iter()
                .map(|n| n / SIZE[0] as usize)
                .collect::<Vec<_>>(),
        ];
        let from_middle = |pixel: usize, side: u32| {
            (pixel as f64 - f64::from(side) / 2.0) / (f64::from(SIZE[1]) / 2.0)
        };
        let left = from_middle(*columns.iter().min().unwrap(), SIZE[0]);
        let top = from_middle(*rows.iter().min().unwrap(), SIZE[1]);
        let expected = [edge(1, 1), edge(1, 2)].map(|all| all.fold(f64::MAX, f64::min));
        for (seen, expected) in [left, top].into_iter().zip(expected) {
            assert!((seen - expected).abs() < 0.04, "{seen} {expected}");
        }
    }
}

#[test]
fn water_does_not_mirror_the_hands() {
    // Over the middle of the pool, nearly straight down: an image of the hands would lie beside them.
    let view = view([416.0, 96.0, 40.0], 75.0, 0.0);
    let pictures = studio(false).draw(Options::default(), &[view; 2], |number, figures, frame| {
        if number == 1 {
            figures.add_hands(frame, CALM, &view, 0.0);
        }
    });
    let hands = pictures[1].hands();
    assert!(hands.len() > 200);
    let pairs = pictures[0]
        .colors()
        .iter()
        .zip(pictures[1].colors())
        .enumerate();
    let other = pairs.filter(|(n, (a, b))| a != b && !hands.contains(n));
    // The soft edge of a triangle is none here: whatever is not covered stays as it is.
    assert_eq!(other.count(), 0);
    // Water is there at all.
    assert!(pictures[0].at(0.0, 0.0) != WALL);
}

/// `docs/formats/particles.md`, 6.1: what is behind times 1 - a, and c times a, where c may be above white.
#[test]
fn fire_hides_what_is_behind_it_and_shines_too() {
    let mut studio = studio(false);
    let mut marks = studio.marks();
    let arsenal = studio.arsenal.clone();
    let place = vec3(200.0, 384.0, 100.0);
    marks.add(&arsenal, (place, Vec3::NEG_Y), None, "concrete", [0.0; 2]);
    let view = view([200.0, 354.0, 100.0], 0.0, 90.0);
    // The picture has 20 of 255.
    let colors = [0.0, 5.0, 10.0, 20.0];
    let pictures = studio.draw(Options::default(), &[view; 4], |number, _, frame| {
        marks.show(&mut frame.strips, |_| None);
        for strip in &mut frame.strips.list {
            (strip.sticker, strip.has_alpha, strip.opacity) = (None, true, 0.5);
        }
        for vertex in &mut frame.strips.vertices {
            vertex.position[1] -= 1.0;
            vertex.normal = [colors[number]; 3];
        }
    });
    for (picture, color) in pictures.iter().zip(colors) {
        let expected = WALL.map(|wall| {
            let sum = f32::from(wall) * 0.5 + 20.0 * color * 0.5;
            sum.min(255.0).round() as u8
        });
        let seen = picture.at(0.0, 0.0);
        let is_near = seen.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 3);
        assert!(is_near, "{color}: {seen:?} {expected:?}");
    }
}

/// The corners of a splash are clear, and the water behind them was gone.
#[test]
fn water_is_seen_through_the_clear_parts_of_a_particle() {
    let mut studio = studio(false);
    let mut marks = studio.marks();
    let arsenal = studio.arsenal.clone();
    // Any picture will do: this one goes from the wall to a place above the pool.
    let place = vec3(200.0, 384.0, 100.0);
    marks.add(&arsenal, (place, Vec3::NEG_Y), None, "concrete", [0.0; 2]);
    let view = view([416.0, 96.0, 40.0], 75.0, 0.0);
    let pictures = studio.draw(Options::default(), &[view; 2], |number, _, frame| {
        if number == 1 {
            marks.show(&mut frame.strips, |_| None);
            for strip in &mut frame.strips.list {
                (strip.sticker, strip.has_alpha, strip.opacity) = (None, true, 0.0);
            }
            assert!(!frame.strips.vertices.is_empty());
            for vertex in &mut frame.strips.vertices {
                let from = Vec3::from(vertex.position) - place;
                vertex.position = [416.0 + from.x, 96.0 + from.z, 0.0];
            }
        }
    });
    assert!(pictures[0].at(0.0, 0.0) != WALL);
    assert!(pictures[0].colors() == pictures[1].colors());
}

/// Scenario "Стрельба по стене". `lantern/wall` is on the north wall at y = 384.
#[test]
fn marks_change_the_wall_and_nothing_beside_them() {
    let mut studio = studio(false);
    let mut marks = studio.marks();
    let arsenal = studio.arsenal.clone();
    let place = vec3(200.0, 384.0, 100.0);
    marks.add(&arsenal, (place, Vec3::NEG_Y), None, "concrete", [0.0; 2]);
    let view = view([200.0, 354.0, 100.0], 0.0, 90.0);
    let pictures = studio.draw(Options::default(), &[view; 2], |number, _, frame| {
        if number == 1 {
            marks.show(&mut frame.strips, |_| None);
        }
    });
    let [clean, marked] = &pictures[..] else {
        unreachable!();
    };
    assert_eq!(clean.at(0.0, 0.0), WALL);
    // Twice the sheet times what is there: 20 of 255.
    let expected = WALL.map(|value| (f32::from(value) * 40.0 / 255.0).round() as u8);
    let seen = marked.at(0.0, 0.0);
    assert!(
        seen.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 3),
        "{seen:?} {expected:?}"
    );
    // Eight units of 30 times the tangent of 30 degrees, turned by 0.
    assert_eq!(marked.at(0.5, 0.0), WALL);
    assert_eq!(marked.at(0.0, 0.5), WALL);
    let changed = clean
        .colors()
        .iter()
        .zip(marked.colors())
        .filter(|(a, b)| a != b);
    let side = 8.0 / (30.0 * 30.0_f32.to_radians().tan() * 2.0) * SIZE[1] as f32;
    assert!((changed.count() as f32 - side * side).abs() < 3.0 * side);
}

/// What is left of a pane looks like all of it did: `docs/behaviour/map-physics.md`, 2.11. The panes of the
/// game have one face, which is seen from both sides, here from behind.
#[test]
fn a_pane_is_seen_around_its_holes() {
    let mut studio = studio_with(false, &[], "UnlitGeneric", true);
    let entity = studio.map.entities.iter();
    let entity = entity
        .map(|own| own.class())
        .position(|own| own == CLASS.as_bytes());
    let entity = entity.unwrap();
    let Geometry {
        surfaces,
        vertices,
        indices,
        ..
    } = &mut studio.geometry;
    let looks_west = |first: usize| vertices[indices[first] as usize].normal[0] < -0.9;
    surfaces.retain(|own| own.entity != Some(entity) || looks_west(own.indices.start));
    let marks = studio.marks();
    let corner = |n: usize| {
        let side = |axis: usize, ends: [f64; 2]| ends[n >> axis & 1];
        dvec3(
            side(0, [2.0, 10.0]),
            side(1, [120.0, 184.0]),
            side(2, [0.0, 112.0]),
        )
    };
    let mut pane = Pane::new(&(0..8).map(corner).collect::<Vec<_>>()).unwrap();
    assert_eq!(pane.knock(dvec3(10.0, 144.0, 56.0), 0.0).len(), 1);
    let views = [56.0, 88.0].map(|z| view([60.0, 144.0, z], 0.0, 180.0));
    let pictures = studio.draw(Options::default(), &views, |_, _, frame| {
        let panes = [(entity, &pane, DAffine3::IDENTITY)].into_iter();
        marks.show_panes(&mut frame.strips, &Teeth::default(), panes);
    });
    let share = f32::from(GLASS_ALPHA) / 255.0;
    let mixed = |n: usize| f32::from(WALL[n]) * (1.0 - share) + f32::from(GLASS[n]) * share;
    let is_glass = |color: Color| (0..3).all(|n| (f32::from(color[n]) - mixed(n)).abs() < 4.0);
    // Twelve units above the middle of the hole there is glass again.
    assert_eq!(pictures[0].at(0.0, 0.0), WALL);
    for color in [pictures[0].at(0.0, -0.42), pictures[1].at(0.0, 0.0)] {
        assert!(is_glass(color), "{color:?}");
    }
}

#[test]
fn a_shot_lights_what_is_near() {
    let at = |distance: f32| view([150.0, 384.0 - distance, 100.0], 0.0, 90.0);
    let views = [at(60.0), at(60.0), at(300.0), at(300.0)];
    let pictures = studio(true).draw(Options::default(), &views, |number, _, frame| {
        if number % 2 == 1 {
            frame.glare = Some(Glare {
                place: views[number].position + Vec3::Y * 10.0,
                radius: GLARE_RADIUS,
                strength: 1.0,
            });
        }
    });
    let sum = |number: usize| {
        pictures[number]
            .at(0.0, 0.0)
            .iter()
            .map(|v| u32::from(*v))
            .sum::<u32>()
    };
    assert!(sum(1) > sum(0) + 40, "{} {}", sum(0), sum(1));
    assert_eq!(sum(3), sum(2));
}

fn brightness(color: Color) -> i32 {
    color.iter().map(|value| i32::from(*value)).sum()
}

/// A lamp 100 units before the wall at y = 384, whose beam is 73 units wide there.
const LAMP: Beam = Beam {
    from: View {
        position: vec3(150.0, 284.0, 100.0),
        angles: [0.0, 90.0, 0.0],
    },
    field: 40.0,
    reach: 300.0,
    ends: 10.0,
    color: [0.5; 3],
    full: 300.0,
    grazes: 1.0,
};

#[test]
fn a_beam_lights_only_its_own_picture_and_ends_where_it_does_not_reach() {
    for baseline in [false, true] {
        let views = [LAMP.from; 6];
        let options = Options {
            baseline,
            ..Options::default()
        };
        let pictures = studio(true).draw(options, &views, |number, _, frame| {
            frame.beam = match number {
                0 => None,
                1 => Some(LAMP),
                2 => Some(Beam {
                    reach: 95.0,
                    ..LAMP
                }),
                3 => Some(Beam { full: 25.0, ..LAMP }),
                // It begins 9 units from its lamp.
                _ => Some(Beam {
                    from: View {
                        position: vec3(149.0, [374.0, 376.0][number - 4], 100.0),
                        ..LAMP.from
                    },
                    ..LAMP
                }),
            };
        });
        let more = |number: usize, right: f32, down: f32| {
            let seen = |number: usize| brightness(pictures[number].at(right, down));
            seen(number) - seen(0)
        };
        // Half of the picture is as high as the tangent of 30 degrees, the beam as that of 20.
        let edge = 20.0_f32.to_radians().tan() / 30.0_f32.to_radians().tan();
        for (right, down) in [(-1.0, 0.0), (-0.4, 1.0), (-0.4, -1.0)] {
            let inside = more(1, right * edge * 0.9, down * edge * 0.9);
            assert!(inside > 40, "{baseline} {right} {down}: {inside}");
            assert_eq!(more(1, right * edge * 1.1, down * edge * 1.1), 0);
        }
        // The picture that the test game throws is dark on its right side.
        assert_eq!(more(1, edge * 0.5, 0.0), 0);
        let middle = [1, 2, 3].map(|number| more(number, -0.2, 0.0));
        assert_eq!(middle[1], 0, "too far away");
        let near = [4, 5].map(|number| more(number, -0.03, 0.0));
        assert!(near[0] > 40 && near[1] == 0, "{near:?}");
        // A quarter of the light.
        assert!((20..middle[0] / 2).contains(&middle[2]), "{middle:?}");
    }
}

/// `docs/behaviour/vehicles.md`, 15.9: the headlight lights what it only grazes ten times as much as the
/// flashlight does, and what it faces no more.
#[test]
fn a_headlight_lights_what_it_only_grazes() {
    // It goes along the wall 6 units before it, and is seen where it is 60 units away: a tenth of its light.
    let along = Beam {
        from: view([150.0, 378.0, 100.0], 0.0, 0.0),
        ..LAMP
    };
    let headlight = |beam: Beam| Beam {
        grazes: 10.0,
        ..beam
    };
    let beside = view([210.0, 300.0, 100.0], 0.0, 90.0);
    let views = [beside, beside, beside, LAMP.from, LAMP.from, LAMP.from];
    let pictures = studio(true).draw(Options::default(), &views, |number, _, frame| {
        frame.beam = match number {
            1 => Some(along),
            2 => Some(headlight(along)),
            4 => Some(LAMP),
            5 => Some(headlight(LAMP)),
            _ => None,
        };
    });
    let linear = |value: u8| (f32::from(value) / 255.0).powf(2.2);
    let light = |number: usize, right: f32| linear(pictures[number].at(right, 0.0)[1]);
    let [none, little, much] = [0, 1, 2].map(|number| light(number, 0.0));
    let times = (much - none) / (little - none);
    assert!((8.0..12.0).contains(&times), "{none} {little} {much}");
    let [flashlight, same] = [4, 5].map(|number| light(number, -0.2));
    assert!((flashlight - same).abs() < 0.01, "{flashlight} {same}");
}

/// A crate hides a part of the wall from the lamp, but not from the eyes beside it. The weakest cards
/// do without that.
#[test]
fn a_beam_does_not_reach_what_is_behind_a_thing() {
    let wall = |z: f32| {
        let from = vec3(80.0, 300.0, 100.0);
        // On the side where the beam is bright.
        let way = vec3(140.0, 384.0, z) - from;
        let pitch = -way.z.atan2(way.truncate().length()).to_degrees();
        view(from.into(), pitch, way.y.atan2(way.x).to_degrees())
    };
    // The crate stands from 84 to 116, 34 units before the lamp, so its shadow is 100 units high.
    let views = [wall(100.0), wall(130.0), wall(155.0)];
    for baseline in [false, true] {
        let options = Options {
            baseline,
            ..Options::default()
        };
        let crates = [Prop::new(CRATE, [150.0, 334.0, 84.0])];
        let views = [views, views].concat();
        let pictures = studio_with(true, &crates, "UnlitGeneric", false).draw(
            options,
            &views,
            |number, _, frame| {
                let field = 80.0;
                frame.beam = (number >= 3).then_some(Beam { field, ..LAMP });
            },
        );
        let more = [0, 1, 2].map(|number| {
            let seen = |number: usize| brightness(pictures[number].at(0.0, 0.0));
            seen(number + 3) - seen(number)
        });
        let is_lit = more.map(|more| more > 20);
        assert_eq!(is_lit, [baseline, baseline, true], "{more:?}");
    }
}

/// They are so near that they would be the brightest of all, so only a quarter of the light falls on them.
#[test]
fn little_of_the_beam_falls_on_the_hands() {
    let view = view([150.0, 200.0, 100.0], 0.0, 90.0);
    // It is bright on its left side only, so that goes over them.
    let beam = Beam {
        from: View {
            angles: [0.0, 50.0, 0.0],
            ..view
        },
        field: 120.0,
        color: [1.0; 3],
        ..LAMP
    };
    let mut studio = studio_with(true, &[], "VertexLitGeneric", false);
    let pictures = studio.draw(Options::default(), &[view; 2], |number, figures, frame| {
        figures.add_hands(frame, CALM, &view, 0.0);
        frame.beam = (number == 1).then_some(beam);
    });
    let linear = |value: u8| (f32::from(value) / 255.0).powf(2.2);
    let pairs = pictures[0].colors().iter().zip(pictures[1].colors());
    // Nothing but the hands has so little green, and what is as bright as can be tells nothing.
    let of_hands = pairs.filter(|(a, b)| a[1] < a[0] / 4 && b[0] < 255);
    let more = of_hands.map(|(a, b)| (linear(b[0]) - linear(a[0])) / linear(HANDS[0]));
    let more: Vec<_> = more.filter(|more| *more > 0.01).collect();
    assert!(more.len() > 50, "{}", more.len());
    let farthest = more
        .iter()
        .map(|more| (more - 0.25).abs())
        .fold(0.0, f32::max);
    assert!(farthest < 0.03, "{farthest}");
}

/// Scenario "Показатели": signs are added to the picture, and backgrounds cover a part of it.
#[test]
fn signs_lie_over_everything_at_their_exact_places() {
    let sheet = Rc::new(Sheet {
        size: [4, 2],
        cover: vec![255, 255, 0, 0, 255, 255, 0, 0],
    });
    let area = |[x, y, right, below]: [f32; 4], u: f32, color: [f32; 4]| {
        let corners = [
            [x, y],
            [right, y],
            [right, below],
            [x, y],
            [right, below],
            [x, below],
        ];
        corners.map(|place| Corner {
            place,
            on_sheet: [u, 1.0],
            color,
        })
    };
    let corners = [
        area([10.0, 20.0, 30.0, 40.0], 1.0, [0.1, 0.0, 0.2, 0.0]),
        area([50.0, 20.0, 70.0, 40.0], 1.0, [0.0, 0.0, 0.0, 0.5]),
        // Nothing of the sheet is covered here.
        area([90.0, 20.0, 110.0, 40.0], 3.0, [1.0, 1.0, 1.0, 1.0]),
        // Over the hands.
        area([0.0, 100.0, 160.0, 120.0], 1.0, [0.0, 0.0, 0.0, 1.0]),
    ];
    let overlay = Overlay {
        sheet,
        corners: corners.concat(),
        pictures: Vec::new(),
    };
    let view = view([200.0, 354.0, 100.0], 0.0, 90.0);
    let pictures = studio(false).draw(Options::default(), &[view; 3], |number, figures, frame| {
        // The third picture gets another sheet.
        frame.overlay = overlay.clone();
        if number == 2 {
            let cover = vec![0; 8];
            frame.overlay.sheet = Rc::new(Sheet {
                size: [4, 2],
                cover,
            });
        }
        figures.add_hands(frame, CALM, &view, 0.0);
    });
    let at = |picture: &Picture, x: usize, y: usize| picture.colors()[y * SIZE[0] as usize + x];
    let near = |seen: Color, expected: [f32; 3]| {
        let is_near = seen
            .iter()
            .zip(expected)
            .all(|(a, b)| (f32::from(*a) - b).abs() < 2.0);
        assert!(is_near, "{seen:?} {expected:?}");
    };
    let [r, g, b] = WALL.map(f32::from);
    let seen = &pictures[1];
    near(at(seen, 10, 20), [r + 25.5, g, b + 51.0]);
    near(at(seen, 29, 39), [r + 25.5, g, b + 51.0]);
    for (x, y) in [(9, 25), (30, 25), (20, 19), (20, 40), (100, 30)] {
        near(at(seen, x, y), [r, g, b]);
    }
    near(at(seen, 60, 30), [r / 2.0, g / 2.0, b / 2.0]);
    near(at(seen, 140, 110), [0.0; 3]);
    near(at(&pictures[2], 20, 30), [r, g, b]);
}
