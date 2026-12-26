//! The program in a window: the map that is played and the menu over it.

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::rc::Rc;
use std::thread::JoinHandle;
use std::time::Duration;

use headwater_files::Game;
use headwater_formats::bsp::Map;
use headwater_formats::printable;
use headwater_game::{Ask, Difficulty, Entrance, Hindrance};
use headwater_hud::{Hud, Pages};
use headwater_movement::{PLACEHOLDERS, Player};
use headwater_platform::{
    Button, Event, SoundOutput, Window, saves_folder, settings_folder, show_file,
};
use headwater_render::{Finish, Gpu, RayLevel, WindowRenderer, WindowSource, set_field};
use headwater_sound::{Clicks, Floors, Mixer, RATE, Stage};
use headwater_world::figures::{Figures, Frame};
use headwater_world::geometry::Geometry;
use headwater_world::light::Atlas;
use headwater_world::marks::{Marks, Spot};
use headwater_world::materials::Materials;
use headwater_world::placement::View;

use crate::captions::{Captions, Shown};
use crate::chapters::{Backgrounds, camera, has_map};
use crate::crash::{is_on_purpose, knows_save, on_purpose};
use crate::gamepad;
use crate::install;
use crate::keys::{self, Action, Bindings, Command, Feel, Keyboard};
use crate::log::Log;
use crate::menu::{Choices, Menu, Order};
use crate::pace::{Drawn, Pace};
use crate::play::{Clock, Session, Start};
use crate::preferences::{Number, Preferences, Store};
use crate::report::{self, Report};
use crate::saves::{self, Around, DAMAGED, Full, Kind, Save, Saves, Small, Writer};
use crate::show::{
    Beginning, Loaded, Settings, State, frame, furnish, log_signals, mark, open, raise, say_card,
    spray, start_of, validated,
};
use crate::travel::{self, Arrival, Memories};

/// How long to wait for the user while nothing moves.
const PAUSE: Duration = Duration::from_millis(50);

/// A window that keeps its size for so long has the one that the user wants. On the way into full
/// screen it can have that of the screen before it is there.
const STEADY: Duration = Duration::from_millis(500);
/// So long after somebody came into a map it is saved, in seconds (`docs/behaviour/menu-saves.md`, 3.2).
const AFTER_ENTRANCE: f64 = 1.0;
/// Of two wishes of the map within this time, in seconds, one is granted (3.2).
const AT_ONCE: f64 = 2.0;
/// Whoever dies so soon after loading a save twice in a row gets an earlier one, in seconds.
const DIES_SOON: f64 = 10.0;
/// Whoever does nothing in the main menu for so long does not mind that it stands still while the map
/// behind it is loaded.
const REST: Duration = Duration::from_millis(700);
/// The picture in a report is no larger, whatever the window is.
const LARGEST_PICTURE: [u32; 2] = [1920, 1080];
/// How long a text over the game is shown at least, and for each letter.
const NOTICE: Duration = Duration::from_millis(1500);
const READING: Duration = Duration::from_millis(60);

/// A save that another thread writes, and what the user reads after that.
struct Writing {
    thread: Option<JoinHandle<Result<PathBuf, String>>>,
    message: &'static str,
}

impl Drop for Writing {
    /// However the program ends, the save does not get lost.
    fn drop(&mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A save that is not on the disk yet, with its picture and what the user reads once it is.
type Snapshot = (Writer, Option<Vec<u8>>, &'static str);

/// The map has asked for a save in a dangerous place: it counts only for somebody who survives that.
struct Danger {
    snapshot: Snapshot,
    /// The time of the game when that is known, and the health that the player needs then.
    ends: f64,
    least: f64,
}

/// Where the menu is without a map.
const NOWHERE: View = View {
    position: glam::Vec3::ZERO,
    angles: [0.0; 3],
};

/// The map that is played.
struct Play<'a> {
    session: Session,
    figures: Figures<'a>,
    marks: Marks,
    /// The baked light of the walls, for rays.
    light: Atlas,
    floors: Rc<Floors>,
    /// How to begin it again.
    arrival: Rc<Arrival>,
    /// What the user or another map called it.
    name: OsString,
    /// The maps so far.
    visited: BTreeSet<String>,
    memories: Memories,
    /// When the player came into the map, in the time of the game.
    entered: f64,
    clock: Clock,
    /// In seconds, before this map began.
    played: f64,
    /// Nobody has saved how the player came here.
    wants_save: bool,
    /// The map wants a save, and since when.
    asked: Option<(Ask, f64)>,
    danger: Option<Danger>,
    /// When the map got its last save, in the time of the game.
    granted: f64,
    /// When the player went on from a save, in the time of the game.
    resumed: Option<f64>,
    /// The player has to know yet how to skip the opening.
    tells_skip: bool,
}

/// What goes on in the next map: the session with its clock, the maps so far and what is known of them.
type Kept = (Session, Clock, BTreeSet<String>, Memories);

impl Play<'_> {
    /// Everything that was played, in seconds.
    fn seconds(&self) -> f64 {
        self.played + self.session.game.time(1.0)
    }
}

/// A map that was just opened and comes next.
struct Next {
    map: Map,
    name: OsString,
    arrival: Rc<Arrival>,
    why: Why,
    /// See [`Play::played`] and [`Play::wants_save`].
    played: f64,
    wants_save: bool,
    /// How it was in a save.
    full: Option<Full>,
}

#[derive(Clone, Copy, PartialEq)]
enum Why {
    /// The player died and begins the same map again.
    Again,
    /// The player has gone there.
    Way,
    /// A game begins or is continued.
    Begin,
    /// Nobody plays there: it is seen behind the main menu.
    Behind,
}

/// What comes after a picture.
enum Turn {
    Stay,
    Go(Box<Next>),
    MainMenu,
    End(End),
}

/// How the program ends.
enum End {
    Quit,
    /// It goes on with another game.
    Other(Box<Game>),
}

/// A map that is loaded, on the way from [`App::load`] to [`App::enter`].
struct Begun {
    /// When that began.
    begin: Duration,
    name: OsString,
    arrival: Rc<Arrival>,
    why: Why,
    played: f64,
    wants_save: bool,
    player: Player,
    kept: Option<Kept>,
    /// Where the player looks who goes on in the middle of the map.
    look: Option<[f32; 2]>,
    /// From a save.
    captions: Vec<Shown>,
    memories: Memories,
    /// On the walls, from when the player was there before.
    marks: Vec<Spot>,
}

/// In the order in which they have to go: what is drawn into the window goes before it.
struct App<'a> {
    settings: &'a Settings,
    log: &'a mut Log,
    game: &'a mut Game,
    store: Store,
    choices: Choices,
    /// The settings as they have been put into effect.
    applied: Preferences,
    /// The player was told that rays need a while the first time.
    knows_rays: bool,
    keyboard: Keyboard,
    /// The user has touched a gamepad last, and not the keys or the mouse.
    by_pad: bool,
    pages: Pages,
    menu: Menu,
    saves: Saves,
    writing: Option<Writing>,
    /// The saves since this map began, the newest last. Whoever dies goes on from there.
    trail: Vec<PathBuf>,
    /// How many times in a row somebody has died soon after that.
    deaths: u32,
    /// A text over the game, and until when it is shown.
    told: Option<(String, Duration)>,
    backgrounds: Backgrounds,
    /// The chapter that began last.
    chapter: String,
    /// When the user did something in the menu for the last time. `None`: there is no map for it.
    touched: Option<Duration>,
    /// Without sounds, or while those of a map have it, `None`.
    stage: Option<Stage>,
    was_drawn: bool,
    is_silent: bool,
    /// The settings were open before the last picture.
    was_choosing: bool,
    /// The user has just asked for a report.
    wants_report: bool,
    /// The log of the run before, if that has crashed.
    crashed: Option<PathBuf>,
    card: String,
    /// Of the window, and since when.
    size: ([u32; 2], Duration),
    renderer: WindowRenderer,
    pace: Pace,
    output: Option<SoundOutput>,
    /// Those of the menu, which goes on while the output of the map waits.
    clicks: Option<(Clicks, SoundOutput)>,
    window: Window,
}

/// What to show first.
pub enum Goal<'a> {
    Menu,
    Map(&'a OsStr),
    Report(Moment),
}

/// The moment of a report.
pub struct Moment {
    pub map: String,
    /// Where the player looked from, in case the save is from another version.
    pub start: Option<Start>,
    /// The file of the save. It may be missing.
    pub save: PathBuf,
    /// Saves go there meanwhile, and not to those of the user.
    pub folder: PathBuf,
}

/// Shows something in a window until the user leaves.
pub fn run(
    mut game: Game,
    mut goal: Goal,
    settings: &Settings,
    log: &mut Log,
) -> Result<(), String> {
    validated(|| {
        loop {
            let now = std::mem::replace(&mut goal, Goal::Menu);
            let End::Other(next) = play(&mut game, now, settings, log)? else {
                break;
            };
            game = *next;
            log.write(&format!("game: {}", printable(game.title().as_bytes())));
        }
        Ok(())
    })
}

fn play(game: &mut Game, goal: Goal, settings: &Settings, log: &mut Log) -> Result<End, String> {
    let map = match &goal {
        Goal::Map(name) => Some(*name),
        Goal::Report(moment) => Some(OsStr::new(&moment.map)),
        Goal::Menu => None,
    };
    // Without the map there is no need for a window.
    let first = map.map(|name| Ok::<_, String>((name, open(game, name, log)?)));
    let first = first.transpose()?;
    let mut app = App::open(game, map, settings, log)?;
    let mut next = first.map(|(name, map)| {
        let start = settings.start(&map, app.log);
        let is_new = settings.begins();
        Box::new(Next {
            arrival: Arrival::Start { start, is_new }.into(),
            map,
            name: name.to_owned(),
            why: Why::Begin,
            played: 0.0,
            // Whoever only looks at a place does not lose a save for it.
            wants_save: is_new,
            full: None,
        })
    });
    if let Goal::Report(moment) = goal {
        app.saves = Saves::of(Some(moment.folder.clone()), app.game).0;
        next = Some(app.go_to(&moment)?);
    }
    let mut kept = None;
    let end = loop {
        let Some(coming) = next.take() else {
            app.open_main_menu()?;
            match app.stay(None)? {
                Turn::Go(coming) => next = Some(coming),
                Turn::End(end) => break end,
                Turn::Stay | Turn::MainMenu => {}
            }
            continue;
        };
        let (loaded, begun) = app.load(*coming, kept.take())?;
        let map = loaded.map.clone();
        let mut play = app.enter(&map, loaded, begun)?;
        let turn = match app.stay(Some(&mut play)) {
            Ok(turn) => turn,
            Err(reason) => {
                app.save_last(&mut play);
                return Err(reason);
            }
        };
        if !matches!(turn, Turn::Go(_)) {
            // Nobody loses the way here by leaving at once.
            app.save_entrance(&mut play);
        }
        let left = app.leave(play);
        match turn {
            Turn::Go(coming) => (next, kept) = (Some(coming), Some(left)),
            Turn::End(end) => break end,
            Turn::Stay | Turn::MainMenu => {}
        }
    };
    app.finish_saving();
    app.remember();
    Ok(end)
}

fn title(map: Option<&OsStr>) -> String {
    match map {
        Some(map) => format!("{} - Headwater", map.display()),
        None => "Headwater".to_owned(),
    }
}

/// How loud everything but music is, and music: `docs/behaviour/menu-saves.md`, 2.3.
fn volumes(own: &Preferences) -> [f64; 2] {
    [Number::Sounds, Number::Music].map(|number| (f64::from(own.get(number)) / 100.0).powi(2))
}

fn feel(choices: &Choices) -> Feel {
    let usual = Preferences::default();
    let own = &choices.own;
    let [mouse, stick] = [Number::Mouse, Number::Stick]
        .map(|number| own.get(number) as f32 / usual.get(number) as f32);
    Feel {
        mouse: [mouse, if own.is_mouse_inverted { -mouse } else { mouse }],
        pad: choices.pad,
        stick,
    }
}

impl<'a> App<'a> {
    fn open(
        game: &'a mut Game,
        map: Option<&OsStr>,
        settings: &'a Settings,
        log: &'a mut Log,
    ) -> Result<Self, String> {
        let (store, mut own, warnings) = Store::open(settings_folder());
        log.warn(&warnings);
        let usual_keys = Bindings::of_the_game(game).unwrap_or_else(|reason| {
            log.warn(&[reason]);
            Bindings::usual()
        });

        let (saves, usable) = Saves::of(saves_folder(), game);
        if let Err(reason) = usable {
            log.warn(&[reason]);
        }

        // Whoever names a map gets a window, as before there was a menu.
        let is_chosen = own.is_fullscreen.unwrap_or(map.is_none()) && settings.size.is_none();
        let is_fullscreen = settings.is_fullscreen || is_chosen;
        let size = settings.size.unwrap_or(own.size);
        let mut window = Window::open(&title(None), size, is_fullscreen)?;
        if let Some(size) = settings.size {
            // Whoever gives a size means pixels.
            window.set_size(size)?;
        }
        log.write(&format!(
            "window: {}, {:?} pixels, {:?} units",
            window.driver(),
            window.size(),
            window.units()
        ));
        let source = WindowSource {
            extensions: window.vulkan_extensions()?,
            create_surface: &|instance| window.create_surface(instance),
        };
        let gpu = Rc::new(Gpu::open(settings.options, Some(&source))?);
        let card = say_card(&gpu, log);
        // Nothing but the menu can be seen before there is a map.
        let nothing = (&Geometry::default(), &Materials::default());
        let renderer = WindowRenderer::new(&gpu, nothing.0, nothing.1)?;
        if let Some(reason) = gpu.why_no_rays() {
            log.write(&format!("no rays: {reason}"));
        }

        let volume = settings.volume.unwrap_or(100);
        let sound = (volume > 0).then(|| Stage::new(f32::from(volume) / 100.0));
        let (mut stage, mixer) = sound.unzip();
        let play = |mut mixer: Mixer| {
            window.play(RATE, move |frames| {
                on_purpose("sound");
                mixer.mix(frames);
            })
        };
        // The maps are heard through it one after the other.
        let output = mixer.and_then(|mixer| match play(mixer) {
            Ok(output) => {
                log.write(&format!("sound output: {}", output.driver()));
                Some(output)
            }
            Err(reason) => {
                log.warn(&[reason]);
                None
            }
        });
        let mut clicks = None;
        if output.is_none() {
            stage = None;
        } else if !game.title().is_empty() {
            let (own, mixer, warnings) = Clicks::new(game, f32::from(volume) / 100.0);
            log.warn(&warnings);
            clicks = play(mixer).ok().map(|output| (own, output));
        }

        if !game.title().is_empty() {
            own.game = Some((game.root().to_owned(), game.name().to_owned()));
        }
        let mut choices = Choices::new(own, usual_keys);
        choices.can_trace = gpu.why_no_rays().is_none();
        let pages = Pages::new(game);
        let mut menu = Menu::new(game, &choices.language(), &pages);
        let path = store.path().map(|path| path.display().to_string());
        menu.settings = path.unwrap_or_default();
        let mut app = Self {
            settings,
            wants_report: false,
            crashed: None,
            card,
            log,
            saves,
            writing: None,
            trail: Vec::new(),
            deaths: 0,
            told: None,
            backgrounds: Backgrounds::new(game),
            chapter: String::new(),
            touched: None,
            game,
            store,
            applied: choices.own.clone(),
            choices,
            keyboard: Keyboard::default(),
            by_pad: false,
            knows_rays: false,
            pages,
            menu,
            stage,
            was_drawn: true,
            is_silent: false,
            was_choosing: false,
            size: (window.size(), window.now()),
            renderer,
            pace: Pace::default(),
            output,
            clicks,
            window,
        };
        app.choices.is_fullscreen = app.window.is_fullscreen();
        app.remember();
        Ok(app)
    }

    /// Writes the settings if they are different now.
    fn remember(&mut self) {
        // Before a game is found there is no folder to stay out of.
        let root = Some(self.game.root()).filter(|root| !root.as_os_str().is_empty());
        if let Err(reason) = self.store.save(&self.choices.own, root) {
            self.menu.note = self.menu.words().say("Headwater_NotRemembered").to_owned();
            self.log.warn(&[reason]);
        }
    }

    /// Everything between two pictures, again and again until something else has to be shown.
    fn stay(&mut self, mut play: Option<&mut Play>) -> Result<Turn, String> {
        loop {
            match self.turn(play.as_deref_mut())? {
                Turn::Stay => {}
                turn => return Ok(turn),
            }
        }
    }

    /// Nothing but the menu can be seen from now on.
    fn clear(&mut self) -> Result<(), String> {
        self.renderer.close_map();
        self.renderer
            .open_map(&Geometry::default(), &Materials::default())
    }

    fn open_main_menu(&mut self) -> Result<(), String> {
        self.clear()?;
        self.window.set_title(&title(None))?;
        let last = &self.choices.own.game;
        self.menu.games = install::find(last.as_ref());
        // The picture behind the menu is that of the last chapter.
        self.see_saves();
        let last_chapter = self.menu.last_chapter();
        if let Some(chapter) = last_chapter.filter(|_| self.chapter.is_empty()) {
            self.chapter = chapter;
        }
        // This one is open already.
        let last = &self.choices.own.game;
        let is_other = |place: &install::Place| {
            let own = last.as_ref();
            own.is_none_or(|(root, name)| (root, name) != (&place.root, &place.game.name))
        };
        self.menu.games.retain(is_other);
        self.menu.has_map = false;
        self.menu.open(false);
        if let Some(path) = self.log.crashed.take() {
            self.crashed = Some(path);
            self.menu.ask_report(true);
        }
        let map = self.backgrounds.name(&self.chapter);
        let is_there = map.is_some_and(|map| has_map(self.game, map));
        self.touched = is_there.then(|| self.window.now());
        if self.output.is_none() && self.settings.volume != Some(0) {
            self.menu.note = self.menu.words().say("Headwater_NoSound").to_owned();
        }
        Ok(())
    }

    /// The map behind the main menu, if the user wants one and rests.
    fn map_behind(&mut self) -> Option<Box<Next>> {
        let rests = self.window.now() - self.touched? >= REST;
        // Whoever writes does not rest.
        let rests = rests && !self.menu.is_typing();
        if !rests || !self.choices.own.is_menu_alive || !self.window.has_focus() {
            return None;
        }
        self.touched = None;
        let name: OsString = self.backgrounds.name(&self.chapter)?.into();
        let map = open(self.game, &name, self.log);
        let map = map.map_err(|reason| self.log.warn(&[reason])).ok()?;
        let start = Start {
            view: camera(&map).unwrap_or_else(|| start_of(&map).view),
            is_exact: false,
            is_flying: true,
        };
        Some(Box::new(Next {
            map,
            name,
            arrival: Arrival::Start {
                start,
                is_new: false,
            }
            .into(),
            why: Why::Behind,
            played: 0.0,
            wants_save: false,
            full: None,
        }))
    }

    /// Loads everything of a map. The one before is gone then, so an error is the end.
    fn load(&mut self, next: Next, kept: Option<Kept>) -> Result<(Loaded, Begun), String> {
        let Next {
            map,
            name,
            arrival,
            why,
            played,
            wants_save,
            full,
        } = next;
        let begin = self.window.now();
        // Both maps at once could be too much for the memory.
        self.renderer.close_map();
        if why == Why::Begin {
            // The player waits before another picture than that of the last map.
            self.clear()?;
        }
        // A new game does not know the player of the last one.
        let kept = kept.filter(|_| matches!(why, Why::Way | Why::Again));
        // Only a game that goes on has been in other maps.
        let known = match (&full, &kept) {
            (Some(full), _) => full.memories.clone(),
            (None, Some((.., memories))) => memories.clone(),
            (None, None) => Memories::default(),
        };
        let back = known.of(&map.name).map(|own| &**own);
        let state = full.as_ref().map(|full| State {
            logic: &full.logic,
            way: None,
        });
        let mut player = match &kept {
            Some((session, ..)) => session.player.clone(),
            None => Player::new(PLACEHOLDERS, glam::DVec3::ZERO),
        };
        let beginning = Beginning {
            begin: |map, solids| arrival.begin(map, solids, &mut player),
            state: state.or_else(|| arrival.state(back)),
        };
        let stage = self.stage.take();
        let size = self.window.size();
        self.menu.background = self.backgrounds.picture(self.game, &self.chapter, size);
        let mut wrong = None;
        let tell = |done: f32| {
            self.window.sign();
            if why == Why::Begin && wrong.is_none() && !self.window.is_hidden() {
                let picture = Frame {
                    overlay: self.pages.draw(&self.menu.loading(done), size),
                    ..Frame::default()
                };
                wrong = self.renderer.draw(size, &NOWHERE, picture).err();
            }
        };
        let mut loaded = furnish(
            self.game,
            map,
            self.settings,
            stage,
            self.log,
            beginning,
            tell,
        );
        if let Some(reason) = wrong {
            return Err(reason);
        }
        if why == Why::Begin {
            self.renderer.close_map();
        }
        if self.renderer.rays() != RayLevel::Off {
            self.announce_rays();
        }
        self.renderer
            .open_map(&loaded.geometry, &loaded.materials)?;
        self.log.warn(self.renderer.warnings());
        if let Err(reason) = self.renderer.expect_picture(saves::SIZE) {
            self.log.warn(&[reason]);
        }
        let length = self.window.now() - begin;
        if let Some((_, end)) = &mut self.told {
            // Nobody could read it meanwhile.
            *end += length;
        }
        let is_saved = full.is_some();
        let (mut look, mut captions, mut marks) = (None, Vec::new(), Vec::new());
        if let Some(own) = loaded.player.take() {
            player = own;
            let sounds = if let Some(Full { around, .. }) = full {
                look = Some(around.look);
                (captions, marks) = (around.captions, around.marks);
                around.sounds
            } else {
                back.and_then(|back| {
                    marks = back.marks.clone();
                    back.sounds.clone()
                })
            };
            if let Some((sounds, kept)) = loaded.sounds.as_mut().zip(sounds) {
                sounds.resume(kept);
            }
        } else if is_saved {
            self.tell("Headwater_BeginsAnew");
        }
        let begun = Begun {
            begin,
            name,
            arrival,
            why,
            played,
            wants_save,
            player,
            kept,
            look,
            captions,
            memories: known,
            marks,
        };
        Ok((loaded, begun))
    }

    /// Puts the player into a map that was loaded.
    fn enter<'m>(
        &mut self,
        map: &'m Map,
        mut loaded: Loaded,
        begun: Begun,
    ) -> Result<Play<'m>, String> {
        let Begun {
            begin,
            name,
            arrival,
            why,
            played,
            wants_save,
            player,
            kept,
            look,
            captions,
            memories,
            marks: kept_marks,
        } = begun;
        let mut figures = Figures::new(map, loaded.models, &loaded.geometry);
        if let Some(sounds) = &loaded.sounds {
            figures.words = sounds.words();
        }
        let arsenal = &loaded.logic.arms;
        let light = std::mem::take(&mut loaded.geometry.light);
        let mut marks = Marks::new(loaded.geometry, map, &loaded.materials, arsenal);
        marks.resume(arsenal, kept_marks);
        let has_weapons = !arsenal.weapons.is_empty();
        // What was played before counts what was played in this map too.
        let time = loaded.logic.time(1.0);
        let played = played - time;
        let now = self.window.now();
        let is_first = kept.is_none();
        let (mut session, clock, mut visited) = match kept {
            Some((mut session, clock, visited, _)) => {
                session.player = player;
                arrival.enter(&mut session, loaded.logic, loaded.sounds);
                if let Some(hud) = session.hud.as_mut().filter(|_| why == Why::Again) {
                    hud.reset();
                }
                let time = (now - begin).as_secs_f64();
                self.log.write(&format!("loaded in {time:.1} s"));
                (session, clock, visited)
            }
            None => {
                let mut session = match look {
                    Some(look) => Session::with(loaded.logic, player, look, now),
                    None => arrival.start(loaded.logic, player, now),
                };
                session.sounds = loaded.sounds;
                if why != Why::Behind {
                    let mut hud = Hud::load(self.game, &self.choices.language());
                    hud.only_says = !has_weapons;
                    if has_weapons {
                        self.log.warn(&hud.warnings);
                    }
                    session.hud = Some(hud);
                }
                (session, Clock::new(now), BTreeSet::new())
            }
        };
        // Whoever loads a save or begins again after a death has read it before.
        let is_new = visited.insert(map.name.clone()) && wants_save && time == 0.0;
        let chapter = map.entities.first();
        let chapter = chapter.and_then(|world| world.get("chaptertitle"));
        if let Some((chapter, hud)) = chapter.zip(session.hud.as_mut()).filter(|_| is_new) {
            hud.show_title(self.game, &String::from_utf8_lossy(chapter));
        }
        self.menu.has_map = why == Why::Behind;
        self.window
            .set_title(&title((why != Why::Behind).then_some(&*name)))?;
        let mut play = Play {
            session,
            figures,
            marks,
            light,
            floors: loaded.floors,
            arrival,
            name,
            visited,
            memories,
            entered: time,
            clock,
            played,
            wants_save,
            asked: None,
            danger: None,
            granted: f64::NEG_INFINITY,
            resumed: look.map(|_| time),
            tells_skip: is_new && !self.saves.list().is_empty(),
        };
        if why == Why::Way || is_new {
            self.finish_saving();
            self.trail.clear();
        }
        self.see_chapter(&map.name);
        if is_first && why != Why::Behind {
            self.set_captions(&mut play);
            if let Some(own) = &mut play.session.captions {
                own.shown = captions;
            }
        }
        Ok(play)
    }

    /// The dead begin the map again anyway.
    fn save_entrance(&mut self, play: &mut Play) {
        if std::mem::take(&mut play.wants_save) && !play.session.game.is_dead() {
            self.save(play, Kind::Automatic);
        }
    }

    /// The card or the window has failed, but the game is whole: nobody loses it with them.
    fn save_last(&mut self, play: &mut Play) {
        let hindrance = play.session.game.hindrance(&play.session.player);
        let is_usable = matches!(hindrance, None | Some(Hindrance::OnlyForMaps(_)));
        // Nobody plays the map behind the main menu.
        if is_usable && !self.menu.has_map {
            self.save(play, Kind::Automatic);
            self.finish_saving();
        }
    }

    /// Ends the sounds of a map and lets the rest of it go.
    fn leave(&mut self, mut play: Play) -> Kept {
        if let Some(sounds) = play.session.sounds.take() {
            self.stage = Some(sounds.end());
        }
        play.clock.pause();
        (play.session, play.clock, play.visited, play.memories)
    }

    fn set_captions(&mut self, play: &mut Play) {
        let wanted = self.settings.captions.clone();
        let wanted = wanted.or_else(|| self.choices.captions());
        let wanted = wanted.map(|language| self.menu.readable(language));
        play.session.captions = wanted.and_then(|language| {
            let opened = Captions::open(self.game, &language);
            opened.map_err(|reason| self.log.warn(&[reason])).ok()
        });
    }

    /// Tells the player to wait, before rays are prepared for the first time. Otherwise the game would
    /// seem to hang.
    fn announce_rays(&mut self) {
        if std::mem::replace(&mut self.knows_rays, true) || self.window.is_hidden() {
            return;
        }
        let mut page = self.menu.loading(1.0);
        page.note = self.menu.words().say("Headwater_RaysNow").to_owned();
        page.progress = None;
        let size = self.window.size();
        let picture = Frame {
            overlay: self.pages.draw(&page, size),
            ..Frame::default()
        };
        if let Err(reason) = self.renderer.draw(size, &NOWHERE, picture) {
            self.log.warn(&[reason]);
        }
    }

    /// Puts the settings into effect that cost nothing.
    fn tune(&mut self, play: Option<&mut Play>) {
        let own = &self.choices.own;
        set_field(own.get(Number::Field) as u32);
        self.renderer.set_finish(Finish {
            power: own.power(),
            percent: self.percent(),
        });
        let level = match self.choices.can_trace {
            false => RayLevel::Off,
            true if self.settings.rays => RayLevel::All,
            true => own.rays,
        };
        if level != RayLevel::Off && self.renderer.rays() == RayLevel::Off && play.is_some() {
            self.announce_rays();
        }
        let sign = &mut || self.window.sign();
        if let Err(reason) = self.renderer.set_rays(level, sign) {
            self.log.warn(&[format!("no rays: {reason}")]);
            self.choices.can_trace = false;
        }
        if let Some(play) = play {
            play.session.volumes = volumes(&self.choices.own);
            let has_shadows = self.choices.can_trace && level >= RayLevel::Shadows;
            play.figures.set_rays(has_shadows);
            let has_lamps = has_shadows && self.choices.own.has_ray_lamps;
            if has_lamps != self.renderer.has_direct() {
                let direct = has_lamps.then(|| play.figures.direct(&play.light));
                let direct = direct.as_ref().map(|own| (own, play.light.size));
                if let Err(reason) = self.renderer.set_direct(direct) {
                    self.log
                        .warn(&[format!("no lamps on walls with rays: {reason}")]);
                    self.choices.own.has_ray_lamps = false;
                }
            }
            play.session.game.difficulty =
                Difficulty::new(self.choices.own.get(Number::Difficulty));
        }
    }

    /// The same for the others, if they were changed since the last time.
    fn apply(&mut self, mut play: Option<&mut Play>) {
        let own = &self.choices.own;
        let old = std::mem::replace(&mut self.applied, own.clone());
        let is_other_language = old.language != own.language;
        let has_other_captions =
            (old.captions, &old.caption_language) != (own.captions, &own.caption_language);
        if is_other_language {
            let language = self.choices.language();
            self.menu.speak(self.game, &language, &self.pages);
            if let Some(play) = &mut play
                && let Some(hud) = &mut play.session.hud
            {
                hud.speak(self.game, &language);
            }
        }
        if let Some(play) = play.filter(|_| is_other_language || has_other_captions) {
            self.set_captions(play);
        }
    }

    /// Stops the game at a moment and shows the menu over it.
    fn pause(
        &mut self,
        play: Option<&mut Play>,
        time: Duration,
        mut actions: Vec<(Duration, Action)>,
    ) {
        self.menu.open(play.is_some());
        if let Some(play) = play {
            // What is held then does not reach the game again.
            actions.push((time, Action::ReleaseAll));
            play.clock.advance(&mut play.session, time, actions);
            play.clock.pause();
        }
        self.keyboard = Keyboard::default();
        self.see_saves();
    }

    fn resume(&mut self) {
        self.menu.close();
        self.keyboard = Keyboard::default();
    }

    /// Everything between two pictures, and the next one.
    fn turn(&mut self, mut play: Option<&mut Play>) -> Result<Turn, String> {
        let is_playing = play.is_some() && !self.menu.is_open();
        self.window.hold_mouse(is_playing);
        self.window.set_typing(self.menu.is_typing());
        self.window
            .show_pointer(!is_playing && self.menu.has_pointer());
        // A map behind the main menu goes on while somebody looks at it.
        let is_behind = play.is_some() && self.menu.has_map;
        let goes_on = is_behind && self.window.has_focus();
        let is_silent = play.is_some() && self.menu.is_open() && !goes_on;
        if std::mem::replace(&mut self.is_silent, is_silent) != is_silent
            && let Some(output) = &self.output
            && let Err(reason) = output.pause(is_silent)
        {
            self.log.warn(&[reason]);
        }
        let patience = if (is_playing || goes_on) && self.was_drawn {
            Duration::ZERO
        } else {
            PAUSE
        };
        let outputs = self.output.iter();
        outputs
            .chain(self.clicks.iter().map(|(_, output)| output))
            .for_each(SoundOutput::check);
        let input = self.window.input(patience);
        self.log.warn(&input.warnings);
        if input.quit {
            return Ok(Turn::End(End::Quit));
        }
        if let Some(folder) = input.dropped.filter(|_| play.is_none() || is_behind) {
            let found = install::games_in(&folder).into_iter().next();
            if let Some(game) = found.and_then(|place| self.open_game(&place)) {
                return Ok(Turn::End(End::Other(game.into())));
            }
            self.menu.note = self.menu.words().say("Headwater_NotAGame").to_owned();
        }
        self.see_size();
        self.choices.is_fullscreen = self.window.is_fullscreen();
        self.choices.pad = self.window.pad().unwrap_or(self.choices.pad);
        if input.fullscreen.is_some() {
            self.choices.own.is_fullscreen = input.fullscreen;
        }

        let mut actions = Vec::new();
        let mut wants_save = false;
        for (time, event) in input.events {
            match event {
                Event::Press(button) => self.by_pad = matches!(button, Button::Pad(_)),
                Event::Move { .. } => self.by_pad = false,
                _ => {}
            }
            if self.menu.is_open() {
                self.touched = self.touched.map(|last| last.max(time));
                let size = self.window.size();
                let order = (self.menu).take(time, event, &mut self.choices, &self.pages, size);
                self.click();
                if let Some(order) = order {
                    match self.obey(order) {
                        Turn::Stay => {}
                        turn => return Ok(turn),
                    }
                }
                continue;
            }
            let feel = feel(&self.choices);
            match self.keyboard.take(event, &self.choices.keys, feel) {
                _ if event == Event::Leave => {
                    self.pause(play.as_deref_mut(), time, std::mem::take(&mut actions));
                }
                Some(Command::Menu) => {
                    self.pause(play.as_deref_mut(), time, std::mem::take(&mut actions));
                }
                Some(Command::Report) => {
                    self.pause(play.as_deref_mut(), time, std::mem::take(&mut actions));
                    self.menu.ask_report(false);
                }
                Some(Command::QuickSave) => wants_save = true,
                Some(Command::QuickLoad) => {
                    if let Some(turn) = self.quick_load() {
                        return Ok(turn);
                    }
                }
                Some(Command::Once(Action::Turn(_)))
                    if play.as_ref().is_some_and(|play| play.clock.is_paused()) =>
                {
                    // The mouse moved over a still picture: the player still looks the same way.
                }
                Some(Command::Once(action)) => actions.push((time, action)),
                Some(Command::Hold(_)) | None => {}
            }
        }
        let now = self.window.now();
        if self.menu.is_open() {
            self.menu.repeat(now, &mut self.choices);
            self.click();
        }
        if std::mem::take(&mut self.wants_report) {
            self.save_report(play.as_deref_mut());
        }
        if let Some(is_on) = self.choices.wants_fullscreen.take() {
            self.choices.own.is_fullscreen = Some(is_on);
            if let Err(reason) = self.window.set_fullscreen(is_on) {
                self.log.warn(&[reason]);
            }
        }
        if let Some(size) = self.choices.wanted_size.take() {
            // The window gets it a moment later.
            self.size.1 = now;
            match self.window.set_size(size) {
                Ok(units) => self.choices.own.size = units,
                Err(reason) => self.log.warn(&[reason]),
            }
        }
        if self.choices.own != self.applied {
            self.apply(play.as_deref_mut());
        }
        self.tune(play.as_deref_mut());
        let is_choosing = self.menu.is_choosing();
        if std::mem::replace(&mut self.was_choosing, is_choosing) && !is_choosing {
            self.remember();
        }
        let is_written = |own: &Writing| own.thread.as_ref().is_none_or(JoinHandle::is_finished);
        if self.writing.as_ref().is_some_and(is_written) {
            self.finish_saving();
        }
        self.told.take_if(|(_, end)| *end <= now);
        if let Some(play) = play.as_deref_mut().filter(|_| wants_save) {
            match play.session.game.hindrance(&play.session.player) {
                None | Some(Hindrance::OnlyForMaps(_)) => self.save(play, Kind::Quick),
                Some(_) => {
                    play.session.game.deny();
                    self.tell("Headwater_NotNow");
                }
            }
        }
        if is_behind && !self.choices.own.is_menu_alive {
            return Ok(Turn::MainMenu);
        }
        match play {
            Some(play) if play.session.game.is_over => Ok(Turn::MainMenu),
            Some(play) if !self.menu.is_open() => self.go_on(play, now, actions),
            mut play => {
                if let Some(play) = play.as_deref_mut().filter(|_| is_behind) {
                    if goes_on {
                        self.advance(play, now, Vec::new());
                        // It leads nowhere from here.
                        play.session.game.exit = None;
                    } else {
                        play.clock.pause();
                    }
                }
                let is_alone = play.is_none();
                self.draw(play, false)?;
                let next = is_alone.then(|| self.map_behind()).flatten();
                Ok(next.map_or(Turn::Stay, Turn::Go))
            }
        }
    }

    /// Lets the user hear what the menu did.
    fn click(&mut self) {
        let click = self.menu.click.take();
        if let Some((click, (clicks, _))) = click.zip(self.clicks.as_mut()) {
            clicks.play(click, volumes(&self.choices.own)[0]);
        }
    }

    /// The user can give the window another size at any time.
    fn see_size(&mut self) {
        let (size, now) = (self.window.size(), self.window.now());
        self.choices.size = size;
        let (last, since) = self.size;
        if last != size {
            if now - since >= STEADY {
                let units = self.window.units();
                (self.log).write(&format!("window: {size:?} pixels, {units:?} units"));
            }
            self.size = (size, now);
            self.menu.forget_pointer();
        } else if now - since >= STEADY
            && self.settings.size.is_none()
            && !self.window.is_fullscreen()
            && !self.window.is_hidden()
        {
            self.choices.own.size = self.window.units();
        }
    }

    fn obey(&mut self, order: Order) -> Turn {
        let turn = match order {
            Order::Resume => {
                self.resume();
                Some(Turn::Stay)
            }
            Order::Report => {
                self.wants_report = true;
                Some(Turn::Stay)
            }
            Order::MainMenu => Some(Turn::MainMenu),
            Order::Quit => Some(Turn::End(End::Quit)),
            Order::Game(number) => {
                let place = self.menu.games[number].clone();
                let game = self.open_game(&place);
                game.map(|game| Turn::End(End::Other(game.into())))
            }
            Order::Chapter(number) => self.begin_chapter(number),
            Order::Load(number) => {
                let save = self.menu.save(number).clone();
                self.go_on_from(&save)
            }
            Order::Delete(number) => {
                let path = self.menu.save(number).path.clone();
                let removed = std::fs::remove_file(&path);
                let shown = path.display();
                self.see_saves();
                let removed = removed.map_err(|error| format!("{shown} stays: {error}"));
                let removed = removed.map_err(|reason| self.log.warn(&[reason]));
                removed.ok().map(|()| Turn::Stay)
            }
        };
        turn.unwrap_or_else(|| {
            // What is open stays so.
            self.menu.note = self.menu.words().say("Headwater_CannotOpen").to_owned();
            Turn::Stay
        })
    }

    fn open_game(&mut self, place: &install::Place) -> Option<Game> {
        let game = Game::open(&place.root, &place.game.name);
        game.map_err(|reason| self.log.warn(&[reason])).ok()
    }

    fn begin_chapter(&mut self, number: usize) -> Option<Turn> {
        let chapter = &self.menu.chapters[number];
        let name: OsString = chapter.map.clone().into();
        let map = open(self.game, &name, self.log);
        let map = map.map_err(|reason| self.log.warn(&[reason])).ok()?;
        self.chapter = chapter.name.clone();
        self.log.write(&format!(
            "a new game begins with the chapter {}",
            chapter.name
        ));
        self.menu.close();
        let arrival = Arrival::Start {
            start: start_of(&map),
            is_new: true,
        };
        Some(Turn::Go(Box::new(Next {
            map,
            name,
            arrival: arrival.into(),
            why: Why::Begin,
            played: 0.0,
            wants_save: true,
            full: None,
        })))
    }

    /// The first map of a chapter is where that begins, whichever way the player came.
    fn see_chapter(&mut self, map: &str) {
        let mut chapters = self.menu.chapters.iter();
        if let Some(chapter) = chapters.find(|chapter| chapter.map == map) {
            self.chapter = chapter.name.clone();
        }
    }

    /// Saves this moment, and how the player came into the map: the game goes on from there if it cannot
    /// from here. The user reads what became of it once it is on the disk.
    fn save(&mut self, play: &mut Play, kind: Kind) {
        if let Some(mut snapshot) = self.snapshot(play, kind) {
            if kind == Kind::Automatic {
                // This one is newer, and as good for the map.
                play.danger = None;
            } else if let Some(danger) = &play.danger {
                snapshot.0.come_after(&danger.snapshot.0);
            }
            self.write(snapshot);
        }
    }

    fn write(&mut self, (writer, picture, message): Snapshot) {
        self.finish_saving();
        let write = move || {
            on_purpose("save");
            let path = writer.write(picture.as_deref())?;
            knows_save(&path);
            Ok(path)
        };
        self.writing = Some(Writing {
            thread: Some(std::thread::spawn(write)),
            message,
        });
        on_purpose("while saving");
    }

    /// A save of this moment with its picture. `None` if there can be none, and then the user knows.
    fn snapshot(&mut self, play: &mut Play, kind: Kind) -> Option<Snapshot> {
        let begin = self.window.now();
        let (writer, message) = self.record(play, kind)?;
        let (view, share) = (play.session.view(), play.session.share());
        let logic = &play.session.game;
        let mut seen = frame(&mut play.figures, logic, share, &view, saves::SIZE);
        play.marks
            .show(&mut seen.strips, |id| logic.way_of(id, share));
        play.marks
            .show_panes(&mut seen.strips, &logic.arms.teeth, logic.panes());
        let picture = self.renderer.picture(saves::SIZE, &view, seen);
        let picture = picture.map_err(|reason| self.log.warn(&[reason])).ok();
        // Until here the picture stands still.
        let time = (self.window.now() - begin).as_secs_f64() * 1e3;
        self.log.write(&format!("saved in {time:.1} ms"));
        Some((writer, picture, message))
    }

    /// Everything that a save of this moment needs but its picture, and what the user reads after that.
    fn record(&mut self, play: &mut Play, kind: Kind) -> Option<(Writer, &'static str)> {
        let map = play.name.to_str().filter(|name| has_map(self.game, name));
        let Some(map) = map.map(str::to_ascii_lowercase) else {
            // It is a file of the user somewhere else, which nobody could find again.
            if kind == Kind::Quick {
                self.tell("Headwater_NotNow");
            }
            return None;
        };
        let begin = self.window.now();
        let (entrance, look) = match &*play.arrival {
            Arrival::Start { .. } => (None, [0.0; 2]),
            Arrival::Way {
                luggage,
                player,
                look,
            } => (Some(Entrance::new(luggage, player)), *look),
        };
        let small = Small {
            game: saves::name_of(self.game),
            kind,
            date: saves::today(),
            seconds: play.seconds() as u64,
            chapter: self.chapter.clone(),
            map,
            look,
            entrance,
        };
        let session = &play.session;
        let logic = session.game.save(&session.player);
        let logic =
            logic.map_err(|reason| self.log.warn(&[format!("only a small save: {reason}")]));
        let state = logic.ok().map(|logic| Full {
            around: Around {
                look: session.look(),
                sounds: session.sounds.as_ref().map(|own| own.kept(&session.game)),
                captions: (session.captions.as_ref()).map_or(Vec::new(), |own| own.shown.clone()),
                marks: play.marks.kept(),
            },
            memories: play.memories.clone(),
            logic,
        });
        let message = match state {
            None if kind == Kind::Quick => "Headwater_QuickSaved",
            _ => "HL2_Saved",
        };
        let size = state.as_ref();
        let size = size.map_or(0, |own| own.logic.len() + own.memories.size()) / 1000;
        let of_state = self.window.now() - begin;
        let writer = self.saves.writer(&small, state);
        let writer =
            writer.map_err(|reason| self.log.warn(&[format!("nothing is saved: {reason}")]));
        let Ok(writer) = writer else {
            if kind == Kind::Quick {
                self.tell("Headwater_NotSaved");
            }
            return None;
        };
        if !writer.is_whole {
            let text = "names in this map are too long: not all that came along is at the entrance";
            self.log.warn(&[text.to_owned()]);
        }
        let of_state = of_state.as_secs_f64() * 1e3;
        self.log
            .write(&format!("the state: {of_state:.1} ms, {size} kB"));
        Some((writer, message))
    }

    /// Writes what the user has asked for in the menu.
    fn save_report(&mut self, play: Option<&mut Play>) {
        self.finish_saving();
        if let Some(line) = self.pace.finish(self.window.now()) {
            self.log.write(&line);
        }
        let (words, is_about_crash) = self.menu.report();
        let words = words.to_owned();
        let mut own = if is_about_crash {
            let mut saves = self.saves.list().into_iter();
            let save = saves.find(|save| save.small.is_some());
            Report::of_crash(
                self.crashed.as_deref(),
                save.as_ref().map(|save| &*save.path),
            )
        } else {
            let mut own = Report::new("the user");
            own.log = self.log.file().and_then(|(path, _)| report::text_of(path));
            own.previous = self.crashed.as_deref().and_then(report::text_of);
            own
        };
        own.words = words;
        own.know("card", &self.card);
        let [width, height] = self.window.size();
        own.know("window", format!("{width}x{height}"));
        // Nobody plays in the map behind the main menu.
        if let Some(play) = play.filter(|_| !is_about_crash && !self.menu.has_map) {
            self.show_in(&mut own, play);
        }
        let folder = report::folder(self.game.root());
        match folder.and_then(|folder| own.save(&folder)) {
            Ok(path) => {
                self.log.write(&format!("report: {}", path.display()));
                self.menu.reported(path.display().to_string());
                show_file(&path);
            }
            Err(reason) => {
                self.log.warn(&[reason]);
                self.menu.note = self.menu.words().say("Headwater_NoReport").to_owned();
            }
        }
    }

    /// Adds this moment to a report: as the player saw it, and as a save.
    fn show_in(&mut self, own: &mut Report, play: &mut Play) {
        let numbers = |numbers: &[f32]| {
            let numbers: Vec<_> = numbers.iter().map(f32::to_string).collect();
            numbers.join(" ")
        };
        let view = play.session.view();
        own.know("game", saves::name_of(self.game));
        own.know("map", play.name.display());
        own.know("place", numbers(&view.position.to_array()));
        own.know("look", numbers(&view.angles[..2]));
        own.know("time", format!("{:.1}", play.session.game.time(1.0)));
        // It is not one of those that the user has asked for.
        if let Some((writer, _)) = self.record(play, Kind::Other) {
            own.moment = Some(writer.file(None));
        }
        let size = self.window.size().map(|side| side.max(1) as f32);
        let scale = (LARGEST_PICTURE[0] as f32 / size[0]).min(LARGEST_PICTURE[1] as f32 / size[1]);
        let size = size.map(|side| (side * scale.min(1.0)).round().max(1.0) as u32);
        let (view, seen) = self.scene(play, size, false, false);
        let picture = self.renderer.picture(size, &view, seen);
        let picture = picture.and_then(|pixels| saves::png_of(size, &pixels));
        own.picture = picture.map_err(|reason| self.log.warn(&[reason])).ok();
        // The next save wants its own size again.
        if let Err(reason) = self.renderer.expect_picture(saves::SIZE) {
            self.log.warn(&[reason]);
        }
    }

    /// The moment of a report comes next. If its save does not fit, its map from the same place.
    fn go_to(&mut self, moment: &Moment) -> Result<Box<Next>, String> {
        let save = Save::of(moment.save.clone());
        let Some(start) = moment.start else {
            // The last save before a crash.
            return match self.go_on_from(&save) {
                Some(Turn::Go(next)) => Ok(next),
                _ => Err("the save in the report cannot be opened".to_owned()),
            };
        };
        let small = save.small.filter(|small| small.map == moment.map);
        let state = Full::open(&save.path);
        let mut full = state.unwrap_or_else(|reason| {
            let reason = format!("the moment itself cannot be opened: {reason}");
            self.log.say(&reason);
            None
        });
        let name: OsString = moment.map.clone().into();
        let mut map = open(self.game, &name, self.log)?;
        // The state knows the map with all who had come along.
        if let Some(own) = &mut full {
            own.memories.people(&mut map);
            let entrance = small.as_ref().and_then(|small| small.entrance.as_ref());
            if let Some(Err(reason)) = entrance.map(|entrance| entrance.repeat(&mut map)) {
                self.log.warn(&[reason]);
            }
        }
        if full.is_none() {
            self.log.say("the map is opened at the place of the report");
        }
        self.chapter = small
            .as_ref()
            .map_or_else(String::new, |small| small.chapter.clone());
        Ok(Box::new(Next {
            map,
            name,
            arrival: Arrival::Start {
                start,
                is_new: false,
            }
            .into(),
            why: Why::Begin,
            played: small.map_or(0.0, |small| small.seconds as f64),
            wants_save: false,
            full,
        }))
    }

    /// Grants the map its saves as soon as the moment is right: `docs/behaviour/menu-saves.md`, 3.2 and 3.3.
    fn grant_saves(&mut self, play: &mut Play) {
        let session = &mut play.session;
        let now = session.game.time(1.0);
        if let Some(ask) = session.game.asks.take() {
            play.asked = Some((ask, now));
        }
        let hindrance = session.game.hindrance(&session.player);
        let health = session.game.kit.health;
        if hindrance.is_none() && play.wants_save && now - play.entered >= AFTER_ENTRANCE {
            self.save_entrance(play);
            play.granted = now;
        }
        if let Some((ask, since)) = play.asked {
            let patience = match hindrance {
                None => f64::INFINITY,
                Some(Hindrance::End) => 0.0,
                Some(Hindrance::Passes(time) | Hindrance::OnlyForMaps(time)) => time,
            };
            if hindrance.is_none() && now - play.granted >= AT_ONCE {
                play.asked = None;
                play.granted = now;
                self.grant(play, ask, now);
            } else if hindrance.is_none() || now - since >= patience {
                play.asked = None;
                self.log
                    .write(&format!("the map gets no save: {hindrance:?}"));
            }
        }
        if let Some(danger) = play.danger.take_if(|own| own.ends <= now)
            && health >= danger.least
            && hindrance != Some(Hindrance::End)
        {
            self.write(danger.snapshot);
        }
        if play.session.game.is_dead() {
            play.danger = None;
        }
    }

    fn grant(&mut self, play: &mut Play, ask: Ask, now: f64) {
        let Some([time, least]) = ask.danger else {
            return self.save(play, Kind::Automatic);
        };
        // The first one goes on waiting: without it nothing would be left of somebody who dies in the second place.
        if play.danger.is_some() {
            return;
        }
        if let Some(mut snapshot) = self.snapshot(play, Kind::Automatic) {
            // It is as old as this moment, whenever it is written.
            self.finish_saving();
            snapshot.0.take_number();
            play.danger = Some(Danger {
                snapshot,
                ends: now + time,
                least,
            });
        }
    }

    /// Waits until the last save is on the disk, and tells what became of it.
    fn finish_saving(&mut self) {
        let Some(mut writing) = self.writing.take() else {
            return;
        };
        let Some(result) = writing.thread.take().map(JoinHandle::join) else {
            return;
        };
        match result.unwrap_or_else(|_| Err("the save was not written".to_owned())) {
            Ok(path) => {
                self.trail.push(path);
                // A dangerous one is older than what was written meanwhile.
                self.trail.sort_by_key(|path| saves::number_of(path));
                self.tell(writing.message);
            }
            Err(reason) => {
                self.log.warn(&[reason]);
                self.tell("Headwater_NotSaved");
            }
        }
    }

    /// Shows a text over the game for as long as it takes to read it.
    fn tell(&mut self, key: &'static str) {
        let text = self.menu.words().say(key).to_owned();
        let letters = text.chars().count() as u32;
        let time = NOTICE.max(READING * letters);
        self.told = Some((text, self.window.now() + time));
    }

    fn quick_load(&mut self) -> Option<Turn> {
        self.finish_saving();
        let mut all = self.saves.list();
        all.retain(|save| {
            let small = save.small.as_ref();
            small.is_some_and(|small| has_map(self.game, &small.map))
        });
        let is_quick = |save: &Save| save.small.as_ref().is_some_and(|s| s.kind == Kind::Quick);
        let best = all.iter().position(is_quick).unwrap_or(0);
        let Some(save) = all.get(best) else {
            self.tell("GameUI_NoSaveGamesToDisplay");
            return None;
        };
        let turn = self.go_on_from(save);
        if turn.is_none() {
            self.tell("Headwater_CannotOpen");
        }
        turn
    }

    /// Goes on from the last save since the map began. `None`: there is none, so the map begins again.
    fn go_on_from_last(&mut self, play: &Play) -> Option<Turn> {
        self.finish_saving();
        let time = play.session.game.time(1.0);
        let is_soon = play.resumed.is_some_and(|since| time - since < DIES_SOON);
        self.deaths = if is_soon { self.deaths + 1 } else { 0 };
        if self.deaths == 2 {
            self.deaths = 0;
            self.trail.pop();
            if !self.trail.is_empty() {
                self.tell("Headwater_EarlierSave");
            }
        }
        while let Some(path) = self.trail.last().cloned() {
            let turn = self.go_on_from(&Save::of(path));
            if turn.is_some() {
                return turn;
            }
            // Too old, removed or damaged.
            self.trail.pop();
        }
        None
    }

    /// Opens the map of a save. `None` if that is not possible: then everything stays as it is.
    fn go_on_from(&mut self, save: &Save) -> Option<Turn> {
        let small = save.small.as_ref()?;
        let shown = save.path.display();
        let mut full = Full::open(&save.path).unwrap_or_else(|reason| {
            self.log
                .warn(&[format!("{shown}: the map begins anew: {reason}")]);
            self.tell(if reason == DAMAGED {
                "Headwater_DamagedPart"
            } else {
                "Headwater_BeginsAnew"
            });
            None
        });
        let begin = |map: &mut Map| -> Result<Arrival, String> {
            let Some(entrance) = &small.entrance else {
                return Ok(Arrival::Start {
                    start: start_of(map),
                    is_new: true,
                });
            };
            let (luggage, player) = entrance.repeat(map)?;
            Ok(Arrival::Way {
                luggage: luggage.into(),
                player: player.into(),
                look: small.look,
            })
        };
        let name: OsString = small.map.clone().into();
        let opened = open(self.game, &name, self.log);
        let opened = opened.and_then(|mut map| {
            // Whoever was there before comes first, as when the player came in.
            if let Some(full) = &mut full {
                full.memories.people(&mut map);
            }
            Ok((begin(&mut map)?, map))
        });
        let opened = opened.map_err(|reason| self.log.warn(&[format!("{shown}: {reason}")]));
        let (arrival, map) = opened.ok()?;
        self.log.write(&format!("the player goes on from {shown}"));
        knows_save(&save.path);
        self.chapter = small.chapter.clone();
        self.menu.close();
        // What came after it does not count any more.
        let known = self.trail.iter().position(|path| *path == save.path);
        self.trail.truncate(known.unwrap_or(0));
        self.trail.push(save.path.clone());
        Some(Turn::Go(Box::new(Next {
            map,
            name,
            arrival: arrival.into(),
            why: Why::Begin,
            played: small.seconds as f64,
            // It is there already, and another one would push out an older one.
            wants_save: false,
            full,
        })))
    }

    /// Reads the list for the menu.
    fn see_saves(&mut self) {
        self.finish_saving();
        self.menu.set_saves(self.saves.list(), self.game);
    }

    fn advance(&mut self, play: &mut Play, now: Duration, actions: Vec<(Duration, Action)>) {
        play.clock.advance(&mut play.session, now, actions);
        let session = &mut play.session;
        if let Some((title, hud)) = session.title.take().zip(session.hud.as_mut()) {
            hud.show_title(self.game, &title);
        }
        // Whoever has a save has played before, and may have seen the opening.
        let tells_skip = play.tells_skip && session.game.is_opening();
        play.tells_skip &= !tells_skip;
        let hint = session.hint.take();
        if (hint.is_some() || tells_skip)
            && let Some(hud) = &mut session.hud
        {
            let (choices, words) = (&self.choices, self.menu.words());
            let say = |key: &str| words.say(key).to_owned();
            let name_of = |command: &str| {
                if self.by_pad {
                    gamepad::name_of(command, keys::does(command), choices.pad, say)
                } else {
                    choices.keys.name_of(command)
                }
            };
            if tells_skip {
                hud.show_words(words.say("Headwater_HoldToSkip"), name_of);
            } else if let Some(hint) = hint {
                hud.show_hint(self.game, &hint, self.by_pad, name_of);
            }
        }
        log_signals(&mut session.game, self.log);
        let now = session.game.time(0.0);
        for strike in std::mem::take(&mut session.strikes) {
            mark(&mut play.marks, &session.game.arms, &play.floors, &strike);
            spray(
                &mut play.figures,
                &session.game.arms,
                &play.floors,
                &strike,
                now,
            );
        }
        for (dust, since) in std::mem::take(&mut session.dusts) {
            raise(&mut play.figures, &play.floors, &dust, since);
        }
        for source in std::mem::take(&mut session.bursts) {
            play.figures.particles.burst(source);
        }
    }

    /// Plays up to this moment, and goes on to the next map if the player does.
    fn go_on(
        &mut self,
        play: &mut Play,
        now: Duration,
        actions: Vec<(Duration, Action)>,
    ) -> Result<Turn, String> {
        self.advance(play, now, actions);
        let session = &mut play.session;
        for message in session.take_messages() {
            println!("{message}");
        }
        self.grant_saves(play);
        let session = &mut play.session;
        let exit = session.game.exit.take();
        let restarts = std::mem::take(&mut session.restarts) && exit.is_none();
        // This picture stays while the next map is loaded, and nobody speaks then.
        let is_last = exit.is_some() || restarts;
        self.draw(Some(play), is_last)?;
        if !is_last {
            return Ok(Turn::Stay);
        }
        if restarts && let Some(turn) = self.go_on_from_last(play) {
            return Ok(turn);
        }
        let played = play.seconds();
        play.clock.pause();
        let next = match &exit {
            Some(exit) => {
                let found = travel::next_map(
                    self.game,
                    &mut play.session,
                    play.marks.kept(),
                    &play.arrival,
                    exit,
                    &mut play.memories,
                    self.log,
                );
                found.map(|(map, arrival)| Next {
                    map,
                    name: exit.map.clone().into(),
                    arrival: arrival.into(),
                    why: Why::Way,
                    played,
                    wants_save: true,
                    full: None,
                })
            }
            None => {
                self.log.write("the player begins the map again");
                open(self.game, &play.name, self.log).map(|mut map| {
                    play.arrival.unpack(&mut map, &mut play.memories);
                    Next {
                        map,
                        name: play.name.clone(),
                        arrival: play.arrival.clone(),
                        why: Why::Again,
                        played,
                        wants_save: play.wants_save,
                        full: None,
                    }
                })
            }
        };
        match next {
            Ok(next) => Ok(Turn::Go(next.into())),
            Err(reason) => {
                let what = if restarts { "begin again" } else { "leave" };
                self.log
                    .warn(&[format!("the player cannot {what}: {reason}")]);
                self.tell("Headwater_CannotOpen");
                Ok(Turn::Stay)
            }
        }
    }

    /// So much of the size of the window is drawn. One that is not full screen has the size that the user wants.
    fn percent(&self) -> u32 {
        if self.window.is_fullscreen() {
            self.choices.own.get(Number::Scale) as u32
        } else {
            100
        }
    }

    /// Notes for the log how long the card needed for a picture of a map.
    fn note_pace(&mut self) {
        let kind = Drawn {
            size: self.window.size(),
            percent: self.percent(),
            rays: self.renderer.rays(),
            has_ray_lamps: self.renderer.has_direct(),
        };
        if let Some(time) = self.renderer.time()
            && let Some(line) = self.pace.add(self.window.now(), kind, time)
        {
            self.log.write(&line);
        }
    }

    /// Shows how everything is now. `is_last`: before another map is loaded.
    fn draw(&mut self, play: Option<&mut Play>, is_last: bool) -> Result<(), String> {
        if play.is_some() && is_on_purpose("card") {
            return Err("on purpose: card".to_owned());
        }
        let size = self.window.size();
        let is_of_map = play.is_some();
        self.was_drawn = !self.window.is_hidden() && {
            if play.is_none() {
                self.menu.background = self.backgrounds.picture(self.game, &self.chapter, size);
            }
            let page = self.menu.is_open().then(|| {
                let page = self.menu.page(&self.choices, &self.pages, size);
                self.pages.draw(&page, size)
            });
            let (view, mut picture) = match play {
                Some(play) => self.scene(play, size, page.is_some(), is_last),
                None => (NOWHERE, Frame::default()),
            };
            if let Some(page) = page {
                picture.overlay = page;
            }
            self.renderer.draw(size, &view, picture)?
        };
        if is_of_map && self.was_drawn {
            self.note_pace();
        }
        Ok(())
    }

    /// The map as the player sees it. `has_page`: under the menu, without all that lies over it. `is_last`:
    /// see [`Self::draw`].
    fn scene(
        &mut self,
        play: &mut Play,
        size: [u32; 2],
        has_page: bool,
        is_last: bool,
    ) -> (View, Frame) {
        let view = match &*play.arrival {
            // Whatever happens there to the player whom nobody sees.
            Arrival::Start { start, .. } if self.menu.has_map => start.view,
            _ => play.session.view(),
        };
        let is_dark = play.session.is_dark();
        let (logic, share) = (&play.session.game, play.session.share());
        let mut picture = frame(&mut play.figures, logic, share, &view, size);
        play.marks
            .show(&mut picture.strips, |id| logic.way_of(id, share));
        play.marks
            .show_panes(&mut picture.strips, &logic.arms.teeth, logic.panes());
        if let Some(hud) = play.session.hud.as_mut().filter(|_| !has_page) {
            let captions = play.session.captions.as_ref();
            let captions = captions.map(Captions::text).unwrap_or_default();
            let told = self.told.as_ref().map_or("", |(told, _)| told);
            hud.said = if is_last {
                self.menu.words().say("GameUI_Loading").to_owned()
            } else {
                format!("{told}\n{captions}")
            };
            hud.is_dark = is_dark;
            picture.overlay = hud.draw(logic, size);
        }
        (view, picture)
    }
}
