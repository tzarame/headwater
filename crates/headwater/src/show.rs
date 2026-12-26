//! Loading a map and everything of it that is seen and heard, and drawing it into a file.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::rc::Rc;

use glam::{DAffine3, DQuat, DVec3, Vec3};
use headwater_files::Game;
use headwater_formats::bsp::Map;
use headwater_game::{Dust, Game as Logic, Luggage, Strike};
use headwater_movement::{PLACEHOLDERS, Player};
use headwater_render::{
    Gpu, Options, PictureRenderer, RayLevel, films, pixel, second, sees, set_zoom,
};
use headwater_sound::{Floors, Sounds, Stage};
use headwater_world::arms::Arsenal;
use headwater_world::chance::share;
use headwater_world::figures::{Figures, Frame};
use headwater_world::geometry::Geometry;
use headwater_world::items;
use headwater_world::marks::Marks;
use headwater_world::materials::Materials;
use headwater_world::models::Models;
use headwater_world::particles::{self, Source};
use headwater_world::pieces;
use headwater_world::placement::{self, View};
use headwater_world::solid::Solids;
use headwater_world::talk;
use headwater_world::timing::Timing;

use crate::log::Log;
use crate::play::Start;
use crate::preferences::{is_language, read_size};

const SIZE: [u32; 2] = [1280, 720];

#[derive(Debug, Default, PartialEq)]
pub struct Settings {
    position: Option<[f32; 3]>,
    /// Pitch and yaw.
    look: Option<[f32; 2]>,
    pub size: Option<[u32; 2]>,
    pub is_fullscreen: bool,
    /// Every signal between things of the map gets a line in the log.
    logs_signals: bool,
    /// 100 if not given. With 0 nothing is read or played.
    pub volume: Option<u8>,
    /// Language of the text for what people say, `None` without any.
    pub captions: Option<String>,
    /// Shows what shiny things reflect with rays, if the graphics card can.
    pub rays: bool,
    pub options: Options,
}

impl Settings {
    /// `None` if something is not understood.
    pub fn read(args: &[OsString]) -> Option<Self> {
        let mut settings = Self::default();
        let mut args = args.iter().map(|arg| arg.to_str());
        while let Some(arg) = args.next() {
            match arg? {
                "--at" => settings.position = Some(numbers(args.next()??, ',')?),
                "--look" => settings.look = Some(numbers(args.next()??, ',')?),
                "--size" => settings.size = Some(read_size(args.next()??)?),
                "--fullscreen" => settings.is_fullscreen = true,
                "--signals" => settings.logs_signals = true,
                "--volume" => {
                    let volume = args.next()??.parse().ok()?;
                    settings.volume = Some(volume).filter(|volume| *volume <= 100);
                    settings.volume?;
                }
                "--no-sound" => settings.volume = Some(0),
                "--captions" => {
                    let language = args.next()??;
                    settings.captions = is_language(language).then(|| language.to_owned());
                    settings.captions.as_ref()?;
                }
                "--rays" => settings.rays = true,
                "--baseline" => settings.options.baseline = true,
                "--no-reflections" => settings.options.is_dull = true,
                "--validate" => settings.options.validate = true,
                _ => return None,
            }
        }
        let is_finite = |values: &[f32]| values.iter().all(|value| value.is_finite());
        let is_usable = settings.position.is_none_or(|values| is_finite(&values))
            && settings.look.is_none_or(|values| is_finite(&values));
        is_usable.then_some(settings)
    }

    /// Whether a game begins in the map. Whoever chooses a place does not begin one: that would soon
    /// lead away from there.
    pub fn begins(&self) -> bool {
        self.position.is_none()
    }

    pub fn start(&self, map: &Map, log: &mut Log) -> Start {
        let mut start = start_of(map);
        if let Some(position) = self.position {
            start = Start {
                view: View {
                    position: position.into(),
                    ..start.view
                },
                is_exact: true,
                is_flying: false,
            };
        } else if start.is_flying {
            let warning = "the map has no starting place, the view is from its middle";
            log.warn(&[warning.to_owned()]);
        }
        if let Some([pitch, yaw]) = self.look {
            start.view.angles = [pitch, yaw, 0.0];
        }
        start
    }
}

/// Where the player begins if nobody chooses another place.
pub fn start_of(map: &Map) -> Start {
    let eyes = |feet| feet + glam::Vec3::Z * PLACEHOLDERS.standing_eyes as f32;
    match placement::start(map) {
        Some((feet, angles)) => Start {
            view: View {
                position: eyes(feet),
                angles,
            },
            is_exact: false,
            is_flying: false,
        },
        None => Start {
            view: placement::middle(map),
            is_exact: false,
            is_flying: true,
        },
    }
}

/// Exactly `N` numbers.
fn numbers<T: std::str::FromStr, const N: usize>(text: &str, separator: char) -> Option<[T; N]> {
    let numbers: Option<Vec<T>> = text
        .split(separator)
        .map(|number| number.trim().parse().ok())
        .collect();
    numbers?.try_into().ok()
}

/// Everything about a map that is needed to draw it and to play in it.
pub struct Loaded {
    pub geometry: Geometry,
    pub materials: Materials,
    pub models: Models,
    pub map: Rc<Map>,
    /// What everything is made of, for sounds and marks.
    pub floors: Rc<Floors>,
    pub logic: Logic,
    /// `None` if the map begins, and does not go on.
    pub player: Option<Player>,
    pub sounds: Option<Sounds>,
}

/// A map for a picture, and where the player starts in it.
fn load(
    game: &mut Game,
    name: &OsStr,
    settings: &Settings,
    log: &mut Log,
) -> Result<(Loaded, Start), String> {
    let map = open(game, name, log)?;
    let start = settings.start(&map, log);
    let is_new = settings.begins();
    let beginning = Beginning {
        begin: |map, solids| Logic::new(map, solids, is_new),
        state: None,
    };
    Ok((
        furnish(game, map, settings, None, log, beginning, |_| {}),
        start,
    ))
}

pub fn open(game: &mut Game, name: &OsStr, log: &mut Log) -> Result<Map, String> {
    let map = game.open_map(name);
    log.warn(&game.take_warnings());
    let mut map = map?;
    items::add_patterns(&mut map);
    log.warn(&pieces::add_patterns(game, &mut map));
    talk::add_scenes(game, &mut map);
    if let Some(path) = game.map_path() {
        log.write(&format!("map: {}, {}", name.display(), path.display()));
    }
    Ok(map)
}

/// How the logic of a map is made.
pub struct Beginning<'a, F: FnOnce(Rc<Map>, Solids) -> Logic> {
    pub begin: F,
    /// If it does not fit, the map begins, and the log tells why.
    pub state: Option<State<'a>>,
}

/// From where a map goes on.
#[derive(Clone, Copy)]
pub struct State<'a> {
    pub logic: &'a [u8],
    /// The player comes back from another map with this. Otherwise the player is there, as in a save.
    pub way: Option<(&'a Luggage, &'a Player)>,
}

/// Loads everything that belongs to a map that was just opened. Without a `stage` nothing is heard.
/// `tell` hears after each part how much is done, from 0 to 1.
pub fn furnish(
    game: &Game,
    mut map: Map,
    settings: &Settings,
    stage: Option<Stage>,
    log: &mut Log,
    beginning: Beginning<impl FnOnce(Rc<Map>, Solids) -> Logic>,
    mut tell: impl FnMut(f32),
) -> Loaded {
    tell(0.2);
    let models = Models::load(game, &map);
    log.warn(&models.warnings);
    tell(0.4);
    let materials = Materials::load(game, &map, &models);
    log.warn(&game.take_warnings());
    log.warn(&materials.warnings);
    tell(0.6);
    let geometry = Geometry::new(&map, &models, &materials);
    log.warn(&geometry.warnings);
    let mut solids = Solids::new(&map, &models);
    log.warn(&std::mem::take(&mut solids.warnings));
    let timing = Timing::load(game, &map, &models);
    log.warn(&timing.warnings);
    log.warn(&game.take_warnings());
    if geometry.light.changing.is_empty() {
        // It is part of `geometry` now, and no lamp can change it.
        map.light = Vec::new();
    }
    let map = Rc::new(map);
    // Before the logic takes the bodies.
    let floors = Rc::new(Floors::new(&map, &models, &materials, &mut solids));
    let arms = models.arsenal.clone();
    let mut timing = Some(timing);
    let resumed = beginning.state.and_then(|state| {
        let (map, solids, timing) = (map.clone(), solids.clone(), timing.take()?);
        let (arms, logic) = (arms.clone(), state.logic);
        let resumed = match state.way {
            None => Logic::restore(map, solids, timing, arms, logic),
            Some((luggage, player)) => {
                Logic::come_back(map, solids, timing, arms, logic, luggage, player)
            }
        };
        let tell = |reason| log.warn(&[format!("the map begins anew, not as it was: {reason}")]);
        resumed.map_err(tell).ok()
    });
    let (mut logic, player) = match resumed {
        Some((logic, player)) => {
            let time = logic.time(1.0);
            log.write(&format!("the map goes on as it was after {time:.2} s"));
            (logic, Some(player))
        }
        None => {
            let mut logic = (beginning.begin)(map.clone(), solids);
            logic.learn(timing.unwrap_or_else(|| Timing::load(game, &map, &models)));
            logic.arms = arms;
            (logic, None)
        }
    };
    logic.is_traced = settings.logs_signals;
    tell(0.8);
    let sounds = stage.map(|stage| {
        let sounds = Sounds::new(stage, game, &map, &models, floors.clone(), &logic);
        log.warn(&game.take_warnings());
        log.warn(&sounds.warnings);
        sounds.notes.iter().for_each(|note| log.write(note));
        sounds
    });
    Loaded {
        geometry,
        materials,
        models,
        map,
        floors,
        logic,
        player,
        sounds,
    }
}

/// Leaves a mark where something was struck.
pub fn mark(marks: &mut Marks, arsenal: &Arsenal, floors: &Floors, strike: &Strike) {
    let bearer = strike.thing.map(|(id, entity)| (id, entity, strike.at));
    let wall = (strike.place.as_vec3(), strike.normal.as_vec3());
    // Always the same for the same blow, and different for others.
    let seed = strike.place.dot(DVec3::new(1.0, 3.0, 7.0));
    let chances = [1, 2].map(|salt| share(seed, salt).into());
    let surface = (floors.struck(strike), strike.leaves);
    marks.add_from(arsenal, wall, bearer, surface, chances);
}

/// Blood, sparks, dust and crumbs that fly from where something was struck.
pub fn spray(figures: &mut Figures, arsenal: &Arsenal, floors: &Floors, strike: &Strike, now: f64) {
    // What is painted there does not come from a blow.
    if strike.leaves.is_some() {
        return;
    }
    let surface = floors.struck(strike);
    let particles = &mut figures.particles;
    if let Some(effect) = particles::of_blow(surface) {
        if strike.thing.is_some() {
            particles.burst(Source::new(effect, strike.back(), now));
        }
    } else if strike.is_bullet {
        let (effects, share) = particles::of_bullet(&arsenal.marks.letter(surface));
        let turn = DQuat::from_rotation_arc(DVec3::Z, strike.normal);
        let place = DAffine3::from_rotation_translation(turn, strike.place);
        let tint = floors.color(strike) * share;
        for (effect, size) in effects {
            particles.burst(Source {
                size: *size,
                tint,
                ..Source::new(effect, place, now)
            });
        }
    }
}

/// Dust that flies up. That of a floor is lighter than it, or nobody would see it there
/// (`docs/behaviour/enemies.md`, 13.9).
pub fn raise(figures: &mut Figures, floors: &Floors, dust: &Dust, since: f64) {
    const LIGHTER: f32 = 1.4;
    let floor = dust.floor.map(|floor| floors.shade(&floor) * LIGHTER);
    let floor = floor.map(|floor| floor.min(Vec3::ONE));
    figures.particles.burst(Source {
        size: dust.size,
        tint: dust.color * floor.unwrap_or(Vec3::ONE),
        ..Source::new(dust.effect, dust.place, since)
    });
}

/// What there is to draw of the things of the map, seen from here. It has to be drawn next, because the
/// glasses of the suit change what all pictures show.
pub fn frame(
    figures: &mut Figures,
    logic: &Logic,
    share: f64,
    view: &View,
    size: [u32; 2],
) -> Frame {
    let zoom = logic.zoom(share);
    set_zoom(zoom.field, zoom.share);
    let is_near = |center, radius| sees(view, size, center, radius);
    let film = match logic.second_view(share) {
        Some(lens) => {
            let (lens, shape) = second(lens, size);
            Some(figures.look_through(&lens, shape, logic.fog(), films))
        }
        None => figures.film(
            logic.showings(share),
            logic.fog(),
            (view.position, pixel(size)),
            is_near,
            films,
        ),
    };
    let is_seen = |center, radius| {
        is_near(center, radius) || film.is_some_and(|film| films(&film, center, radius))
    };
    figures.eyes = view.position;
    figures.switch(logic.lamps());
    let now = logic.time(share);
    let mut frame = figures.frame(logic.placed(share), now, is_seen);
    frame.film = film;
    frame.blend = logic.blend(share);
    figures.add_shines(&mut frame, logic.shines(share));
    let hides = |eyes, lamp, near| logic.hides(eyes, lamp, near);
    figures.move_particles(logic.flames(share), view.position, now);
    figures.for_each_view(
        &mut frame,
        (view, pixel(size)),
        |figures, frame, view, pixel| {
            figures.add_air(frame, logic.fog(), view, pixel, now, hides);
            figures.add_blasts(frame, logic.blasts(), view, now);
            let beams = logic.beams().map(|ends| ends.map(|end| end.as_vec3()));
            figures.add_beams(frame, beams, view, now);
            let balls = logic.balls();
            let balls = balls.map(|(place, velocity)| (place.as_vec3(), velocity.as_vec3()));
            figures.add_balls(frame, balls, view);
            if let Some(place) = logic.laser() {
                figures.add_laser(frame, place.as_vec3(), view, pixel);
            }
            figures.add_wakes(frame, logic.wakes(), now);
            let flashes = logic.cannon_flashes(share);
            figures.add_cannons(frame, flashes, logic.traces(), view, now);
            figures.add_particles(frame, view, is_seen);
        },
    );
    if let Some(density) = logic.stars() {
        figures.add_stars(&mut frame, density, view, now);
    }
    frame.beam = logic.beam(view, share);
    if let Some(held) = logic.in_hands(share) {
        figures.add_hands(&mut frame, held, view, now);
    }
    frame
}

/// Writes down what the things of the map had to say.
pub fn log_signals(logic: &mut Logic, log: &mut Log) {
    log.warn(&std::mem::take(&mut logic.warnings));
    for note in std::mem::take(&mut logic.notes) {
        log.write(&note);
    }
}

pub fn say_card(gpu: &Gpu, log: &mut Log) -> String {
    let textures = if gpu.uses_compressed_textures {
        "compressed"
    } else {
        "unpacked"
    };
    let card = format!("{}, textures {textures}", gpu.name);
    log.say(&format!("graphics card: {card}"));
    card
}

/// Runs `draw` and then fails if the validation layer found mistakes, also those that show only
/// when everything is closed.
pub fn validated(draw: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    draw()?;
    match headwater_render::validation_errors() {
        0 => Ok(()),
        count => Err(format!("Vulkan was used wrongly, mistakes found: {count}")),
    }
}

/// Saves one picture without opening a window.
pub fn save_picture(
    game: &mut Game,
    map: &OsStr,
    file: &Path,
    settings: &Settings,
    log: &mut Log,
) -> Result<(), String> {
    validated(|| {
        let (loaded, start) = load(game, map, settings, log)?;
        let gpu = Rc::new(Gpu::open(settings.options, None)?);
        say_card(&gpu, log);
        let size = settings.size.unwrap_or(SIZE);
        let mut renderer = PictureRenderer::new(&gpu, &loaded.geometry, &loaded.materials, size)?;
        log.warn(renderer.warnings());
        let mut figures = Figures::new(&loaded.map, loaded.models, &loaded.geometry);
        if settings.rays {
            match renderer.set_rays(RayLevel::All) {
                Ok(()) => figures.set_rays(true),
                Err(reason) => log.warn(&[format!("no rays: {reason}")]),
            }
        }
        let view = &start.view;
        let frame = frame(&mut figures, &loaded.logic, 1.0, view, size);
        let pixels = renderer.draw(view, frame)?;
        write_png(file, size, &pixels)
            .map_err(|error| format!("cannot write {}: {error}", file.display()))?;
        println!("saved {}", file.display());
        Ok(())
    })
}

fn write_png(file: &Path, [width, height]: [u32; 2], pixels: &[u8]) -> Result<(), String> {
    let output = File::create(file).map_err(|error| error.to_string())?;
    let mut encoder = png::Encoder::new(BufWriter::new(output), width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let write = |encoder: png::Encoder<_>| {
        let mut writer = encoder.write_header()?;
        writer.write_image_data(pixels)?;
        writer.finish()
    };
    write(encoder).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use headwater_test_game::rig::PUPPET;
    use headwater_test_game::{CRATE, GAME, MAP, map, temporary, write_file};

    use std::time::Duration;

    use super::*;
    use crate::play::Session;

    fn read(text: &str) -> Option<Settings> {
        let args: Vec<_> = text.split_whitespace().map(OsString::from).collect();
        Settings::read(&args)
    }

    #[test]
    fn settings_are_read_or_refused() {
        let settings = read(
            "--at -1.5,2,3 --look 10,-90 --size 640x480 --baseline --signals --no-reflections --rays",
        )
        .unwrap();
        assert_eq!(settings.position, Some([-1.5, 2.0, 3.0]));
        assert_eq!(settings.look, Some([10.0, -90.0]));
        assert_eq!(settings.size, Some([640, 480]));
        assert!(settings.options.baseline && !settings.options.validate);
        assert!(settings.logs_signals && settings.options.is_dull && settings.rays);
        assert_eq!(read(""), Some(Settings::default()));
        assert_eq!(read("--volume 40").unwrap().volume, Some(40));
        assert_eq!(read("--no-sound").unwrap().volume, Some(0));
        let captions = read("--captions russian").unwrap().captions;
        assert_eq!(captions.as_deref(), Some("russian"));
        for text in [
            "--at",
            "--at 1,2",
            "--at 1,2,3,4",
            "--at 1,2,NaN",
            "--look 1,inf",
            "--size 640",
            "--size 0x480",
            "--size -1x5",
            "--volume",
            "--volume 101",
            "--volume -1",
            "--captions",
            "--captions ../secret",
            "--unknown",
            "file",
        ] {
            assert_eq!(read(text), None, "{text}");
        }
    }

    /// Scenario "Вокзал с людьми" of `openspec/changes/living-map/specs/map-objects/spec.md`: maps
    /// hold people above the floor or a little below it.
    #[test]
    fn people_stand_on_the_floor_and_others_stay_where_they_are() {
        let dir = temporary();
        let mut file = map();
        // Those of the map itself come first.
        let first = Map::read(&file.encode()).unwrap().entities.len();
        file.lumps[0].pop();
        // The floor is at 0, the steps nearby at 48, and the room is 256 high.
        for (class, origin) in [
            ("npc_someone", "300 150 40"),
            ("npc_someone", "300 150 -4"),
            ("npc_someone", "160 50 60"),
            ("npc_someone", "300 150 200"),
            ("npc_manhack", "60 150 40"),
            ("prop_dynamic", "60 190 40"),
            // A crate of 32 units, someone above it, and someone inside of it.
            ("prop_physics", "400 150 0"),
            ("npc_someone", "400 150 50"),
            ("npc_someone", "400 150 10"),
        ] {
            let model = if class == "prop_physics" {
                CRATE
            } else {
                PUPPET
            };
            // Bit 8: the crate does not fall into the pool below it.
            let entity = format!(
                "{{\n\"classname\" \"{class}\"\n\"model\" \"{model}\"\n\"origin\" \"{origin}\"\n\
                 \"spawnflags\" \"8\"\n}}\n"
            );
            file.lumps[0].extend(entity.into_bytes());
        }
        file.lumps[0].push(0);
        let path = format!("{GAME}/maps/{MAP}.bsp");
        write_file(&dir.path().join(path), file.encode());
        let mut game = Game::open(dir.path(), GAME).unwrap();
        let mut log = Log::start(None);
        let (loaded, _) = load(&mut game, MAP.as_ref(), &Settings::default(), &mut log).unwrap();
        let things = loaded.logic.placed(1.0);
        let added = things.filter(|thing| thing.entity >= first);
        let heights: Vec<_> = added.map(|thing| thing.origin.z).collect();
        let expected = [0.0, 0.0, 48.0, 200.0, 40.0, 40.0, 0.0, 32.0, 10.0];
        assert_eq!(heights.len(), expected.len());
        for (seen, expected) in heights.iter().zip(expected) {
            assert!((seen - expected).abs() < 0.05, "{heights:?}");
        }
        // They are drawn there too.
        let mut figures = Figures::new(&loaded.map, loaded.models, &loaded.geometry);
        let drawn = figures.frame(loaded.logic.placed(1.0), 0.0, |_, _| true);
        let is_down = |origin: glam::Vec3| origin.x == 300.0 && origin.z < 0.05;
        let down = drawn.figures.iter();
        assert_eq!(down.filter(|f| is_down(f.instance.origin)).count(), 2);
    }

    /// A lamp that the map switches on when it begins, as the ceiling of the test map has one.
    #[test]
    fn signals_reach_the_light_of_the_picture() {
        let dir = temporary();
        let mut file = map();
        let end = file.lumps[0].len() - 1;
        let entities = "{\n\"classname\" \"light\"\n\"targetname\" \"lamp\"\n\"style\" \"1\"\n\
                        \"spawnflags\" \"1\"\n}\n{\n\"classname\" \"logic_auto\"\n\
                        \"OnMapSpawn\" \"lamp,TurnOn,,0.1,-1\"\n}\n";
        file.lumps[0].splice(end..end, entities.bytes());
        let path = format!("{GAME}/maps/{MAP}.bsp");
        write_file(&dir.path().join(path), file.encode());
        let mut game = Game::open(dir.path(), GAME).unwrap();
        let mut log = Log::start(None);
        let (loaded, start) =
            load(&mut game, MAP.as_ref(), &Settings::default(), &mut log).unwrap();
        let mut figures = Figures::new(&loaded.map, loaded.models, &loaded.geometry);
        let mut session = Session::new(loaded.logic, PLACEHOLDERS, start, Duration::ZERO);
        let mut is_switched = |millis: u64| {
            session.advance(Duration::from_millis(millis), Vec::new());
            let view = session.view();
            let frame = frame(&mut figures, &session.game, session.share(), &view, SIZE);
            frame.switched.map(|switched| switched.areas.len())
        };
        let count = loaded.geometry.light.changing.len();
        let seen = [50, 80, 120, 150].map(&mut is_switched);
        assert!(
            count > 0 && seen == [None, None, Some(count), None],
            "{seen:?}"
        );
    }
}
