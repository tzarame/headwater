//! What the user has chosen, and the file that remembers it: `settings.txt` in a folder of the user.
//! Rules: `docs/behaviour/menu-saves.md`, 2.3 and 2.4.

use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

use headwater_formats::keyvalues::{self, Pair, Value};
use headwater_platform::is_inside;
use headwater_render::RayLevel;

use crate::disk;

const FILE: &str = "settings.txt";
/// Where a file goes that cannot be understood, once there is something new to write.
const DAMAGED: &str = "settings.bad.txt";
const LARGEST_FILE: u64 = 64 << 10;
const HEADER: &str =
    "// Settings of Headwater. They can be changed here while it is not running.\n";

/// Where the settings of the user are, if there is a place for them.
pub fn file() -> Option<PathBuf> {
    Some(headwater_platform::settings_folder()?.join(FILE))
}

/// Numbers that the user can choose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Number {
    /// How finely the map is drawn, in percent.
    Scale,
    Brightness,
    Field,
    Sounds,
    Music,
    /// In tenths.
    Mouse,
    /// In hundredths.
    Stick,
    /// 1 to 3, see `headwater_game::Difficulty`.
    Difficulty,
}

pub struct Range {
    /// In the file.
    key: &'static str,
    pub least: i32,
    pub most: i32,
    pub step: i32,
    usual: i32,
    /// So many of them are 1 for the user.
    parts: i32,
}

impl Range {
    pub fn show(&self, value: i32) -> String {
        let digits = self.parts.ilog10() as usize;
        format!("{:.digits$}", f64::from(value) / f64::from(self.parts))
    }

    /// `None` for what cannot be chosen.
    fn read(&self, text: &str) -> Option<i32> {
        let value: f64 = text.trim().parse().ok()?;
        let value = (value * f64::from(self.parts)).round();
        let is_allowed = (f64::from(self.least)..=f64::from(self.most)).contains(&value);
        is_allowed.then_some(value as i32)
    }
}

/// In the order of [`Number`].
const RANGES: [Range; 8] = [
    range("picture_percent", [50, 100, 25], 100),
    range("brightness", [-5, 5, 1], 0),
    range("field_of_view", [75, 120, 5], 75),
    range("sound_volume", [0, 100, 10], 100),
    range("music_volume", [0, 100, 10], 100),
    Range {
        parts: 10,
        ..range("mouse_speed", [1, 60, 1], 30)
    },
    Range {
        parts: 100,
        ..range("stick_speed", [50, 200, 5], 100)
    },
    range("difficulty", [1, 3, 1], 2),
];

const fn range(key: &'static str, [least, most, step]: [i32; 3], usual: i32) -> Range {
    Range {
        key,
        least,
        most,
        step,
        usual,
        parts: 1,
    }
}

impl Number {
    pub fn range(self) -> &'static Range {
        &RANGES[self as usize]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Preferences {
    /// As in the names of the files of the game. `None`: that of the system.
    pub language: Option<String>,
    /// `None`: nobody has chosen yet.
    pub is_fullscreen: Option<bool>,
    /// Of the window, in units of the window system, see `Window::units`.
    pub size: [u32; 2],
    numbers: [i32; RANGES.len()],
    /// Whether to show what people say. `None`: only if the user does not understand English.
    pub captions: Option<bool>,
    /// `None`: the one of the menu.
    pub caption_language: Option<String>,
    pub is_mouse_inverted: bool,
    /// Behind the main menu a map takes the place of its picture.
    pub is_menu_alive: bool,
    /// How much rays show, on a graphics card that can trace them.
    pub rays: RayLevel,
    /// Whether these also find the shadows that lamps cast on walls, in place of the baked ones.
    pub has_ray_lamps: bool,
    /// See `Bindings::read`. Empty: those of the game.
    pub keys: Vec<Pair>,
    /// The game that was played last: the folder that holds it, and its own name there.
    pub game: Option<(PathBuf, String)>,
    /// What this version of the engine does not know. It stays in the file.
    others: Vec<Pair>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            language: None,
            is_fullscreen: None,
            size: [1280, 720],
            numbers: RANGES.map(|range| range.usual),
            captions: None,
            caption_language: None,
            is_mouse_inverted: false,
            // The console has too little memory and power for that (1.2).
            is_menu_alive: !cfg!(target_arch = "aarch64"),
            rays: RayLevel::Off,
            has_ray_lamps: false,
            keys: Vec::new(),
            game: None,
            others: Vec::new(),
        }
    }
}

/// By the number in the file. 1 meant all of it before there were levels.
const RAYS: [RayLevel; 4] = [
    RayLevel::Off,
    RayLevel::All,
    RayLevel::Shadows,
    RayLevel::Reflections,
];

fn read_rays(text: &str) -> Option<RayLevel> {
    RAYS.get(text.parse::<usize>().ok()?).copied()
}

fn yes_or_no(text: &str) -> Option<bool> {
    match text {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    }
}

/// Part of the name of a file of the game.
pub fn is_language(text: &str) -> bool {
    let is_letter = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
    (1..=32).contains(&text.len()) && text.chars().all(is_letter)
}

impl Preferences {
    pub fn get(&self, number: Number) -> i32 {
        self.numbers[number as usize]
    }

    pub fn set(&mut self, number: Number, value: i32) {
        let Range { least, most, .. } = *number.range();
        self.numbers[number as usize] = value.clamp(least, most);
    }

    /// What the files of the game call the language of the user.
    pub fn language(&self) -> String {
        let system = || language_of(&headwater_platform::language().unwrap_or_default()).to_owned();
        self.language.clone().unwrap_or_else(system)
    }

    /// What the colors of the map are raised to, see `Finish`.
    pub fn power(&self) -> f32 {
        1.0 - 0.08 * self.get(Number::Brightness) as f32
    }

    /// `None` if this is not a file of settings at all. Values that make no sense are left out.
    fn read(data: &[u8], warnings: &mut Vec<String>) -> Option<Self> {
        let pairs = keyvalues::parse(data).ok()?.pairs;
        let mut own = Self::default();
        let mut known = 0;
        let (mut folder, mut game) = (None, None);
        for pair in &pairs {
            let key = pair.key.to_ascii_lowercase();
            known += 1;
            let text = match &pair.value {
                Value::Text(text) => text.as_str(),
                Value::Block(keys) if key == "keys" => {
                    own.keys = keys.clone();
                    continue;
                }
                Value::Block(_) => {
                    known -= 1;
                    own.others.push(pair.clone());
                    continue;
                }
            };
            let language = || is_language(text).then(|| text.to_ascii_lowercase());
            let is_good = match key.as_str() {
                "language" => language().map(|name| own.language = Some(name)),
                "fullscreen" => yes_or_no(text).map(|is_on| own.is_fullscreen = Some(is_on)),
                "window_size" => read_size(text).map(|size| own.size = size),
                "captions" => yes_or_no(text).map(|is_on| own.captions = Some(is_on)),
                "caption_language" => language().map(|name| own.caption_language = Some(name)),
                "mouse_inverted" => yes_or_no(text).map(|is_on| own.is_mouse_inverted = is_on),
                "live_menu" => yes_or_no(text).map(|is_on| own.is_menu_alive = is_on),
                "rays" => read_rays(text).map(|level| own.rays = level),
                "ray_lamps" => yes_or_no(text).map(|is_on| own.has_ray_lamps = is_on),
                "game_folder" => folder.replace(PathBuf::from(text)).map(drop).or(Some(())),
                "game" => game.replace(text.to_owned()).map(drop).or(Some(())),
                _ => match RANGES.iter().position(|range| range.key == key) {
                    Some(number) => RANGES[number]
                        .read(text)
                        .map(|value| own.numbers[number] = value),
                    None => {
                        known -= 1;
                        own.others.push(pair.clone());
                        continue;
                    }
                },
            };
            if is_good.is_none() {
                let line = pair.line;
                warnings.push(format!(
                    "{FILE}: line {line}: {key} cannot be {text:?}, the usual value is used"
                ));
            }
        }
        own.game = folder
            .filter(|folder: &PathBuf| folder.is_absolute())
            .zip(game);
        (known > 0 || pairs.is_empty()).then_some(own)
    }

    fn write(&self) -> String {
        let mut pairs = Vec::new();
        let mut add = |key: &str, value: Option<String>| {
            pairs.extend(value.map(|value| Pair::text(key, value)));
        };
        let number = |is_on: bool| u8::from(is_on).to_string();
        add("language", self.language.clone());
        add("fullscreen", self.is_fullscreen.map(number));
        add(
            "window_size",
            Some(self.size.map(|n| n.to_string()).join("x")),
        );
        for (range, value) in RANGES.iter().zip(self.numbers) {
            add(range.key, Some(range.show(value)));
        }
        add("captions", self.captions.map(number));
        add("caption_language", self.caption_language.clone());
        add("mouse_inverted", Some(number(self.is_mouse_inverted)));
        add("live_menu", Some(number(self.is_menu_alive)));
        let rays = RAYS.iter().position(|level| *level == self.rays);
        add("rays", rays.map(|number| number.to_string()));
        add("ray_lamps", Some(number(self.has_ray_lamps)));
        if let Some((folder, game)) = &self.game {
            add("game_folder", folder.to_str().map(str::to_owned));
            add("game", Some(game.clone()));
        }
        if !self.keys.is_empty() {
            pairs.push(Pair::block("keys", self.keys.clone()));
        }
        pairs.extend(self.others.iter().cloned());
        format!("{HEADER}{}", keyvalues::write(&pairs))
    }
}

/// Width and height with an `x` between them.
pub fn read_size(text: &str) -> Option<[u32; 2]> {
    let (width, height) = text.split_once('x')?;
    let size = [width, height].map(|side| side.trim().parse().ok());
    let size = [size[0]?, size[1]?];
    size.iter()
        .all(|side| (1..=16384).contains(side))
        .then_some(size)
}

/// The file of the settings.
pub struct Store {
    /// `None` if nothing can be remembered.
    path: Option<PathBuf>,
    is_damaged: bool,
    /// What is in the file, as far as this program knows.
    written: String,
}

impl Store {
    /// Reads the settings in a folder. Whatever is wrong with the file, there are always some; the
    /// reasons are for the log. Nothing is written yet.
    pub fn open(folder: Option<PathBuf>) -> (Self, Preferences, Vec<String>) {
        let mut store = Self {
            path: folder.map(|folder| folder.join(FILE)),
            is_damaged: false,
            written: String::new(),
        };
        let mut warnings = Vec::new();
        let Some(path) = &store.path else {
            let reason = "the system names no folder for the settings, they are not remembered";
            return (store, Preferences::default(), vec![reason.to_owned()]);
        };
        let mut data = Vec::new();
        let read =
            File::open(path).and_then(|file| file.take(LARGEST_FILE + 1).read_to_end(&mut data));
        let shown = path.display();
        let own = match read {
            Ok(_) if data.len() as u64 <= LARGEST_FILE => Preferences::read(&data, &mut warnings),
            Ok(_) => None,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return (store, Preferences::default(), warnings);
            }
            Err(error) => {
                // It may be fine, so nobody writes over it.
                warnings.push(format!(
                    "{shown}: cannot read: {error}; the usual settings are used and changes are \
                     not remembered"
                ));
                store.path = None;
                return (store, Preferences::default(), warnings);
            }
        };
        let Some(own) = own else {
            warnings = vec![format!(
                "{shown} is damaged, the usual settings are used. It becomes {DAMAGED} when new \
                 ones are written"
            )];
            store.is_damaged = true;
            return (store, Preferences::default(), warnings);
        };
        store.written = own.write();
        (store, own, warnings)
    }

    /// Where the file is, or would be.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Remembers the settings if they are different from those in the file. `root` is the folder of
    /// the game: nothing is ever written there.
    pub fn save(&mut self, own: &Preferences, root: Option<&Path>) -> Result<(), String> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let text = own.write();
        if text == self.written {
            return Ok(());
        }
        let shown = path.display();
        if root.is_some_and(|root| is_inside(path, root)) {
            let reason = format!("{shown} lies in the folder of the game, so it is not written");
            self.path = None;
            return Err(reason);
        }
        let fail = |error| format!("{shown}: the settings are not remembered: {error}");
        if self.is_damaged {
            fs::rename(path, path.with_file_name(DAMAGED)).map_err(fail)?;
            self.is_damaged = false;
        }
        disk::replace(path, &[text.as_bytes()]).map_err(fail)?;
        self.written = text;
        Ok(())
    }
}

/// What the files of the game call a language of the system, for example `ru_RU.UTF-8`.
pub fn language_of(system: &str) -> &'static str {
    let own = system.to_ascii_lowercase().replace('-', "_");
    // Those with a country come first.
    let known = [
        ("es_mx", "latam"),
        ("es_419", "latam"),
        ("pt_br", "brazilian"),
        ("zh_tw", "tchinese"),
        ("zh_hk", "tchinese"),
        ("zh", "schinese"),
        ("bg", "bulgarian"),
        ("cs", "czech"),
        ("da", "danish"),
        ("de", "german"),
        ("el", "greek"),
        ("es", "spanish"),
        ("fi", "finnish"),
        ("fr", "french"),
        ("hu", "hungarian"),
        ("it", "italian"),
        ("ja", "japanese"),
        ("ko", "korean"),
        ("nb", "norwegian"),
        ("nl", "dutch"),
        ("no", "norwegian"),
        ("pl", "polish"),
        ("pt", "portuguese"),
        ("ro", "romanian"),
        ("ru", "russian"),
        ("sv", "swedish"),
        ("th", "thai"),
        ("tr", "turkish"),
        ("uk", "ukrainian"),
        ("vi", "vietnamese"),
    ];
    let found = known.iter().find(|(start, _)| own.starts_with(start));
    found.map_or("english", |(_, name)| name)
}

#[cfg(test)]
mod tests {
    use headwater_test_game::{TempDir, write_file};

    use super::*;

    fn open(dir: &TempDir) -> (Store, Preferences, Vec<String>) {
        Store::open(Some(dir.path().to_owned()))
    }

    fn some() -> Preferences {
        let mut own = Preferences {
            language: Some("russian".to_owned()),
            is_fullscreen: Some(false),
            size: [800, 600],
            captions: Some(true),
            caption_language: Some("german".to_owned()),
            is_mouse_inverted: true,
            keys: vec![Pair::text("+forward", "Up"), Pair::text("+back", "")],
            game: Some(("/games/Half-Life 2".into(), "hl2".to_owned())),
            ..Preferences::default()
        };
        own.set(Number::Mouse, 5);
        own.set(Number::Brightness, -99);
        own.set(Number::Music, 40);
        own
    }

    #[test]
    fn everything_is_remembered_and_what_is_unknown_stays() {
        let dir = TempDir::new();
        let (mut store, own, warnings) = open(&dir);
        assert_eq!((own, warnings), (Preferences::default(), vec![]));
        store.save(&some(), None).unwrap();
        let path = dir.path().join(FILE);
        let mut text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"mouse_speed\"\t\"0.5\"\n\"") && text.starts_with("//"));
        // Before there were levels, 1 was all that rays show.
        text.push_str("newer { a b } newest \"c\"\nsound_volume 0\nrays 1\n");
        fs::write(&path, text).unwrap();
        let (mut store, mut own, warnings) = open(&dir);
        assert_eq!(warnings, [""; 0]);
        assert_eq!(
            [Number::Brightness, Number::Sounds].map(|n| own.get(n)),
            [-5, 0]
        );
        assert_eq!(own.rays, RayLevel::All);
        own.rays = RayLevel::Reflections;
        own.is_mouse_inverted = false;
        store.save(&own, None).unwrap();
        let (_, again, _) = open(&dir);
        // Lines are counted anew.
        assert_eq!(again.write(), own.write());
        assert_eq!(again.rays, RayLevel::Reflections);
        assert_eq!((again.others.len(), &again.game), (2, &some().game));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    /// Scenario "Испорченный файл" of `openspec/changes/menu-saves/specs/settings/spec.md`.
    #[test]
    fn a_damaged_file_gives_the_usual_values_and_stays_beside() {
        let binary: Vec<u8> = (0..5000_u32).map(|n| ((n * n) >> 3) as u8).collect();
        let large = "// too long\n".repeat(6000);
        for content in [
            &b"language \"russian"[..],
            b"poem { roses red }",
            &binary,
            large.as_bytes(),
        ] {
            let dir = TempDir::new();
            let path = dir.path().join(FILE);
            write_file(&path, content);
            let (mut store, own, warnings) = open(&dir);
            assert_eq!((own, warnings.len()), (Preferences::default(), 1));
            // Nothing happens to it until there is something new.
            assert_eq!(fs::read(&path).unwrap(), content);
            store.save(&some(), None).unwrap();
            assert_eq!(fs::read(dir.path().join(DAMAGED)).unwrap(), content);
            assert_eq!(open(&dir).1.write(), some().write());
        }
        // Nothing is lost with an empty one.
        let dir = TempDir::new();
        write_file(&dir.path().join(FILE), "");
        assert_eq!(open(&dir).1, Preferences::default());
    }

    #[test]
    fn values_without_a_sense_are_replaced_one_by_one() {
        let dir = TempDir::new();
        let text = "language ../../etc\nfullscreen maybe\nwindow_size 0x5\nsound_volume 101\n\
                    mouse_speed NaN\nbrightness 1e99\nmusic_volume 30\ngame_folder relative\ngame hl2";
        write_file(&dir.path().join(FILE), text);
        let (_, own, warnings) = open(&dir);
        assert_eq!(warnings.len(), 6, "{warnings:?}");
        let mut expected = Preferences::default();
        expected.set(Number::Music, 30);
        assert_eq!(own, expected);
    }

    #[test]
    fn no_damage_stops_the_engine() {
        let whole = some().write().into_bytes();
        let mut random = 1_u32;
        let mut next = |most: usize| {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (random >> 8) as usize % most
        };
        for _ in 0..3000 {
            let mut data = whole.clone();
            for _ in 0..=next(6) {
                let place = next(data.len());
                match next(3) {
                    0 => data[place] = next(256) as u8,
                    1 => data.truncate(place.max(1)),
                    _ => data.insert(place, b"\"{}\n/"[next(5)]),
                }
            }
            let mut warnings = Vec::new();
            if let Some(own) = Preferences::read(&data, &mut warnings) {
                for (range, value) in RANGES.iter().zip(own.numbers) {
                    assert!((range.least..=range.most).contains(&value));
                }
                // Whatever was understood can be written and is understood again.
                let text = own.write();
                let again = Preferences::read(text.as_bytes(), &mut warnings);
                assert_eq!(again.unwrap().write(), text);
            }
        }
    }

    /// Scenario "Папка игры не меняется": also through a link, and if the folder is not there yet.
    #[test]
    fn nothing_is_written_into_the_folder_of_the_game() {
        let dir = TempDir::new();
        let [game, user] = ["game", "user"].map(|name| dir.path().join(name));
        fs::create_dir_all(game.join("hl2")).unwrap();
        let mut folders = vec![game.join("hl2/new/config")];
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(game.join("hl2"), &user).unwrap();
            folders.push(user.join("config"));
        }
        for folder in folders {
            let (mut store, ..) = Store::open(Some(folder));
            let error = store.save(&some(), Some(&game)).unwrap_err();
            assert!(error.contains("folder of the game"), "{error}");
            // It is told once.
            assert_eq!(store.save(&some(), Some(&game)), Ok(()));
        }
        assert_eq!(fs::read_dir(game.join("hl2")).unwrap().count(), 0);
        let (mut store, ..) = Store::open(Some(dir.path().join("game too")));
        assert_eq!(store.save(&some(), Some(&game)), Ok(()));
    }

    #[test]
    fn the_language_of_the_system_has_a_name_in_the_game() {
        for (system, expected) in [
            ("ru_RU.UTF-8", "russian"),
            ("pt_BR", "brazilian"),
            ("pt-PT", "portuguese"),
            ("C.UTF-8", "english"),
            ("", "english"),
        ] {
            assert_eq!(language_of(system), expected);
        }
    }
}
