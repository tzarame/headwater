//! A report about a mistake: one ZIP file with everything that shows what the player saw. Nothing sends
//! it anywhere. The plan: `openspec/changes/bug-reports`.
//!
//! It is written without any packing, so any system opens it. Of one that comes from somebody else only
//! the known names are read, none of them larger than it can be.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use headwater_formats::keyvalues::{self, Pair, find_text};
use headwater_formats::pakfile::Pakfile;
use headwater_formats::{GamePath, crc32, printable};
use headwater_platform::{is_inside, local_time};

use crate::saves::{self, Small};
use crate::{disk, preferences};

const FACTS: &str = "report.txt";
const WORDS: &str = "words.txt";
const PICTURE: &str = "picture.png";
const MOMENT: &str = "moment.hws";
const LOG: &str = "headwater.log";
const PREVIOUS: &str = "previous.log";
const SETTINGS: &str = "settings.txt";

/// No part of a report is larger, and neither are all of them together.
const LARGEST_TEXT: u64 = 64 << 10;
const LARGEST_LOG: u64 = 4 << 20;
const LARGEST_PICTURE: u64 = 32 << 20;
const LARGEST_MOMENT: u64 = 48 << 20;
const LARGEST: u64 = 96 << 20;
/// Of a longer log only its beginning and its end count.
const BEGINNING: usize = 256 << 10;
const END: usize = 2 << 20;

/// All files that are read. Each may be missing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// What the program knows, for people and for [`Self::fact`].
    pub facts: Vec<Pair>,
    /// What the player has written.
    pub words: String,
    /// As a PNG file.
    pub picture: Option<Vec<u8>>,
    /// The file of a save.
    pub moment: Option<Vec<u8>>,
    pub log: Option<String>,
    /// Of the run before, if that has crashed.
    pub previous: Option<String>,
    pub settings: Option<String>,
}

impl Report {
    /// What is the same in every report. `reason`: who wants it.
    pub fn new(reason: &str) -> Self {
        Self {
            facts: vec![
                Pair::text("version", crate::version()),
                Pair::text("system", headwater_platform::system()),
                Pair::text("date", date(saves::today())),
                Pair::text("reason", reason),
            ],
            settings: preferences::file().and_then(|path| text_of(&path)),
            ..Self::default()
        }
    }

    /// What is left of a run that has crashed. `save`: the last one of it.
    pub fn of_crash(log: Option<&Path>, save: Option<&Path>) -> Self {
        let mut own = Self::new("crash");
        own.previous = log.and_then(text_of);
        if let Some(save) = save {
            own.moment = read(save, LARGEST_MOMENT);
            let small = own.moment.as_deref().and_then(saves::small_in);
            own.tell_of(small.as_ref());
        }
        own
    }

    /// In which game and map a save is.
    pub fn tell_of(&mut self, small: Option<&Small>) {
        if let Some(small) = small {
            self.know("game", &small.game);
            self.know("map", &small.map);
        }
    }

    pub fn know(&mut self, key: &str, value: impl ToString) {
        self.facts.push(Pair::text(key, value));
    }

    pub fn fact(&self, key: &str) -> Option<&str> {
        find_text(&self.facts, key)
    }

    /// Three or two numbers of the facts.
    pub fn numbers<const N: usize>(&self, key: &str) -> Option<[f32; N]> {
        let numbers = self.fact(key)?.split(' ').map(|n| n.parse().ok());
        let numbers: Option<Vec<f32>> = numbers.collect();
        let numbers: [f32; N] = numbers?.try_into().ok()?;
        numbers.iter().all(|n| n.is_finite()).then_some(numbers)
    }

    /// Writes it into a folder and tells its name there.
    pub fn save(&self, folder: &Path) -> Result<PathBuf, String> {
        let now = saves::today();
        let map = self.fact("map").unwrap_or_default().chars();
        let map: String = map
            .filter(|c| c.is_ascii_alphanumeric() || "_-".contains(*c))
            .collect();
        let name = format!("headwater-{}-{map}", date(now).replace([' ', ':'], "-"));
        let name = name.trim_end_matches('-');
        let names = (1..100).map(|n| match n {
            1 => folder.join(format!("{name}.zip")),
            n => folder.join(format!("{name}-{n}.zip")),
        });
        let path = { names }.find(|path| !path.exists());
        let path = path.ok_or("there are too many reports of this minute")?;
        let data = zip(&self.parts(&Veil::new()), now);
        disk::replace(&path, &[&data])
            .map_err(|error| format!("{}: no report: {error}", path.display()))?;
        Ok(path)
    }

    fn parts(&self, veil: &Veil) -> Vec<(&'static str, Vec<u8>)> {
        let hidden = |text: &String| veil.hide(text).into_bytes();
        let words = (!self.words.is_empty()).then(|| self.words.clone().into_bytes());
        let facts = Some(hidden(&keyvalues::write(&self.facts)));
        let parts = [
            (FACTS, facts),
            (WORDS, words),
            (PICTURE, self.picture.clone()),
            (MOMENT, self.moment.clone()),
            (LOG, self.log.as_ref().map(hidden)),
            (PREVIOUS, self.previous.as_ref().map(hidden)),
            (SETTINGS, self.settings.as_ref().map(hidden)),
        ];
        let parts = parts.into_iter();
        parts
            .filter_map(|(name, data)| Some((name, data?)))
            .collect()
    }

    /// Reads one that somebody else may have made, with what is wrong with it.
    pub fn open(path: &Path) -> Result<(Self, Vec<String>), String> {
        let explain = |reason: &str| format!("{}: {reason}", path.display());
        let data =
            read(path, LARGEST).ok_or_else(|| explain("it cannot be read or is too large"))?;
        let archive = Pakfile::open(&data, LARGEST).map_err(|reason| explain(&reason))?;
        let mut warnings = Vec::new();
        let mut count = 0;
        let mut part = |name: &str, most: u64| {
            let path = GamePath::new(name).expect("a plain name");
            let data = archive.get(&path)?;
            count += 1;
            let data = data.and_then(|data| match data.len() as u64 > most {
                true => Err("it is too large".to_owned()),
                false => Ok(data),
            });
            data.map_err(|reason| warnings.push(format!("{name}: {reason}")))
                .ok()
        };
        let text = |data: Vec<u8>| String::from_utf8_lossy(&data).into_owned();
        let facts = part(FACTS, LARGEST_TEXT).and_then(|data| keyvalues::parse(&data).ok());
        let own = Self {
            facts: facts.map(|document| document.pairs).unwrap_or_default(),
            words: part(WORDS, LARGEST_TEXT).map(text).unwrap_or_default(),
            picture: part(PICTURE, LARGEST_PICTURE),
            moment: part(MOMENT, LARGEST_MOMENT),
            log: part(LOG, LARGEST_LOG).map(text),
            previous: part(PREVIOUS, LARGEST_LOG).map(text),
            settings: part(SETTINGS, LARGEST_TEXT).map(text),
        };
        if count < archive.len() {
            warnings.push(format!(
                "other files in it are ignored: {}",
                archive.len() - count
            ));
        }
        if own.facts.is_empty() {
            return Err(explain("this is no report of Headwater"));
        }
        Ok((own, warnings))
    }

    /// What is in it, for whoever reads it in a terminal. Nothing of it can command that.
    pub fn describe(&self) -> String {
        let lines = |text: &str| {
            let lines = text.lines().map(|line| format!("  {}\n", clean(line)));
            lines.collect::<String>()
        };
        let mut text = String::new();
        if !self.words.is_empty() {
            text += &format!("The player writes:\n{}", lines(&self.words));
        }
        text += "What is known:\n";
        for pair in &self.facts {
            if let keyvalues::Value::Text(value) = &pair.value {
                text += &format!("  {:<8} {}\n", clean(&pair.key), clean(value));
            }
        }
        text += "Files:\n";
        let size = |data: &Option<Vec<u8>>| data.as_ref().map(Vec::len);
        let length = |text: &Option<String>| text.as_ref().map(String::len);
        for (name, size) in [
            (PICTURE, size(&self.picture)),
            (MOMENT, size(&self.moment)),
            (LOG, length(&self.log)),
            (PREVIOUS, length(&self.previous)),
            (SETTINGS, length(&self.settings)),
        ] {
            let size = size.map_or("none".to_owned(), |size| {
                format!("{} kB", size.div_ceil(1000))
            });
            text += &format!("  {name:<14} {size}\n");
        }
        for (name, log) in [(PREVIOUS, &self.previous), (LOG, &self.log)] {
            if let Some(log) = log {
                let all: Vec<_> = log.lines().collect();
                let last = all[all.len().saturating_sub(LAST_LINES)..].join("\n");
                text += &format!("The end of {name}:\n{}", lines(&last));
            }
        }
        text
    }
}

/// So much of a log is shown.
const LAST_LINES: usize = 15;

fn clean(text: &str) -> String {
    printable(text.as_bytes())
}

/// Where reports go: a folder that the user knows, and never that of the game.
pub fn folder(game: &Path) -> Result<PathBuf, String> {
    let documents = headwater_platform::documents_folder().map(|own| own.join("Headwater"));
    let saves = headwater_platform::saves_folder().map(|own| own.with_file_name("reports"));
    let is_apart = |own: &PathBuf| game.as_os_str().is_empty() || !is_inside(own, game);
    let mut all = documents.into_iter().chain(saves).filter(is_apart);
    all.next()
        .ok_or("the system names no folder for reports".to_owned())
}

/// Year, month, day, hour and minute where the user is.
fn date(seconds: u64) -> String {
    let [year, month, day, hour, minute] = local_time(seconds).unwrap_or_default();
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}")
}

/// `None` if it is not there or larger.
fn read(path: &Path, most: u64) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    let file = File::open(path).ok()?;
    file.take(most + 1).read_to_end(&mut data).ok()?;
    (data.len() as u64 <= most).then_some(data)
}

/// The text of a log or of the settings.
pub fn text_of(path: &Path) -> Option<String> {
    Some(shortened(&fs::read(path).ok()?))
}

fn shortened(data: &[u8]) -> String {
    let text = |data| String::from_utf8_lossy(data);
    if data.len() <= BEGINNING + END {
        return text(data).into_owned();
    }
    let (first, last) = (&data[..BEGINNING], &data[data.len() - END..]);
    let left = data.len() - BEGINNING - END;
    format!(
        "{}\n[{left} bytes are left out]\n{}",
        text(first),
        text(last)
    )
}

/// Takes the name of the user out of the paths in a text.
struct Veil {
    home: String,
    names: Vec<String>,
}

impl Veil {
    fn new() -> Self {
        let home = std::env::home_dir().unwrap_or_default();
        let folder = home
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
        let names = ["USER", "USERNAME", "LOGNAME"].map(|name| std::env::var(name).ok());
        Self {
            home: home.to_string_lossy().into_owned(),
            names: folder
                .into_iter()
                .chain(names.into_iter().flatten())
                .collect(),
        }
    }

    fn hide(&self, text: &str) -> String {
        let mut text = text.to_owned();
        // As it is, as programs print it for programmers, and as some write it on Windows.
        let homes = [
            self.home.clone(),
            self.home.replace('\\', "\\\\"),
            self.home.replace('\\', "/"),
        ];
        // The root of everything is nobody's home.
        for home in homes.iter().filter(|home| home.chars().count() > 3) {
            text = replaced(&text, home, "~", false);
        }
        for name in self.names.iter().filter(|name| name.chars().count() > 1) {
            text = replaced(&text, name, "<user>", true);
        }
        text
    }
}

/// Replaces whole names, whatever the case of their letters. `is_part`: only as a part of a path.
fn replaced(text: &str, name: &str, by: &str, is_part: bool) -> String {
    let small = |text: &str| -> Vec<char> { text.chars().flat_map(char::to_lowercase).collect() };
    let name = small(name);
    let mut result = String::with_capacity(text.len());
    let mut before = None;
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let is_here = !is_part || matches!(before, Some('/' | '\\'));
        let end = is_here.then_some(rest).and_then(|rest| {
            let mut wanted = name.iter();
            let mut length = 0;
            for own in rest.chars() {
                if wanted.as_slice().is_empty() {
                    let goes_on = own.is_alphanumeric() || "_-".contains(own);
                    return (!goes_on).then_some(length);
                }
                if !own.to_lowercase().all(|own| wanted.next() == Some(&own)) {
                    return None;
                }
                length += own.len_utf8();
            }
            wanted.as_slice().is_empty().then_some(length)
        });
        let (taken, next) = end.map_or((first.len_utf8(), None), |end| (end, Some(by)));
        result.push_str(next.unwrap_or(&rest[..taken]));
        before = rest[..taken].chars().next_back();
        rest = &rest[taken..];
    }
    result
}

/// A ZIP archive with these files, not packed.
fn zip(files: &[(&str, Vec<u8>)], seconds: u64) -> Vec<u8> {
    let [year, month, day, hour, minute] = local_time(seconds)
        .unwrap_or([1980, 1, 1, 0, 0])
        .map(|own| own.max(0) as u16);
    let time = [
        hour << 11 | minute << 5,
        year.saturating_sub(1980).min(127) << 9 | month << 5 | day,
    ];
    let mut data = Vec::new();
    let mut list = Vec::new();
    for (name, content) in files {
        let start = data.len() as u32;
        let size = content.len() as u32;
        // What both headers have: version 2.0, names in UTF-8, not packed.
        let mut both = Vec::new();
        for number in [20, 1 << 11, 0, time[0], time[1]] {
            both.extend(u16::to_le_bytes(number));
        }
        for number in [crc32(content), size, size] {
            both.extend(number.to_le_bytes());
        }
        both.extend((name.len() as u16).to_le_bytes());
        both.extend([0; 2]);
        data.extend(*b"PK\x03\x04");
        data.extend(&both);
        data.extend(name.as_bytes());
        data.extend(content);
        list.extend(*b"PK\x01\x02");
        list.extend(20_u16.to_le_bytes());
        list.extend(both);
        // Neither a comment nor attributes.
        list.extend([0; 10]);
        list.extend(start.to_le_bytes());
        list.extend(name.as_bytes());
    }
    let (start, count) = (data.len() as u32, files.len() as u16);
    data.extend(&list);
    data.extend(*b"PK\x05\x06");
    data.extend([0; 4]);
    data.extend([count, count].map(u16::to_le_bytes).concat());
    data.extend([list.len() as u32, start].map(u32::to_le_bytes).concat());
    data.extend([0; 2]);
    data
}

#[cfg(test)]
mod tests {
    use headwater_test_game::TempDir;

    use super::*;

    fn full() -> Report {
        Report {
            facts: keyvalues::parse(b"version 7\nmap d1_town_01\nplace \"1.5 -2 3\"")
                .unwrap()
                .pairs,
            words: "дверь не открылась\nдважды".to_owned(),
            picture: Some(vec![1, 2, 3]),
            moment: Some((0..=255).cycle().take(5000).collect()),
            log: Some("a\nb\n".to_owned()),
            previous: Some("before".to_owned()),
            settings: None,
        }
    }

    #[test]
    fn a_report_is_read_as_it_was_written() {
        let dir = TempDir::new();
        let folder = dir.path().join("Мои документы/Headwater");
        let report = full();
        let path = report.save(&folder).unwrap();
        let name = path.file_name().unwrap().to_str().unwrap();
        assert!(
            name.starts_with("headwater-2") && name.ends_with("-d1_town_01.zip"),
            "{name}"
        );
        assert_eq!(Report::open(&path).unwrap(), (report.clone(), Vec::new()));
        assert_eq!(report.numbers::<3>("place"), Some([1.5, -2.0, 3.0]));
        assert_eq!(report.numbers::<2>("place"), None);
        // The next one does not take its place.
        let other = Report {
            words: String::new(),
            ..report
        };
        let second = other.save(&folder).unwrap();
        assert_ne!(second, path);
        assert_eq!(Report::open(&second).unwrap().0, other);
        let text = other.describe();
        assert!(
            text.contains("d1_town_01") && !text.contains("writes"),
            "{text}"
        );
    }

    /// Scenario "Чужой или испорченный файл" of
    /// `openspec/changes/bug-reports/specs/bug-reports/spec.md`.
    #[test]
    fn strange_files_are_refused_or_ignored() {
        let dir = TempDir::new();
        let path = dir.path().join("a.zip");
        let open = |data: &[u8]| {
            fs::write(&path, data).unwrap();
            Report::open(&path)
        };
        let facts = |text: &str| (FACTS, text.as_bytes().to_vec());
        let known = facts("\"map\" \"a\x1b[31m\"");
        let files = [
            known.clone(),
            ("../../outside.txt", vec![1]),
            ("/etc/passwd", vec![1]),
            ("other.exe", vec![1]),
            (WORDS, vec![b'a'; LARGEST_TEXT as usize + 1]),
        ];
        let (report, warnings) = open(&zip(&files, 0)).unwrap();
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(report.words.is_empty());
        let text = report.describe();
        assert!(!text.contains('\x1b'), "{text}");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        for data in [&b"nothing"[..], &[], &zip(&[("a.txt", vec![1])], 0)] {
            assert!(open(data).is_err());
        }
        // Whatever is damaged, nothing ends the program.
        let whole = zip(&[known, (MOMENT, vec![7; 50])], 0);
        for place in 0..whole.len() {
            let _ = open(&whole[..place]);
            let mut damaged = whole.clone();
            damaged[place] ^= 0xff;
            let _ = open(&damaged);
        }
    }

    /// Scenario "Имя в пути" of the same file.
    #[test]
    fn paths_do_not_tell_the_name_of_the_user() {
        let veil = |home: &str, name: &str| Veil {
            home: home.to_owned(),
            names: vec![name.to_owned()],
        };
        let linux = veil("/home/ivan", "ivan");
        for (text, hidden) in [
            ("game: /home/ivan/Games, more", "game: ~/Games, more"),
            ("\"/home/ivan\"", "\"~\""),
            ("/run/media/ivan/Disk/hl2", "/run/media/<user>/Disk/hl2"),
            ("Z:\\home\\Ivan\\a", "Z:\\home\\<user>\\a"),
            // These are others.
            ("/home/ivanka/ivan-hoe ivan", "/home/ivanka/ivan-hoe ivan"),
        ] {
            assert_eq!(linux.hide(text), hidden);
        }
        let windows = veil("C:\\Users\\Имя Фамилия", "Имя Фамилия");
        for (text, hidden) in [
            ("C:\\Users\\Имя Фамилия\\a", "~\\a"),
            ("[\"C:\\\\Users\\\\Имя Фамилия\\\\a\"]", "[\"~\\\\a\"]"),
            ("c:/users/имя фамилия/a", "~/a"),
            ("D:\\Backup\\Имя Фамилия: no", "D:\\Backup\\<user>: no"),
        ] {
            assert_eq!(windows.hide(text), hidden);
        }
        assert_eq!(veil("/", "").hide("/a/b"), "/a/b");
    }

    #[test]
    fn of_a_long_log_the_beginning_and_the_end_are_kept() {
        let mut data = b"first".to_vec();
        data.resize(BEGINNING + END + 100, b'.');
        data.extend(b"last");
        let text = shortened(&data);
        assert!(text.starts_with("first") && text.ends_with("last"));
        assert!(text.contains("[104 bytes are left out]"));
        assert!((text.len() as u64) < LARGEST_LOG);
    }
}
