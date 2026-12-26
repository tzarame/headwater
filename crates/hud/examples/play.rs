//! Plays a map without a window and saves pictures of it with everything that lies over them. Needs an
//! installed game and changes nothing in it. The pictures hold content of the game, so they must not
//! lie in the repository.
//!
//! cargo run --release -p headwater-hud --example play -- <GAME_FOLDER> <GAME> <MAP> <FOLDER> [ACTION]...
//!
//! Actions, one after another:
//!   at=X,Y,Z           puts the feet there. As the first one it is the start, and the map does not
//!                      begin its story then
//!   wait=SECONDS       stands still
//!   until=SOUND        the same until this sound is heard, for a minute at most
//!   to=X,Y, run=X,Y    walks there on a straight line
//!   look=PITCH,YAW     turns there at once
//!   aim=X,Y,Z          the same towards a point
//!   use=SECONDS        holds the use key
//!   hit=SECONDS        holds the attack key, 0 for a short press
//!   hit2=SECONDS       the same with the other one, for grenades of the SMG1
//!   reload, slot=N, scroll=N
//!   light              switches the flashlight
//!   zoom=SECONDS       holds the key for the glasses of the suit
//!   give=CLASS         a weapon, or `suit`. Another weapon has to be chosen: slot=2 hit=0
//!   ammo=N (and three grenades of each kind and balls of the AR2), health=N, armor=N, clip=N
//!   size=WxH           of the next pictures
//!   signal=NAME.INPUT  for example to a scene
//!   russian            labels and captions in Russian
//!   everything         all that templates hold is there from the start, for example enemies
//!   baseline           as on the weakest graphics card
//!   rays               the next pictures are made with all that rays can show, or without if they were.
//!                      With =1 only reflections, with =2 also shadows, with =3 all
//!   lamps              the same for the shadows of lamps on walls, if there are rays
//!   shot=NAME          saves NAME.png
//!   times=N            draws the same picture N times and tells how long one takes
//!   find=CLASS         tells where things of a class are now
//!   tell               tells what the player has and where the player is

use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use glam::{DVec2, DVec3, Vec3};
use headwater_files::Game as Files;
use headwater_formats::GamePath;
use headwater_formats::captions::Captions;
use headwater_game::{EXPLODES, Event, Game, Wants};
use headwater_hud::Hud;
use headwater_movement::{Controls, PLACEHOLDERS, Player, TICK};
use headwater_render::{
    Gpu, Options, PictureRenderer, RayLevel, films, pixel, second, sees, set_zoom,
    validation_errors,
};
use headwater_world::direct::Direct;
use headwater_world::figures::Figures;
use headwater_world::geometry::Geometry;
use headwater_world::items;
use headwater_world::materials::Materials;
use headwater_world::models::Models;
use headwater_world::pieces;
use headwater_world::placement::{self, View};
use headwater_world::solid::Solids;
use headwater_world::talk;
use headwater_world::timing::Timing;

struct Stage<'a> {
    game: Game,
    player: Player,
    files: &'a Files,
    hud: Hud,
    look: [f32; 2],
    figures: Figures<'a>,
    /// `None` if the game has none in this language, and the last words that were said.
    captions: Option<Captions>,
    said: String,
    /// What was struck since the last action, for its marks.
    strikes: Vec<headwater_game::Strike>,
    time: f64,
}

/// The usual keys of the commands that hints name.
fn usual_key(command: &str) -> Option<String> {
    let keys = [
        ("+forward", "W"),
        ("+back", "S"),
        ("+moveleft", "A"),
        ("+moveright", "D"),
        ("+use", "E"),
        ("+jump", "Space"),
        ("+duck", "Left Ctrl"),
        ("+speed", "Left Shift"),
        ("+attack", "Mouse 1"),
        ("+attack2", "Mouse 2"),
        ("phys_swap", "G"),
        ("impulse 100", "F"),
        ("+zoom", "Z"),
    ];
    let mut keys = keys.iter();
    let own = keys.find(|(own, _)| own.eq_ignore_ascii_case(command))?;
    Some(own.1.to_owned())
}

impl Stage<'_> {
    fn step(&mut self, controls: Controls, is_using: bool, wants: Wants) {
        let controls = Controls {
            look: self.look,
            ..controls
        };
        self.game.wants = wants;
        if let Some(jump) = self.game.tick(&mut self.player, &controls, is_using) {
            self.look = jump.look.unwrap_or(self.look);
        }
        self.time += TICK.as_secs_f64();
        self.hud.tick(&self.game, &self.player, self.look[1]);
        for (id, event) in self.game.events() {
            let is_told = match event {
                Event::Hinted(name) => {
                    println!("{:7.2} s  hint: {name}", self.time);
                    self.hud.show_hint(self.files, name, false, usual_key);
                    continue;
                }
                Event::Hurt(blow) => {
                    println!(
                        "{:7.2} s  hurt: {} of kind {}",
                        self.time, blow.amount, blow.kind
                    );
                    continue;
                }
                Event::Speaks { caption, .. } => {
                    let words = self.captions.as_ref().and_then(|own| own.get(caption));
                    self.said = words.unwrap_or_default();
                    println!("{:7.2} s  {id} says {}", self.time, self.said);
                    continue;
                }
                Event::Struck(strike) => {
                    self.strikes.push(*strike);
                    true
                }
                Event::Exploded { floor, .. } => {
                    self.strikes.extend(*floor);
                    true
                }
                Event::Broke { .. } | Event::Took { .. } => true,
                Event::Plays(_) | Event::Hums(_) | Event::Quiet(_) => true,
                _ => false,
            };
            if is_told {
                println!("{:7.2} s  {id}: {event:?}", self.time);
            }
        }
        self.game.warnings.clear();
        for note in self.game.notes.drain(..) {
            println!("{:7.2} s  {note}", self.time);
        }
        if let Some(exit) = &self.game.exit {
            println!("{:7.2} s  exit to {}", self.time, exit.map);
        }
    }

    fn hold(&mut self, seconds: f64, is_using: bool, wants: Wants) {
        for _ in 0..((seconds / TICK.as_secs_f64()).round() as usize).max(1) {
            self.step(Controls::default(), is_using, wants);
        }
    }

    fn walk(&mut self, to: DVec2, is_fast: bool) {
        for _ in 0..3000 {
            let before = self.player.feet();
            let way = to - before.truncate();
            if way.length() < 6.0 || self.game.exit.is_some() {
                break;
            }
            self.look[1] = way.to_angle().to_degrees() as f32;
            let controls = Controls {
                walk: [1.0, 0.0],
                is_fast,
                ..Controls::default()
            };
            self.step(controls, false, Wants::default());
        }
        println!("{:7.2} s  at {:.0}", self.time, self.player.feet());
    }
}

fn numbers<const N: usize>(text: &str) -> [f64; N] {
    let numbers = text
        .split([',', 'x'])
        .map(|number| number.parse().expect("a number"));
    numbers
        .collect::<Vec<_>>()
        .try_into()
        .expect("so many numbers")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, name, map, target, actions @ ..] = &args[..] else {
        panic!("see the first lines of this file");
    };
    let target = Path::new(target);
    std::fs::create_dir_all(target).unwrap();
    let repository = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    assert!(
        !target.canonicalize().unwrap().starts_with(repository),
        "pictures of the game must not lie in the repository"
    );
    let files = Files::open(folder.as_ref(), name).unwrap();
    let mut files = files;
    let mut map = files.open_map(map.as_ref()).unwrap();
    if actions.iter().any(|action| action == "everything") {
        map.entities.retain(|own| own.class() != b"point_template");
    }
    items::add_patterns(&mut map);
    pieces::add_patterns(&files, &mut map);
    talk::add_scenes(&files, &mut map);
    let models = Models::load(&files, &map);
    models
        .warnings
        .iter()
        .for_each(|warning| println!("{warning}"));
    let materials = Materials::load(&files, &map, &models);
    let geometry = Geometry::new(&map, &models, &materials);
    let mut solids = Solids::new(&map, &models);
    let timing = Timing::load(&files, &map, &models);
    let map = Rc::new(map);
    let first = actions
        .first()
        .and_then(|action| action.strip_prefix("at="));
    let floors = headwater_sound::Floors::new(&map, &models, &materials, &mut solids);
    let mut game = Game::new(map.clone(), solids, first.is_none());
    let words = headwater_sound::words(&files, &models, &timing);
    game.learn(timing);
    game.arms = models.arsenal.clone();
    let (feet, angles) = placement::start(&map).unwrap_or_default();
    let feet = first.map_or(feet.as_dvec3(), |first| DVec3::from(numbers::<3>(first)));
    let mut player = Player::new(PLACEHOLDERS, feet);
    player.stop_flying(&game.world);
    let is_on = |name: &str| actions.iter().any(|action| action == name);
    let language = if is_on("russian") {
        "russian"
    } else {
        "english"
    };
    let hud = Hud::load(&files, language);
    let captions = GamePath::new(format!("resource/closecaption_{language}.dat")).unwrap();
    let captions = files
        .find(&captions)
        .map(|found| files.read(&found).unwrap());
    let captions = captions.map(|file| Captions::read(file).unwrap());
    hud.warnings
        .iter()
        .for_each(|warning| println!("{warning}"));
    let options = Options {
        validate: true,
        baseline: is_on("baseline"),
        ..Options::default()
    };
    let gpu = Rc::new(Gpu::open(options, None).unwrap());
    let mut size = [1280, 720];
    let mut renderer = None;
    let (mut level, mut has_lamps) = (RayLevel::Off, false);
    let direct = std::cell::OnceCell::new();
    let arsenal = models.arsenal.clone();
    let mut figures = Figures::new(&map, models, &geometry);
    figures.words = words;
    let copy = Geometry {
        vertices: geometry.vertices.clone(),
        indices: geometry.indices.clone(),
        surfaces: geometry.surfaces.clone(),
        ..Geometry::default()
    };
    let mut marks = headwater_world::marks::Marks::new(copy, &map, &materials, &arsenal);
    let mut stage = Stage {
        game,
        player,
        files: &files,
        hud,
        look: [angles[0], angles[1]],
        figures,
        captions,
        said: String::new(),
        strikes: Vec::new(),
        time: 0.0,
    };
    for action in actions {
        let (what, value) = action.split_once('=').unwrap_or((action, ""));
        let whole = || value.parse::<u32>().expect("a number");
        match what {
            "at" => {
                let feet = DVec3::from(numbers::<3>(value));
                stage.player.teleport(feet, DVec3::ZERO, &stage.game.world);
            }
            "until" => {
                for _ in 0..6000 {
                    stage.step(Controls::default(), false, Wants::default());
                    let mut events = stage.game.events().iter();
                    let is_it = |event: &Event| match event {
                        Event::Plays(own) => own == value,
                        Event::Exploded { .. } => value == EXPLODES,
                        _ => false,
                    };
                    if events.any(|(_, event)| is_it(event)) {
                        break;
                    }
                }
            }
            "wait" => stage.hold(numbers::<1>(value)[0], false, Wants::default()),
            "use" => stage.hold(numbers::<1>(value)[0], true, Wants::default()),
            "to" | "run" => stage.walk(DVec2::from(numbers::<2>(value)), what == "run"),
            "signal" => {
                let (name, input) = value.rsplit_once('.').expect("NAME.INPUT");
                stage.game.signal(name, input);
            }
            "look" => stage.look = numbers::<2>(value).map(|angle| angle as f32),
            "aim" => {
                let way = DVec3::from(numbers::<3>(value)) - stage.player.eyes();
                let pitch = -way.z.atan2(way.truncate().length());
                let yaw = way.truncate().to_angle();
                stage.look = [pitch, yaw].map(|angle| angle.to_degrees() as f32);
            }
            "light" | "zoom" => {
                let wants = Wants {
                    light: what == "light",
                    zooms: what == "zoom",
                    ..Wants::default()
                };
                let seconds = if wants.zooms {
                    numbers::<1>(value)[0]
                } else {
                    0.0
                };
                stage.hold(seconds, false, wants);
            }
            "hit" | "hit2" | "reload" | "slot" | "scroll" => {
                let wants = Wants {
                    attack: what == "hit",
                    attack2: what == "hit2",
                    reload: what == "reload",
                    slot: (what == "slot").then(|| whole() - 1),
                    scroll: if what == "scroll" {
                        value.parse().unwrap()
                    } else {
                        0
                    },
                    ..Wants::default()
                };
                let seconds = if what.starts_with("hit") {
                    numbers::<1>(value)[0]
                } else {
                    0.0
                };
                stage.hold(seconds, false, wants);
            }
            "give" if value == "suit" => stage.game.kit.has_suit = true,
            "give" => {
                let clip = arsenal.weapon(value).and_then(|own| own.script.clip);
                let kit = &mut stage.game.kit;
                kit.weapons
                    .insert(value.to_owned(), clip.unwrap_or_default());
                kit.in_hands.get_or_insert(value.to_owned());
            }
            "clip" => {
                let class = stage.game.kit.in_hands.clone().expect("a weapon");
                stage.game.kit.weapons.insert(class, whole());
            }
            "ammo" => {
                let few = ["smg1_grenade", "grenade", "ar2altfire"].map(|kind| (kind, 3));
                let boxes = ["pistol", "smg1", "357", "buckshot", "ar2", "xbowbolt"];
                let boxes = boxes.map(|kind| (kind, whole()));
                for (kind, count) in boxes.into_iter().chain(few) {
                    stage.game.kit.ammo.insert(kind.to_owned(), count);
                }
            }
            "health" => stage.game.kit.health = whole().into(),
            "armor" => stage.game.kit.armor = whole().into(),
            "size" => {
                size = numbers::<2>(value).map(|side| side as u32);
                renderer = None;
            }
            "shot" | "times" => {
                let renderer = renderer.get_or_insert_with(|| {
                    PictureRenderer::new(&gpu, &geometry, &materials, size).unwrap()
                });
                renderer.set_rays(level).unwrap();
                let direct = || direct.get_or_init(|| Direct::new(&map, &geometry.light));
                let direct = has_lamps.then(|| (direct(), geometry.light.size));
                renderer.set_direct(direct).unwrap();
                stage.figures.set_rays(level >= RayLevel::Shadows);
                let mut eyes = stage.player.eyes() + stage.game.shaken(1.0);
                eyes.z -= stage.game.collapse(1.0) * 50.0;
                let [down, aside, roll] = stage.game.jolted(1.0);
                let own = View {
                    position: eyes.as_vec3(),
                    angles: [stage.look[0] + down, stage.look[1] + aside, roll],
                };
                let view = stage.game.gaze(1.0).unwrap_or(own);
                let count = if what == "times" { whole() } else { 1 };
                let (mut times, mut card) = (Vec::new(), Vec::new());
                for _ in 0..count {
                    let begin = Instant::now();
                    let frame = frame(&mut stage, &mut marks, &view, size);
                    let made = begin.elapsed();
                    let pixels = renderer.draw(&view, frame).unwrap();
                    times.push((begin.elapsed(), made));
                    card.extend(renderer.time());
                    if what == "shot" {
                        save(&target.join(format!("{value}.png")), size, &pixels);
                    }
                }
                times.sort_unstable();
                card.sort_by(f32::total_cmp);
                let (whole, made) = times[times.len() / 2];
                // Small screens cost something only in every other picture.
                let mean = times.iter().map(|(whole, _)| *whole).sum::<Duration>() / count;
                println!(
                    "a picture of {size:?} takes {whole:.1?}, {made:.2?} of it for its content, on average {mean:.1?}, the \
                     card {:.2} ms of it",
                    card.get(card.len() / 2).copied().unwrap_or_default()
                );
            }
            "find" => {
                for id in stage.game.find(value) {
                    let there = stage.game.whereabouts(id).unwrap();
                    let [min, max] = there.bounds;
                    println!("{value} {id} #{} from {min:.0} to {max:.0}", there.entity);
                }
            }
            "tell" => {
                let (feet, kit) = (stage.player.feet(), &stage.game.kit);
                println!("{:7.2} s  at {feet:.0}, {kit:?}", stage.time);
            }
            "rays" => {
                level = match value {
                    "" if level == RayLevel::Off => RayLevel::All,
                    "1" => RayLevel::Reflections,
                    "2" => RayLevel::Shadows,
                    "3" => RayLevel::All,
                    _ => RayLevel::Off,
                }
            }
            "lamps" => has_lamps = !has_lamps,
            "russian" | "baseline" | "everything" => {}
            _ => panic!("{action} is not known"),
        }
        for strike in std::mem::take(&mut stage.strikes) {
            let bearer = strike.thing.map(|(id, entity)| (id, entity, strike.at));
            let wall = (strike.place.as_vec3(), strike.normal.as_vec3());
            let chance = strike.place.x.abs().fract();
            let surface = (floors.struck(&strike), strike.leaves);
            println!("           on {}", surface.0);
            marks.add_from(&arsenal, wall, bearer, surface, [chance, chance]);
        }
    }
    drop(renderer);
    drop(gpu);
    println!(
        "mistakes found by the validation layer: {}",
        validation_errors()
    );
}

fn frame(
    stage: &mut Stage,
    marks: &mut headwater_world::marks::Marks,
    view: &View,
    size: [u32; 2],
) -> headwater_world::figures::Frame {
    let game = &stage.game;
    let zoom = game.zoom(1.0);
    set_zoom(zoom.field, zoom.share);
    let is_near = |center: Vec3, radius| sees(view, size, center, radius);
    let film = match game.second_view(1.0) {
        Some(lens) => {
            let (lens, shape) = second(lens, size);
            Some((stage.figures).look_through(&lens, shape, game.fog(), films))
        }
        None => stage.figures.film(
            game.showings(1.0),
            game.fog(),
            (view.position, pixel(size)),
            is_near,
            films,
        ),
    };
    let is_seen = |center, radius| {
        is_near(center, radius) || film.is_some_and(|film| films(&film, center, radius))
    };
    stage.figures.eyes = view.position;
    stage.figures.switch(game.lamps());
    let now = game.time(1.0);
    let mut frame = stage.figures.frame(game.placed(1.0), now, is_seen);
    frame.film = film;
    frame.blend = game.blend(1.0);
    (stage.figures).add_shines(&mut frame, game.shines(1.0));
    let hides = |eyes, lamp, near| game.hides(eyes, lamp, near);
    (stage.figures).move_particles(game.flames(1.0), view.position, now);
    let own = (view, pixel(size));
    (stage.figures).for_each_view(&mut frame, own, |figures, frame, view, pixel| {
        figures.add_air(frame, game.fog(), view, pixel, now, hides);
        figures.add_blasts(frame, game.blasts(), view, now);
        let beams = game.beams().map(|ends| ends.map(|end| end.as_vec3()));
        figures.add_beams(frame, beams, view, now);
        let balls = game.balls();
        let balls = balls.map(|(place, velocity)| (place.as_vec3(), velocity.as_vec3()));
        figures.add_balls(frame, balls, view);
        figures.add_particles(frame, view, is_seen);
        if let Some(place) = game.laser() {
            figures.add_laser(frame, place.as_vec3(), view, pixel);
        }
        figures.add_wakes(frame, game.wakes(), now);
        let flashes = game.cannon_flashes(1.0);
        figures.add_cannons(frame, flashes, game.traces(), view, now);
    });
    if let Some(held) = game.in_hands(1.0) {
        stage.figures.add_hands(&mut frame, held, view, now);
    }
    if let Some(density) = game.stars() {
        (stage.figures).add_stars(&mut frame, density, view, now);
    }
    frame.beam = game.beam(view, 1.0);
    marks.show(&mut frame.strips, |id| game.way_of(id, 1.0));
    marks.show_panes(&mut frame.strips, &game.arms.teeth, game.panes());
    stage.hud.said.clone_from(&stage.said);
    frame.overlay = stage.hud.draw(game, size);
    frame
}

fn save(file: &Path, [width, height]: [u32; 2], pixels: &[u8]) {
    let output = std::io::BufWriter::new(std::fs::File::create(file).unwrap());
    let mut encoder = png::Encoder::new(output, width, height);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(pixels).unwrap();
    println!("saved {}", file.display());
}
