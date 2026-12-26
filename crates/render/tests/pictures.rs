//! Pictures of the test map without any window: expected colors at chosen points of the map.
//! Every Vulkan call is checked by the validation layer.
//! Scenarios of `openspec/changes/open-first-map/specs/map-rendering/spec.md`.

use std::ffi::OsStr;
use std::rc::Rc;
use std::sync::{Condvar, Mutex, PoisonError};

use glam::{Mat3, Mat4, Vec3};
use headwater_files::Game;
use headwater_game::Game as Logic;
use headwater_render::{
    Gpu, Options, PictureRenderer, RayLevel, films, pixel, second, sees, validation_errors,
};
use headwater_test_game::actor::{ACTOR, actor};
use headwater_test_game::face::{FaceFile, PLAIN, ShiftFile, StepValue};
use headwater_test_game::rig::{PUPPET, puppet};
use headwater_test_game::{
    AMBIENT, CRATE, DIRECTED_LIGHT, EmbeddedFile, Encoding, EyeFile, GAME, GATE, LampFile, MAP,
    MapFile, MeshFile, Prop, Sticker, TempDir, TextureFile, crate_model, gate_model, lamps, light,
    map, static_props, stickers, temporary, write_file,
};
use headwater_world::air::{Fog, Paint};
use headwater_world::direct::Direct;
use headwater_world::faces::Grimace;
use headwater_world::figures::{Beam, Figures, Glare, Shine};
use headwater_world::films::{Blend, Lens};
use headwater_world::geometry::Geometry;
use headwater_world::materials::Materials;
use headwater_world::models::Models;
use headwater_world::placement::View;
use headwater_world::solid::Solids;

type Color = [u8; 3];
type Moved = (usize, Mat4);

/// Leave to open a device. The software driver takes hundreds of megabytes for each while it compiles
/// shaders, so only four are open at once.
struct Turn;

static FREE: Mutex<usize> = Mutex::new(4);
static FREED: Condvar = Condvar::new();

impl Turn {
    fn take() -> Self {
        // A test that failed has left nothing in between.
        let free = FREE.lock().unwrap_or_else(PoisonError::into_inner);
        let free = FREED.wait_while(free, |free| *free == 0);
        *free.unwrap_or_else(PoisonError::into_inner) -= 1;
        Self
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        *FREE.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        FREED.notify_one();
    }
}

/// What the logic of a map did to it.
enum State<'a> {
    Start,
    /// These entities with brushes are there, each so far from its place.
    Moved(&'a [Moved]),
    /// The lamps of the style 1: whether they are on, and their pattern.
    Lamps(bool, &'a str),
    /// The eyes of everybody turn so far to the left and down, in degrees.
    Looks([f32; 2]),
    /// The faces of these people, in their order, are so far above where they belong.
    Faces([Option<f32>; 2]),
    /// So much light falls into the mouths of these people.
    Mouths([f32; 2]),
    Beam(Beam),
    /// A shot or a flame shines.
    Shines(Glare),
    /// Screens keep the picture that they have.
    NoFilm,
    Blend(Blend),
    /// Mixed with what is seen from here, by somebody who is this entity.
    Second(Blend, View, usize),
    /// Lamps that move.
    Moving(&'a [Shine]),
}

const WALL: Color = [200, 150, 40];
const FLOOR: Color = [90, 90, 200];
const BRICK: Color = [170, 60, 50];
const GROUND: Color = [120, 90, 60];
const MOSS: Color = [60, 130, 50];
const GRATE: Color = [30, 30, 30];
const GLASS: Color = [40, 220, 230];
const GLASS_ALPHA: u8 = 102;
/// Sides of the sky of the test game, as compressed textures store them.
const SKY_RT: Color = [206, 60, 57];
const SKY_UP: Color = [90, 150, 231];
const SKY_DN: Color = [82, 69, 57];

// Numbers of lumps.
const ENTITIES: usize = 0;
const TEXINFO: usize = 6;
const LIGHTING: usize = 8;
const LEAVES: usize = 10;
const WORLDLIGHTS: usize = 15;
const OVERLAYS: usize = 45;

const SIZE: [u32; 2] = [64, 48];
/// Rounding differs between graphics cards.
const TOLERANCE: u8 = 3;

const CHECKED: Options = Options {
    baseline: false,
    is_dull: false,
    validate: true,
};

/// The test game, mostly with materials of one plain color without light, so that every point of
/// the picture is known exactly.
struct Place {
    dir: TempDir,
    size: [u32; 2],
    options: Options,
    rays: RayLevel,
    /// Whether they also find the shadows of lamps on walls.
    direct: bool,
}

impl Place {
    /// The materials as they are.
    fn original() -> Self {
        Self {
            dir: temporary(),
            size: SIZE,
            options: CHECKED,
            rays: RayLevel::Off,
            direct: false,
        }
    }

    fn plain() -> Self {
        let place = Self::original();
        place.models(&[]);
        for (name, color) in [
            ("wall", WALL),
            ("floor", FLOOR),
            ("brick", BRICK),
            ("embedded", BRICK),
            ("moss", MOSS),
            ("ground", GROUND),
        ] {
            place.paint(name, |_, _| opaque(color));
            place.material(
                name,
                &format!("UnlitGeneric {{ $basetexture test/{name} }}"),
            );
        }
        // Holes and bars of 8 units.
        let [r, g, b] = GRATE;
        place.paint("grate", |x, _| [r, g, b, if x < 0.5 { 0 } else { 255 }]);
        let [r, g, b] = GLASS;
        place.paint("glass", |_, _| [r, g, b, GLASS_ALPHA]);
        // It glows everywhere, which leaves no room for shading.
        let text = "WorldVertexTransition { $basetexture test/ground $basetexture2 test/moss \
                    $selfillum 1 }";
        place.material("ground", text);
        let text = "UnlitGeneric { $basetexture test/grate $alphatest 1 $nocull 1 }";
        place.material("grate", text);
        let text = "UnlitGeneric { $basetexture test/glass $translucent 1 }";
        place.material("glass", text);
        place
    }

    fn map(&self, map: &MapFile) {
        let name = format!("{GAME}/maps/{MAP}.bsp");
        write_file(&self.dir.path().join(name), map.encode());
    }

    /// The test map with these models instead of its own.
    fn models(&self, props: &[Prop]) {
        let mut map = map();
        map.embedded.clear();
        map.static_props = static_props(props);
        self.map(&map);
    }

    /// The test map with another text of its entities.
    fn entities(&self, from: &str, to: &str) {
        let mut map = map();
        map.embedded.clear();
        let text = String::from_utf8(map.lumps[ENTITIES].clone()).unwrap();
        assert!(text.contains(from));
        map.lumps[ENTITIES] = text.replace(from, to).into_bytes();
        self.map(&map);
    }

    /// The test map with these stickers instead of its own, and without models.
    fn stickers(&self, list: &[Sticker]) {
        let mut map = map();
        map.embedded.clear();
        map.static_props = static_props(&[]);
        map.lumps[OVERLAYS] = stickers(list);
        self.map(&map);
    }

    /// Puts these materials into the light of the map.
    fn light_up(&self, names: &[&str]) {
        for name in names {
            let text = format!("LightmappedGeneric {{ $basetexture test/{name} }}");
            self.material(name, &text);
        }
    }

    fn material(&self, name: &str, text: &str) {
        let name = format!("{GAME}/Materials/lantern/{name}.vmt");
        write_file(&self.dir.path().join(name), text);
    }

    /// The material of the crate and of the puppet.
    fn material_of_models(&self, text: &str) {
        let name = format!("{GAME}/Materials/models/lantern/crate.vmt");
        write_file(&self.dir.path().join(name), text);
    }

    fn texture(&self, name: &str, texture: &TextureFile) {
        let name = format!("{GAME}/Materials/test/{name}.vtf");
        write_file(&self.dir.path().join(name), texture.encode());
    }

    fn paint(&self, name: &str, color: impl Fn(f64, f64) -> [u8; 4]) {
        self.texture(name, &TextureFile::paint(64, Encoding::Bgra8888, color));
    }

    fn draw(&self, views: &[View]) -> Vec<Picture> {
        self.draw_at(&views.iter().map(|view| (0.0, *view)).collect::<Vec<_>>())
    }

    /// Each view so many seconds after the start of the map.
    fn draw_at(&self, views: &[(f64, View)]) -> Vec<Picture> {
        self.draw_states(views, &[State::Start])
    }

    /// All views for each of these states, one after the other.
    fn draw_states(&self, views: &[(f64, View)], states: &[State]) -> Vec<Picture> {
        let mut game = Game::open(self.dir.path(), GAME).unwrap();
        let map = game.open_map(OsStr::new(MAP)).unwrap();
        let models = Models::load(&game, &map);
        let materials = Materials::load(&game, &map, &models);
        let geometry = Geometry::new(&map, &models, &materials);
        let _turn = Turn::take();
        let gpu = Rc::new(Gpu::open(self.options, None).unwrap());
        let mut renderer = PictureRenderer::new(&gpu, &geometry, &materials, self.size).unwrap();
        assert_eq!(renderer.warnings(), [""; 0]);
        renderer.set_rays(self.rays).unwrap();
        if self.direct {
            let direct = Direct::new(&map, &geometry.light);
            assert!(!direct.luxels.is_empty());
            let size = geometry.light.size;
            renderer.set_direct(Some((&direct, size))).unwrap();
        }
        let map = Rc::new(map);
        let logic = Logic::new(map.clone(), Solids::new(&map, &models), true);
        let mut figures = Figures::new(&map, models, &geometry);
        figures.set_rays(self.rays >= RayLevel::Shadows);
        let mut pictures = Vec::new();
        for state in states {
            if let State::Lamps(is_on, pattern) = state {
                figures.switch([(1, (*is_on, *pattern))]);
            }
            pictures.extend(views.iter().map(|(seconds, view)| {
                // Rays show also what is behind the eyes. `sees` knows whether there are any, but only for the
                // whole program, where another test may have switched them off just now.
                let has_rays = self.rays != RayLevel::Off;
                let is_near = |center, radius| has_rays || sees(view, self.size, center, radius);
                let showings = logic.showings(1.0);
                let mut film = figures.film(
                    showings,
                    logic.fog(),
                    (view.position, pixel(self.size)),
                    is_near,
                    films,
                );
                if let State::Second(_, view, hides) = state {
                    let lens = Lens {
                        id: 0,
                        view: *view,
                        field: 75.0,
                        fog: Fog::default(),
                        hides: Some(*hides),
                    };
                    let (lens, shape) = second(lens, self.size);
                    film = Some(figures.look_through(&lens, shape, logic.fog(), films));
                }
                let is_seen = |center, radius| {
                    is_near(center, radius) || film.is_some_and(|film| films(&film, center, radius))
                };
                let mut frame = figures.frame(logic.placed(1.0), *seconds, is_seen);
                frame.film = film.filter(|_| !matches!(state, State::NoFilm));
                if let State::Looks(angles) = state {
                    let [left, down] = angles.map(|angle| angle.to_radians().sin_cos());
                    let poses = frame.figures.iter_mut().filter_map(|f| f.pose.as_mut());
                    for eyes in poses.filter_map(|pose| pose.last_mut()) {
                        eyes[0] = [left.0, left.1, down.0, down.1];
                    }
                }
                if let State::Faces(all) = state {
                    let people = frame.figures.iter_mut().filter(|f| f.pose.is_some());
                    for (figure, up) in people.zip(all) {
                        let (_, place) = &geometry.props.faces[&figure.look];
                        let mut vertices = geometry.props.moving_vertices[place.clone()].to_vec();
                        let first = place.start;
                        figure.face = up.map(|up| {
                            vertices.iter_mut().for_each(|v| v.position[2] += up);
                            Grimace { first, vertices }
                        });
                    }
                }
                if let State::Mouths(all) = state {
                    let people = frame.figures.iter_mut().filter(|f| f.pose.is_some());
                    people
                        .zip(all)
                        .for_each(|(figure, mouth)| figure.mouth = *mouth);
                }
                if let State::Blend(blend) | State::Second(blend, ..) = state {
                    frame.blend = Some(*blend);
                }
                if let State::Moving(shines) = state {
                    figures.add_shines(&mut frame, shines.iter().copied());
                }
                if let State::Beam(beam) = state {
                    frame.beam = Some(*beam);
                }
                if let State::Shines(glare) = state {
                    frame.glare = Some(*glare);
                    frame.shining = vec![*glare];
                }
                let hides = |eyes, lamp, near| logic.hides(eyes, lamp, near);
                let own = (view, pixel(self.size));
                figures.for_each_view(&mut frame, own, |figures, frame, view, pixel| {
                    figures.add_air(frame, logic.fog(), view, pixel, *seconds, hides);
                });
                if let State::Moved(moved) = state {
                    frame.brushes.clear();
                    for (entity, way) in *moved {
                        let brushes = frame.brushes.entry(*entity).or_default();
                        brushes.push((*way, Paint::PLAIN));
                    }
                }
                Picture {
                    size: self.size,
                    pixels: renderer.draw(view, frame).unwrap(),
                }
            }));
        }
        drop((renderer, gpu));
        // What was not freed is reported when the card is closed.
        assert_eq!(validation_errors(), 0, "see the messages above");
        pictures
    }

    /// The colors in the middle of pictures made from one point towards another.
    fn see(&self, points: &[([f32; 3], [f32; 3])]) -> Vec<Color> {
        let views: Vec<_> = points.iter().map(|(from, to)| look(*from, *to)).collect();
        let pictures = self.draw(&views);
        let middle = |picture: &Picture| picture.at(0.0, 0.0);
        pictures.iter().map(middle).collect()
    }
}

struct Picture {
    size: [u32; 2],
    pixels: Vec<u8>,
}

impl Picture {
    /// Distance from the middle to the right and down, as a share of the height of the picture.
    fn at(&self, right: f32, down: f32) -> Color {
        let [width, height] = self.size.map(|side| side as f32);
        let x = (width / 2.0 + right * height) as usize;
        let y = (height / 2.0 + down * height) as usize;
        self.colors()[y * self.size[0] as usize + x]
    }

    fn colors(&self) -> &[Color] {
        self.pixels.as_chunks::<3>().0
    }
}

/// Adds to the text of a map, behind the world, which has to be first.
fn add_entities(map: &mut MapFile, text: &str) {
    let entities = &mut map.lumps[ENTITIES];
    let end = entities.len() - 1;
    entities.splice(end..end, text.bytes());
}

fn opaque([r, g, b]: Color) -> [u8; 4] {
    [r, g, b, 255]
}

fn look(from: [f32; 3], to: [f32; 3]) -> View {
    let position = Vec3::from(from);
    let direction = (Vec3::from(to) - position).normalize();
    let yaw = direction.y.atan2(direction.x).to_degrees();
    View {
        position,
        angles: [-direction.z.asin().to_degrees(), yaw, 0.0],
    }
}

/// Mixes colors as the screen shows them, the way things that can be seen through do.
fn mix(from: Color, to: Color, share: f32) -> Color {
    let part = |n: usize| f32::from(from[n]) * (1.0 - share) + f32::from(to[n]) * share;
    [0, 1, 2].map(|channel| part(channel).round() as u8)
}

/// Mixes colors the way light does, for textures that lie on each other.
fn mix_light(from: Color, to: Color, share: f32) -> Color {
    let light = |value: u8| f32::from(value).powf(2.2);
    let sum = |n: usize| light(from[n]) * (1.0 - share) + light(to[n]) * share;
    [0, 1, 2].map(|channel| sum(channel).powf(1.0 / 2.2).round() as u8)
}

/// A color in this light, where 1 leaves it as it is. `docs/formats/bsp-v20.md`, 11.1.
fn in_light(color: Color, light: [f32; 3]) -> Color {
    let part = |n: usize| (f32::from(color[n]) * light[n].powf(1.0 / 2.2)).min(255.0);
    [0, 1, 2].map(|channel| part(channel).round() as u8)
}

/// A color in the light that the test map has at this point.
fn lit(color: Color, point: [f64; 3], normal: [f64; 3]) -> Color {
    in_light(color, light_of_map(point, normal))
}

fn is_near(a: &[u8], b: &[u8]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= TOLERANCE)
}

#[track_caller]
fn assert_colors(seen: &[Color], expected: &[Color]) {
    assert_eq!(seen.len(), expected.len());
    let is_right = seen.iter().zip(expected).all(|(a, b)| is_near(a, b));
    assert!(is_right, "\n    seen {seen:?}\nexpected {expected:?}");
}

#[test]
fn surfaces_are_in_their_places_and_tools_are_not_seen() {
    let seen = Place::plain().see(&[
        ([300.0, 150.0, 100.0], [300.0, 150.0, 0.0]),
        ([100.0, 50.0, 100.0], [0.0, 50.0, 100.0]),
        // The door, an entity.
        ([100.0, 150.0, 50.0], [10.0, 150.0, 50.0]),
        // The slope.
        ([256.0, 48.0, 100.0], [256.0, 48.0, 24.0]),
        // Through the trigger and through the barrier for players.
        ([440.0, 150.0, 48.0], [440.0, 240.0, 48.0]),
        ([324.0, 150.0, 60.0], [324.0, 200.0, 60.0]),
        // Walls have no back side: from outside one can look into the room.
        ([-100.0, 50.0, 100.0], [0.0, 50.0, 100.0]),
        // The window to the sky and a wall next to it.
        ([660.0, 64.0, 50.0], [660.0, 64.0, 128.0]),
        ([660.0, 64.0, 50.0], [728.0, 64.0, 50.0]),
    ]);
    let expected = [FLOOR, WALL, BRICK, BRICK, WALL, WALL, WALL, SKY_UP, BRICK];
    assert_colors(&seen, &expected);
}

/// Scenario "Дверь перед игроком" as it is seen.
#[test]
fn entities_are_drawn_where_they_are_now() {
    // The door in front of the wall at x = 0, and the one of the closet.
    const DOOR: usize = 2;
    const CLOSET: usize = 4;
    let place = Place::plain();
    // The door is seen from its side, so that nothing else has the color of bricks.
    let towards = |y: f32| look([100.0, y, 60.0], [0.0, y, 60.0]);
    let views = [towards(150.0), towards(230.0)].map(|view| (0.0, view));
    let by = |y: f32| Mat4::from_translation(Vec3::new(0.0, y, 0.0));
    // A quarter turn around its middle puts its small side in front.
    let middle = Vec3::new(6.0, 152.0, 0.0);
    let turn = Mat4::from_translation(middle)
        * Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2)
        * Mat4::from_translation(-middle);
    let states = [
        State::Start,
        State::Moved(&[(DOOR, Mat4::IDENTITY), (CLOSET, Mat4::IDENTITY)]),
        State::Moved(&[(DOOR, by(80.0))]),
        // Not there, and there twice.
        State::Moved(&[(CLOSET, by(80.0))]),
        State::Moved(&[(DOOR, by(0.0)), (DOOR, by(80.0))]),
        State::Moved(&[(DOOR, turn)]),
    ];
    let pictures = place.draw_states(&views, &states);
    let middles: Vec<_> = pictures
        .iter()
        .map(|picture| picture.at(0.0, 0.0))
        .collect();
    let expected = [
        [BRICK, WALL],
        [BRICK, WALL],
        [WALL, BRICK],
        [WALL, WALL],
        [BRICK, BRICK],
        [BRICK, WALL],
    ];
    assert_colors(&middles, expected.as_flattened());
    // 8 units wide from the front instead of 64.
    let bricks = |picture: &Picture| {
        picture
            .colors()
            .iter()
            .filter(|c| is_near(&c[..], &BRICK))
            .count()
    };
    let [before, after] = [0, 10].map(|number| bricks(&pictures[number]));
    assert!(after > 0 && after * 4 < before, "{after} of {before}");
}

#[test]
fn a_grate_has_holes_and_glass_lets_light_through() {
    let seen = Place::plain().see(&[
        // A bar, and a hole with glass and a wall behind it.
        ([150.0, 204.0, 60.0], [200.0, 204.0, 60.0]),
        ([150.0, 212.0, 60.0], [200.0, 212.0, 60.0]),
        // The other side of the bar.
        ([230.0, 204.0, 60.0], [204.0, 204.0, 60.0]),
        ([230.0, 250.0, 60.0], [260.0, 250.0, 60.0]),
    ]);
    let through_glass = mix(WALL, GLASS, f32::from(GLASS_ALPHA) / 255.0);
    // From y = 200 on the texture starts in its middle: u = y / 16.
    assert_colors(&seen, &[GRATE, through_glass, GRATE, through_glass]);
}

#[test]
fn compressed_textures_have_their_own_transparency() {
    let place = Place::plain();
    let [r, g, b] = GLASS;
    for encoding in [Encoding::Dxt3, Encoding::Dxt5] {
        let texture = TextureFile::paint(64, encoding, |_, _| [r, g, b, GLASS_ALPHA]);
        place.texture("glass", &texture);
        let seen = place.see(&[([230.0, 250.0, 60.0], [260.0, 250.0, 60.0])]);
        assert_colors(&seen, &[mix(WALL, GLASS, f32::from(GLASS_ALPHA) / 255.0)]);
    }
}

#[test]
fn the_threshold_of_a_cutout_comes_from_the_material() {
    let place = Place::plain();
    let [r, g, b] = GRATE;
    place.paint("grate", |_, _| [r, g, b, 100]);
    let mut seen = Vec::new();
    for threshold in ["", "$alphatestreference .3"] {
        let text = format!("UnlitGeneric {{ $basetexture test/grate $alphatest 1 {threshold} }}");
        place.material("grate", &text);
        // Only the grate lies between the camera and the wall.
        seen.extend(place.see(&[([230.0, 204.0, 60.0], [204.0, 204.0, 60.0])]));
    }
    assert_colors(&seen, &[WALL, GRATE]);
}

#[test]
fn transparent_surfaces_cover_each_other_from_both_sides() {
    let place = Place::plain();
    let paint: Color = [230, 60, 200];
    let [r, g, b] = paint;
    place.paint("grate", |_, _| [r, g, b, 128]);
    let text = "UnlitGeneric { $basetexture test/grate $translucent 1 $alpha .5 }";
    place.material("grate", text);
    let seen = place.see(&[
        ([150.0, 250.0, 60.0], [200.0, 250.0, 60.0]),
        ([320.0, 250.0, 60.0], [264.0, 250.0, 60.0]),
    ]);
    let glass = |behind| mix(behind, GLASS, f32::from(GLASS_ALPHA) / 255.0);
    let grate = |behind| mix(behind, paint, 128.0 / 255.0 * 0.5);
    assert_colors(&seen, &[grate(glass(WALL)), glass(grate(WALL))]);
}

#[test]
fn light_can_be_added_to_what_is_behind() {
    let place = Place::plain();
    let text = "UnlitGeneric { $basetexture test/glass $additive 1 $alpha .25 }";
    place.material("glass", text);
    let seen = place.see(&[([230.0, 250.0, 60.0], [260.0, 250.0, 60.0])]);
    let sum = |n: usize| f32::from(WALL[n]) + 0.25 * f32::from(GLASS[n]);
    assert_colors(&seen, &[[0, 1, 2].map(|n| sum(n).min(255.0) as u8)]);
}

#[test]
fn water_is_seen_and_does_not_hide_the_floor_below() {
    let seen = Place::plain().see(&[([416.0, 96.0, 60.0], [416.0, 96.0, -8.0])]);
    assert_colors(&seen, &[mix(FLOOR, [20, 60, 70], 0.8)]);
}

#[test]
fn the_ground_blends_two_textures() {
    // The middle of the hill, half way down and almost the corner.
    let seen = Place::plain().see(&[
        ([96.0, 288.0, 80.0], [96.0, 288.0, 16.0]),
        ([64.0, 288.0, 80.0], [64.0, 288.0, 8.0]),
        ([33.0, 225.0, 20.0], [33.0, 225.0, 0.0]),
    ]);
    assert_colors(&seen, &[MOSS, mix_light(GROUND, MOSS, 0.5), GROUND]);
}

#[test]
fn colors_of_materials_are_factors_of_light() {
    let place = Place::plain();
    let text = "UnlitGeneric { $basetexture test/floor $color \"[.25 .5 1]\" }";
    place.material("floor", text);
    place.material("wall", "UnlitGeneric { $color \"[1 1 1]\" }");
    let seen = place.see(&[
        ([300.0, 150.0, 100.0], [300.0, 150.0, 0.0]),
        ([100.0, 50.0, 100.0], [0.0, 50.0, 100.0]),
    ]);
    assert_colors(&seen, &[in_light(FLOOR, [0.25, 0.5, 1.0]), [255; 3]]);
}

/// `docs/formats/materials.md`, 10.1.
#[test]
fn a_detail_texture_changes_the_light_of_a_surface() {
    let place = Place::plain();
    let stripes: [Color; 2] = [[200, 128, 60], [90, 0, 255]];
    place.paint("stripes", |u, _| opaque(stripes[usize::from(u >= 0.5)]));
    let detail = "$basetexture test/floor $detail test/stripes";
    let see = |text: &str, stripe: f32| {
        place.material("floor", text);
        // In the middle of the first stripes. The texture of the floor is 16 units wide.
        place.see(&[0.5, 1.5, 2.5].map(|n| {
            let x = 288.0 + n * stripe;
            ([x, 150.0, 6.0], [x, 150.0, 0.0])
        }))
    };
    let changed = |strength: f32| {
        [0, 1, 0].map(|n: usize| {
            let factor = |byte| 1.0 + strength * (2.0 * f32::from(byte) / 255.0 - 1.0);
            in_light(FLOOR, stripes[n].map(|byte| factor(byte).max(0.0)))
        })
    };
    // Four times in the texture of the floor and with all its strength if nothing else is said.
    let seen = see(&format!("UnlitGeneric {{ {detail} }}"), 2.0);
    assert_colors(&seen, &changed(1.0));
    // More than all of it, which leaves no green in the second stripe.
    let more = "$detailscale 2 $detailblendfactor 1.2";
    let seen = see(&format!("UnlitGeneric {{ {detail} {more} }}"), 4.0);
    assert_colors(&seen, &changed(1.2));
}

#[test]
fn shapes_can_be_told_apart_without_the_light_of_the_map() {
    let place = Place::plain();
    let mut dark = map();
    dark.embedded.clear();
    dark.lumps[LIGHTING].clear();
    place.map(&dark);
    for name in ["wall", "floor"] {
        place.material(name, "LightmappedGeneric { $basetexture test/moss }");
    }
    let seen = place.see(&[
        ([300.0, 150.0, 100.0], [300.0, 150.0, 0.0]),
        ([300.0, 150.0, 100.0], [300.0, 150.0, 256.0]),
        ([300.0, 100.0, 150.0], [0.0, 100.0, 150.0]),
        ([300.0, 100.0, 150.0], [512.0, 100.0, 150.0]),
        ([300.0, 100.0, 150.0], [300.0, 0.0, 150.0]),
        ([300.0, 100.0, 150.0], [300.0, 384.0, 150.0]),
    ]);
    for (number, a) in seen.iter().enumerate() {
        assert!((0..3).all(|channel| a[channel] < MOSS[channel]), "{seen:?}");
        let others = &seen[number + 1..];
        assert!(others.iter().all(|b| a[1].abs_diff(b[1]) > 3), "{seen:?}");
    }
    assert_eq!(seen.iter().max(), Some(&seen[0]), "the floor: {seen:?}");
}

#[test]
fn a_missing_texture_is_noticeable() {
    let place = Place::plain();
    place.material("wall", "UnlitGeneric { $basetexture test/absent }");
    let picture = &place.draw(&[look([20.0, 50.0, 100.0], [0.0, 50.0, 100.0])])[0];
    let count = |color: Color| {
        let is_it = |pixel: &&Color| is_near(*pixel, &color);
        picture.colors().iter().filter(is_it).count() as f32 / picture.colors().len() as f32
    };
    let shares = [count([255, 0, 255]), count([0; 3])];
    assert!(shares.iter().all(|share| *share > 0.2), "{shares:?}");
}

#[test]
fn smaller_levels_are_used_far_away() {
    let place = Place::plain();
    let [near, middle, far] = [[250, 10, 10], [10, 250, 10], [10, 10, 250]];
    let mut texture = TextureFile::paint(64, Encoding::Bgra8888, |_, _| [0; 4]);
    texture.image.clear();
    // From the smallest level to the largest, as in the file.
    for level in (0..7).rev() {
        let [r, g, b]: Color = [near, middle, far][usize::min(level, 2)];
        let side = 64_usize >> level;
        texture.image.extend([b, g, r, 255].repeat(side * side));
    }
    place.texture("floor", &texture);
    // A pixel covers 0.024 units for each unit of distance, and a texel has 0.25 units.
    let seen = place.see(&[
        ([300.0, 150.0, 6.0], [300.0, 150.0, 0.0]),
        ([300.0, 150.0, 20.8], [300.0, 150.0, 0.0]),
        ([300.0, 150.0, 200.0], [300.0, 150.0, 0.0]),
    ]);
    let is_mostly = |color: Color, channel| color[channel] > 200;
    assert!(is_mostly(seen[0], 0) && is_mostly(seen[1], 1), "{seen:?}");
    assert_colors(&seen[2..], &[far]);
}

#[test]
fn proportions_hold_in_every_shape_of_picture() {
    for size in [[200, 100], [100, 200], [120, 120]] {
        let mut place = Place::plain();
        place.size = size;
        // The door: 64 units wide, 112 high. 60 degrees between the upper and the lower edge.
        let distance = 180.0;
        let door = [10.0, 152.0, 56.0];
        let view = look([door[0] + distance, door[1], door[2]], door);
        let picture = &place.draw(&[view])[0];
        let share = |units: f32| units / distance / (2.0 * 30_f32.to_radians().tan());
        let (right, down) = (share(32.0), share(56.0));
        for side in [-1.0, 1.0] {
            let seen = [
                picture.at(side * right * 0.85, 0.0),
                picture.at(side * right * 1.15, 0.0),
                picture.at(0.0, side * down * 0.92),
            ];
            assert_colors(&seen, &[BRICK, WALL, BRICK]);
        }
        let seen = [picture.at(0.0, -down * 1.08), picture.at(0.0, down * 1.08)];
        assert_colors(&seen, &[WALL, FLOOR]);
    }
}

#[test]
fn unpacked_textures_look_like_compressed_ones() {
    let mut place = Place::original();
    place.size = [160, 120];
    // Behind the grate. The usual filter for slanted surfaces is off in the baseline too, which
    // shows on patterns further away.
    place.material("glass", "UnlitGeneric { $color \"[.1 .6 .8]\" }");
    // Straight at surfaces with DXT1, DXT1 and DXT3 together, holes in DXT1, and DXT5.
    let views = [
        look([300.0, 150.0, 20.0], [300.0, 150.0, 0.0]),
        look([96.0, 288.0, 60.0], [96.0, 288.0, 16.0]),
        look([190.0, 250.0, 60.0], [200.0, 250.0, 60.0]),
        look([720.0, 64.0, 50.0], [728.0, 64.0, 50.0]),
        // DXT1 and DXT5 with normals, and a sticker with DXT5.
        look([112.0, 48.0, 42.0], [112.0, 48.0, 32.0]),
        look([400.0, 18.0, 128.0], [400.0, 0.0, 128.0]),
    ];
    let usual = place.draw(&views);
    place.options.baseline = true;
    let baseline = place.draw(&views);

    let uses_compressed = |options| Gpu::open(options, None).unwrap().uses_compressed_textures;
    assert!(uses_compressed(CHECKED), "otherwise this compares nothing");
    assert!(!uses_compressed(place.options));
    for (number, (a, b)) in usual.iter().zip(&baseline).enumerate() {
        let (a, b) = (a.colors(), b.colors());
        let different = a.iter().zip(b).filter(|(a, b)| !is_near(*a, *b)).count();
        assert!(different * 200 < a.len(), "view {number}: {different}");
        // A picture of one color would prove nothing.
        assert!(a.iter().any(|pixel| !is_near(pixel, &a[0])), "{number}");
    }
}

/// Its shadow has the holes of its texture, and glass has none. The game has no picture for the beam, so it is
/// a round spot. The weakest cards show no shadows at all.
#[test]
fn a_beam_goes_through_the_holes_of_a_grate() {
    let mut place = Place::plain();
    place.light_up(&["wall"]);
    // The grate is at x = 200, a pane at 260 and the wall at 512. The eyes are behind both.
    let from = |x: f32| View {
        position: Vec3::new(x, 250.0, 60.0),
        angles: [0.0; 3],
    };
    let beam = Beam {
        from: from(150.0),
        field: 40.0,
        reach: 1000.0,
        ends: 10.0,
        color: [1.0; 3],
        full: 1000.0,
        grazes: 1.0,
    };
    let color = [0.0; 3];
    let states = [State::Beam(Beam { color, ..beam }), State::Beam(beam)];
    for baseline in [false, true] {
        place.options.baseline = baseline;
        let [dark, lit] = &place.draw_states(&[(0.0, from(280.0))], &states)[..] else {
            panic!("one picture for each");
        };
        // The beam is 263 units wide on the wall, and its brightest part half of that.
        let is_lit = (-20..=20).map(|n| {
            let right = n as f32 / 100.0;
            let [dark, lit] = [dark, lit].map(|picture| picture.at(right, 0.0));
            lit.iter().zip(dark).any(|(a, b)| a.abs_diff(b) > TOLERANCE)
        });
        let is_lit: Vec<_> = is_lit.collect();
        let edges = is_lit.windows(2).filter(|pair| pair[0] != pair[1]).count();
        // Bars and holes of 8 units are 58 wide there, and 107 units are seen.
        if baseline {
            assert!(is_lit.iter().all(|own| *own), "{is_lit:?}");
        } else {
            assert!((1..=3).contains(&edges), "{is_lit:?}");
        }
    }
}

#[test]
fn two_runs_draw_the_same() {
    let place = Place::original();
    let views = [look([30.0, 30.0, 200.0], [300.0, 250.0, 0.0])];
    let [a, b] = [place.draw(&views), place.draw(&views)];
    assert!(is_near(&a[0].pixels, &b[0].pixels));
}

#[test]
fn a_map_without_anything_to_draw_is_no_problem() {
    let place = Place::plain();
    let mut map = map();
    // The flags of each TEXINFO: SURF_NODRAW.
    for info in map.lumps[TEXINFO].chunks_mut(72) {
        info[64..68].copy_from_slice(&0x80_u32.to_le_bytes());
    }
    let down = ([300.0, 150.0, 100.0], [300.0, 150.0, 0.0]);
    place.map(&map);
    assert_colors(&place.see(&[down]), &[SKY_DN]);
    // Not even a sky.
    map.lumps[ENTITIES].clear();
    map.lumps[ENTITIES].extend(b"{\n\"classname\" \"worldspawn\"\n}\n");
    place.map(&map);
    assert_colors(&place.see(&[down]), &[[0; 3]]);
}

#[test]
fn the_light_of_the_map_falls_on_its_surfaces() {
    let place = Place::plain();
    // The brick has light for three directions, of which only the undirected one is shown.
    place.light_up(&["wall", "floor", "brick", "embedded"]);
    let text = "WorldVertexTransition { $basetexture test/ground $basetexture2 test/moss }";
    place.material("ground", text);
    let [x, y, up] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let against_x = [-1.0, 0.0, 0.0];
    let mut points = Vec::new();
    let mut expected = Vec::new();
    // Places of samples: there is nothing between them that smoothing could change.
    for (color, point, normal) in [
        (FLOOR, [336.0, 208.0, 0.0], up),
        (FLOOR, [176.0, 176.0, 0.0], up),
        (FLOOR, [496.0, 368.0, 0.0], up),
        (WALL, [0.0, 48.0, 96.0], x),
        (WALL, [0.0, 336.0, 208.0], x),
        (WALL, [400.0, 0.0, 160.0], y),
        (BRICK, [112.0, 48.0, 32.0], up),
        // The lamp is behind it, in the same room.
        (BRICK, [128.0, 48.0, 40.0], against_x),
        // Half way down the hill, which has the light of the flat ground.
        (mix_light(GROUND, MOSS, 0.5), [64.0, 288.0, 0.0], up),
        // In the sun of the second room.
        (BRICK, [664.0, 64.0, 0.0], up),
    ] {
        let near = [0, 1, 2].map(|axis| (point[axis] + 30.0 * normal[axis]) as f32);
        points.push((near, point.map(|value| value as f32)));
        expected.push(lit(color, point, normal));
    }
    let seen = place.see(&points);
    assert_colors(&seen, &expected);
    let brightness = |number: usize| seen[number].iter().map(|c| u32::from(*c)).sum::<u32>();
    assert!(2 * brightness(6) > 3 * brightness(7), "light and shadow");
}

#[test]
fn neighbouring_faces_have_no_seam_in_their_light() {
    let mut place = Place::plain();
    place.size = [160, 120];
    place.light_up(&["floor"]);
    // The displacement looks like the floor around it.
    let text = "WorldVertexTransition { $basetexture test/floor $basetexture2 test/floor }";
    place.material("ground", text);
    // Straight down at places where two and three pieces of the floor meet, and at the edges and
    // corners of the hill, which is flat there.
    let views = [
        look([160.0, 160.0, 60.0], [160.0, 160.0, 0.0]),
        look([352.0, 208.0, 60.0], [352.0, 208.0, 0.0]),
        look([160.0, 288.0, 60.0], [160.0, 288.0, 0.0]),
        look([160.0, 224.0, 60.0], [160.0, 224.0, 0.0]),
        look([96.0, 352.0, 30.0], [96.0, 352.0, 0.0]),
    ];
    for (number, picture) in place.draw(&views).iter().enumerate() {
        let colors = picture.colors();
        let width = place.size[0] as usize;
        let step = |a: usize, b: usize| {
            let channels = colors[a].iter().zip(&colors[b]);
            channels.map(|(a, b)| a.abs_diff(*b)).max().unwrap()
        };
        let across = (0..colors.len() - 1).filter(|at| at % width != width - 1);
        let across = across.map(|at| step(at, at + 1)).max().unwrap();
        let down = (0..colors.len() - width).map(|at| step(at, at + width));
        let down = down.max().unwrap();
        assert!(across.max(down) <= 2, "view {number}: {across} {down}");
        // It does change over the whole picture, so the light is there.
        let corners = [0, width - 1, colors.len() - width, colors.len() - 1];
        let change = corners.map(|corner| step(corners[0], corner));
        assert!(
            change.into_iter().max() > Some(2),
            "view {number}: {change:?}"
        );
    }
}

/// Far from everything: only the flat sky is left, except below.
const HIGH: [f32; 3] = [300.0, 200.0, 50000.0];
const LOW: [f32; 3] = [300.0, 200.0, -50000.0];

/// Nothing is solid, or it would be black out there.
fn map_in_the_air() -> MapFile {
    let mut map = map();
    for leaf in map.lumps[LEAVES].chunks_mut(32) {
        leaf[..4].fill(0);
    }
    map
}

#[test]
fn the_flat_sky_lies_around_the_eyes_as_its_table_says() {
    let mut place = Place::plain();
    place.map(&map_in_the_air());
    // Half a pixel must not lead to the next side.
    place.size = [320, 240];
    // Another color in each quarter of each side: green to the right, blue at the bottom.
    let sides = ["rt", "lf", "bk", "ft", "up", "dn"];
    for (number, side) in sides.into_iter().enumerate() {
        let red = 40 * number as u8 + 20;
        let part = |value: f64| if value < 0.5 { 40 } else { 220 };
        let color = |x, y| [red, part(x), part(y), 255];
        let texture = TextureFile::paint(16, Encoding::Bgra8888, color);
        let name = format!("{GAME}/Materials/skybox/lantern_sky{side}.vtf");
        write_file(&place.dir.path().join(name), texture.encode());
    }
    let mut points = Vec::new();
    let mut expected = Vec::new();
    // For each side the direction of its middle, of its right edge and of its upper edge.
    let [x, y, z] = [Vec3::X, Vec3::Y, Vec3::Z];
    for (number, (middle, right, top)) in [
        (x, -y, z),
        (-x, y, z),
        (y, x, z),
        (-y, -x, z),
        (z, -y, -x),
        (-z, -y, x),
    ]
    .into_iter()
    .enumerate()
    {
        for (to_right, to_top) in [(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
            // Near the corners, to notice gaps, a wrong size and pictures that repeat.
            let direction = middle + 0.97 * (right * to_right + top * to_top);
            let eyes = Vec3::from(if middle == -z { LOW } else { HIGH });
            points.push((eyes.to_array(), (eyes + direction * 1000.0).to_array()));
            let part = |is_far| if is_far { 220 } else { 40 };
            let red = 40 * number as u8 + 20;
            expected.push([red, part(to_right > 0.0), part(to_top < 0.0)]);
        }
    }
    assert_colors(&place.see(&points), &expected);
}

/// A side that is twice as wide as high has a material that says `scale 1 2`. In the game some square
/// ones have it too, for their other picture, and fill the whole side all the same.
#[test]
fn only_a_wide_side_of_the_sky_is_kept_to_its_upper_half() {
    let place = Place::plain();
    place.map(&map_in_the_air());
    let (upper, lower) = ([200, 40, 90], [30, 160, 70]);
    let file = |ending: &str| {
        let name = format!("{GAME}/Materials/skybox/lantern_skyrt.{ending}");
        place.dir.path().join(name)
    };
    let text = "UnlitGeneric { $basetexture skybox/lantern_skyrt \
                $basetexturetransform \"center 0 0 scale 1 2 rotate 0 translate 0 0\" }";
    write_file(&file("vmt"), text);
    let toward = |z: f32| {
        let eyes = Vec3::from(HIGH);
        let to = eyes + Vec3::new(1000.0, 0.0, z);
        (HIGH, to.to_array())
    };
    // The horizon is in the middle of the side. Below it the last row of a wide one goes on.
    for (height, expected) in [(8, [upper, lower, lower]), (16, [upper, upper, lower])] {
        let mut texture = TextureFile::paint(16, Encoding::Bgr888, |_, _| [0; 4]);
        (texture.height, texture.levels) = (height, 1);
        let half = 16 * usize::from(height) / 2;
        let rows = [upper, lower].map(|[r, g, b]: Color| [b, g, r].repeat(half));
        texture.image = rows.concat();
        write_file(&file("vtf"), texture.encode());
        let seen = place.see(&[toward(750.0), toward(250.0), toward(-50.0)]);
        assert_colors(&seen, &expected);
    }
}

/// The leaf of the eyes tells it, whatever they see.
#[test]
fn where_the_map_knows_of_no_sky_it_is_black() {
    let place = courtyard();
    let mut map = map();
    map.embedded.clear();
    // The area of a leaf is in the lower nine bits, its flags are above them.
    for leaf in map.lumps[LEAVES].chunks_mut(32) {
        leaf[7] &= 0x1;
    }
    place.map(&map);
    let to_wall = ([660.0, 64.0, 100.0], [728.0, 64.0, 68.0]);
    assert_colors(&place.see(&[THROUGH_WINDOW, to_wall]), &[[0; 3], MOSS]);
}

/// The second room, with walls that look unlike the tower outside.
fn courtyard() -> Place {
    let place = Place::plain();
    place.paint("embedded", |_, _| opaque(MOSS));
    place
}

/// Straight through the wall of the second room that is a window to the sky above 72.
const THROUGH_WINDOW: ([f32; 3], [f32; 3]) = ([660.0, 64.0, 100.0], [728.0, 64.0, 100.0]);
/// To the middle of the side of the tower that looks to the second room.
const TO_TOWER: ([f32; 3], [f32; 3]) = ([660.0, 64.0, 100.0], [1024.0, 208.0, 150.0]);

#[test]
fn distant_buildings_are_seen_through_the_sky_at_full_size() {
    // The tower reaches from (1024, 160, -64) to (1152, 256, 192).
    let mut points = vec![TO_TOWER];
    let mut expected = vec![BRICK];
    for eyes in [[660.0, 64.0, 100.0], [610.0, 40.0, 90.0]] {
        for (to, color) in [
            // Below and above the upper edge of its near side.
            ([1024.0, 208.0, 184.0], BRICK),
            ([1024.0, 208.0, 200.0], SKY_RT),
            // Its right edge is on the far side.
            ([1152.0, 168.0, 150.0], BRICK),
            ([1152.0, 152.0, 150.0], SKY_RT),
        ] {
            points.push((eyes, to));
            expected.push(color);
        }
    }
    points.extend([
        // The floor of the small room lies 64 below that of the map.
        ([660.0, 64.0, 120.0], [1100.0, 20.0, -64.0]),
        // The wall below the window, and the way over it.
        ([660.0, 64.0, 100.0], [728.0, 64.0, 68.0]),
        THROUGH_WINDOW,
        // Where the tower stands in the file there is nothing to be seen.
        ([780.0, 73.0, 10.0], [828.0, 73.0, 10.0]),
        // From behind the tower: the map covers it although the tower is nearer.
        ([1500.0, 200.0, 150.0], [0.0, 200.0, 150.0]),
    ]);
    expected.extend([FLOOR, MOSS, SKY_RT, SKY_RT, MOSS]);
    assert_colors(&courtyard().see(&points), &expected);
}

#[test]
fn windows_to_the_flat_sky_leave_out_the_buildings() {
    let place = courtyard();
    let mut map = map();
    map.embedded.clear();
    // SURF_SKY becomes SURF_SKY2D.
    for info in map.lumps[TEXINFO].chunks_mut(72) {
        if info[64] & 0x4 != 0 {
            info[64] = info[64] & !0x4 | 0x2;
        }
    }
    place.map(&map);
    let floor = ([660.0, 64.0, 120.0], [1100.0, 20.0, -64.0]);
    let seen = place.see(&[TO_TOWER, THROUGH_WINDOW, floor]);
    // The way to the floor ends at the lower side of the flat sky or the one to the right.
    assert_colors(&seen[..2], &[SKY_RT, SKY_RT]);
    assert!(!is_near(&seen[2], &FLOOR), "{seen:?}");
}

#[test]
fn a_window_to_the_sky_hides_only_what_is_behind_it() {
    let place = courtyard();
    let text = "\"model\" \"*1\"";
    // The door reaches from (2, 120, 0) to (10, 184, 112): first behind the window, then before it.
    for (origin, color) in [("900 -90 40", SKY_RT), ("690 -90 40", BRICK)] {
        place.entities(text, &format!("{text}\n\"origin\" \"{origin}\""));
        assert_colors(&place.see(&[THROUGH_WINDOW]), &[color]);
    }
}

/// The colors of the picture on the crate: upper left, upper right, lower left, lower right.
const QUARTERS: [Color; 4] = [[220, 170, 60], [170, 110, 60], [150, 90, 40], [120, 80, 50]];

/// The light that the test map has for models, from one of its sides.
fn ambient(side: usize) -> [f32; 3] {
    AMBIENT[side].map(|value| f32::from(value) / 256.0)
}

fn side_of(normal: Vec3) -> usize {
    let sides = [Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y, Vec3::Z, -Vec3::Z];
    let side = sides.iter().position(|side| side.dot(normal) > 0.99);
    side.expect("it looks along an axis")
}

#[test]
fn a_model_stands_in_its_place_with_its_pictures_the_right_way_round() {
    let place = Place::plain();
    let middle = Vec3::new(110.0, 160.0, 100.0);
    for [pitch, yaw, roll] in [[0.0_f32, 0.0, 0.0], [90.0, 90.0, 0.0], [0.0, -90.0, 90.0]] {
        let turn = Mat3::from_rotation_z(yaw.to_radians())
            * Mat3::from_rotation_y(pitch.to_radians())
            * Mat3::from_rotation_x(roll.to_radians());
        let origin = middle - turn * Vec3::Z * 16.0;
        place.models(&[Prop {
            angles: [pitch, yaw, roll].map(f64::from),
            ..Prop::new(CRATE, origin.to_array().map(f64::from))
        }]);
        // The middles of the quarters of each side, for eyes in front of it. Each direction also
        // has a light of its own.
        let mut points = Vec::new();
        let mut expected = Vec::new();
        for (normal, right, up) in [
            (Vec3::X, Vec3::Y, Vec3::Z),
            (-Vec3::X, -Vec3::Y, Vec3::Z),
            (Vec3::Y, -Vec3::X, Vec3::Z),
            (-Vec3::Y, Vec3::X, Vec3::Z),
            (Vec3::Z, -Vec3::Y, Vec3::X),
            (-Vec3::Z, Vec3::Y, Vec3::X),
        ] {
            let [normal, right, up] = [normal, right, up].map(|axis| turn * axis);
            for (quarter, color) in QUARTERS.into_iter().enumerate() {
                let [u, v] = [quarter % 2, quarter / 2].map(|n| n as f32 * 16.0 - 8.0);
                let to = middle + normal * 16.0 + right * u - up * v;
                // Not straight along z, where no direction is up.
                let from = to + normal * 40.0 + Vec3::new(0.5, 0.0, 0.0);
                points.push((from.to_array(), to.to_array()));
                expected.push(in_light(color, ambient(side_of(normal))));
            }
        }
        // Beside it there is nothing.
        for (x, y) in [
            (128.0, 160.0),
            (92.0, 160.0),
            (110.0, 178.0),
            (110.0, 142.0),
        ] {
            points.push(([x, y, 150.0], [x, y, 0.0]));
            expected.push(FLOOR);
        }
        assert_colors(&place.see(&points), &expected);
    }
}

#[test]
fn light_from_two_sides_is_mixed_on_a_slanted_surface() {
    let place = Place::plain();
    let mean = |a: usize, b: usize| {
        let (a, b) = (ambient(a), ambient(b));
        [0, 1, 2].map(|n| (a[n] + b[n]) / 2.0)
    };
    // The side that looked to +x now looks between +x and +y, then between -x and -y.
    for (yaw, light) in [(45.0_f32, mean(0, 2)), (225.0, mean(1, 3))] {
        place.models(&[Prop {
            angles: [0.0, yaw.into(), 0.0],
            ..Prop::new(CRATE, [110.0, 160.0, 60.0])
        }]);
        let turn = Mat3::from_rotation_z(yaw.to_radians());
        // The upper left quarter.
        let to = Vec3::new(110.0, 160.0, 60.0) + turn * Vec3::new(16.0, -8.0, 24.0);
        let from = to + turn * Vec3::X * 40.0;
        let seen = place.see(&[(from.to_array(), to.to_array())]);
        assert_colors(&seen, &[in_light(QUARTERS[0], light)]);
    }
}

const PANE: Color = [230, 60, 200];
const CLOTH: Color = [240, 200, 60];

/// A game whose gates are of brick, with a pane of another color than the glass of the map.
fn with_gates() -> Place {
    let place = Place::plain();
    let write = |name: &str, text: &str| {
        let name = format!("{GAME}/Materials/models/lantern/{name}.vmt");
        write_file(&place.dir.path().join(name), text);
    };
    write("iron", "VertexLitGeneric { $basetexture test/brick }");
    let [r, g, b] = PANE;
    place.paint("pane", |_, _| [r, g, b, 128]);
    let text = "VertexLitGeneric { $basetexture test/pane $translucent 1 }";
    write("pane", text);
    place
}

#[test]
fn skins_and_every_part_of_a_model_are_shown_in_both_modes() {
    let mut place = with_gates();
    let painted = Prop {
        skin: 1,
        ..Prop::new(CRATE, [110.0, 140.0, 0.0])
    };
    place.models(&[painted, Prop::new(GATE, [300.0, 140.0, 0.0])]);
    let from_west = |x: f32, y: f32, z: f32| ([x - 60.0, y, z], [x, y, z]);
    let points = [
        from_west(94.0, 148.0, 24.0),
        // The posts of the gate and its beam, the way between them, and the glass before the wall.
        from_west(296.0, 108.0, 50.0),
        from_west(296.0, 172.0, 50.0),
        from_west(296.0, 140.0, 100.0),
        from_west(296.0, 140.0, 50.0),
        from_west(299.0, 140.0, 88.0),
    ];
    let light = ambient(1);
    let blue = [80.0, 160.0, 255.0].map(|value: f32| value / 255.0);
    let painted = [0, 1, 2].map(|n| light[n] * blue[n]);
    let brick = in_light(BRICK, light);
    let glass = mix(WALL, in_light(PANE, light), 128.0 / 255.0);
    let expected = [
        in_light(QUARTERS[0], painted),
        brick,
        brick,
        brick,
        WALL,
        glass,
    ];
    for baseline in [false, true] {
        place.options.baseline = baseline;
        assert_colors(&place.see(&points), &expected);
    }
}

/// Between two distances from its origin a model shines through, but hides its own parts as before.
#[test]
fn a_model_vanishes_far_away() {
    let place = with_gates();
    let gate = |fade| Prop {
        fade,
        ..Prop::new(GATE, [300.0, 140.0, 0.0])
    };
    let brick = |side| in_light(BRICK, ambient(side));
    // The first post, and both of them behind each other.
    let ways = [
        ([236.0, 108.0, 50.0], [296.0, 108.0, 50.0]),
        ([300.0, 60.0, 50.0], [300.0, 100.0, 50.0]),
    ];
    let far = |way: usize| Vec3::from(ways[way].0).distance(Vec3::new(300.0, 140.0, 0.0));
    let bare = {
        place.models(&[]);
        place.see(&ways)
    };
    assert_ne!(bare[1], brick(3));
    let whole = [brick(1), brick(3)];
    for (near, gone) in [(0.0, 200.0), (50.0, 100.0), (80.0, 400.0)] {
        place.models(&[gate([near, gone])]);
        let expected = [0, 1].map(|way| {
            let left = (gone as f32 - far(way)) / (gone - near) as f32;
            assert!(0.05 < left && left < 1.0, "{left}");
            mix(bare[way], whole[way], left)
        });
        assert_colors(&place.see(&ways), &expected);
    }
    for (near, gone, expected) in [
        (150.0, 200.0, whole),
        (150.0, 150.0, whole),
        (20.0, 60.0, [bare[0], bare[1]]),
        (60.0, 60.0, [bare[0], bare[1]]),
    ] {
        place.models(&[gate([near, gone])]);
        assert_colors(&place.see(&ways), &expected);
    }
    // The farther one is seen through the nearer one, whichever comes first in the file.
    let [a, b] = [300.0, 340.0].map(|x| Prop {
        fade: [0.0, 200.0],
        ..Prop::new(GATE, [x, 140.0, 0.0])
    });
    let left = |x: f32| 1.0 - Vec3::from(ways[0].0).distance(Vec3::new(x, 140.0, 0.0)) / 200.0;
    for props in [[a, b], [b, a]] {
        place.models(&props);
        let behind = mix(bare[0], brick(1), left(340.0));
        let expected = mix(behind, brick(1), left(300.0));
        assert_colors(&place.see(&ways[..1]), &[expected]);
    }
}

#[test]
fn panes_of_models_and_of_the_map_cover_each_other_in_order() {
    let place = with_gates();
    // On their way to the west the eyes also pass a hole of the grate.
    let ways = [
        ([210.0, 244.0, 88.0], [220.0, 244.0, 88.0]),
        ([330.0, 244.0, 88.0], [320.0, 244.0, 88.0]),
    ];
    // The glass of the map stands at x = 260, between the two.
    place.models(&[230.0, 300.0].map(|x| Prop::new(GATE, [x, 250.0, 0.0])));
    let seen = place.see(&ways);
    let glass = |behind| mix(behind, GLASS, f32::from(GLASS_ALPHA) / 255.0);
    let pane = |behind, side| mix(behind, in_light(PANE, ambient(side)), 128.0 / 255.0);
    let expected = [1, 0].map(|side| pane(glass(pane(WALL, side)), side));
    assert_colors(&seen, &expected);
    // Another order would look different.
    assert!(!is_near(&expected[0], &glass(pane(pane(WALL, 1), 1))));

    // The same for gates that can move.
    place.models(&[]);
    let gates = [230, 300].map(|x| {
        format!(
            "{{\n\"classname\" \"prop_dynamic\"\n\"model\" \"{GATE}\"\n\"origin\" \"{x} 250 0\"\n}}\n"
        )
    });
    let start = "{\n\"classname\" \"info_player_start\"";
    place.entities(start, &format!("{}{start}", gates.concat()));
    assert_colors(&place.see(&ways), &expected);
    // Only the farther one, from between the two.
    let between = place.see(&[([280.0, 244.0, 88.0], [290.0, 244.0, 88.0])]);
    assert_colors(&between, &[pane(WALL, 1)]);
}

#[test]
fn vertices_with_their_own_light_ignore_any_other() {
    let place = with_gates();
    // One part of the gate gets no such light, because it has normals, so the gate as a whole also
    // gets that of its place.
    let name = format!("{GAME}/Materials/models/lantern/pane.vmt");
    let text = "VertexLitGeneric { $basetexture test/pane $bumpmap test/pane }";
    write_file(&place.dir.path().join(name), text);
    let bytes = [100_u8, 50, 140];
    let mut map = map();
    map.static_props = static_props(&[
        Prop::new(CRATE, [110.0, 140.0, 0.0]),
        Prop::new(GATE, [300.0, 140.0, 0.0]),
    ]);
    let file = |name: &str, data| EmbeddedFile {
        name: name.to_owned(),
        data,
    };
    map.embedded = vec![
        file("sp_0.vhv", crate_model().vhv(|_, _| bytes)),
        file("sp_1.vhv", gate_model().vhv(|_, _| bytes)),
    ];
    // It holds the light of the lamps already.
    let lamp = |x| LampFile::new([x, 130.0, 30.0], [1.0; 3]);
    map.lumps[WORLDLIGHTS] = lamps(&[lamp(40.0), lamp(230.0)]);
    place.map(&map);
    let seen = place.see(&[
        ([34.0, 148.0, 24.0], [94.0, 148.0, 24.0]),
        ([236.0, 108.0, 50.0], [296.0, 108.0, 50.0]),
    ]);
    // As `docs/formats/models.md` measured it, section 7.
    let light = bytes.map(|value| (2.0 * f32::from(value) / 255.0).powf(2.2));
    let expected = [QUARTERS[0], BRICK].map(|color| in_light(color, light));
    assert_colors(&seen, &expected);
}

#[test]
fn a_missing_model_is_noticeable() {
    let place = Place::plain();
    place.models(&[Prop::new(CRATE, [110.0, 140.0, 60.0])]);
    let name = format!("{GAME}/{CRATE}");
    std::fs::remove_file(place.dir.path().join(name)).unwrap();
    // The box around the origin reaches from 44 to 76 and fills most of the height.
    // Edges between the cells are smoothed, so not every pixel has one of the two colors.
    let picture = &place.draw(&[look([60.0, 140.0, 60.0], [94.0, 140.0, 60.0])])[0];
    let count = |color: Color| {
        let is_it = |pixel: &&Color| is_near(*pixel, &color);
        picture.colors().iter().filter(is_it).count() as f32 / picture.colors().len() as f32
    };
    let shares = [count([255, 0, 255]), count([0; 3])];
    assert!(shares.iter().all(|share| *share > 0.15), "{shares:?}");
}

#[test]
fn models_in_the_3d_sky_are_seen_at_full_size() {
    let place = courtyard();
    // It seems to stand at (1664, -320, 0), 16 times larger.
    place.models(&[Prop::new(CRATE, [868.0, 40.0, 4.0])]);
    let eyes = [660.0, 64.0, 100.0];
    let near_side = |y: f32, z: f32| (eyes, [1408.0, y, z]);
    let seen = place.see(&[
        near_side(-192.0, 384.0),
        near_side(-448.0, 384.0),
        // Above it.
        near_side(-192.0, 560.0),
    ]);
    let color = |quarter: usize| in_light(QUARTERS[quarter], ambient(1));
    assert_colors(&seen, &[color(0), color(1), SKY_RT]);
}

const POSTER: &str = "lantern/poster";
const STAIN: &str = "lantern/stain";
const UP: [f64; 3] = [0.0, 0.0, 1.0];

/// Four corners of a sticker of this size.
fn sized(width: f64, height: f64) -> [[f64; 2]; 4] {
    let [x, y] = [width / 2.0, height / 2.0];
    [[-x, -y], [-x, y], [x, y], [x, -y]]
}

/// The colors of the poster: upper left, upper right, lower left, lower right.
const PARTS: [Color; 4] = [[200, 40, 40], [40, 180, 60], [50, 70, 200], [220, 210, 60]];

fn part_of(x: f64, y: f64) -> Color {
    PARTS[usize::from(x > 0.5) + 2 * usize::from(y > 0.5)]
}

#[test]
fn a_sticker_lies_in_its_place_the_right_way_round() {
    let place = Place::plain();
    place.paint("poster", |x, y| opaque(part_of(x, y)));
    let text = "UnlitGeneric { $basetexture test/poster $translucent 1 }";
    place.material("poster", text);
    let (east, north) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let stickers = [
        Sticker::new(POSTER, [400.0, 0.0, 128.0], north, [-1.0, 0.0, 0.0]),
        Sticker::new(POSTER, [0.0, 60.0, 100.0], east, north),
        // Across the border between two pieces of the floor.
        Sticker::new(POSTER, [160.0, 170.0, 0.0], UP, [0.6, -0.8, 0.0]),
        // On the top of the hill.
        Sticker::new(POSTER, [96.0, 288.0, 0.0], UP, north),
    ];
    let (mut inside, mut beside, mut expected) = (Vec::new(), Vec::new(), Vec::new());
    for sticker in &stickers {
        let vector = |axis: [f64; 3]| Vec3::from(axis.map(|value| value as f32));
        let [n, right, middle] = [sticker.normal, sticker.right, sticker.origin].map(vector);
        let down = right.cross(n);
        let see = |x: f32, y: f32| {
            let to = middle + right * x + down * y;
            // Not straight along z, where no direction is up.
            ((to + n * 40.0 + Vec3::X * 0.1).to_array(), to.to_array())
        };
        for (x, y) in [(-12.0, -6.0), (12.0, -6.0), (-12.0, 6.0), (12.0, 6.0)] {
            inside.push(see(x, y));
            expected.push(part_of(f64::from(x) + 0.5, f64::from(y) + 0.5));
        }
        beside
            .extend([(-26.0, 0.0), (26.0, 0.0), (0.0, -14.0), (0.0, 14.0)].map(|(x, y)| see(x, y)));
    }
    // The map can also say that the second axis goes up, and count v from the bottom.
    let others = stickers.map(|sticker| Sticker {
        is_turned: false,
        v: [1.0, 0.0],
        ..sticker
    });
    let points = [&inside[..], &beside].concat();
    for stickers in [stickers, others] {
        place.stickers(&stickers);
        let seen = place.see(&points);
        assert_colors(&seen[..16], &expected);
        assert_colors(&seen[16..28], &[[WALL; 8].as_slice(), &[FLOOR; 4]].concat());
        // The hill mixes its textures there.
        let is_part = |color: &Color| PARTS.iter().any(|part| is_near(color, part));
        assert!(!seen[28..].iter().any(is_part), "{seen:?}");
    }
}

#[test]
fn stickers_cover_each_other_in_their_order() {
    let place = Place::plain();
    let (red, blue): (Color, Color) = ([200, 40, 40], [50, 70, 200]);
    place.paint("poster", |_, _| opaque(red));
    place.paint("stain", |_, _| [blue[0], blue[1], blue[2], 128]);
    let text = "UnlitGeneric { $basetexture test/stain $translucent 1 }";
    place.material("stain", text);
    let stain = |behind| mix(behind, blue, 128.0 / 255.0);
    // The poster reaches to 294 and the stain begins at 276.
    let poster = |y: f64| Sticker::new(POSTER, [270.0, y, 0.0], UP, [1.0, 0.0, 0.0]);
    let stain_at = |y: f64, order| Sticker {
        order,
        ..Sticker::new(STAIN, [300.0, y, 0.0], UP, [1.0, 0.0, 0.0])
    };
    let [a, b, c] = [322.0, 347.0, 372.0];
    place.stickers(&[
        poster(a),
        stain_at(a, 0),
        stain_at(b, 0),
        poster(b),
        stain_at(c, 1),
        poster(c),
    ]);
    let mut points = Vec::new();
    let mut expected = Vec::new();
    for (y, middle) in [(a, stain(red)), (b, red), (c, stain(red))] {
        let y = y as f32;
        let see = |x: f32| ([x, y - 0.1, 60.0], [x, y, 0.0]);
        points.extend([see(260.0), see(285.0), see(310.0)]);
        expected.extend([red, middle, stain(FLOOR)]);
        // Where they overlap, and from the side: there equal depths hardly ever come out equal.
        for n in (0..8).map(|n| n as f32) {
            let to = [278.0 + n * 1.9, y - 6.0 + n * 1.5, 0.0];
            points.push(([250.0 - 5.0 * n, y - 18.0 + 2.5 * n, 12.0 + 4.5 * n], to));
            expected.push(middle);
        }
    }
    // The first of the two can hide the other one or not, but never leaves a trace of its depth.
    for transparency in ["", "$translucent 1"] {
        let text = format!("UnlitGeneric {{ $basetexture test/poster {transparency} }}");
        place.material("poster", &text);
        assert_colors(&place.see(&points), &expected);
    }
}

#[test]
fn a_sticker_never_flickers() {
    let mut place = Place::plain();
    place.size = [400, 300];
    let red: Color = [200, 40, 40];
    place.paint("poster", |_, _| opaque(red));
    place.material("poster", "UnlitGeneric { $basetexture test/poster }");
    let large = |origin, normal, right, corners| Sticker {
        corners,
        ..Sticker::new(POSTER, origin, normal, right)
    };
    // On the hill and the floor around it, and on a wall.
    let floor = large(
        [110.0, 270.0, 0.0],
        UP,
        [1.0, 0.0, 0.0],
        sized(180.0, 160.0),
    );
    let wall = large(
        [0.0, 260.0, 170.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        sized(200.0, 100.0),
    );
    place.stickers(&[floor, wall]);
    let mut views = Vec::new();
    for (sticker, eyes) in [
        (floor, [60.0, 100.0, 30.0]),
        (floor, [170.0, 110.0, 20.0]),
        (floor, [-1500.0, 1900.0, 2400.0]),
        (wall, [8.0, 60.0, 150.0]),
        (wall, [420.0, 330.0, 240.0]),
        (wall, [1500.0, 260.0, 2100.0]),
    ] {
        let middle = sticker.origin.map(|v| v as f32);
        views.push((sticker, look(eyes, middle)));
    }
    let pictures = place.draw(&views.iter().map(|(_, view)| *view).collect::<Vec<_>>());
    for ((sticker, view), picture) in views.iter().zip(&pictures) {
        let [n, right] =
            [sticker.normal, sticker.right].map(|axis| Vec3::from(axis.map(|v| v as f32)));
        let middle = Vec3::from(sticker.origin.map(|v| v as f32));
        let ahead = (middle - view.position).normalize();
        let aside = ahead.cross(Vec3::Z).normalize();
        let above = aside.cross(ahead);
        let half_height = 30_f32.to_radians().tan();
        // Pixels at the edge can belong to what is beside the sticker.
        let distance = (middle - view.position).length();
        let pixel = 2.0 * half_height * distance / 300.0;
        let margin = 1.5 * pixel / ahead.dot(n).abs();
        let mut seen = 0;
        for (x, y) in (0..60 * 60).map(|n| ((n % 60) as f32, (n / 60) as f32)) {
            let [width, height] = sticker.corners[2].map(|v| 2.0 * (v as f32 - margin));
            let (x, y) = ((x / 59.0 - 0.5) * width, (y / 59.0 - 0.5) * height);
            let mut point = middle + right * x + right.cross(n) * y;
            if n == Vec3::Z {
                let far = f32::max((point.x - 96.0).abs(), (point.y - 288.0).abs());
                // The foot of the hill is not that simple, and from below it hides its other side.
                let is_known = far < 31.0 && view.position.z > 100.0;
                if !is_known && far < 66.0 {
                    continue;
                }
                point.z = (16.0 - far / 4.0).max(0.0);
            }
            let to = point - view.position;
            let [across, down] =
                [aside, -above].map(|axis| to.dot(axis) / to.dot(ahead) / half_height / 2.0);
            if to.dot(ahead) < 5.0 || across.abs() > 0.66 || down.abs() > 0.49 {
                continue;
            }
            let color = picture.at(across, down);
            // The hill can hide what lies behind it, but only behind more of the sticker.
            assert!(is_near(&color, &red), "from {view:?} at {point}: {color:?}");
            seen += 1;
        }
        assert!(seen > 300, "from {view:?}: {seen}");
    }
}

#[test]
fn a_sticker_has_the_light_of_its_wall_or_changes_what_is_behind_it() {
    let place = Place::plain();
    place.paint("poster", |_, _| opaque(MOSS));
    place.paint("bumps", |_, _| [250, 128, 160, 255]);
    place.light_up(&["wall"]);
    let text = "LightmappedGeneric { $basetexture test/poster $translucent 1 }";
    place.material("poster", text);
    // Its light comes from three directions, which mean nothing for the sticker.
    let text = "LightmappedGeneric { $basetexture test/brick $bumpmap test/bumps }";
    place.material("brick", text);
    let on_wall = Sticker::new(
        POSTER,
        [400.0, 0.0, 160.0],
        [0.0, 1.0, 0.0],
        [-1.0, 0.0, 0.0],
    );
    let on_step = Sticker::new(POSTER, [112.0, 48.0, 32.0], UP, [1.0, 0.0, 0.0]);
    // The middle of its range changes nothing, the rest is a factor.
    place.paint("stain", |x, _| {
        if x < 0.5 {
            [128, 128, 128, 255]
        } else {
            [30, 90, 200, 255]
        }
    });
    place.material("stain", "DecalModulate { $basetexture test/stain }");
    let on_floor = Sticker::new(STAIN, [300.0, 150.0, 0.0], UP, [1.0, 0.0, 0.0]);
    place.stickers(&[on_wall, on_step, on_floor]);
    let seen = place.see(&[
        ([400.0, 30.0, 160.0], [400.0, 0.0, 160.0]),
        ([112.0, 47.9, 62.0], [112.0, 48.0, 32.0]),
        ([288.0, 149.9, 50.0], [288.0, 150.0, 0.0]),
        ([312.0, 149.9, 50.0], [312.0, 150.0, 0.0]),
    ]);
    let [wall, step] = [on_wall, on_step].map(|s| lit(MOSS, s.origin, s.normal));
    let factor = [30.0, 90.0, 200.0].map(|value| 2.0 * value / 255.0);
    let changed = [0, 1, 2].map(|n| (f32::from(FLOOR[n]) * factor[n]).min(255.0) as u8);
    assert_colors(&seen, &[wall, step, FLOOR, changed]);
}

/// The light that a surface gets where the light without a direction is `light`, and its normals
/// are stored as this color. `docs/formats/bsp-v20.md`, 11.3.
fn directed([r, g, b]: Color, light: [f32; 3]) -> [f32; 3] {
    let normal = [r, g, b].map(|value| 2.0 * f32::from(value) / 255.0 - 1.0);
    let normal = Vec3::from(normal).normalize();
    let toward = [
        Vec3::new((2.0_f32 / 3.0).sqrt(), 0.0, (1.0_f32 / 3.0).sqrt()),
        Vec3::new(
            -(1.0_f32 / 6.0).sqrt(),
            0.5_f32.sqrt(),
            (1.0_f32 / 3.0).sqrt(),
        ),
        Vec3::new(
            -(1.0_f32 / 6.0).sqrt(),
            -(0.5_f32.sqrt()),
            (1.0_f32 / 3.0).sqrt(),
        ),
    ];
    let weights = toward.map(|direction| direction.dot(normal).max(0.0).powi(2));
    let maps = weights.iter().zip(&DIRECTED_LIGHT[1..]);
    let sum: f32 = maps.map(|(weight, map)| weight * *map as f32).sum();
    let factor = 3.0_f32.sqrt() / weights.iter().sum::<f32>();
    light.map(|value| value * sum * factor)
}

fn light_of_map(point: [f64; 3], normal: [f64; 3]) -> [f32; 3] {
    light(point, normal).map(|value| value as f32 / 255.0)
}

/// Normals that lean along u, along v, against both, and hardly at all. Every direction gives
/// another light, or a mistake could go unnoticed.
const BUMPS: [Color; 4] = [
    [230, 128, 200],
    [128, 230, 200],
    [60, 40, 190],
    [128, 128, 255],
];

/// One of them around each of the points where u and v are 0 or one half.
fn bump_around(u: f64, v: f64) -> [u8; 4] {
    let is_half = |value: f64| usize::from((0.25..0.75).contains(&value));
    opaque(BUMPS[is_half(u) + 2 * is_half(v)])
}

#[test]
fn normals_choose_from_the_light_of_three_directions() {
    let mut place = Place::plain();
    place.paint("bumps", bump_around);
    let text = "LightmappedGeneric { $basetexture test/brick $bumpmap test/bumps }";
    place.material("brick", text);
    let text = "WorldVertexTransition { $basetexture test/brick $basetexture2 test/brick \
                $bumpmap test/bumps }";
    place.material("ground", text);
    let mut points = Vec::new();
    let mut expected = Vec::new();
    // A step from above and from the side, and the hill, which has the light of the flat floor.
    // For each a sample of its light, which lies where u and v are 0, and where u and v grow.
    for (point, normal, along) in [
        ([112.0, 48.0, 32.0], UP, [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0]]),
        (
            [128.0, 48.0, 48.0],
            [-1.0, 0.0, 0.0],
            [[0.0, 1.0, 0.0], [0.0, 0.0, -1.0]],
        ),
        ([64.0, 288.0, 0.0], UP, [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0]]),
    ] {
        for (number, bump) in BUMPS.into_iter().enumerate() {
            // Half of a repeat is also half of the way to the next sample.
            let halves = [number % 2, number / 2].map(|n| 8.0 * n as f64);
            let at = |share: f64| -> [f64; 3] {
                [0, 1, 2]
                    .map(|n| point[n] + share * (halves[0] * along[0][n] + halves[1] * along[1][n]))
            };
            let ends = |u: f64, v: f64| {
                let [u, v] = [2.0 * u * halves[0], 2.0 * v * halves[1]];
                light_of_map(
                    [0, 1, 2].map(|n| point[n] + u * along[0][n] + v * along[1][n]),
                    normal,
                )
            };
            let samples = [
                ends(0.0, 0.0),
                ends(1.0, 0.0),
                ends(0.0, 1.0),
                ends(1.0, 1.0),
            ];
            let light =
                [0, 1, 2].map(|n| samples.iter().map(|sample| sample[n]).sum::<f32>() / 4.0);
            let to = at(1.0);
            let near = [0, 1, 2].map(|axis| (to[axis] + 14.0 * normal[axis]) as f32);
            points.push((near, to.map(|value| value as f32)));
            expected.push(in_light(BRICK, directed(bump, light)));
        }
    }
    for baseline in [false, true] {
        place.options.baseline = baseline;
        assert_colors(&place.see(&points), &expected);
    }
    let differ = |a: usize| (0..a).all(|b| !is_near(&expected[a], &expected[b]));
    assert!((0..4).all(differ), "{expected:?}");
}

#[test]
fn the_second_texture_of_the_ground_brings_its_own_normals() {
    let place = Place::plain();
    let (first, second) = (BUMPS[0], BUMPS[2]);
    place.paint("bumps", |_, _| opaque(first));
    place.paint("other_bumps", |_, _| opaque(second));
    let text = "WorldVertexTransition { $basetexture test/brick $basetexture2 test/brick \
                $bumpmap test/bumps $bumpmap2 test/other_bumps }";
    place.material("ground", text);
    // Outside, half way up and on the top of the hill.
    let points = [[32.0, 224.0, 0.0], [64.0, 288.0, 0.0], [96.0, 288.0, 0.0]];
    let see = points.map(|[x, y, _]: [f64; 3]| {
        // Inside the very corner, and near enough that a pixel does not reach over it.
        let (x, y) = (x.max(32.3) as f32, y.max(224.3) as f32);
        ([x, y, 20.0], [x, y, 0.0])
    });
    let middle = [0, 1, 2].map(|n| first[n].midpoint(second[n]));
    let expected = [0, 1, 2].map(|n| {
        in_light(
            BRICK,
            directed([first, middle, second][n], light_of_map(points[n], UP)),
        )
    });
    assert_colors(&place.see(&see), &expected);
}

#[test]
fn normals_can_hold_shares_of_light() {
    let place = Place::plain();
    let shares: Color = [100, 30, 60];
    place.paint("bumps", |_, _| opaque(shares));
    let text = "LightmappedGeneric { $basetexture test/brick $bumpmap test/bumps $ssbump 1 }";
    place.material("brick", text);
    let point = [112.0, 48.0, 32.0];
    let maps = shares.iter().zip(&DIRECTED_LIGHT[1..]);
    let sum: f32 = maps
        .map(|(share, map)| f32::from(*share) / 255.0 * *map as f32)
        .sum();
    let light = light_of_map(point, UP).map(|value| value * sum);
    let seen = place.see(&[([112.0, 48.0, 62.0], [112.0, 48.0, 32.0])]);
    assert_colors(&seen, &[in_light(BRICK, light)]);
}

#[test]
fn normals_turn_the_light_on_a_model() {
    let mut place = Place::plain();
    // One in each quarter.
    place.paint("bumps", |u, v| {
        opaque(BUMPS[usize::from(u > 0.5) + 2 * usize::from(v > 0.5)])
    });
    let text = "VertexLitGeneric { $basetexture test/brick $bumpmap test/bumps }";
    let name = format!("{GAME}/Materials/models/lantern/crate.vmt");
    write_file(&place.dir.path().join(name), text);
    let middle = Vec3::new(110.0, 160.0, 76.0);
    let turn = Mat3::from_rotation_z(30_f32.to_radians());
    place.models(&[Prop {
        angles: [0.0, 30.0, 0.0],
        ..Prop::new(CRATE, [110.0, 160.0, 60.0])
    }]);
    // The normal, the right side and the upper side of the picture for each side of the crate.
    let sides = [
        (Vec3::X, Vec3::Y, Vec3::Z),
        (-Vec3::X, -Vec3::Y, Vec3::Z),
        (Vec3::Y, -Vec3::X, Vec3::Z),
        (-Vec3::Y, Vec3::X, Vec3::Z),
        (Vec3::Z, -Vec3::Y, Vec3::X),
        (-Vec3::Z, Vec3::Y, Vec3::X),
    ];
    for is_mirrored in [false, true] {
        if is_mirrored {
            // The place of the vertices is in the head of the file.
            let mut file = crate_model().vvd();
            let start = i32::from_le_bytes(file[56..60].try_into().unwrap()) as usize;
            for vertex in file[start..].chunks_mut(48).take(24) {
                let u = f32::from_le_bytes(vertex[40..44].try_into().unwrap());
                vertex[40..44].copy_from_slice(&(1.0 - u).to_le_bytes());
            }
            let name = format!("{GAME}/{}", CRATE.replace(".mdl", ".vvd"));
            write_file(&place.dir.path().join(name), file);
        }
        let mut points = Vec::new();
        let mut expected = Vec::new();
        for (normal, right, up) in sides {
            for (number, bump) in BUMPS.into_iter().enumerate() {
                // The middle of a quarter of the picture, for eyes in front of it.
                let [x, y] = [number % 2, number / 2].map(|n| n as f32 * 16.0 - 8.0);
                let along_u = if is_mirrored { -right } else { right };
                let own = bump.map(|value| 2.0 * f32::from(value) / 255.0 - 1.0);
                let own = Vec3::from(own).normalize();
                let n = turn * (along_u * own.x - up * own.y + normal * own.z);
                // From both sides of each axis, the one that it leans to.
                let light = [0, 1, 2].map(|channel| {
                    let axes = [0, 1, 2].map(|axis| {
                        let side = 2 * axis + usize::from(n[axis] < 0.0);
                        n[axis] * n[axis] * ambient(side)[channel]
                    });
                    axes.iter().sum()
                });
                let to = middle + turn * (normal * 16.0 + along_u * x - up * y);
                let from = to + turn * normal * 40.0 + Vec3::new(0.5, 0.0, 0.0);
                points.push((from.to_array(), to.to_array()));
                expected.push(in_light(BRICK, light));
            }
        }
        place.options.baseline = is_mirrored;
        assert_colors(&place.see(&points), &expected);
    }
}

/// Models are drawn where the logic of the map has them, in both modes: a door that starts open, a
/// crate that is switched off, and more of them than there is room for at first.
#[test]
fn models_are_drawn_where_they_are_now() {
    let mut place = Place::plain();
    let start = "{\n\"classname\" \"info_player_start\"";
    let thing = |keys: &str| format!("{{\n\"model\" \"{CRATE}\"\n{keys}\n}}\n");
    // A door around the middle of the crate, open by 45 degrees.
    let door = "\"classname\" \"prop_door_rotating\"\n\"origin\" \"100 160 40\"\n\
                \"spawnpos\" \"1\"\n\"distance\" \"45\"";
    let hidden = "\"classname\" \"prop_dynamic\"\n\"origin\" \"100 240 40\"\n\
                  \"StartDisabled\" \"1\"";
    let mut all = thing(door) + &thing(hidden);
    for n in 0..600 {
        // Behind the eyes and one in front, frozen, or they would push each other away.
        let x = if n == 599 { 100 } else { 300 };
        let keys = format!(
            "\"classname\" \"prop_physics\"\n\"spawnflags\" \"8\"\n\"origin\" \"{x} 80 {}\"",
            n % 200
        );
        all += &thing(&keys);
    }
    for n in 0..40 {
        let keys = format!(
            "\"classname\" \"prop_dynamic\"\n\"DefaultAnim\" \"wave\"\n\"origin\" \"{} 300 0\"",
            20 + n * 10
        );
        all += &format!("{{\n\"model\" \"{PUPPET}\"\n{keys}\n}}\n");
    }
    place.entities(start, &format!("{all}{start}"));
    let at = |y: f32| look([40.0, y, 56.0], [100.0, y, 56.0]);
    let views = [
        // Turned by 45 degrees the crate reaches 22.6 units to each side instead of 16.
        at(160.0),
        at(160.0 + 20.0),
        at(160.0 + 25.0),
        at(240.0),
        // Each of those that wave has a place of its own.
        look([150.0, 200.0, 25.0], [150.0, 300.0, 25.0]),
        // All of them at once, many waving, with every call checked. Then few again.
        look([500.0, 200.0, 100.0], [100.0, 200.0, 60.0]),
        at(160.0),
    ];
    for baseline in [false, true] {
        place.options.baseline = baseline;
        let pictures = place.draw(&views);
        let behind = place_without(&place, start).draw(&views);
        let is_seen = pictures.iter().zip(&behind);
        let is_seen: Vec<_> = is_seen
            .map(|(with, without)| !is_near(&with.at(0.0, 0.0), &without.at(0.0, 0.0)))
            .collect();
        assert_eq!(is_seen[..5], [true, true, false, false, true], "{baseline}");
        assert!(is_seen[6], "{baseline}");
    }
}

/// The same place without anything that the test has added.
fn place_without(place: &Place, start: &str) -> Place {
    let mut empty = Place::plain();
    empty.options = place.options;
    empty.entities(start, start);
    empty
}

/// Scenarios of `openspec/changes/living-map/specs/map-objects/spec.md`: things that follow bones
/// are where their movement has them at each time, in the light of their place.
#[test]
fn a_model_moves_with_its_bones_in_both_modes() {
    let mut place = Place::plain();
    place.paint("cloth", |_, _| opaque(CLOTH));
    let text = "VertexLitGeneric { $basetexture test/cloth }";
    let file = format!("{GAME}/Materials/models/lantern/crate.vmt");
    write_file(&place.dir.path().join(&file), text);
    let start = "{\n\"classname\" \"info_player_start\"";
    let someone = |x: u32, keys: &str| {
        format!("{{\n\"model\" \"{PUPPET}\"\n\"origin\" \"{x} 160 20\"\n{keys}\n}}\n")
    };
    let waving = "\"classname\" \"prop_dynamic\"\n\"DefaultAnim\" \"wave\"";
    // The second one looks the other way and stands still, the third stands far behind it.
    // Of a kind that stays above the floor.
    let turned = "\"classname\" \"npc_manhack\"\n\"angles\" \"0 180 0\"";
    let all = [(110, waving), (150, turned), (400, waving)];
    let all: String = all.map(|(x, keys)| someone(x, keys)).concat();
    place.entities(start, &format!("{all}{start}"));

    // From the west. The shoulder is at a height of 50, and the arm is 20 units long.
    let east = |y: f32, z: f32| look([60.0, y, z], [108.0, y, z]);
    let front = east(164.0 + 10.0, 50.0);
    // Beside the torso, which ends at 164.
    let below = east(165.0, 50.0 - 13.0);
    let diagonal = |angle: f32| {
        let (sin, cos) = angle.to_radians().sin_cos();
        east(164.0 + 13.0 * cos, 50.0 + 13.0 * sin)
    };
    for baseline in [false, true] {
        place.options.baseline = baseline;
        let pictures = place.draw_at(&[
            (1.0, front),
            (0.0, front),
            // A quarter and three quarters of the time are both halfway.
            (0.5, diagonal(-45.0)),
            (1.5, diagonal(-45.0)),
            (1.0, diagonal(-45.0)),
            (2.0, below),
            (1.0, below),
            // Now the first one is out of the picture.
            (1.0, look([350.0, 174.0, 50.0], [398.0, 174.0, 50.0])),
        ]);
        let is_model =
            |picture: &Picture| is_near(&picture.at(0.0, 0.0), &in_light(CLOTH, ambient(1)));
        let seen: Vec<_> = pictures.iter().map(is_model).collect();
        assert_eq!(
            seen,
            [true, false, true, true, false, true, false, true],
            "{baseline}"
        );
    }
    // The one that stands still has its arm on the other side.
    let still = [look([200.0, 156.0, 37.0], [152.0, 156.0, 37.0])];
    let seen = place.draw(&still)[0].at(0.0, 0.0);
    assert_colors(&[seen], &[in_light(CLOTH, ambient(0))]);

    // Normals that lean all the way to where u grows, which is the right side of each picture.
    place.paint("bumps", |_, _| [255, 128, 128, 255]);
    let text = "VertexLitGeneric { $basetexture test/cloth $bumpmap test/bumps }";
    write_file(&place.dir.path().join(file), text);
    let torso = look([60.0, 158.0, 37.0], [102.0, 158.0, 37.0]);
    let [west, east] = [torso, still[0]].map(|view| place.draw(&[view])[0].at(0.0, 0.0));
    let lights = [ambient(3), ambient(2)].map(|light| in_light(CLOTH, light));
    assert_colors(&[west, east], &lights);
}

/// What a lamp adds to a surface with a normal. `docs/formats/bsp-v20.md`, 12.1 and 12.3.
fn from_lamp(lamp: &LampFile, point: Vec3, normal: Vec3, is_soft: bool) -> [f32; 3] {
    let vector = |values: [f64; 3]| Vec3::from(values.map(|value| value as f32));
    let (place, ahead) = (vector(lamp.place), vector(lamp.direction));
    let [inner, outer, exponent] = lamp.cone.map(|value| value as f32);
    let [c0, c1, c2] = lamp.falloff.map(|value| value as f32);
    let way = place - point;
    let r = way.length();
    let behind_edge = -(way / r).dot(ahead);
    let (toward, share) = match lamp.kind {
        lamps::SUN => (-ahead, 1.0),
        // Weaker to its sides only for walls.
        lamps::SURFACE => (way / r, f32::from(behind_edge > 0.0) / (r * r)),
        kind => {
            let mut share = 1.0 / (c0 + c1 * r + c2 * r * r);
            if kind == lamps::SPOT {
                let edge = ((behind_edge - outer) / (inner - outer)).clamp(0.0, 1.0);
                share *= behind_edge.max(0.0) * edge.powf(exponent);
            }
            (way / r, share)
        }
    };
    let cosine = toward.dot(normal);
    let cosine = if is_soft {
        (0.5 * cosine + 0.5).powi(2)
    } else {
        cosine.max(0.0)
    };
    lamp.power.map(|value| value as f32 * share * cosine)
}

/// Lamps of all kinds in the first room, each with a crate as its only model, or with a puppet
/// that moves. The sun shines into the second room.
fn all_lamps() -> [LampFile; 6] {
    let lamp = LampFile::new([40.0, 110.0, 130.0], [4.0, 3.0, 2.0]);
    [
        LampFile {
            falloff: [1.0, 0.01, 0.0005],
            ..lamp
        },
        LampFile {
            kind: lamps::SPOT,
            falloff: [0.0, 0.0, 0.0004],
            // The models are half way between the inner and the outer angle.
            direction: [0.8, 0.0, -0.6],
            cone: [0.99, 0.7, 2.0],
            ..lamp
        },
        // The exponent 0 stands for 1.
        LampFile {
            kind: lamps::SPOT,
            falloff: [2.0, 0.0, 0.0],
            // The models are half way between the inner and the outer angle.
            direction: [0.8, 0.0, -0.6],
            cone: [0.98, 0.6, 0.0],
            ..lamp
        },
        LampFile {
            kind: lamps::SURFACE,
            power: [9000.0, 6000.0, 3000.0],
            direction: [0.6, 0.0, -0.8],
            ..lamp
        },
        // The middle of the crate is behind this one, and the places where one looks are before it.
        LampFile {
            kind: lamps::SURFACE,
            place: [60.0, 110.0, 40.0],
            power: [9000.0, 6000.0, 3000.0],
            direction: [0.0, 0.0, 1.0],
            ..lamp
        },
        // Brighter than a texture is painted.
        LampFile {
            kind: lamps::SUN,
            direction: [0.28, 0.0, -0.96],
            power: [2.5, 2.0, 1.5],
            ..lamp
        },
    ]
}

fn with_exponent(lamp: LampFile) -> LampFile {
    let [inner, outer, exponent] = lamp.cone;
    let exponent = if exponent == 0.0 { 1.0 } else { exponent };
    LampFile {
        cone: [inner, outer, exponent],
        ..lamp
    }
}

#[test]
fn lamps_light_models_that_stand_and_that_move() {
    let mut place = Place::plain();
    let color: Color = [90, 80, 70];
    place.paint("cloth", |_, _| opaque(color));
    // Leans to where u grows, which is the right side of each picture.
    place.paint("bumps", |_, _| [230, 128, 200, 255]);
    let bump = [230.0, 128.0, 200.0].map(|value: f32| value / 127.5 - 1.0);
    let bump = Vec3::from(bump).normalize();
    for (number, lamp) in all_lamps().into_iter().enumerate() {
        let expected_lamp = with_exponent(lamp);
        // A crate, and before it a puppet that waves.
        let still = if lamp.kind == lamps::SUN {
            Vec3::new(660.0, 64.0, 20.0)
        } else {
            Vec3::new(110.0, 160.0, 20.0)
        };
        let moving = still - Vec3::Y * 40.0;
        let mut file = map();
        file.embedded.clear();
        file.lumps[WORLDLIGHTS] = lamps(&[lamp]);
        let origin = still.to_array().map(f64::from);
        file.static_props = static_props(&[Prop::new(CRATE, origin)]);
        let [x, y, z] = moving.to_array();
        let entity = format!(
            "{{\n\"classname\" \"prop_dynamic\"\n\"model\" \"{PUPPET}\"\n\
             \"origin\" \"{x} {y} {z}\"\n\"DefaultAnim\" \"wave\"\n}}\n"
        );
        add_entities(&mut file, &entity);
        place.map(&file);
        for (settings, is_soft, is_bumpy) in [
            ("", false, false),
            ("$halflambert 1", true, false),
            ("$bumpmap test/bumps", false, true),
        ] {
            // These change nothing about the lamp, so one kind is enough for them.
            if number > 0 && !settings.is_empty() {
                continue;
            }
            let text = format!("VertexLitGeneric {{ $basetexture test/cloth {settings} }}");
            place.material_of_models(&text);
            let mut points = Vec::new();
            let mut expected = Vec::new();
            for (origin, half) in [(still, [16.0, 16.0]), (moving, [8.0, 4.0])] {
                // Two places on the west side and one on the south side.
                for (normal, right, offset) in [
                    (Vec3::NEG_X, Vec3::NEG_Y, Vec3::new(-half[0], -2.0, 30.0)),
                    (Vec3::NEG_X, Vec3::NEG_Y, Vec3::new(-half[0], 1.0, 24.0)),
                    (Vec3::NEG_Y, Vec3::X, Vec3::new(-3.0, -half[1], 28.0)),
                ] {
                    let point = origin + offset;
                    points.push(((point + normal * 15.0).to_array(), point.to_array()));
                    let n = if is_bumpy {
                        right * bump.x - Vec3::Z * bump.y + normal * bump.z
                    } else {
                        normal
                    };
                    let own = from_lamp(&expected_lamp, point, n, is_soft);
                    let light = [0, 1, 2].map(|channel| {
                        let sides = [0, 1, 2].map(|axis| {
                            let side = 2 * axis + usize::from(n[axis] < 0.0);
                            n[axis] * n[axis] * ambient(side)[channel]
                        });
                        own[channel] + sides.iter().sum::<f32>()
                    });
                    expected.push(in_light(color, light));
                    // Without the lamp the west sides would look different.
                    let without = [0, 1, 2].map(|channel| light[channel] - own[channel]);
                    let is_same = is_near(&in_light(color, without), &in_light(color, light));
                    assert!(normal == Vec3::NEG_Y || !is_same, "{number} {own:?}");
                }
            }
            place.options.baseline = is_bumpy;
            let seen = place.see(&points);
            let is_right = seen.iter().zip(&expected).all(|(a, b)| is_near(a, b));
            assert!(is_right, "{number} {settings}: {seen:?} {expected:?}");
        }
    }
}

/// A box of 8 units that looks along x, with an iris that is 4 units wide.
#[test]
fn faces_are_drawn_as_they_are_in_this_frame() {
    let place = Place::plain();
    place.paint("cloth", |_, _| opaque(CLOTH));
    place.material_of_models("VertexLitGeneric { $basetexture test/cloth }");
    // One shape for all of the only mesh, so all of the body belongs to the face.
    let face = FaceFile {
        controls: vec![("jaw_drop", [0.0, 1.0])],
        shapes: vec!["mouth"],
        rules: vec![(0, vec![(2, StepValue::Place(0))])],
        shifts: vec![ShiftFile {
            shapes: [0, 0],
            edges: PLAIN,
            vertices: vec![(0, 0, [[0.0, 0.0, 1.0]; 2])],
        }],
        mouth: None,
    };
    let file = face.add_to(actor().mdl());
    write_file(&place.dir.path().join(GAME).join(ACTOR), file);
    // Of a kind that stays above the floor.
    let someone = |y: f32| {
        format!(
            "{{\n\"classname\" \"npc_manhack\"\n\"model\" \"{ACTOR}\"\n\
             \"origin\" \"110 {y} 20\"\n}}\n"
        )
    };
    let start = "{\n\"classname\" \"info_player_start\"";
    let sides = [130.0, 170.0];
    place.entities(start, &format!("{}{start}", sides.map(someone).concat()));
    // The body ends at 93 above and at 20 below.
    let views = sides.map(|y| [30.0, 103.0].map(|z| (0.0, look([60.0, y, z], [108.0, y, z]))));
    let states = [
        [None, None],
        [Some(20.0), None],
        [None, Some(20.0)],
        [Some(20.0); 2],
    ];
    let pictures = place.draw_states(views.as_flattened(), &states.map(State::Faces));
    let is_model = |picture: &Picture| is_near(&picture.at(0.0, 0.0), &in_light(CLOTH, ambient(1)));
    let seen: Vec<_> = pictures.iter().map(is_model).collect();
    let (calm, lifted) = ([true, false], [false, true]);
    let expected = [
        [calm, calm],
        [lifted, calm],
        [calm, lifted],
        [lifted, lifted],
    ];
    assert_eq!(seen, expected.as_flattened().as_flattened());
}

/// `docs/formats/materials.md`, 10.8. All of these two is made of teeth, or nothing.
#[test]
fn teeth_are_as_bright_as_the_mouth_lets_them() {
    let sides = [130.0, 170.0];
    let someone = |y: f32| {
        format!(
            "{{\n\"classname\" \"npc_manhack\"\n\"model\" \"{ACTOR}\"\n\
             \"origin\" \"110 {y} 20\"\n}}\n"
        )
    };
    let start = "{\n\"classname\" \"info_player_start\"";
    let views = sides.map(|y| (0.0, look([60.0, y, 30.0], [108.0, y, 30.0])));
    let states = [[1.0, 1.0], [0.1, 0.5]];
    for (shader, follows) in [("Teeth", true), ("VertexLitGeneric", false)] {
        let place = Place::plain();
        place.paint("cloth", |_, _| opaque(CLOTH));
        place.material_of_models(&format!("{shader} {{ $basetexture test/cloth }}"));
        let file = actor().mdl();
        write_file(&place.dir.path().join(GAME).join(ACTOR), file);
        place.entities(start, &format!("{}{start}", sides.map(someone).concat()));
        let seen = place.draw_states(&views, &states.map(State::Mouths));
        for (picture, mouth) in seen.iter().zip(states.as_flattened()) {
            let light = ambient(1).map(|light| if follows { light * mouth } else { light });
            let (seen, expected) = (picture.at(0.0, 0.0), in_light(CLOTH, light));
            assert!(
                is_near(&seen, &expected),
                "{shader} {mouth}: {seen:?} {expected:?}"
            );
        }
    }
}

#[test]
fn an_eye_has_its_iris_in_front_and_the_right_way_round() {
    let place = Place::plain();
    let white: Color = [220, 210, 200];
    place.paint("white", |_, _| opaque(white));
    // Another color in each quarter, clear in the middle and thin around it.
    place.paint("iris", |x, y| {
        let far = f64::max((x - 0.5).abs(), (y - 0.5).abs());
        let alpha = [255, 128, 0][usize::from(far > 0.25) + usize::from(far > 0.4)];
        let [r, g, b] = part_of(x, y);
        [r, g, b, alpha]
    });
    place.material_of_models("Eyes { $basetexture test/white $iris test/iris }");
    let mut model = puppet();
    let eye = EyeFile {
        bone: 0,
        middle: [0.0; 3],
        up: [0.0, 0.0, 1.0],
        back: [-1.0, 0.0, 0.0],
        radius: 4.0,
        width: 4.0,
    };
    let start = "{\n\"classname\" \"info_player_start\"";
    // The middle of the box is at (110, 160, 60), and u grows along y for who looks at it.
    let mut points = Vec::new();
    let mut expected = Vec::new();
    for (y, z, share) in [
        (-0.6, 0.6, 1.0),
        (0.6, 0.6, 1.0),
        (-0.6, -0.6, 1.0),
        (0.6, -0.6, 1.0),
        (1.3, 0.6, 128.0 / 255.0),
        (-0.6, -1.3, 128.0 / 255.0),
        (2.6, 0.5, 0.0),
        (0.5, -2.6, 0.0),
    ] {
        points.push(([118.0, 160.0 + y, 60.0 + z], [114.0, 160.0 + y, 60.0 + z]));
        let iris = part_of(f64::from(y) + 0.5, 0.5 - f64::from(z));
        expected.push(in_light(mix_light(white, iris, share), ambient(0)));
    }
    // From behind, where the same picture would lie.
    points.push(([102.0, 160.6, 60.6], [106.0, 160.6, 60.6]));
    expected.push(in_light(white, ambient(1)));
    let wave = "\"DefaultAnim\" \"wave\"";
    // Some models of the game have the axis the other way round. The vertices tell what is ahead.
    for (bone, keys, back) in [(0, "", -1.0), (0, "", 1.0), (0, wave, -1.0), (99, "", -1.0)] {
        let back = [back, 0.0, 0.0];
        model.meshes = vec![MeshFile {
            slot: 0,
            boxes: vec![[[-3.0, -4.0, -4.0], [4.0; 3]]],
            far: 1,
            eye: Some(EyeFile { bone, back, ..eye }),
        }];
        model.parts = vec![vec![0..1]];
        model.rig.as_mut().unwrap().follows = vec![vec![(0, 1.0)]];
        model.write(place.dir.path(), PUPPET);
        let entity = format!(
            "{{\n\"classname\" \"prop_dynamic\"\n\"model\" \"{PUPPET}\"\n\
             \"origin\" \"110 160 40\"\n{keys}\n}}\n"
        );
        place.entities(start, &format!("{entity}{start}"));
        if bone == 99 {
            // Such an eye is damaged and stays white.
            expected[..8].fill(in_light(white, ambient(0)));
        }
        assert_colors(&place.see(&points), &expected);
        if keys.is_empty() {
            continue;
        }
        // It moves, so the eye can turn: to its left, which is along y, and up.
        let [left, down] = [20.0_f32, -10.0].map(f32::to_radians);
        let mut points = Vec::new();
        let mut turned = Vec::new();
        for (y, z) in [(1.0, 0.2), (2.0, 0.2), (1.0, 1.3), (2.0, 1.3), (-0.6, 0.6)] {
            let front = 4.0 * left.cos() + y * left.sin();
            let right = y * left.cos() - 4.0 * left.sin();
            let up = z * down.cos() + front * down.sin();
            let [u, v] = [0.5 + right / 4.0, 0.5 - up / 4.0].map(f64::from);
            let far = f64::max((u - 0.5).abs(), (v - 0.5).abs());
            let share = [1.0, 128.0 / 255.0, 0.0][usize::from(far > 0.25) + usize::from(far > 0.4)];
            turned.push(in_light(mix_light(white, part_of(u, v), share), ambient(0)));
            points.push(look(
                [118.0, 160.0 + y, 60.0 + z],
                [114.0, 160.0 + y, 60.0 + z],
            ));
        }
        let views: Vec<_> = points.into_iter().map(|view| (0.0, view)).collect();
        let pictures = place.draw_states(&views, &[State::Looks([20.0, -10.0])]);
        let seen: Vec<_> = pictures
            .iter()
            .map(|picture| picture.at(0.0, 0.0))
            .collect();
        assert_colors(&seen, &turned);
    }
}

#[test]
fn parts_of_a_texture_glow() {
    let place = Place::plain();
    let share = 100.0 / 255.0;
    let half: Color = [120, 100, 80];
    let [r, g, b] = half;
    place.paint("half", |_, _| [r, g, b, 100]);
    place.paint("mask", |_, _| [100, 100, 100, 255]);
    place.paint("mask_in_alpha", |_, _| [255, 255, 255, 100]);
    let glowing = |light: [f32; 3], tint: [f32; 3]| {
        let mixed = [0, 1, 2].map(|n| light[n] * (1.0 - share) + tint[n] * share);
        in_light(half, mixed)
    };
    let tint = [0.25, 0.5, 1.0];
    let text = "LightmappedGeneric { $basetexture test/half $selfillum 1 \
                $selfillumtint \"[.25 .5 1]\" }";
    place.material("floor", text);
    // The mask of a sticker is the alpha of another texture, and that of a model its color.
    place.paint("poster", |_, _| [r, g, b, 200]);
    let text = "DecalBaseTimesLightmapAlphaBlendSelfIllum { $basetexture test/poster \
                $selfillumtexture test/mask_in_alpha }";
    place.material("poster", text);
    // A sticker has the light of its wall.
    place.light_up(&["wall"]);
    let text = "VertexLitGeneric { $basetexture test/half $selfillum 1 $selfillummask test/mask }";
    place.material_of_models(text);

    let mut file = map();
    file.embedded.clear();
    file.static_props = static_props(&[Prop::new(CRATE, [110.0, 140.0, 0.0])]);
    let on_wall = Sticker::new(
        POSTER,
        [400.0, 0.0, 160.0],
        [0.0, 1.0, 0.0],
        [-1.0, 0.0, 0.0],
    );
    file.lumps[OVERLAYS] = stickers(&[on_wall]);
    place.map(&file);
    let floor = [336.0, 208.0, 0.0];
    let seen = place.see(&[
        ([336.0, 208.0, 30.0], [336.0, 208.0, 0.0]),
        ([400.0, 30.0, 160.0], [400.0, 0.0, 160.0]),
        ([34.0, 148.0, 24.0], [94.0, 148.0, 24.0]),
    ]);
    let light = light_of_map(on_wall.origin, on_wall.normal);
    let expected = [
        glowing(light_of_map(floor, UP), tint),
        mix(
            in_light(WALL, light),
            glowing(light, [1.0; 3]),
            200.0 / 255.0,
        ),
        glowing(ambient(1), [1.0; 3]),
    ];
    assert_colors(&seen, &expected);
}

#[test]
fn two_textures_multiply_each_other_and_modulated_ones_what_is_behind() {
    let place = Place::plain();
    let other: Color = [250, 120, 60];
    place.paint(
        "other",
        |x, _| if x < 0.5 { [255; 4] } else { opaque(other) },
    );
    let product = |a: Color, b: Color| {
        [0, 1, 2].map(|n| (f32::from(a[n]) * f32::from(b[n]) / 255.0).round() as u8)
    };
    // The floor has 16 units for each repeat, and the second texture only a half.
    let transform = "$texture2transform \"center 0 0 scale 2 1 rotate 0 translate 0 0\"";
    let points = [
        ([296.0, 150.0, 20.0], [290.0, 150.0, 0.0]),
        ([300.0, 150.0, 20.0], [294.0, 150.0, 0.0]),
        ([304.0, 150.0, 20.0], [298.0, 150.0, 0.0]),
    ];
    for (settings, scaled, factor) in [
        ("", false, 1.0),
        (transform, true, 1.0),
        ("$mod2x 1", false, 2.0),
    ] {
        let text = format!(
            "UnlitTwoTexture {{ $basetexture test/floor $texture2 test/other {settings} }}"
        );
        place.material("floor", &text);
        let expected = points.map(|(_, [x, ..])| {
            let u: f32 = x / if scaled { 8.0 } else { 16.0 };
            let second = if u.rem_euclid(1.0) < 0.5 {
                [255; 3]
            } else {
                other
            };
            in_light(product(FLOOR, second), [factor; 3])
        });
        assert_colors(&place.see(&points), &expected);
    }

    place.material("floor", "UnlitGeneric { $basetexture test/floor }");
    place.paint("stain", |_, _| opaque(other));
    place.material("stain", "Modulate { $basetexture test/stain }");
    place.stickers(&[Sticker::new(
        STAIN,
        [300.0, 150.0, 0.0],
        UP,
        [1.0, 0.0, 0.0],
    )]);
    let seen = place.see(&[([300.0, 149.9, 50.0], [300.0, 150.0, 0.0])]);
    assert_colors(&seen, &[product(FLOOR, other)]);
}

/// A map in which something switches a lamp has to look like one that started that way: walls with
/// and without normals, a model that never moves, one that stands and one that waves.
#[test]
fn a_switched_lamp_changes_the_picture() {
    let mut place = Place::plain();
    place.light_up(&["wall"]);
    place.paint("bumps", |_, _| [230, 128, 200, 255]);
    let text = "LightmappedGeneric { $basetexture test/brick $bumpmap test/bumps }";
    place.material("brick", text);
    place.material_of_models("VertexLitGeneric { $basetexture test/moss }");
    let write = |keys: &str| {
        let mut file = map();
        file.embedded.clear();
        file.static_props = static_props(&[Prop::new(CRATE, [110.0, 160.0, 20.0])]);
        let lamp = LampFile::new([40.0, 160.0, 90.0], [0.6, 0.4, 0.2]);
        file.lumps[WORLDLIGHTS] = lamps(&[LampFile { style: 1, ..lamp }]);
        let thing = |y: u32, keys: &str| {
            format!("\"model\" \"{PUPPET}\"\n\"origin\" \"110 {y} 20\"\n\"classname\" {keys}")
        };
        let entities = [
            format!("\"classname\" \"light\"\n\"targetname\" \"a\"\n\"style\" \"1\"\n{keys}"),
            thing(220, "\"npc_manhack\""),
            thing(260, "\"prop_dynamic\"\n\"DefaultAnim\" \"wave\""),
        ];
        let text = entities.map(|pairs| format!("{{\n{pairs}\n}}\n")).concat();
        add_entities(&mut file, &text);
        place.map(&file);
    };
    let at = |y: f32, z: f32| look([60.0, y, z], [90.0, y, z]);
    let views = [
        look([300.0, 150.0, 200.0], [300.0, 150.1, 256.0]),
        look([112.0, 47.9, 60.0], [112.0, 48.0, 32.0]),
        at(155.0, 45.0),
        at(220.0, 48.0),
        at(260.0, 48.0),
    ];
    let views = views.map(|view| (0.5, view));
    let keys = [(true, ""), (false, ""), (true, "az")];
    let expected = keys.map(|(is_on, pattern)| {
        let flags = u32::from(!is_on);
        write(&format!(
            "\"spawnflags\" \"{flags}\"\n\"pattern\" \"{pattern}\""
        ));
        place.draw_states(&views, &[State::Start])
    });
    // It starts dark and is switched on, off, and to one half.
    write("\"spawnflags\" \"1\"");
    let states = [
        State::Start,
        State::Lamps(true, ""),
        State::Lamps(false, ""),
        State::Lamps(true, "az"),
    ];
    let wanted = [1, 0, 1, 2];
    for baseline in [false, true] {
        place.options.baseline = baseline;
        let seen = place.draw_states(&views, &states);
        for (state, seen) in seen.chunks(views.len()).enumerate() {
            for (view, (seen, expected)) in seen.iter().zip(&expected[wanted[state]]).enumerate() {
                // Other filters make other edges.
                let is_same = if baseline {
                    is_near(&seen.at(0.0, 0.0), &expected.at(0.0, 0.0))
                } else {
                    is_near(&seen.pixels, &expected.pixels)
                };
                assert!(is_same, "{baseline}, state {state}, view {view}");
            }
        }
    }
    // Every view shows something that it lights.
    for (view, (on, off)) in expected[0].iter().zip(&expected[1]).enumerate() {
        assert!(!is_near(&on.at(0.0, 0.0), &off.at(0.0, 0.0)), "{view}");
    }
}

#[path = "pictures/air.rs"]
mod air;
#[path = "pictures/rays.rs"]
mod rays;

/// The test map with its door as a screen, whose camera looks at a wall and the floor in front of it.
fn with_camera(more: &str) -> MapFile {
    let door = "\"classname\" \"func_door\"\n\"targetname\" \"door\"";
    let monitor = "\"classname\" \"func_monitor\"\n\"target\" \"camera\"";
    let mut file = map();
    file.embedded.clear();
    file.static_props = static_props(&[]);
    let text = String::from_utf8(file.lumps[ENTITIES].clone()).unwrap();
    assert!(text.contains(door));
    file.lumps[ENTITIES] = text.replace(door, monitor).into_bytes();
    add_entities(
        &mut file,
        "{\n\"classname\" \"point_camera\"\n\"targetname\" \"camera\"\n\
         \"origin\" \"380 340 8\"\n\"angles\" \"0 90 0\"\n\"FOV\" \"90\"\n}\n",
    );
    add_entities(&mut file, more);
    file
}

/// Two points of the screen for each state: near the upper edge of the picture, and near the lower one.
fn see_screen(place: &Place, states: &[State]) -> Vec<Color> {
    // It is repeated every 16 units.
    let views = [62.0, 50.0].map(|z| (0.0, look([30.0, 152.0, z], [10.0, 152.0, z])));
    let pictures = place.draw_states(&views, states);
    let middle = |picture: &Picture| picture.at(0.0, 0.0);
    pictures.iter().map(middle).collect()
}

#[test]
fn a_screen_shows_what_its_camera_sees() {
    const BLACK: Color = [0; 3];
    let place = Place::plain();
    place.map(&with_camera(""));
    let states = [State::NoFilm, State::Start, State::NoFilm];
    let see = |place: &Place| see_screen(place, &states);
    place.material("brick", "UnlitGeneric { $basetexture _rt_Camera }");
    let expected = [[BLACK; 2], [WALL, FLOOR], [WALL, FLOOR]];
    assert_colors(&see(&place), expected.as_flattened());
    let weak = Place {
        options: Options {
            baseline: true,
            ..CHECKED
        },
        ..place
    };
    assert_colors(&see(&weak), expected.as_flattened());
    let place = Place {
        options: CHECKED,
        ..weak
    };

    // Without a picture nothing is added to the wall behind the screen.
    let text = "UnlitTwoTexture { $basetexture _rt_Camera $additive 1 $color \"[.5 .5 .5]\" }";
    place.material("brick", text);
    let half = 0.5_f32.powf(1.0 / 2.2);
    let with = |color: Color| {
        let sum = |n: usize| f32::from(WALL[n]) + half * f32::from(color[n]);
        [0, 1, 2].map(|n| sum(n).min(255.0) as u8)
    };
    let shown = [with(WALL), with(FLOOR)];
    let expected = [[WALL; 2], shown, shown];
    assert_colors(&see(&place), expected.as_flattened());

    // Three layers of a screen add their light, and not the numbers of the display: that would be white.
    let text = "UnlitTwoTexture { $basetexture _rt_Camera $additive 1 $color \"[.04 .04 .04]\" }";
    place.material("brick", text);
    let layer = "{\n\"classname\" \"func_monitor\"\n\"target\" \"camera\"\n\"model\" \"*1\"\n}\n";
    place.map(&with_camera(&layer.repeat(2)));
    let three = 0.12_f32.powf(1.0 / 2.2);
    let with = |color: Color| {
        let sum = |n: usize| f32::from(WALL[n]) + three * f32::from(color[n]);
        [0, 1, 2].map(|n| sum(n).min(255.0) as u8)
    };
    assert_colors(&see(&place)[2..4], &[with(WALL), with(FLOOR)]);
    place.map(&with_camera(""));

    // Grey, and in the color of an old tube.
    let text = "MonitorScreen { $basetexture _rt_Camera $saturation 0 $tint \"[1 0 1]\" }";
    place.material("brick", text);
    let seen = see(&place);
    for color in &seen[2..] {
        assert!(color[1] == 0 && color[0] > 60, "{seen:?}");
        assert!(color[0].abs_diff(color[2]) <= TOLERANCE, "{seen:?}");
    }
}

/// The glow of a lamp is flat: turned to the player, the camera would see nothing but its edge.
#[test]
fn lights_in_the_picture_of_a_camera_are_turned_to_it() {
    let place = Place::plain();
    place.material("brick", "UnlitGeneric { $basetexture _rt_Camera }");
    place.paint("glow", |_, _| [0, 255, 0, 255]);
    let name = format!("{GAME}/Materials/sprites/glow.vmt");
    write_file(
        &place.dir.path().join(name),
        "Sprite { $basetexture test/glow }",
    );
    let glow = "{\n\"classname\" \"env_sprite\"\n\"model\" \"sprites/glow.spr\"\n\
                \"origin\" \"380 370 8\"\n\"rendermode\" \"9\"\n}\n";
    place.map(&with_camera(glow));
    let green = |color: Color| [color[0], 255, color[2]];
    assert_colors(
        &see_screen(&place, &[State::Start]),
        &[WALL, FLOOR].map(green),
    );
}

/// Without a second picture: as it is, turned around, and half way between.
#[test]
fn a_picture_can_be_mixed_with_nothing() {
    let place = Place::plain();
    let views = [([400.0, 250.0, 160.0], [400.0, 0.0, 160.0])];
    let views = views.map(|(from, to)| (0.0, look(from, to)));
    let blend = |modes, share| {
        State::Blend(Blend {
            modes,
            share,
            has_second: false,
        })
    };
    let states = [
        State::Start,
        blend([0, 6], 0.3),
        blend([1, 1], 1.0),
        blend([1, 6], 0.25),
        blend([3, 3], 1.0),
        blend([5, 5], 1.0),
        State::Start,
    ];
    let seen = place.draw_states(&views, &states);
    let seen: Vec<_> = seen.iter().map(|picture| picture.at(0.2, 0.0)).collect();
    let negative = WALL.map(|part| 255 - part);
    // Its middle greys give way to what is not there.
    let [r, g, b] = WALL.map(f32::from);
    let bright = (0.299 * r + 0.587 * g + 0.114 * b) / 255.0;
    let grey = (bright * (2.0 * bright - 1.0).abs() * 255.0).round() as u8;
    let steps = WALL.map(|part| (f32::from(part) / 85.0).round() as u8 * 85);
    let expected = [
        WALL,
        WALL,
        negative,
        mix(negative, WALL, 0.25),
        [grey; 3],
        steps,
        WALL,
    ];
    assert_colors(&seen, &expected);
}

/// Each way of mixing by its formula, with a second picture as large as the first.
#[test]
fn two_pictures_are_mixed_by_their_brightness() {
    // The door in front of the wall at x = 0.
    const DOOR: usize = 2;
    let place = Place::plain();
    let views = [(0.0, look([400.0, 250.0, 160.0], [400.0, 0.0, 160.0]))];
    let below = look([400.0, 250.0, 60.0], [400.0, 251.0, 0.0]);
    let door = look([100.0, 150.0, 60.0], [0.0, 150.0, 60.0]);
    let only = |mode| Blend {
        modes: [mode; 2],
        share: 1.0,
        has_second: true,
    };
    let mut states: Vec<_> = (0..10)
        .map(|mode| State::Second(only(mode), below, 0))
        .collect();
    states.extend([0, DOOR].map(|hides| State::Second(only(7), door, hides)));
    // It stays black where nothing is told about it.
    states.push(State::Blend(Blend {
        has_second: false,
        ..only(7)
    }));
    let seen = place.draw_states(&views, &states);
    let seen: Vec<_> = seen.iter().map(|picture| picture.at(0.2, 0.0)).collect();

    let [a, b] = [WALL, FLOOR].map(|color| color.map(|part| f32::from(part) / 255.0));
    let grey = |[r, g, b]: [f32; 3]| 0.299 * r + 0.587 * g + 0.114 * b;
    let (bright, other) = (grey(a), grey(b));
    let window = 1.0 - (2.0 * bright - 1.0).abs();
    let mix = |from: f32, to: f32, share: f32| from + (to - from) * share;
    let formulas: [&dyn Fn(usize) -> f32; 10] = [
        &|n| a[n] * (1.5 - other).min(1.0),
        &|n| 1.0 - a[n] + other,
        &|n| bright * b[n],
        &|n| mix(bright, b[n], window),
        &|n| mix(a[n], b[n], window),
        &|n| b[n],
        &|n| a[n] + b[n],
        &|n| b[n],
        &|n| a[n],
        &|n| mix(a[n], b[n], other),
    ];
    let color = |formula: &dyn Fn(usize) -> f32| -> Color {
        [0, 1, 2].map(|n| (formula(n).min(1.0) * 255.0).round() as u8)
    };
    let mut expected: Vec<_> = formulas.iter().map(|formula| color(formula)).collect();
    expected.extend([BRICK, WALL, [0; 3]]);
    assert_colors(&seen, &expected);
}

/// `docs/behaviour/opening.md`, 4.2.
#[test]
fn lamps_that_move_shine_on_everything_near() {
    let place = Place::plain();
    place.light_up(&["wall"]);
    // Straight above it on the wall at y = 0, and 40 units aside.
    let point = [400.0, 0.0, 160.0];
    let views = [point, [440.0, 0.0, 160.0]];
    let views = views.map(|to| (0.0, look([to[0], 60.0, to[2]], to)));
    let shine = Shine {
        place: Vec3::new(400.0, 30.0, 160.0),
        reach: 120.0,
        color: [1.0, 0.5, 0.0],
        strength: 2.0,
        style: 0,
        cone: None,
        lights: [true; 2],
    };
    let narrow = Shine {
        cone: Some((Vec3::NEG_Y, 30.0)),
        ..shine
    };
    let away = Shine {
        cone: Some((Vec3::Y, 30.0)),
        ..shine
    };
    let only_models = Shine {
        lights: [false, true],
        ..shine
    };
    let (all, both) = ([shine], [away, only_models, narrow]);
    let states = [
        State::Start,
        State::Moving(&all),
        State::Moving(&both),
        State::Start,
    ];
    let seen = place.draw_states(&views, &states);
    let seen: Vec<_> = seen.iter().map(|picture| picture.at(0.0, 0.0)).collect();
    let up = [0.0, 1.0, 0.0];
    let light = |x: f64| light_of_map([x, 0.0, 160.0], up);
    let color = [1.0, 0.5_f32.powf(2.2), 0.0];
    let with = |x: f64, share: f32| {
        let light = light(x);
        in_light(WALL, [0, 1, 2].map(|n| light[n] + 2.0 * color[n] * share))
    };
    // 30 of 120 units away, and 50 at a slant.
    let (near, aside) = (1.0 - 30.0 / 120.0, (1.0 - 50.0 / 120.0) * 0.6);
    let expected = [
        [with(400.0, 0.0), with(440.0, 0.0)],
        [with(400.0, near), with(440.0, aside)],
        [with(400.0, near), with(440.0, 0.0)],
        [with(400.0, 0.0), with(440.0, 0.0)],
    ];
    assert_colors(&seen, expected.as_flattened());
}

/// Water is drawn first of all, and it mirrors the screen: that must not read a picture before there is one, as in
/// the first moment of `d1_canals_07`.
#[test]
fn water_can_mirror_a_screen_that_has_no_picture_yet() {
    let place = Place::plain();
    place.map(&with_camera(""));
    place.material("brick", "UnlitGeneric { $basetexture _rt_Camera }");
    place.material("water", "Water { $fogcolor \"{40 60 120}\" }");
    let views = [(0.0, look([400.0, 156.0, 20.0], [400.0, 0.0, -66.0]))];
    for state in [State::Start, State::NoFilm] {
        // It fails if the validation layer finds a mistake.
        place.draw_states(&views, &[state]);
    }
}
