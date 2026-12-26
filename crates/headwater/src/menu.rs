//! The menu: which window is open, what is chosen in it and what the user does there. It draws nothing
//! and changes nothing but the settings; everything else it asks for is an [`Order`].
//! Rules: `docs/behaviour/menu-saves.md`, sections 1 and 2.

use std::rc::Rc;
use std::time::Duration;

use headwater_files::Game;
use headwater_formats::GamePath;
use headwater_formats::keyvalues::{Pair, Value, find_text, parse};
use headwater_hud::{Behind, Page, Pages, Row, Side, Texts};
use headwater_platform::{Button, Event, Labels, Pad, PadKind, Scancode, local_time};
use headwater_render::RayLevel;
use headwater_sound::Click;
use headwater_world::overlay::Image;

use crate::chapters::{Chapter, chapters, has_map};
use crate::gamepad::lettered;
use crate::install::Place;
use crate::keys::{self, Bindings, Command};
use crate::preferences::{Number, Preferences};
use crate::saves::{self, Kind, Save};
use crate::words::Words;

const ENTRIES: &str = "resource/gamemenu.res";
const LARGEST_FILE: u64 = 1 << 20;

/// Whoever holds a button down goes on after this long, and then again and again.
const FIRST_REPEAT: Duration = Duration::from_millis(400);
const NEXT_REPEAT: Duration = Duration::from_millis(100);

/// So many letters can be written about a mistake: more would push the lines below from a small screen.
const MOST_WORDS: usize = 400;

/// Sizes that a window can be given.
const SIZES: [[u32; 2]; 8] = [
    [640, 480],
    [800, 600],
    [1024, 768],
    [1280, 720],
    [1600, 900],
    [1920, 1080],
    [2560, 1440],
    [3840, 2160],
];

/// What the menu cannot do itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    Resume,
    /// Begin the game with this chapter.
    Chapter(usize),
    /// Go on from this save, or remove it.
    Load(usize),
    Delete(usize),
    /// Open another one of the games.
    Game(usize),
    /// Save a report, see [`Menu::report`].
    Report,
    MainMenu,
    Quit,
}

/// What the user has chosen. The program looks at it before each picture.
pub struct Choices {
    pub own: Preferences,
    pub keys: Bindings,
    usual_keys: Bindings,
    /// As the window is now, whoever has changed it.
    pub is_fullscreen: bool,
    pub size: [u32; 2],
    /// Whether the graphics card can trace rays.
    pub can_trace: bool,
    /// The gamepad that was used last.
    pub pad: PadKind,
    /// What the user has just asked for instead.
    pub wants_fullscreen: Option<bool>,
    pub wanted_size: Option<[u32; 2]>,
}

impl Choices {
    pub fn new(own: Preferences, usual_keys: Bindings) -> Self {
        Self {
            keys: Bindings::read(&own.keys, &usual_keys),
            own,
            usual_keys,
            is_fullscreen: false,
            size: [0; 2],
            can_trace: false,
            pad: PadKind::default(),
            wants_fullscreen: None,
            wanted_size: None,
        }
    }

    /// What the files of the game call the language of the menu.
    pub fn language(&self) -> String {
        self.own.language()
    }

    fn has_captions(&self) -> bool {
        self.own.captions.unwrap_or(self.language() != "english")
    }

    fn language_of_captions(&self) -> String {
        let own = self.own.caption_language.clone();
        own.unwrap_or_else(|| self.language())
    }

    /// In which language to show what people say, if at all.
    pub fn captions(&self) -> Option<String> {
        self.has_captions().then(|| self.language_of_captions())
    }
}

/// A line of the main window.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Entry {
    Resume,
    NewGame,
    LoadGame,
    OtherGame,
    Options,
    Report,
    MainMenu,
    Quit,
}

impl Entry {
    /// What `gamemenu.res` calls it. Lines with other commands are not shown.
    fn of(command: &str) -> Option<Self> {
        Some(match command.to_ascii_lowercase().as_str() {
            "resumegame" => Self::Resume,
            "opennewgamedialog" => Self::NewGame,
            "openloadgamedialog" => Self::LoadGame,
            "openoptionsdialog" => Self::Options,
            "openmainmenudialog" => Self::MainMenu,
            "quit" => Self::Quit,
            _ => return None,
        })
    }
}

/// For a game without a list.
const USUAL_ENTRIES: [(Entry, &str); 8] = [
    (Entry::Resume, "GameUI_GameMenu_ResumeGame"),
    (Entry::NewGame, "GameUI_GameMenu_NewGame"),
    (Entry::LoadGame, "GameUI_GameMenu_LoadGame"),
    (Entry::OtherGame, "Headwater_OtherGame"),
    (Entry::Options, "GameUI_GameMenu_Options"),
    (Entry::Report, "Headwater_Report"),
    (Entry::MainMenu, "GameUI_GameMenu_ReturnToMainMenu"),
    (Entry::Quit, "GameUI_GameMenu_Quit"),
];

const DIFFICULTY: &str = "GameUI_Difficulty";
/// Its levels and what they mean.
const LEVELS: [[&str; 2]; 3] = [
    ["GameUI_SkillEasy", "GameUI_EasyDescription"],
    ["GameUI_SkillNormal", "GameUI_NormalDescription"],
    ["GameUI_SkillHard", "GameUI_HardDescription"],
];

/// The words for the chosen one.
fn level_of(choices: &Choices) -> [&'static str; 2] {
    LEVELS[choices.own.get(Number::Difficulty) as usize - 1]
}

/// A line of the window with settings.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Setting {
    Difficulty,
    Language,
    Display,
    Size,
    Number(Number),
    Captions,
    CaptionLanguage,
    Inverted,
    LiveMenu,
    Rays,
    RayLamps,
    Keys,
}

/// How much rays show, and what the menu calls it. The first after "off" is what we advise.
const RAY_LEVELS: [(RayLevel, &str); 4] = [
    (RayLevel::Off, "GameUI_Disabled"),
    (RayLevel::Shadows, "Headwater_RaysShade"),
    (RayLevel::Reflections, "Headwater_RaysReflect"),
    (RayLevel::All, "Headwater_RaysAll"),
];

const SETTINGS: [(Setting, &str); 17] = [
    (Setting::Difficulty, DIFFICULTY),
    (Setting::Language, "Headwater_Language"),
    (Setting::Display, "GameUI_DisplayMode"),
    (Setting::Size, "GameUI_Resolution"),
    (Setting::Number(Number::Brightness), "GameUI_Gamma"),
    (Setting::Number(Number::Field), "GameUI_FOV"),
    (Setting::LiveMenu, "Headwater_LiveMenu"),
    (Setting::Rays, "Headwater_Rays"),
    (Setting::RayLamps, "Headwater_RayLamps"),
    (Setting::Number(Number::Sounds), "GameUI_SoundEffectVolume"),
    (Setting::Number(Number::Music), "GameUI_MusicVolume"),
    (Setting::Captions, "GameUI_CloseCaptions_Checkbox"),
    (Setting::CaptionLanguage, "Headwater_CaptionLanguage"),
    (Setting::Number(Number::Mouse), "GameUI_MouseSensitivity"),
    (Setting::Inverted, "GameUI_ReverseMouse"),
    (
        Setting::Number(Number::Stick),
        "GameUI_Gamepad_JoystickSensitivity",
    ),
    (Setting::Keys, "GameUI_Keyboard"),
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Window {
    Main,
    /// The first line is the difficulty, all others are chapters.
    Chapters,
    Saves,
    /// What to do with one of them.
    Save(usize),
    Games,
    Settings,
    Keys,
    /// Words about a mistake can be written here.
    Report,
    /// The report is there.
    Reported,
    /// Yes or no.
    Ask(Question),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Question {
    /// Leave the one that is played for this chapter.
    NewGame(usize),
    Delete(usize),
    MainMenu,
    Quit,
}

/// A save in the list.
struct Saved {
    save: Save,
    /// The game has its map.
    is_there: bool,
    /// Read when somebody looks at it.
    picture: Option<Option<Rc<Image>>>,
}

/// A window with what is chosen in it, and the first line that is seen.
#[derive(Clone, Copy, Debug)]
struct Level {
    window: Window,
    chosen: usize,
    first: usize,
}

/// What was used last.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Device {
    Keys,
    Mouse,
    Pad,
}

/// All that is needed to use any window.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Up,
    Down,
    Left,
    Right,
    Yes,
    Back,
    Delete,
    /// Takes the last letter back.
    Erase,
    /// Out of the menu at once, whatever is open.
    Close,
}

fn step_of(button: Button, labels: Labels) -> Option<Step> {
    let place = match button {
        Button::Key(place) => place,
        Button::Pad(pad) => {
            return Some(match pad {
                Pad::Up | Pad::StickUp => Step::Up,
                Pad::Down | Pad::StickDown => Step::Down,
                Pad::Left | Pad::StickLeft => Step::Left,
                Pad::Right | Pad::StickRight => Step::Right,
                Pad::Start => Step::Close,
                pad if pad == lettered('A', labels) => Step::Yes,
                pad if pad == lettered('B', labels) => Step::Back,
                pad if pad == lettered('Y', labels) => Step::Delete,
                _ => return None,
            });
        }
        _ => return None,
    };
    Some(match place {
        Scancode::Up | Scancode::W => Step::Up,
        Scancode::Down | Scancode::S => Step::Down,
        Scancode::Left => Step::Left,
        Scancode::Right => Step::Right,
        Scancode::Return | Scancode::KpEnter | Scancode::Space => Step::Yes,
        Scancode::Escape => Step::Back,
        Scancode::Delete => Step::Delete,
        _ => return None,
    })
}

/// The same where one writes: letters are only letters.
fn step_in_text(place: Scancode) -> Option<Step> {
    Some(match place {
        Scancode::Up => Step::Up,
        Scancode::Down => Step::Down,
        Scancode::Return | Scancode::KpEnter => Step::Yes,
        Scancode::Escape => Step::Back,
        Scancode::Backspace => Step::Erase,
        _ => return None,
    })
}

const LEFT_BUTTON: Button = Button::Mouse(1);
const RIGHT_BUTTON: Button = Button::Mouse(2);

pub struct Menu {
    /// The last one is seen. Empty: the menu is closed.
    levels: Vec<Level>,
    is_in_game: bool,
    /// Without one there is not much to choose.
    has_game: bool,
    words: Words,
    /// The name of the game in its main menu.
    logo: Vec<String>,
    entries: Vec<(Entry, String)>,
    pub chapters: Vec<Chapter>,
    saves: Vec<Saved>,
    /// Those that can be opened instead of this one.
    pub games: Vec<Place>,
    /// Behind the main menu.
    pub background: Option<Rc<Image>>,
    /// A map goes on there instead.
    pub has_map: bool,
    /// The file with the settings, for whoever has to write there.
    pub settings: String,
    /// Commands that can have keys, with their names.
    commands: Vec<(usize, String)>,
    /// Languages of the menu and of what people say, with their names.
    languages: Vec<(String, String)>,
    caption_languages: Vec<(String, String)>,
    /// Waits for a key for this command.
    waits_for_key: Option<usize>,
    device: Device,
    pointer: [f32; 2],
    /// The first news of the pointer tell only where it rests: nobody has moved it.
    knows_pointer: bool,
    /// The mouse holds the slider of the chosen line.
    is_sliding: bool,
    /// A button that is held, what it does and when it does so again.
    held: Option<(Button, Step, Duration)>,
    /// A button that has chosen something and is still down.
    pressed: Option<Button>,
    /// What is to be heard now.
    pub click: Option<Click>,
    /// Something that the user should know, below the list.
    pub note: String,
    /// What the user has written about a mistake.
    words_of_user: String,
    /// It is about the run before.
    has_crashed: bool,
    /// Where the last report is.
    reported: String,
}

impl Menu {
    pub fn new(game: &Game, language: &str, pages: &Pages) -> Self {
        let has_game = !game.title().is_empty();
        let logo = match game.logo() {
            _ if !has_game => vec!["HEADWATER".to_owned()],
            [] => vec![game.title().to_owned()],
            logo => logo.to_vec(),
        };
        let mut menu = Self {
            levels: Vec::new(),
            is_in_game: false,
            has_game,
            words: Words::default(),
            logo,
            entries: entries(game),
            chapters: chapters(game),
            saves: Vec::new(),
            games: Vec::new(),
            background: None,
            has_map: false,
            settings: String::new(),
            commands: keys::list(game),
            languages: Vec::new(),
            caption_languages: Vec::new(),
            waits_for_key: None,
            device: Device::Keys,
            pointer: [0.0; 2],
            knows_pointer: false,
            is_sliding: false,
            held: None,
            pressed: None,
            click: None,
            note: String::new(),
            words_of_user: String::new(),
            has_crashed: false,
            reported: String::new(),
        };
        menu.speak(game, language, pages);
        menu
    }

    /// Says everything in another language from now on. One whose letters the engine does not have is
    /// replaced by English.
    pub fn speak(&mut self, game: &Game, language: &str, pages: &Pages) {
        self.words = Words::load(game, language);
        let sample = "GameUI_GameMenu_NewGame";
        if !pages.can_show(self.words.say(sample)) {
            self.words = Words::load(game, "english");
        }
        let folder = GamePath::new("resource").expect("a plain name");
        let names = game.names(&folder, false);
        let list = |start: &str, end: &str| {
            let names = names.iter();
            let own = names.filter_map(|name| name.strip_prefix(start)?.strip_suffix(end));
            // The same language once more under another name.
            let own = own.filter(|name| *name != "koreana");
            let own = own.map(|name| (name.to_owned(), self.name_of(name)));
            own.collect::<Vec<_>>()
        };
        // `None`: the game has no menu in this language.
        let can_show = |name: &str| {
            let texts = Texts::load(game, &["gameui"], &[name]);
            texts.get(sample).map(|text| pages.can_show(text))
        };
        let mut languages = list("gameui_", ".txt");
        languages.retain(|(name, _)| can_show(name) == Some(true));
        let mut captions = list("closecaption_", ".dat");
        captions.retain(|(name, _)| can_show(name) != Some(false));
        (self.languages, self.caption_languages) = (languages, captions);
    }

    /// What the user calls a language of the game.
    fn name_of(&self, language: &str) -> String {
        let key = match language {
            "schinese" => "Simplified_Chinese",
            "tchinese" => "Traditional_Chinese",
            "latam" => "Latam_Spanish",
            other => other,
        };
        let key = format!("GameUI_Language_{key}");
        let name = self.words.say(&key);
        if name == key { language } else { name }.to_owned()
    }

    /// This language of captions, or English if the game or the engine does not have it.
    pub fn readable(&self, language: String) -> String {
        let all = &self.caption_languages;
        if all.is_empty() || all.iter().any(|(name, _)| *name == language) {
            language
        } else {
            "english".to_owned()
        }
    }

    pub fn words(&self) -> &Words {
        &self.words
    }

    /// What is open in it stays so.
    pub fn open(&mut self, is_in_game: bool) {
        if self.is_open() && self.is_in_game == is_in_game {
            return;
        }
        self.is_in_game = is_in_game;
        self.knows_pointer = false;
        self.levels.clear();
        self.push(Window::Main);
        self.held = None;
        self.note.clear();
    }

    pub fn close(&mut self) {
        self.levels.clear();
        self.waits_for_key = None;
        self.is_sliding = false;
        self.held = None;
        self.pressed = None;
    }

    pub fn is_open(&self) -> bool {
        !self.levels.is_empty()
    }

    /// The screen has moved below the pointer.
    pub fn forget_pointer(&mut self) {
        self.knows_pointer = false;
    }

    /// Whether the mouse shows a pointer.
    pub fn has_pointer(&self) -> bool {
        self.device == Device::Mouse
    }

    /// Whether letters are written now.
    pub fn is_typing(&self) -> bool {
        self.levels
            .last()
            .is_some_and(|own| own.window == Window::Report)
    }

    /// Lets the user write a report, about this moment or about the run before that `has_crashed`.
    pub fn ask_report(&mut self, has_crashed: bool) {
        self.has_crashed = has_crashed;
        self.words_of_user.clear();
        self.note.clear();
        self.push(Window::Report);
    }

    /// What the user has written, and whether it is about the run before.
    pub fn report(&self) -> (&str, bool) {
        (self.words_of_user.trim(), self.has_crashed)
    }

    /// The report is there now.
    pub fn reported(&mut self, path: String) {
        self.reported = path;
        self.levels.pop();
        self.push(Window::Reported);
    }

    /// The user is about to change settings.
    pub fn is_choosing(&self) -> bool {
        let has_settings = [Window::Settings, Window::Keys, Window::Chapters];
        let is_choosing = |level: &Level| has_settings.contains(&level.window);
        self.levels.iter().any(is_choosing)
    }

    /// These are there now, the newest first.
    pub fn set_saves(&mut self, saves: Vec<Save>, game: &Game) {
        let saved = |save: Save| Saved {
            is_there: save
                .small
                .as_ref()
                .is_some_and(|small| has_map(game, &small.map)),
            save,
            picture: None,
        };
        self.saves = saves.into_iter().map(saved).collect();
        // Windows about one of them mean another one now.
        let list = self
            .levels
            .iter()
            .position(|level| level.window == Window::Saves);
        if let Some(list) = list {
            self.levels.truncate(list + 1);
        }
    }

    /// The chapter of the newest save that can be read.
    pub fn last_chapter(&self) -> Option<String> {
        let mut saves = self.saves.iter();
        saves.find_map(|saved| Some(saved.save.small.as_ref()?.chapter.clone()))
    }

    pub fn save(&self, number: usize) -> &Save {
        &self.saves[number].save
    }

    fn push(&mut self, window: Window) {
        // Whoever goes on without looking begins the first chapter.
        let chosen = usize::from(window == Window::Chapters);
        self.levels.push(Level {
            window,
            chosen,
            first: 0,
        });
    }

    fn main_entries(&self) -> impl Iterator<Item = &(Entry, String)> {
        let is_shown = |(entry, _): &&(Entry, String)| match entry {
            Entry::Resume | Entry::MainMenu => self.is_in_game,
            Entry::NewGame | Entry::LoadGame => self.has_game,
            Entry::OtherGame => !self.is_in_game && !self.games.is_empty(),
            Entry::Options | Entry::Report | Entry::Quit => true,
        };
        self.entries.iter().filter(is_shown)
    }

    /// Takes in what the user did. `size` is that of the screen.
    pub fn take(
        &mut self,
        time: Duration,
        event: Event,
        choices: &mut Choices,
        pages: &Pages,
        size: [u32; 2],
    ) -> Option<Order> {
        match event {
            Event::Press(button) => {
                if let Some(command) = self.waits_for_key.take() {
                    // Those of a gamepad have commands of their own, so any of them ends the waiting.
                    let is_usable = !matches!(button, Button::Pad(_));
                    if is_usable && button != Button::Key(Scancode::Escape) {
                        choices.keys.give(button, command);
                        choices.own.keys = choices.keys.write();
                    }
                    return None;
                }
                self.device = match button {
                    Button::Key(_) => Device::Keys,
                    Button::Pad(_) => Device::Pad,
                    _ => Device::Mouse,
                };
                if !self.is_typing() && choices.keys.command(button) == Some(Command::Report) {
                    self.ask_report(false);
                    return None;
                }
                match button {
                    LEFT_BUTTON => return self.press(choices, pages, size),
                    RIGHT_BUTTON => return self.step(Step::Back, choices),
                    Button::WheelUp => self.go(-1, false, choices),
                    Button::WheelDown => self.go(1, false, choices),
                    _ => {
                        let step = match button {
                            Button::Key(place) if self.is_typing() => step_in_text(place),
                            _ => step_of(button, choices.pad.labels),
                        }?;
                        let is_held = [Step::Up, Step::Down, Step::Left, Step::Right, Step::Erase];
                        if is_held.contains(&step) {
                            self.held = Some((button, step, time + FIRST_REPEAT));
                        } else if step == Step::Yes {
                            self.pressed = Some(button);
                        }
                        return self.step(step, choices);
                    }
                }
            }
            Event::Release(button) => {
                self.held.take_if(|(own, ..)| *own == button);
                if self.pressed.take_if(|own| *own == button).is_some() {
                    self.click = Some(Click::Release);
                }
                self.is_sliding &= button != LEFT_BUTTON;
            }
            Event::Leave => {
                self.held = None;
                self.pressed = None;
                self.is_sliding = false;
                self.waits_for_key = None;
                self.knows_pointer = false;
            }
            Event::Letter(letter) => {
                let has_room = self.words_of_user.chars().count() < MOST_WORDS;
                if self.is_typing() && has_room && !letter.is_control() {
                    self.words_of_user.push(letter);
                }
            }
            // It is a button too.
            Event::Stick { .. } => {}
            Event::Move { to, .. } => {
                let is_known = std::mem::replace(&mut self.knows_pointer, true);
                let has_moved = std::mem::replace(&mut self.pointer, to) != to;
                if !is_known || !has_moved || self.waits_for_key.is_some() {
                    return None;
                }
                self.device = Device::Mouse;
                let page = self.page(choices, pages, size);
                let found = pages.at(&page, size, to);
                if self.is_sliding {
                    // It follows the mouse also above and below its line.
                    let level = self.levels.last()?;
                    let place = pages.along(&page, size, to[0]);
                    self.slide(level.chosen, place, choices);
                } else if let Some((row, _)) = found {
                    self.point(row);
                }
            }
        }
        None
    }

    /// Goes on while a button is held.
    pub fn repeat(&mut self, now: Duration, choices: &mut Choices) {
        while let Some((_, step, next)) = &mut self.held
            && *next <= now
        {
            *next += NEXT_REPEAT;
            if *next + FIRST_REPEAT < now {
                // After a long pause it does not catch up.
                *next = now + NEXT_REPEAT;
            }
            let step = *step;
            self.step(step, choices);
        }
    }

    fn press(&mut self, choices: &mut Choices, pages: &Pages, size: [u32; 2]) -> Option<Order> {
        let page = self.page(choices, pages, size);
        let (row, place) = pages.at(&page, size, self.pointer)?;
        self.levels.last_mut()?.chosen = row;
        if let Some(place) = place {
            self.is_sliding = true;
            self.slide(row, place, choices);
            return None;
        }
        self.pressed = Some(LEFT_BUTTON);
        self.step(Step::Yes, choices)
    }

    /// Chooses a line of the window.
    fn point(&mut self, row: usize) {
        if let Some(level) = self.levels.last_mut()
            && std::mem::replace(&mut level.chosen, row) != row
        {
            self.click = Some(Click::Over);
        }
    }

    fn slide(&mut self, row: usize, place: f32, choices: &mut Choices) {
        if let Some((Setting::Number(number), _)) = SETTINGS.get(row) {
            let range = number.range();
            let steps = (range.most - range.least) / range.step;
            let step = (place * steps as f32).round() as i32;
            choices.own.set(*number, range.least + step * range.step);
        }
    }

    /// Goes along the list. From its end to its beginning only if it `turns`.
    fn go(&mut self, by: isize, turns: bool, choices: &Choices) {
        let count = self.rows(choices).len().max(1) as isize;
        if let Some(level) = self.levels.last() {
            let next = level.chosen as isize + by;
            self.point(if turns {
                next.rem_euclid(count)
            } else {
                next.clamp(0, count - 1)
            } as usize);
        }
    }

    fn step(&mut self, step: Step, choices: &mut Choices) -> Option<Order> {
        let Level { window, chosen, .. } = *self.levels.last()?;
        match step {
            Step::Up => self.go(-1, true, choices),
            Step::Down => self.go(1, true, choices),
            Step::Left | Step::Right => {
                if window == Window::Settings {
                    let by = if step == Step::Left { -1 } else { 1 };
                    // It is as loud as the sounds are now.
                    self.click = Some(Click::Over);
                    self.change(SETTINGS[chosen].0, by, false, choices);
                } else if (window, chosen) == (Window::Chapters, 0) {
                    let by = if step == Step::Left { -1 } else { 1 };
                    self.click = Some(Click::Over);
                    self.change(Setting::Difficulty, by, false, choices);
                }
            }
            Step::Erase => {
                self.words_of_user.pop();
            }
            Step::Close => {
                return self.is_in_game.then_some(Order::Resume);
            }
            Step::Back => {
                self.note.clear();
                if self.levels.len() > 1 {
                    self.levels.pop();
                } else if self.is_in_game {
                    return Some(Order::Resume);
                }
            }
            Step::Delete if window == Window::Saves && chosen < self.saves.len() => {
                self.push(Window::Ask(Question::Delete(chosen)));
            }
            Step::Delete => {
                if window == Window::Keys
                    && let Some((command, _)) = self.commands.get(chosen)
                {
                    choices.keys.clear(*command);
                    choices.own.keys = choices.keys.write();
                }
            }
            Step::Yes => {
                self.click = Some(Click::Press);
                return self.choose(window, chosen, choices);
            }
        }
        None
    }

    fn choose(&mut self, window: Window, chosen: usize, choices: &mut Choices) -> Option<Order> {
        match window {
            Window::Main => {
                let entry = self.main_entries().nth(chosen)?.0;
                match entry {
                    Entry::Resume => return Some(Order::Resume),
                    Entry::NewGame => self.push(Window::Chapters),
                    Entry::LoadGame => self.push(Window::Saves),
                    Entry::OtherGame => self.push(Window::Games),
                    Entry::Options => self.push(Window::Settings),
                    Entry::Report => self.ask_report(false),
                    Entry::MainMenu => self.push(Window::Ask(Question::MainMenu)),
                    Entry::Quit => self.push(Window::Ask(Question::Quit)),
                }
            }
            Window::Chapters if chosen == 0 => self.change(Setting::Difficulty, 1, true, choices),
            Window::Chapters => {
                let chapter = chosen - 1;
                let is_there = self.chapters.get(chapter)?.is_there;
                match self.is_in_game {
                    _ if !is_there => {}
                    true => self.push(Window::Ask(Question::NewGame(chapter))),
                    false => return Some(Order::Chapter(chapter)),
                }
            }
            Window::Saves if chosen < self.saves.len() => self.push(Window::Save(chosen)),
            Window::Saves => {}
            // The last line removes it, and the one before is only there if it can be loaded.
            Window::Save(number) => match self.saves[number].is_there && chosen == 0 {
                true => return Some(Order::Load(number)),
                false => self.push(Window::Ask(Question::Delete(number))),
            },
            Window::Games => return (chosen < self.games.len()).then_some(Order::Game(chosen)),
            Window::Settings => self.change(SETTINGS[chosen].0, 1, true, choices),
            Window::Keys => match self.commands.get(chosen) {
                Some((command, _)) => self.waits_for_key = Some(*command),
                None => {
                    choices.own.keys.clear();
                    choices.keys = choices.usual_keys.clone();
                }
            },
            Window::Report => return Some(Order::Report),
            Window::Reported => return self.step(Step::Back, choices),
            Window::Ask(question) => {
                self.levels.pop();
                if chosen == 0 {
                    return Some(match question {
                        Question::NewGame(chapter) => Order::Chapter(chapter),
                        Question::Delete(save) => Order::Delete(save),
                        Question::MainMenu => Order::MainMenu,
                        Question::Quit => Order::Quit,
                    });
                }
            }
        }
        None
    }

    /// Takes the next value or the one before. From the last one to the first only if it `turns`: so
    /// everything can be chosen with one button.
    fn change(&mut self, setting: Setting, by: i32, turns: bool, choices: &mut Choices) {
        let next = |now: usize, count: usize| {
            let next = now as i32 + by;
            let count = count.max(1) as i32;
            if turns {
                next.rem_euclid(count) as usize
            } else {
                next.clamp(0, count - 1) as usize
            }
        };
        let turn = |number: Number, own: &mut Preferences| {
            let range = number.range();
            let now = own.get(number);
            let wanted = now + by * range.step;
            own.set(
                number,
                if turns && now >= range.most {
                    range.least
                } else {
                    wanted
                },
            );
        };
        let language = |all: &[(String, String)], own: &str| {
            let now = all.iter().position(|(name, _)| name == own);
            all.get(now.map_or(0, |now| next(now, all.len())))
                .map(|(name, _)| name.clone())
        };
        match setting {
            Setting::Language => {
                let found = language(&self.languages, &choices.language());
                choices.own.language = found.or(choices.own.language.take());
            }
            Setting::CaptionLanguage => {
                let now = self.readable(choices.language_of_captions());
                let found = language(&self.caption_languages, &now);
                choices.own.caption_language = found.or(choices.own.caption_language.take());
            }
            Setting::Display => choices.wants_fullscreen = Some(!choices.is_fullscreen),
            Setting::Size if choices.is_fullscreen => turn(Number::Scale, &mut choices.own),
            Setting::Size => {
                let area = |size: &[u32; 2]| size[0] * size[1];
                let own = area(&choices.size);
                let now = SIZES.iter().position(|size| area(size) >= own);
                let now = now.unwrap_or(SIZES.len() - 1);
                // Between two of them the larger one is the next.
                let is_between = SIZES[now] != choices.size && by > 0;
                let wanted = if is_between {
                    now
                } else {
                    next(now, SIZES.len())
                };
                choices.wanted_size = Some(SIZES[wanted]);
            }
            Setting::Number(number) => turn(number, &mut choices.own),
            Setting::Difficulty => turn(Number::Difficulty, &mut choices.own),
            Setting::Captions => choices.own.captions = Some(!choices.has_captions()),
            Setting::Inverted => choices.own.is_mouse_inverted ^= true,
            Setting::LiveMenu => choices.own.is_menu_alive ^= true,
            Setting::Rays if !choices.can_trace => {}
            Setting::Rays => {
                let levels = RAY_LEVELS.map(|(level, _)| level);
                let now = levels.iter().position(|level| *level == choices.own.rays);
                choices.own.rays = levels[next(now.unwrap_or(0), levels.len())];
            }
            Setting::RayLamps => choices.own.has_ray_lamps ^= choices.can_trace,
            Setting::Keys if turns => self.push(Window::Keys),
            Setting::Keys => {}
        }
    }

    fn value(&self, setting: Setting, choices: &Choices) -> (String, Option<f32>) {
        let say = |key: &str| self.words.say(key).to_owned();
        let on = |is_on: bool| match is_on {
            true => say("GameUI_Enabled"),
            false => say("GameUI_Disabled"),
        };
        let name = |all: &[(String, String)], own: String| {
            let found = all.iter().find(|(name, _)| *name == own);
            found.map_or(own, |(_, name)| name.clone())
        };
        let text = match setting {
            Setting::Difficulty => say(level_of(choices)[0]),
            Setting::Language => name(&self.languages, choices.language()),
            Setting::CaptionLanguage => {
                let own = self.readable(choices.language_of_captions());
                name(&self.caption_languages, own)
            }
            Setting::Display if choices.is_fullscreen => say("GameUI_Fullscreen"),
            Setting::Display => say("GameUI_Windowed"),
            Setting::Size if choices.is_fullscreen => {
                format!("{} %", choices.own.get(Number::Scale))
            }
            Setting::Size => choices.size.map(|side| side.to_string()).join(" × "),
            Setting::Number(number) => {
                let (range, value) = (number.range(), choices.own.get(number));
                let share = (value - range.least) as f32 / (range.most - range.least) as f32;
                return (range.show(value), Some(share));
            }
            Setting::Captions => on(choices.has_captions()),
            Setting::Inverted => on(choices.own.is_mouse_inverted),
            Setting::LiveMenu => on(choices.own.is_menu_alive),
            Setting::Rays | Setting::RayLamps if !choices.can_trace => say("Headwater_NoRays"),
            Setting::Rays => {
                let mut levels = RAY_LEVELS.iter();
                let own = levels.find(|(level, _)| *level == choices.own.rays);
                say(own.map_or("GameUI_Disabled", |(_, name)| name))
            }
            Setting::RayLamps => on(choices.own.has_ray_lamps),
            Setting::Keys => "…".to_owned(),
        };
        (text, None)
    }

    fn title(&self, chapter: &Chapter) -> String {
        if chapter.name.is_empty() {
            return chapter.map.clone();
        }
        let own = self.words.chapter(&chapter.name);
        own.map_or_else(|| self.number(chapter), str::to_owned)
    }

    /// What the user calls a save: its chapter, or its map if nobody knows that.
    fn title_of(&self, saved: &Saved) -> String {
        let Some(small) = &saved.save.small else {
            return self.words.say("Headwater_Damaged").to_owned();
        };
        let mut chapters = self.chapters.iter();
        let chapter = chapters.find(|own| !own.name.is_empty() && own.name == small.chapter);
        chapter.map_or_else(|| small.map.clone(), |chapter| self.title(chapter))
    }

    /// Everything else that is known about it.
    fn about(&self, saved: &Saved) -> Vec<String> {
        let say = |key: &'static str| self.words.say(key);
        let mut lines = vec![self.title_of(saved)];
        let Some(small) = &saved.save.small else {
            let name = saved.save.path.file_name().unwrap_or_default();
            lines.push(name.to_string_lossy().into_owned());
            return lines;
        };
        let kind = match small.kind {
            Kind::Automatic => "Headwater_Entrance",
            Kind::Quick => "Valve_Quick_Save",
            Kind::Other => "Headwater_Unknown",
        };
        let minutes = small.seconds / 60;
        lines.extend([
            small.map.clone(),
            say(kind).to_owned(),
            date(small.date),
            format!(
                "{}: {} {} {} {}",
                say("Headwater_Played"),
                minutes / 60,
                say("Headwater_Hours"),
                minutes % 60,
                say("Headwater_Minutes"),
            ),
        ]);
        lines
    }

    fn number(&self, chapter: &Chapter) -> String {
        format!("{} {}", self.words.say("Headwater_Chapter"), chapter.name)
    }

    /// What is seen while a map is loaded, and how much of that is done.
    pub fn loading(&self, done: f32) -> Page {
        Page {
            is_main: true,
            logo: self.logo.clone(),
            note: self.words.say("GameUI_Loading").to_owned(),
            progress: Some(done),
            behind: Behind::Picture(self.background.clone()),
            ..Page::default()
        }
    }

    /// The lines of the window that is seen.
    fn rows(&self, choices: &Choices) -> Vec<Row> {
        let say = |key: &str| self.words.say(key).to_owned();
        let plain = |name: String| Row {
            name,
            ..Row::default()
        };
        match self.levels.last().map(|level| level.window) {
            None => Vec::new(),
            Some(Window::Main) => {
                let entries = self.main_entries();
                entries.map(|(_, title)| plain(say(title))).collect()
            }
            Some(Window::Chapters) => {
                let row = |chapter: &Chapter| Row {
                    name: self.title(chapter),
                    is_off: !chapter.is_there,
                    ..Row::default()
                };
                let level = Row {
                    name: say(DIFFICULTY),
                    value: say(level_of(choices)[0]),
                    ..Row::default()
                };
                [level]
                    .into_iter()
                    .chain(self.chapters.iter().map(row))
                    .collect()
            }
            Some(Window::Saves) => {
                let row = |saved: &Saved| Row {
                    name: self.title_of(saved),
                    // The day and the time are enough to tell the last ones apart.
                    value: saved.save.small.as_ref().map_or_else(String::new, |small| {
                        date(small.date).get(5..).unwrap_or_default().to_owned()
                    }),
                    is_off: !saved.is_there,
                    ..Row::default()
                };
                self.saves.iter().map(row).collect()
            }
            Some(Window::Save(number)) => {
                let load = self.saves[number].is_there.then_some("Headwater_Load");
                let keys = load.into_iter().chain(["GameUI_ConfirmDeleteSaveGame_OK"]);
                keys.map(|key| plain(say(key))).collect()
            }
            Some(Window::Games) => {
                let games = self.games.iter();
                games.map(|place| plain(place.game.title.clone())).collect()
            }
            Some(Window::Settings) => SETTINGS
                .iter()
                .map(|(setting, title)| {
                    let (value, share) = self.value(*setting, choices);
                    let is_off = *setting == Setting::CaptionLanguage && !choices.has_captions();
                    Row {
                        name: say(title),
                        value,
                        share,
                        is_off,
                    }
                })
                .collect(),
            Some(Window::Keys) => {
                let commands = self.commands.iter().map(|(command, title)| {
                    let keys: Vec<_> = choices.keys.buttons(*command).map(Button::name).collect();
                    let value = if self.waits_for_key == Some(*command) {
                        "…".to_owned()
                    } else if keys.is_empty() {
                        say("Headwater_NoKey")
                    } else {
                        keys.join(", ")
                    };
                    Row {
                        name: say(title),
                        value,
                        ..Row::default()
                    }
                });
                let last = plain(say("GameUI_UseDefaults"));
                commands.chain([last]).collect()
            }
            Some(Window::Report) => vec![plain(say("Headwater_SaveReport"))],
            Some(Window::Reported) => vec![plain(say("Headwater_Done"))],
            Some(Window::Ask(_)) => ["GameUI_Yes", "GameUI_No"]
                .map(|key| plain(say(key)))
                .into(),
        }
    }

    /// What the window that is seen looks like now.
    pub fn page(&mut self, choices: &Choices, pages: &Pages, size: [u32; 2]) -> Page {
        let Some(level) = self.levels.last().copied() else {
            return Page::default();
        };
        let save = match level.window {
            Window::Saves => Some(level.chosen),
            Window::Save(number) | Window::Ask(Question::Delete(number)) => Some(number),
            _ => None,
        };
        let save = save.filter(|number| *number < self.saves.len());
        if let Some(saved) = save.map(|number| &mut self.saves[number]) {
            let path = &saved.save.path;
            saved.picture.get_or_insert_with(|| saves::picture(path));
        }
        let save = save.map(|number| &self.saves[number]);
        let say = |key: &str| self.words.say(key).to_owned();
        let mut page = Page {
            rows: self.rows(choices),
            behind: match self.has_map {
                _ if self.is_in_game => Behind::Game,
                true => Behind::Map,
                false => Behind::Picture(self.background.clone()),
            },
            note: self.note.clone(),
            hints: self.hints(level.window, choices.pad.labels),
            ..Page::default()
        };
        match level.window {
            Window::Main => {
                page.is_main = true;
                page.logo = self.logo.clone();
                if !self.has_game {
                    let [what, how] = ["Headwater_NoGame", "Headwater_HowToGive"].map(say);
                    page.text = format!("{what}\n{how}\n{}", self.settings);
                }
            }
            Window::Chapters => {
                page.heading = say("GameUI_GameMenu_NewGame");
                let chapter = level.chosen.checked_sub(1);
                let chapter = chapter.and_then(|chapter| self.chapters.get(chapter));
                let about_level = Side {
                    picture: None,
                    lines: level_of(choices).map(say).into(),
                };
                let about_chapter = |chapter: &Chapter| {
                    let mut lines = vec![self.title(chapter)];
                    if !chapter.name.is_empty() {
                        lines.extend([self.number(chapter), chapter.map.clone()]);
                    }
                    let picture = chapter.picture.clone();
                    Side { picture, lines }
                };
                page.side = Some(chapter.map_or(about_level, about_chapter));
                if self.chapters.is_empty() {
                    page.text = say("Headwater_NoChapters");
                } else if chapter.is_some_and(|chapter| !chapter.is_there) {
                    page.note = say("Headwater_NoMap");
                }
            }
            Window::Saves | Window::Save(_) => {
                page.heading = say("GameUI_GameMenu_LoadGame");
                match save {
                    None => page.text = say("GameUI_NoSaveGamesToDisplay"),
                    Some(saved) if saved.save.small.is_none() => {
                        page.note = say("GameUI_SaveGame_CorruptFile").replace('\n', " ");
                    }
                    Some(saved) if !saved.is_there => page.note = say("Headwater_NoSavedMap"),
                    Some(saved) if saved.save.is_full => {}
                    Some(_) => page.note = say("Headwater_BeginsAgain"),
                }
            }
            Window::Games => page.heading = say("Headwater_OtherGame"),
            Window::Settings => {
                page.heading = say("GameUI_GameMenu_Options");
                let (setting, _) = SETTINGS[level.chosen.min(SETTINGS.len() - 1)];
                if setting == Setting::Number(Number::Brightness) {
                    page.greys = Some(choices.own.power());
                    page.note = say("Headwater_Greys");
                } else if setting == Setting::Difficulty {
                    page.note = say(level_of(choices)[1]);
                }
            }
            Window::Keys => {
                page.heading = say("GameUI_Keyboard");
                if self.waits_for_key.is_some() {
                    page.note = say("Headwater_PressKey");
                }
            }
            Window::Report => {
                page.heading = say("Headwater_Report");
                let what = match self.has_crashed {
                    true => "Headwater_ReportCrash",
                    false => "Headwater_ReportWhat",
                };
                let [what, words] = [what, "Headwater_ReportWords"].map(say);
                // The line shows where the next letter goes.
                page.text = format!("{what}\n\n{words}\n{}_", self.words_of_user);
            }
            Window::Reported => {
                page.heading = say("Headwater_ReportSaved");
                page.text = format!("{}\n{}", say("Headwater_PassItOn"), self.reported);
            }
            Window::Ask(Question::NewGame(chapter)) => {
                let chapter = self.chapters.get(chapter);
                page.heading = chapter
                    .map(|chapter| self.title(chapter))
                    .unwrap_or_default();
                page.text = say("GameUI_NewGameWarning");
            }
            Window::Ask(Question::Delete(_)) => {
                page.heading = say("GameUI_ConfirmDeleteSaveGame_Title");
                page.text = say("GameUI_ConfirmDeleteSaveGame_Info");
            }
            Window::Ask(Question::MainMenu) => {
                page.heading = say("GameUI_GameMenu_ReturnToMainMenu");
                page.text = say("GameUI_DisconnectConfirmationText");
            }
            Window::Ask(Question::Quit) => {
                page.heading = say("GameUI_QuitConfirmationTitle");
                page.text = say("GameUI_QuitConfirmationText");
            }
        }
        if self.is_in_game
            && matches!(
                level.window,
                Window::Ask(Question::Quit | Question::MainMenu)
            )
        {
            page.text = format!("{}\n{}", page.text, say("Headwater_BeginsAgain"));
        }
        page.side = page.side.or(save.map(|saved| Side {
            picture: saved.picture.clone().flatten(),
            lines: self.about(saved),
        }));
        page.chosen = level.chosen.min(page.rows.len().saturating_sub(1));
        // Only so far that the chosen line is seen, and no empty lines at the end.
        let room = pages.room(&page, size);
        let least = (page.chosen + 1).saturating_sub(room);
        let most = page.chosen.min(page.rows.len().saturating_sub(room));
        page.first = level.first.clamp(least.min(most), most);
        if let Some(level) = self.levels.last_mut() {
            (level.chosen, level.first) = (page.chosen, page.first);
        }
        page
    }

    /// What the buttons do in this window, for the device that was used last.
    fn hints(&self, window: Window, labels: Labels) -> String {
        let say = |key: &'static str| self.words.say_alike(key);
        let [yes, back, remove] = match (self.device, labels) {
            (Device::Keys, _) => ["Headwater_Enter", "Headwater_Escape", "Headwater_Delete"],
            (Device::Mouse, _) => ["Headwater_LeftButton", "Headwater_RightButton", ""],
            (Device::Pad, Labels::Shapes) => {
                ["Headwater_Cross", "Headwater_Circle", "Headwater_Triangle"]
            }
            // There are no other words for these.
            (Device::Pad, _) => ["A", "B", "Y"],
        };
        let hint =
            |button: &'static str, does: &'static str| format!("{}: {}", say(button), say(does));
        if self.waits_for_key.is_some() {
            return hint(back, "Headwater_Cancel");
        }
        let mut hints = vec![hint(yes, "GameUI_Select")];
        let is_level =
            window == Window::Chapters && self.levels.last().is_some_and(|level| level.chosen == 0);
        if (window == Window::Settings || is_level) && self.device != Device::Mouse {
            hints.push(hint("Headwater_Keys", "Headwater_Change"));
        }
        if matches!(window, Window::Keys | Window::Saves) && !remove.is_empty() {
            hints.push(hint(remove, "Headwater_Remove"));
        }
        if self.levels.len() > 1 || self.is_in_game {
            hints.push(hint(back, "GameUI_Back"));
        }
        hints.join("     ")
    }
}

/// When something was saved, where the user is.
fn date(seconds: u64) -> String {
    let time = local_time(seconds).unwrap_or_default();
    let [year, month, day, hour, minute] = time;
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}")
}

/// The lines of the main window in the order of the game, with keys of their texts.
fn entries(game: &Game) -> Vec<(Entry, String)> {
    let read = || parse(&game.load(ENTRIES, LARGEST_FILE).ok()?).ok();
    let pairs = read().map(|document| document.pairs).unwrap_or_default();
    let list = pairs.iter().find_map(|pair| match &pair.value {
        Value::Block(list) => Some(&list[..]),
        Value::Text(_) => None,
    });
    let entry = |pair: &Pair| {
        let Value::Block(keys) = &pair.value else {
            return None;
        };
        let order = find_text(keys, "InGameOrder").and_then(|order| order.parse::<i32>().ok());
        let entry = Entry::of(find_text(keys, "command")?)?;
        Some((
            order.unwrap_or(0),
            entry,
            find_text(keys, "label")?.to_owned(),
        ))
    };
    let mut found: Vec<_> = list.unwrap_or_default().iter().filter_map(entry).collect();
    // Those with the same number stay in the order of the file.
    found.sort_by_key(|(order, ..)| *order);
    let mut entries: Vec<(Entry, String)> = Vec::new();
    for (_, entry, label) in found {
        if !entries.iter().any(|(own, _)| *own == entry) {
            entries.push((entry, label));
        }
    }
    // Nobody can be left without the way out.
    for (place, (entry, label)) in USUAL_ENTRIES.iter().enumerate() {
        if !entries.iter().any(|(own, _)| own == entry) {
            entries.insert(place.min(entries.len()), (*entry, (*label).to_owned()));
        }
    }
    entries
}

#[cfg(test)]
mod tests {
    use headwater_test_game::{GAME, TempDir, menu, temporary, write_file};

    use super::*;
    use crate::saves::Small;

    const SMALL: [u32; 2] = [640, 480];
    const NOW: Duration = Duration::from_secs(1);

    struct Try {
        dir: TempDir,
        menu: Menu,
        choices: Choices,
        pages: Pages,
        size: [u32; 2],
    }

    impl Try {
        fn new(language: &str) -> Self {
            let dir = temporary();
            menu::write(dir.path());
            let game = Game::open(dir.path(), GAME).unwrap();
            let mut own = Preferences::default();
            own.language = Some(language.to_owned());
            let choices = Choices::new(own, Bindings::of_the_game(&game).unwrap());
            let pages = Pages::new(&game);
            Self {
                dir,
                menu: Menu::new(&game, &choices.language(), &pages),
                choices,
                pages,
                size: SMALL,
            }
        }

        fn take(&mut self, event: Event) -> Option<Order> {
            let Self {
                menu,
                choices,
                pages,
                size,
                ..
            } = self;
            menu.take(NOW, event, choices, pages, *size)
        }

        fn press(&mut self, name: &str) -> Option<Order> {
            let button = Button::named(name).unwrap();
            let order = self.take(Event::Press(button));
            self.take(Event::Release(button));
            order
        }

        fn page(&mut self) -> Page {
            self.menu.page(&self.choices, &self.pages, self.size)
        }

        /// The chosen line and its value.
        fn chosen(&mut self) -> (String, String) {
            let page = self.page();
            let row = page.rows[page.chosen].clone();
            (row.name, row.value)
        }

        /// Goes to a line with the arrow keys only.
        fn find(&mut self, name: &str) {
            for _ in 0..50 {
                if self.chosen().0 == name {
                    return;
                }
                self.press("Down");
            }
            panic!("no line {name}: {:?}", self.page().rows);
        }

        /// A place on a line that is seen, so far from its left side to its right one.
        fn place(&mut self, name: &str, share: f32) -> [f32; 2] {
            let page = self.page();
            let [width, height] = self.size.map(|side| side as f32);
            let is_there = |place: [f32; 2]| {
                let found = self.pages.at(&page, self.size, place);
                found.is_some_and(|(row, _)| page.rows[row].name == name)
            };
            // Every line is higher than this, and begins left of the middle.
            let mut rows = (0..200).map(|n| height * n as f32 / 200.0);
            let y = rows.find(|y| is_there([width * 0.3, *y]));
            let y = y.unwrap_or_else(|| panic!("no line {name} is seen: {:?}", page.rows));
            let across = || (0..400).map(|n| width * n as f32 / 400.0);
            let mut inside = across().filter(|x| is_there([*x, y]));
            let left = inside.next().unwrap();
            let right = inside.next_back().unwrap();
            [left + (right - left) * share, y]
        }

        fn point(&mut self, to: [f32; 2]) {
            self.take(Event::Move { by: [1.0, 0.0], to });
        }

        fn click(&mut self, name: &str, share: f32) -> Option<Order> {
            let to = self.place(name, share);
            self.point(to);
            let order = self.take(Event::Press(LEFT_BUTTON));
            self.take(Event::Release(LEFT_BUTTON));
            order
        }
    }

    #[test]
    fn the_lines_are_those_of_the_game_in_its_order_and_in_the_language_of_the_user() {
        let mut test = Try::new("russian");
        test.menu.open(true);
        let names = |test: &mut Try| -> Vec<String> {
            let rows = test.page().rows.into_iter();
            rows.map(|row| row.name).collect()
        };
        // The game has no Russian word for some of it.
        let resume = "ВОЗОБНОВИТЬ ИГРУ";
        let first = [
            "НАЧАТЬ СНАЧАЛА",
            "ЗАГРУЗИТЬ ИГРУ",
            "НАСТРОЙКИ",
            "СООБЩИТЬ ОБ ОШИБКЕ",
        ];
        let last = ["ВЕРНУТЬСЯ К ПЕРВОМУ МЕНЮ", "ВЫХОД"];
        assert_eq!(names(&mut test), [&[resume], &first[..], &last].concat());
        test.menu.open(false);
        assert_eq!(names(&mut test), [&first[..], &last[1..]].concat());
        // One without letters is replaced.
        let mut test = Try::new("japanese");
        test.menu.open(true);
        assert_eq!(
            names(&mut test)[1..4],
            ["BEGIN ANEW", "LOAD GAME", "CHOICES"]
        );
        let own: Vec<_> = test
            .menu
            .languages
            .iter()
            .map(|(name, _)| &name[..])
            .collect();
        assert_eq!(own, ["english", "russian"]);

        // Without any game there is a menu too.
        let nothing = Game::default();
        let pages = Pages::new(&nothing);
        let mut menu = Menu::new(&nothing, "russian", &pages);
        menu.open(false);
        let choices = Choices::new(Preferences::default(), Bindings::usual());
        let page = menu.page(&choices, &pages, SMALL);
        let names: Vec<_> = page.rows.iter().map(|row| &row.name[..]).collect();
        assert_eq!(names, ["НАСТРОЙКИ", "СООБЩИТЬ ОБ ОШИБКЕ", "ВЫХОД"]);
        assert!(page.text.contains("ИГРА НЕ НАЙДЕНА"));
        assert_eq!(page.logo, ["HEADWATER"]);
    }

    /// Scenario "Нет файлов меню" of the same file.
    #[test]
    fn captions_are_only_in_languages_whose_letters_can_be_shown() {
        let mut test = Try::new("english");
        for (language, sample) in [("ukrainian", "НОВА ГРА: ЄІЇҐ"), ("korean", "새 게임")]
        {
            let folder = test.dir.path().join(GAME).join("resource");
            let text = format!("lang {{ Tokens {{ GameUI_GameMenu_NewGame \"{sample}\" }} }}");
            write_file(&folder.join(format!("gameui_{language}.txt")), text);
            write_file(&folder.join(format!("closecaption_{language}.dat")), "");
        }
        let game = Game::open(test.dir.path(), GAME).unwrap();
        test.menu.speak(&game, "ukrainian", &test.pages);
        assert_eq!(
            test.menu.words().say("GameUI_GameMenu_NewGame"),
            "НОВА ГРА: ЄІЇҐ"
        );
        let readable = |language: &str| test.menu.readable(language.to_owned());
        assert_eq!(
            ["ukrainian", "korean"].map(readable),
            ["ukrainian", "english"]
        );
        for list in [&test.menu.languages, &test.menu.caption_languages] {
            let has = |language| list.iter().any(|(name, _)| name == language);
            assert!(has("ukrainian") && !has("korean"), "{list:?}");
        }
    }

    #[test]
    fn a_game_without_any_file_for_the_menu_has_one_too() {
        let dir = temporary();
        let game = Game::open(dir.path(), GAME).unwrap();
        let mut choices = Choices::new(Preferences::default(), Bindings::usual());
        let pages = Pages::new(&game);
        let mut menu = Menu::new(&game, "english", &pages);
        menu.open(false);
        let names = |menu: &mut Menu, choices: &Choices| -> Vec<String> {
            let rows = menu.page(choices, &pages, SMALL).rows.into_iter();
            rows.map(|row| row.name).collect()
        };
        let expected = [
            "NEW GAME",
            "LOAD GAME",
            "OPTIONS",
            "REPORT A PROBLEM",
            "QUIT",
        ];
        assert_eq!(names(&mut menu, &choices), expected);
        let mut enter = || {
            let press = Event::Press(Button::named("Return").unwrap());
            menu.take(NOW, press, &mut choices, &pages, SMALL)
        };
        assert_eq!(enter(), None);
        // There are no chapters, but a map.
        assert_eq!(enter(), Some(Order::Chapter(0)));
        let rows = names(&mut menu, &choices);
        assert_eq!(rows, ["Difficulty", headwater_test_game::MAP]);
    }

    /// Chapters have their own names, and one without a map cannot begin.
    #[test]
    fn a_chapter_is_chosen_by_its_name_and_picture() {
        let mut test = Try::new("russian");
        test.menu.open(false);
        test.find("НАЧАТЬ СНАЧАЛА");
        test.press("Return");
        let page = test.page();
        let rows: Vec<_> = page
            .rows
            .iter()
            .map(|row| (&row.name[..], row.is_off))
            .collect();
        let expected = [
            ("Сложность", false),
            ("ПОДВАЛ", false),
            ("«МЫ НЕ ПОДНИМАЕМСЯ НА ЧЕРДАК...»", false),
            ("Глава 9", true),
            // Not translated, but better than the title that another game has for it.
            ("THE END", false),
            ("Глава 10", true),
        ];
        assert_eq!(rows, expected);
        let side = page.side.unwrap();
        assert!(side.picture.is_some());
        assert_eq!(side.lines, ["ПОДВАЛ", "Глава 1", "cellar"]);
        // The line above them changes the level at once, for the settings too.
        test.press("Up");
        let level = |test: &mut Try| (test.chosen().1, test.choices.own.get(Number::Difficulty));
        assert_eq!(level(&mut test), ("Обычная".to_owned(), 2));
        test.press("Right");
        assert_eq!(level(&mut test), ("Трудная".to_owned(), 3));
        assert!(test.page().side.unwrap().lines[1].contains("патронов"));
        test.press("Right");
        assert_eq!(level(&mut test).1, 3);
        assert_eq!(test.press("Return"), None);
        assert_eq!(level(&mut test), ("Лёгкая".to_owned(), 1));
        assert!(test.menu.is_choosing());
        test.find("Глава 9");
        assert_eq!(test.press("Return"), None);
        assert_eq!(test.page().note, "Карты этой главы нет");
        test.press("Up");
        assert_eq!(test.press("Return"), Some(Order::Chapter(1)));
        // Whoever plays already is asked.
        test.menu.open(true);
        test.find("НАЧАТЬ СНАЧАЛА");
        test.press("Return");
        assert_eq!(test.press("Return"), None);
        assert_eq!(test.page().heading, "ПОДВАЛ");
        assert_eq!(test.press("Return"), Some(Order::Chapter(0)));
    }

    fn save(kind: Kind, chapter: &str, map: &str) -> Save {
        let small = Small {
            kind,
            date: 1_766_689_200,
            seconds: 4321,
            chapter: chapter.to_owned(),
            map: map.to_owned(),
            game: String::new(),
            look: [0.0; 2],
            entrance: None,
        };
        Save {
            path: "/no/such/7.hws".into(),
            small: Some(small),
            is_full: false,
        }
    }

    /// A chapter, a map without one, a map that is gone, and a damaged file.
    fn saves() -> Vec<Save> {
        let damaged = Save {
            path: "/no/such/2.hws".into(),
            small: None,
            is_full: false,
        };
        vec![
            save(Kind::Automatic, "2", "cellar"),
            save(Kind::Quick, "", "CELLAR"),
            save(Kind::Other, "1", "../cellar"),
            damaged,
        ]
    }

    #[test]
    fn a_save_is_loaded_or_removed_with_four_buttons() {
        let mut test = Try::new("english");
        let game = Game::open(test.dir.path(), GAME).unwrap();
        test.menu.open(false);
        test.find("LOAD GAME");
        test.press("Return");
        assert_eq!(test.page().text, "There are no saved games");
        assert_eq!(test.press("Return"), None);
        assert_eq!(test.press("Delete"), None);
        test.menu.set_saves(saves(), &game);
        let rows = test.page().rows;
        let names: Vec<_> = rows.iter().map(|row| (&row.name[..], row.is_off)).collect();
        let expected = [
            ("\"WE DO NOT GO INTO THE ATTIC...\"", false),
            ("CELLAR", false),
            ("THE CELLAR", true),
            ("Damaged", true),
        ];
        assert_eq!(names, expected);
        let lines = test.page().side.unwrap().lines;
        assert_eq!(lines[1..3], ["cellar", "Entrance of the map"]);
        assert!(lines[3].starts_with("2025-12-2"), "{lines:?}");
        assert_eq!(lines[4], "Played: 1 h 12 min");
        test.press("Down");
        test.press("Return");
        assert_eq!(test.chosen().0, "Load");
        assert_eq!(test.press("Return"), Some(Order::Load(1)));
        // Removing is asked twice, whichever way one goes.
        test.press("Down");
        assert_eq!(test.press("Return"), None);
        assert_eq!(test.press("Return"), Some(Order::Delete(1)));
        test.press("Escape");
        test.press("Delete");
        assert_eq!(test.press("Escape"), None);
        test.press("Delete");
        assert_eq!(test.press("Return"), Some(Order::Delete(1)));
        // What cannot be loaded can only be removed.
        for number in [2, 3] {
            test.press("Down");
            test.press("Return");
            assert_eq!(test.page().rows.len(), 1);
            assert!(!test.page().note.is_empty());
            assert_eq!(test.press("Return"), None);
            assert_eq!(test.press("Return"), Some(Order::Delete(number)));
            test.press("Escape");
        }
        // The list gets shorter while a window tells of one that is gone.
        test.press("Return");
        test.menu.set_saves(Vec::new(), &game);
        assert_eq!(test.page().text, "There are no saved games");
    }

    /// Scenario "Управление" of `openspec/changes/menu-saves/specs/menu/spec.md`: up, down, yes and
    /// back are enough for everything.
    #[test]
    fn four_buttons_are_enough() {
        let mut test = Try::new("english");
        test.menu.open(true);
        test.find("CHOICES");
        test.press("Return");
        assert!(test.menu.is_choosing());
        test.choices.size = [640, 480];
        let before = test.choices.own.clone();
        // What the graphics card cannot do says so and stays off.
        test.find("Ray tracing");
        test.press("Return");
        assert_eq!(test.chosen().1, "Not on this graphics card");
        assert_eq!(test.choices.own.rays, RayLevel::Off);
        test.choices.can_trace = true;
        test.press("Return");
        assert_eq!(test.choices.own.rays, RayLevel::Shadows);
        test.choices.own.rays = RayLevel::Off;
        for (_, title) in &SETTINGS[..15] {
            let name = test.menu.words.say(title).to_owned();
            test.find(&name);
            let first = test.chosen().1;
            // Every value comes by, and the first one again.
            let mut seen = vec![first.clone()];
            for _ in 0..70 {
                test.press("Return");
                let is_fullscreen = test.choices.wants_fullscreen.take();
                test.choices.is_fullscreen = is_fullscreen.unwrap_or(test.choices.is_fullscreen);
                let size = test.choices.wanted_size.take();
                test.choices.size = size.unwrap_or(test.choices.size);
                let value = test.chosen().1;
                if value == first {
                    break;
                }
                seen.push(value);
            }
            assert_eq!(test.chosen().1, first, "{name}: {seen:?}");
            assert!(seen.len() >= 2, "{name}: {seen:?}");
        }
        assert_eq!(
            test.choices.own.get(Number::Sounds),
            before.get(Number::Sounds)
        );

        test.find("Keyboard");
        test.press("Return");
        // The order and the names of the game come first.
        assert_eq!(test.chosen(), ("Jump".to_owned(), "Space".to_owned()));
        test.press("Down");
        assert_eq!(test.chosen(), ("Go ahead".to_owned(), "W".to_owned()));
        test.press("Return");
        // Even a key of the menu can be one of the game, but not the one that leads out.
        test.press("Down");
        assert_eq!(test.chosen().1, "W, Down");
        test.press("Return");
        test.press("Escape");
        assert_eq!(test.chosen().1, "W, Down");
        // Taken from another command, which shows that it has none now.
        test.press("Return");
        test.press("Space");
        assert_eq!(test.chosen().1, "Down, Space");
        test.press("Up");
        assert_eq!(test.chosen().1, "none");
        assert!(!test.choices.own.keys.is_empty());
        test.press("Delete");
        test.find("Use the usual keys");
        test.press("Return");
        assert!(test.choices.own.keys.is_empty());
        assert_eq!(test.choices.keys, test.choices.usual_keys);

        test.press("Escape");
        test.press("Escape");
        assert!(!test.menu.is_choosing());
        test.find("LEAVE");
        assert_eq!(test.press("Return"), None);
        test.find("No");
        assert_eq!(test.press("Return"), None);
        test.press("Return");
        test.find("Yes");
        assert_eq!(test.press("Return"), Some(Order::Quit));
        assert_eq!(test.press("Escape"), Some(Order::Resume));
    }

    /// Scenario "Консоль" of the same file: a new game, a save, the settings and the way out with the
    /// cross and two buttons, whatever is written on them.
    #[test]
    fn a_gamepad_is_enough() {
        for (labels, yes, back, names) in [
            (Labels::Letters, Pad::South, Pad::East, ["A", "B", "Y"]),
            (Labels::Swapped, Pad::East, Pad::South, ["A", "B", "Y"]),
            (
                Labels::Shapes,
                Pad::South,
                Pad::East,
                ["Cross", "Circle", "Triangle"],
            ),
        ] {
            let mut test = Try::new("english");
            test.choices.pad.labels = labels;
            let game = Game::open(test.dir.path(), GAME).unwrap();
            test.menu.set_saves(saves(), &game);
            let press = |test: &mut Try, pad: Pad| {
                let button = Button::Pad(pad);
                let order = test.take(Event::Press(button));
                test.take(Event::Release(button));
                order
            };
            // Goes down to a line, once with the cross and once with the stick.
            let find = |test: &mut Try, name: &str, down: Pad| {
                for _ in 0..30 {
                    if test.chosen().0 == name {
                        return;
                    }
                    press(test, down);
                }
                panic!("no line {name}");
            };
            test.menu.open(false);
            find(&mut test, "BEGIN ANEW", Pad::Down);
            assert_eq!(press(&mut test, yes), None);
            assert_eq!(press(&mut test, yes), Some(Order::Chapter(0)));
            assert_eq!(press(&mut test, back), None);
            find(&mut test, "LOAD GAME", Pad::StickDown);
            press(&mut test, yes);
            let hints = format!(
                "{}: Select     {}: Remove     {}: Back",
                names[0], names[2], names[1]
            );
            assert_eq!(test.page().hints, hints);
            press(&mut test, yes);
            assert_eq!(press(&mut test, yes), Some(Order::Load(0)));
            press(&mut test, back);
            press(&mut test, lettered('Y', labels));
            assert_eq!(press(&mut test, yes), Some(Order::Delete(0)));
            press(&mut test, back);
            find(&mut test, "CHOICES", Pad::Down);
            press(&mut test, yes);
            find(&mut test, "Sound volume", Pad::Down);
            press(&mut test, Pad::Left);
            press(&mut test, Pad::StickLeft);
            assert_eq!(test.choices.own.get(Number::Sounds), 80);
            // The keys can be looked at, but its own buttons are not among them.
            find(&mut test, "Keyboard", Pad::Down);
            press(&mut test, yes);
            press(&mut test, yes);
            assert_eq!(test.page().hints, format!("{}: Cancel", names[1]));
            press(&mut test, back);
            assert_eq!(test.chosen().1, "Space");
            assert!(test.choices.own.keys.is_empty());
            // Without a game there is nowhere to go back to.
            assert_eq!(press(&mut test, Pad::Start), None);
            press(&mut test, back);
            press(&mut test, back);
            find(&mut test, "LEAVE", Pad::Down);
            press(&mut test, yes);
            assert_eq!(press(&mut test, yes), Some(Order::Quit));

            // In a game one button closes all windows at once.
            test.menu.open(true);
            find(&mut test, "CHOICES", Pad::Down);
            press(&mut test, yes);
            assert_eq!(press(&mut test, Pad::Start), Some(Order::Resume));
            // The hints are those of what was used last.
            test.press("Down");
            assert!(test.page().hints.starts_with("Enter: "));
        }
    }

    #[test]
    fn the_mouse_is_enough() {
        for size in [SMALL, [1920, 1080], [300, 700]] {
            let mut test = Try::new("english");
            test.size = size;
            test.menu.open(true);
            assert_eq!(test.click("CHOICES", 0.5), None);
            assert!(test.menu.has_pointer());
            let sound = "Sound volume";
            // Beside the slider the line is like a button, on it the place counts.
            let mut value = |share: f32| {
                test.click(sound, share);
                test.choices.own.get(Number::Sounds)
            };
            assert_eq!([value(0.1), value(0.1)], [0, 10]);
            let at = [0.75, 0.8].map(&mut value);
            assert!(at[0] < at[1] && at[0] > 0 && at[1] < 100, "{at:?}");
            // Held, it follows the mouse out of its line.
            let place = test.place(sound, 0.75);
            test.point(place);
            test.take(Event::Press(LEFT_BUTTON));
            test.point([size[0] as f32, 0.0]);
            assert_eq!(test.choices.own.get(Number::Sounds), 100);
            test.point([0.0, 0.0]);
            assert_eq!(test.choices.own.get(Number::Sounds), 0);
            test.take(Event::Release(LEFT_BUTTON));
            test.point([size[0] as f32, 0.0]);
            assert_eq!(test.choices.own.get(Number::Sounds), 0);

            // The last line of a long list is reached with the wheel.
            let down = |test: &mut Try| {
                for _ in 0..40 {
                    test.press("Wheel down");
                }
            };
            down(&mut test);
            test.click("Keyboard", 0.2);
            down(&mut test);
            assert_eq!(test.chosen().0, "Use the usual keys");
            test.click("Pause", 0.5);
            test.press("Mouse 3");
            assert_eq!(test.chosen().1, "Pause, Mouse 3");
            assert_eq!(test.press("Mouse 2"), None);
            test.press("Mouse 2");
            // Beside the list nothing happens.
            test.point([size[0] as f32 - 1.0, 1.0]);
            assert_eq!(test.press("Mouse 1"), None);
            test.click("LEAVE", 0.9);
            assert_eq!(test.click("Yes", 0.1), Some(Order::Quit));
            assert_eq!(test.press("Mouse 2"), Some(Order::Resume));
        }
    }

    /// The system tells where the pointer is when a window opens below it.
    #[test]
    fn a_pointer_that_rests_on_a_line_chooses_nothing() {
        let mut test = Try::new("english");
        test.menu.open(true);
        let place = test.place("LEAVE", 0.5);
        let first = test.chosen();
        test.point(place);
        test.point(place);
        assert_eq!(
            (test.chosen(), test.menu.has_pointer()),
            (first.clone(), false)
        );
        // The window grows and the pointer stays.
        test.menu.forget_pointer();
        test.point([place[0], place[1] + 1.0]);
        assert_eq!((test.chosen(), test.menu.has_pointer()), (first, false));
        test.point([place[0] + 1.0, place[1]]);
        assert_eq!(
            (test.chosen().0, test.menu.has_pointer()),
            ("LEAVE".to_owned(), true)
        );
    }

    #[test]
    fn everything_that_is_chosen_can_be_heard() {
        let mut test = Try::new("english");
        test.menu.open(true);
        let heard = |test: &mut Try, event: Event| {
            test.take(event);
            test.menu.click.take()
        };
        let [down, yes, wheel] =
            ["Down", "Return", "Wheel up"].map(|name| Button::named(name).unwrap());
        assert_eq!(heard(&mut test, Event::Press(down)), Some(Click::Over));
        assert_eq!(heard(&mut test, Event::Release(down)), None);
        assert_eq!(heard(&mut test, Event::Press(wheel)), Some(Click::Over));
        // The list has ended.
        assert_eq!(heard(&mut test, Event::Press(wheel)), None);
        test.find("CHOICES");
        test.menu.click = None;
        assert_eq!(heard(&mut test, Event::Press(yes)), Some(Click::Press));
        assert_eq!(heard(&mut test, Event::Release(yes)), Some(Click::Release));
        // It is below what is seen at first, and another line is chosen.
        test.find("Mouse speed");
        test.press("Down");
        test.menu.click = None;
        let place = test.place("Mouse speed", 0.1);
        let to = |x: f32| Event::Move {
            by: [1.0, 0.0],
            to: [place[0] + x, place[1]],
        };
        heard(&mut test, to(0.0));
        assert_eq!(heard(&mut test, to(1.0)), Some(Click::Over));
        assert_eq!(heard(&mut test, to(2.0)), None);
    }

    #[test]
    fn a_held_button_goes_on_through_the_list() {
        let mut test = Try::new("english");
        test.menu.open(true);
        test.find("CHOICES");
        test.press("Return");
        let down = Button::named("Down").unwrap();
        test.take(Event::Press(down));
        let mut at = |millis: u64| {
            let now = NOW + Duration::from_millis(millis);
            test.menu.repeat(now, &mut test.choices);
            test.menu.levels.last().unwrap().chosen
        };
        assert_eq!(
            [0, 399, 401, 499, 501, 701].map(&mut at),
            [1, 1, 2, 2, 3, 5]
        );
        // A long break is not made up for.
        assert_eq!(at(60_000), 6);
        test.take(Event::Release(down));
        let before = test.menu.levels.last().unwrap().chosen;
        test.menu.repeat(NOW * 100, &mut test.choices);
        assert_eq!(test.menu.levels.last().unwrap().chosen, before);
    }

    /// Requirement "640 × 480 и 3840 × 2160" of `docs/behaviour/menu-saves.md`, section 7.
    /// Scenarios "Со словами", "Буквы" and "Только геймпад" of
    /// `openspec/changes/bug-reports/specs/bug-reports/spec.md`.
    #[test]
    fn a_report_takes_words_and_needs_none() {
        let mut test = Try::new("russian");
        test.menu.open(true);
        test.find("СООБЩИТЬ ОБ ОШИБКЕ");
        assert!(!test.menu.is_typing());
        test.press("Return");
        assert!(test.menu.is_typing());
        // These would go up and down, choose and remove.
        for (key, letter) in [("W", 'ц'), ("Space", ' '), ("S", 'ы'), ("Delete", '\u{7f}')] {
            assert_eq!(test.press(key), None);
            test.take(Event::Letter(letter));
        }
        assert_eq!(test.menu.report(), ("ц ы", false));
        test.press("Backspace");
        assert_eq!(test.menu.report().0, "ц");
        assert!(test.page().text.ends_with("ц _"), "{}", test.page().text);
        for _ in 0..2 * MOST_WORDS {
            test.take(Event::Letter('ы'));
        }
        assert_eq!(test.menu.report().0.chars().count(), MOST_WORDS);
        assert_eq!(test.press("Return"), Some(Order::Report));
        // A disk can be full: then the words are still there.
        assert!(test.menu.is_typing());
        test.menu.reported("/home/Имя Фамилия/a.zip".to_owned());
        assert!(!test.menu.is_typing());
        assert!(test.page().text.contains("/home/Имя Фамилия/a.zip"));
        test.press("Return");
        assert_eq!(test.chosen().0, "СООБЩИТЬ ОБ ОШИБКЕ");

        // The key works in every window, and what was written before is gone.
        test.press("F8");
        assert_eq!(test.menu.report(), ("", false));
        // A gamepad needs no letters.
        let yes = Event::Press(Button::Pad(lettered('A', test.choices.pad.labels)));
        assert_eq!(test.take(yes), Some(Order::Report));
        // And one can go away without a report.
        test.press("Escape");
        assert!(!test.menu.is_typing() && test.menu.is_open());

        // After a crash the main menu asks by itself.
        test.menu.open(false);
        test.menu.ask_report(true);
        assert!(test.page().text.contains("закрылся неожиданно"));
        assert_eq!(test.menu.report(), ("", true));
    }

    #[test]
    fn nothing_leaves_the_screen_in_any_window() {
        for language in ["english", "russian"] {
            for size in [SMALL, [3840, 2160], [320, 240], [720, 720]] {
                let mut test = Try::new(language);
                test.size = size;
                let game = Game::open(test.dir.path(), GAME).unwrap();
                test.menu.set_saves(saves(), &game);
                test.menu.open(true);
                let windows = [
                    Window::Main,
                    Window::Chapters,
                    Window::Saves,
                    Window::Save(0),
                    Window::Ask(Question::Delete(3)),
                    Window::Ask(Question::NewGame(1)),
                    Window::Ask(Question::MainMenu),
                    Window::Settings,
                    Window::Keys,
                    Window::Report,
                    Window::Reported,
                    Window::Ask(Question::Quit),
                ];
                test.menu.words_of_user = "дверь не открылась ".repeat(MOST_WORDS / 19);
                test.menu.reported = format!("/home/{}/a.zip", "Имя Фамилия/".repeat(8));
                for window in windows {
                    test.menu.push(window);
                    let mut drawn = None;
                    // Without any game the main window has a long text.
                    test.menu.has_game = window != Window::Main;
                    test.menu.settings = "/home/somebody/.config/headwater/settings.txt".to_owned();
                    for _ in 0..test.page().rows.len() {
                        test.press("Down");
                        let page = test.page();
                        let room = test.pages.room(&page, size);
                        assert!((page.first..page.first + room).contains(&page.chosen));
                        if drawn.replace(page.first) == Some(page.first) {
                            continue;
                        }
                        let overlay = test.pages.draw(&page, size);
                        assert!(overlay.corners.len() > 100);
                        for corner in &overlay.corners {
                            let [x, y] = corner.place;
                            let is_inside = (-1.0..=size[0] as f32 + 1.0).contains(&x)
                                && (-1.0..=size[1] as f32 + 1.0).contains(&y);
                            assert!(is_inside, "{window:?} {size:?}: {:?}", corner.place);
                        }
                    }
                }
            }
        }
    }
}
