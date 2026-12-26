//! Saved games: files in a folder of the user, one for each save.
//! Rules: `docs/behaviour/menu-saves.md`, 3.2, 3.4 and 3.5.
//!
//! A file has a header and then parts, each with its own checksum. The small part comes first: it says
//! in which map the player is and how that began, as a text. Any version of the engine understands it.
//! Then comes a picture. The full part has everything that happened in the map and in those that the
//! player can come back to: see [`Full`]. Without it the map begins again.
//!
//! Numbers are big-endian. Header, 32 bytes: `HWSAVE`, version u16, count of parts u32, length of the
//! file u64, CRC-32 of all that follows the header, 8 bytes that are zero. A part: its name in 4
//! bytes, its length u64, CRC-32, its content.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use glam::DAffine3;
use headwater_files::Game;
use headwater_formats::crc32;
use headwater_formats::keyvalues::{self, Pair, Value, find_block, find_text};
use headwater_game::{Ajar, Entrance, Kit, Lamp};
use headwater_sound::Kept;
use headwater_world::keep;
use headwater_world::keep::{Keep, Reader, Shape};
use headwater_world::marks::Spot;
use headwater_world::overlay::Image;

use crate::captions::Shown;
use crate::disk;
use crate::travel::Memories;

const SIGNATURE: &[u8] = b"HWSAVE";
const VERSION: u16 = 1;
/// What the text calls each state of the flashlight, in their order.
const LAMPS: [(&str, Lamp); 3] = [
    ("off", Lamp::Off),
    ("on", Lamp::On),
    ("barred", Lamp::Barred),
];
const HEADER: usize = 32;
const PART_HEADER: usize = 16;
const SMALL: &[u8; 4] = b"SMAL";
const PICTURE: &[u8; 4] = b"PNG ";
const STATE: &[u8; 4] = b"FULL";

const LARGEST_SMALL: u64 = 1 << 20;
const LARGEST_PICTURE: u64 = 4 << 20;
/// The largest maps of the game need less than one of these megabytes, and up to 13 are remembered.
const LARGEST_STATE: u64 = 32 << 20;
/// Neither the picture nor its sides are larger. That of the engine has the size [`SIZE`].
const LONGEST_SIDE: u32 = 1024;
/// Of the picture of a save.
pub const SIZE: [u32; 2] = [480, 270];
/// Longer names do not come from a map or from the engine.
const LONGEST_TEXT: usize = 255;
const MOST_ROUNDS: u32 = 9999;
/// No map has so many things (`docs/behaviour/menu-saves.md`, 3.5).
const MOST_COMPANY: usize = 1 << 16;
/// No more saves are listed.
const MOST: usize = 200;

/// Why the full part of a save cannot be used, if it is not that of another version.
pub const DAMAGED: &str = "it is damaged";

/// Who has asked for a save, and so how many of these are kept.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// The engine, when the player came into a map.
    Automatic,
    Quick,
    /// Something that this version of the engine does not know. All of them are kept.
    Other,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Automatic => "automatic",
            Self::Quick => "quick",
            Self::Other => "other",
        }
    }

    fn kept(self) -> usize {
        match self {
            Self::Automatic => 3,
            Self::Quick => 2,
            Self::Other => usize::MAX,
        }
    }
}

/// The part that every version of the engine understands: it only ever gets more keys.
#[derive(Clone, Debug, PartialEq)]
pub struct Small {
    pub kind: Kind,
    /// Seconds since 1970.
    pub date: u64,
    /// Played so far, in seconds.
    pub seconds: u64,
    /// As in `cfg/chapter<…>.cfg`, or empty.
    pub chapter: String,
    pub map: String,
    /// See [`name_of`].
    pub game: String,
    /// Pitch and yaw at the entrance.
    pub look: [f32; 2],
    /// `None`: the game began in this map.
    pub entrance: Option<Entrance>,
}

/// What tells the saves of a game from those of others that somebody has put into the same folder.
pub fn name_of(game: &Game) -> String {
    let folder = game.folder().file_name().unwrap_or_default();
    format!("{} {}", folder.to_string_lossy(), game.app())
}

fn numbers<const N: usize>(text: &str) -> Option<[f64; N]> {
    let numbers: Option<Vec<f64>> = text.split(' ').map(|n| n.parse().ok()).collect();
    let numbers: [f64; N] = numbers?.try_into().ok()?;
    numbers.iter().all(|n| n.is_finite()).then_some(numbers)
}

/// The texts of a block, as far as they can be names.
fn texts<'a>(pairs: &'a [Pair], key: &str) -> impl Iterator<Item = (&'a str, &'a str)> {
    let block = find_block(pairs, key).unwrap_or_default().iter();
    block.filter_map(|pair| match &pair.value {
        Value::Text(text) if pair.key.len() <= LONGEST_TEXT => Some((&pair.key[..], &text[..])),
        _ => None,
    })
}

impl Small {
    fn write(&self) -> String {
        let join = |numbers: &[f64]| {
            let numbers: Vec<_> = numbers.iter().map(f64::to_string).collect();
            numbers.join(" ")
        };
        let yes = |is_so: bool| u8::from(is_so);
        let (folder, app) = self.game.rsplit_once(' ').unwrap_or_default();
        let mut pairs = vec![
            Pair::text("kind", self.kind.name()),
            Pair::text("date", self.date),
            Pair::text("seconds", self.seconds),
            Pair::text("chapter", &self.chapter),
            Pair::text("map", &self.map),
            Pair::text("folder", folder),
            Pair::text("app", app),
            Pair::text("engine", env!("CARGO_PKG_VERSION")),
        ];
        if let Some(own) = &self.entrance {
            let rounds = |all: &BTreeMap<String, u32>| {
                all.iter().map(|(name, n)| Pair::text(name, n)).collect()
            };
            let states = |all: &BTreeMap<String, bool>| {
                let all = all.iter();
                all.map(|(name, on)| Pair::text(name, yes(*on))).collect()
            };
            let doors = own.doors.iter().map(|(name, ajar)| {
                let numbers = [ajar.is_open, ajar.is_locked].map(|is_so| f64::from(yes(is_so)));
                Pair::text(name, join(&[ajar.share, numbers[0], numbers[1]]))
            });
            let places = own.places.iter().map(|(name, (place, is_frozen))| {
                let frozen = [f64::from(yes(*is_frozen))];
                Pair::text(name, join(&[&place.to_cols_array()[..], &frozen].concat()))
            });
            let company = own.company.iter().enumerate().map(|(number, words)| {
                let words = words.iter().map(|(key, value)| Pair::text(key, value));
                Pair::block(&number.to_string(), words.collect())
            });
            let held = own.held.map(|(number, held)| {
                let number = [number as f64];
                join(&[&number[..], &held].concat())
            });
            let kit = &own.kit;
            pairs.push(Pair::block(
                "entrance",
                vec![
                    Pair::text("landmark", &own.landmark),
                    Pair::text("place", join(&own.place.to_array())),
                    Pair::text("velocity", join(&own.velocity.to_array())),
                    Pair::text("look", join(&self.look.map(f64::from))),
                    Pair::text("crouched", yes(own.is_crouched)),
                    Pair::text("health", kit.health),
                    Pair::text("suit", yes(kit.has_suit)),
                    Pair::text("armor", kit.armor),
                    Pair::text("lamp", LAMPS[kit.lamp as usize].0),
                    Pair::text("in_hands", kit.in_hands.as_deref().unwrap_or_default()),
                    Pair::block("weapons", rounds(&kit.weapons)),
                    Pair::block("ammo", rounds(&kit.ammo)),
                    Pair::block("globals", states(&own.globals)),
                    Pair::block("doors", doors.collect()),
                    Pair::block(
                        "gone",
                        own.gone.iter().map(|name| Pair::text(name, "")).collect(),
                    ),
                    Pair::block("switched", states(&own.switched)),
                    Pair::block("places", places.collect()),
                    Pair::block("company", company.collect()),
                    Pair::text("held", held.unwrap_or_default()),
                ],
            ));
        }
        keyvalues::write(&pairs)
    }

    /// `None` if something is missing without which the map cannot begin.
    fn read(data: &[u8]) -> Option<Self> {
        let pairs = keyvalues::parse(data).ok()?.pairs;
        let text = |pairs: &[Pair], key: &str| {
            let text = find_text(pairs, key).filter(|text| text.len() <= LONGEST_TEXT);
            text.map(str::to_owned)
        };
        let number = |key: &str| text(&pairs, key).and_then(|text| text.parse().ok());
        let kind = match text(&pairs, "kind")?.as_str() {
            "automatic" => Kind::Automatic,
            "quick" => Kind::Quick,
            _ => Kind::Other,
        };
        let mut look = [0.0; 2];
        let mut entrance = None;
        if let Some(own) = find_block(&pairs, "entrance") {
            let three = |key: &str| numbers::<3>(&text(own, key)?).map(glam::DVec3::from);
            let is_on = |text: &str| text == "1";
            let has = |key: &str| text(own, key).is_some_and(|text| is_on(&text));
            let within = |key: &str, most: f64| {
                let [value] = numbers(&text(own, key)?)?;
                Some(value.clamp(0.0, most))
            };
            let rounds = |key: &str| {
                let all = texts(own, key).filter_map(|(name, count)| {
                    let count: u32 = count.parse().ok()?;
                    Some((name.to_owned(), count.min(MOST_ROUNDS)))
                });
                all.collect::<BTreeMap<_, _>>()
            };
            let states = |key: &str| {
                let all = texts(own, key);
                all.map(|(name, text)| (name.to_owned(), is_on(text)))
                    .collect()
            };
            let doors = texts(own, "doors").filter_map(|(name, text)| {
                let [share, is_open, is_locked] = numbers(text)?;
                let ajar = Ajar {
                    share: share.clamp(-1.0, 1.0),
                    is_open: is_open != 0.0,
                    is_locked: is_locked != 0.0,
                };
                Some((name.to_owned(), ajar))
            });
            let places = texts(own, "places").filter_map(|(name, text)| {
                let numbers = numbers::<13>(text)?;
                let (place, is_frozen) = (numbers.first_chunk()?, numbers[12] != 0.0);
                let place = DAffine3::from_cols_array(place);
                Some((name.to_owned(), (place, is_frozen)))
            });
            // Saves of the first versions have none of these.
            let company = find_block(own, "company").unwrap_or_default().iter();
            let company = company.take(MOST_COMPANY).map(|pair| match &pair.value {
                Value::Block(words) => words
                    .iter()
                    .filter_map(|pair| match &pair.value {
                        Value::Text(text) => Some((pair.key.clone(), text.clone())),
                        Value::Block(_) => None,
                    })
                    .collect(),
                Value::Text(_) => Vec::new(),
            });
            let company: Vec<_> = company.collect();
            let held = text(own, "held").and_then(|text| numbers::<7>(&text));
            let held = held.and_then(|[number, held @ ..]| {
                let number = number as usize;
                (number < company.len()).then_some((number, held))
            });
            look = numbers::<2>(&text(own, "look")?)?.map(|angle| angle as f32);
            if !look.iter().all(|angle| angle.is_finite()) {
                return None;
            }
            let weapons = rounds("weapons");
            let in_hands = text(own, "in_hands");
            entrance = Some(Entrance {
                landmark: text(own, "landmark")?,
                place: three("place")?,
                velocity: three("velocity").unwrap_or_default(),
                is_crouched: has("crouched"),
                kit: Kit {
                    // Whoever loads a game is cured (`docs/behaviour/enemies.md`, 12.4).
                    poisoned: 0.0,
                    cures_in: 0,
                    // Nobody who is alive has 0.
                    health: within("health", 100.0)?.max(1.0),
                    has_suit: has("suit"),
                    armor: within("armor", 200.0).unwrap_or_default(),
                    lamp: text(own, "lamp")
                        .and_then(|name| LAMPS.into_iter().find(|(own, _)| *own == name))
                        .map_or(Lamp::Off, |(_, lamp)| lamp),
                    in_hands: in_hands.filter(|class| weapons.contains_key(class)),
                    weapons,
                    ammo: rounds("ammo"),
                },
                globals: states("globals"),
                doors: doors.collect(),
                gone: texts(own, "gone")
                    .map(|(name, _)| name.to_owned())
                    .collect(),
                switched: states("switched"),
                places: places.collect(),
                company,
                held,
            });
        }
        Some(Self {
            kind,
            date: number("date").unwrap_or_default(),
            seconds: number("seconds").unwrap_or_default(),
            chapter: text(&pairs, "chapter").unwrap_or_default(),
            map: text(&pairs, "map").filter(|map| !map.is_empty())?,
            game: format!("{} {}", text(&pairs, "folder")?, text(&pairs, "app")?),
            look,
            entrance,
        })
    }
}

/// Seconds since 1970.
pub fn today() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs())
}

/// A file in the folder of saves.
#[derive(Clone)]
pub struct Save {
    pub path: PathBuf,
    /// `None`: the file is damaged.
    pub small: Option<Small>,
    /// It has the state of the map, so the game goes on in the same moment. Another version of the
    /// engine may not understand that.
    pub is_full: bool,
}

impl Save {
    pub fn of(path: PathBuf) -> Self {
        Self {
            small: small_of(&path).ok().flatten(),
            is_full: has_state(&path).unwrap_or(false),
            path,
        }
    }
}

/// The state of a map in the middle of a game (`docs/behaviour/menu-saves.md`, 4).
pub struct Full {
    pub around: Around,
    /// The logic of these and of this map know their own version and the map.
    pub memories: Memories,
    pub logic: Vec<u8>,
}
keep!(struct Full { around, memories, logic });

/// What the logic does not know.
pub struct Around {
    /// Pitch and yaw.
    pub look: [f32; 2],
    pub sounds: Option<Kept>,
    pub captions: Vec<Shown>,
    pub marks: Vec<Spot>,
}
keep!(struct Around { look, sounds, captions, marks });

impl Full {
    fn version() -> u32 {
        let mut shape = Shape::default();
        Self::shape(&mut shape);
        shape.version()
    }

    pub fn write(&self) -> Vec<u8> {
        let mut to = keep::Writer::default();
        Self::version().put(&mut to);
        self.put(&mut to);
        to.bytes
    }

    fn read(data: &[u8]) -> Result<Self, String> {
        let from = &mut Reader { bytes: data };
        if u32::take(from)? != Self::version() {
            return Err("it is from another version of the engine".to_owned());
        }
        Self::take(from)
    }

    /// The full part of a save. `None` if it has none.
    pub fn open(path: &Path) -> Result<Option<Self>, String> {
        let read = || -> io::Result<_> {
            let mut file = File::open(path)?;
            let Some((_, next)) = small_part(&mut file)? else {
                return Ok(None);
            };
            let Some(start) = find(&mut file, next, STATE)? else {
                return Ok(None);
            };
            Ok(Some(part(&mut file, start, STATE, LARGEST_STATE)?))
        };
        match read().map_err(|error| error.to_string())? {
            None => Ok(None),
            Some(None) => Err(DAMAGED.to_owned()),
            Some(Some((data, _))) => Self::read(&data).map(Some),
        }
    }
}

/// The saves of one game.
pub struct Saves {
    /// `None` if nothing can be saved.
    folder: Option<PathBuf>,
    /// See [`name_of`].
    game: String,
}

impl Saves {
    /// `folder` is that for the saves of all games. An error tells why nothing can be saved.
    pub fn of(folder: Option<PathBuf>, game: &Game) -> (Self, Result<(), String>) {
        let of = |folder| Self {
            folder,
            game: name_of(game),
        };
        let nowhere = |reason: String| (of(None), Err(reason));
        let Some(name) = game.folder().file_name() else {
            return (of(None), Ok(()));
        };
        let Some(folder) = folder else {
            return nowhere("the system names no folder for saves".to_owned());
        };
        // The number alone would not tell some games apart.
        let folder = folder.join(format!("{}-{}", name.to_string_lossy(), game.app()));
        if headwater_platform::is_inside(&folder, game.root()) {
            let shown = folder.display();
            return nowhere(format!(
                "{shown} lies in the folder of the game, so nothing is saved"
            ));
        }
        (of(Some(folder)), Ok(()))
    }

    /// All files, the newest first, but for saves of other games.
    pub fn list(&self) -> Vec<Save> {
        let files = self.folder.as_deref().map(files).unwrap_or_default();
        let newest = files.into_iter().rev().take(MOST);
        let is_own = |save: &Save| save.small.as_ref().is_none_or(|own| own.game == self.game);
        newest
            .map(|(_, path)| Save::of(path))
            .filter(is_own)
            .collect()
    }

    /// What is needed to write a save, which can happen on another thread.
    /// An error tells why there can be none.
    pub fn writer(&self, small: &Small, state: Option<Full>) -> Result<Writer, String> {
        let folder = self.folder.clone().ok_or("there is no folder for saves")?;
        let text = small.write();
        let read = Small::read(text.as_bytes()).filter(|_| text.len() as u64 <= LARGEST_SMALL);
        let mut read = read.ok_or("a name in this map is too long, or there is too much of all")?;
        // Loading heals, and nothing else may be missing.
        if let Some((read, own)) = read.entrance.as_mut().zip(small.entrance.as_ref()) {
            read.kit = own.kit.clone();
        }
        let is_whole = read == *small;
        Ok(Writer {
            folder,
            kind: small.kind,
            game: small.game.clone(),
            text,
            state,
            is_whole,
            number: None,
            after: 0,
        })
    }
}

/// The larger, the newer is the save.
pub fn number_of(path: &Path) -> Option<u32> {
    path.file_stem()?.to_str()?.parse().ok()
}

/// The saves in a folder with their numbers, the oldest first.
fn files(folder: &Path) -> Vec<(u32, PathBuf)> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut files: Vec<_> = files
        .filter_map(|file| {
            let path = file.path();
            let is_save = path.extension().is_some_and(|end| end == "hws") && path.is_file();
            is_save.then_some((number_of(&path)?, path))
        })
        .collect();
    files.sort();
    files
}

/// The content of a part and where the next one begins. `None` if it is another one, damaged or too
/// large.
fn part(
    file: &mut (impl Read + Seek),
    start: u64,
    name: &[u8; 4],
    limit: u64,
) -> io::Result<Option<(Vec<u8>, u64)>> {
    let mut header = [0; PART_HEADER];
    file.seek(SeekFrom::Start(start))?;
    file.read_exact(&mut header)?;
    let [a, b, c, d, length @ .., e, f, g, h] = header;
    let length = u64::from_be_bytes(length);
    if [a, b, c, d] != *name || length > limit {
        return Ok(None);
    }
    let mut data = Vec::new();
    file.by_ref().take(length).read_to_end(&mut data)?;
    let is_whole = data.len() as u64 == length && crc32(&data) == u32::from_be_bytes([e, f, g, h]);
    Ok(is_whole.then_some((data, start + PART_HEADER as u64 + length)))
}

/// Where the first part with this name begins, from here on. `None` if there is none.
fn find(file: &mut (impl Read + Seek), mut start: u64, name: &[u8; 4]) -> io::Result<Option<u64>> {
    let end = file.seek(SeekFrom::End(0))?;
    // Each header takes the search farther.
    while start.saturating_add(PART_HEADER as u64) <= end {
        let mut header = [0; PART_HEADER];
        file.seek(SeekFrom::Start(start))?;
        file.read_exact(&mut header)?;
        let [a, b, c, d, length @ .., _, _, _, _] = header;
        if [a, b, c, d] == *name {
            return Ok(Some(start));
        }
        let next = start + PART_HEADER as u64;
        start = next.saturating_add(u64::from_be_bytes(length));
    }
    Ok(None)
}

fn has_state(path: &Path) -> io::Result<bool> {
    let mut file = File::open(path)?;
    let Some((_, next)) = small_part(&mut file)? else {
        return Ok(false);
    };
    Ok(find(&mut file, next, STATE)?.is_some())
}

/// The small part of a file, whatever became of the others.
fn small_part(file: &mut (impl Read + Seek)) -> io::Result<Option<(Vec<u8>, u64)>> {
    let mut header = [0; HEADER];
    file.read_exact(&mut header)?;
    if !header.starts_with(SIGNATURE) {
        return Ok(None);
    }
    part(file, HEADER as u64, SMALL, LARGEST_SMALL)
}

fn small_of(path: &Path) -> io::Result<Option<Small>> {
    let found = small_part(&mut File::open(path)?)?;
    Ok(found.and_then(|(data, _)| Small::read(&data)))
}

/// The small part of a file that is in memory.
pub fn small_in(data: &[u8]) -> Option<Small> {
    let (data, _) = small_part(&mut io::Cursor::new(data)).ok()??;
    Small::read(&data)
}

/// The picture of a save, if it has one.
pub fn picture(path: &Path) -> Option<Rc<Image>> {
    let read = || -> io::Result<_> {
        let mut file = File::open(path)?;
        let Some((_, next)) = small_part(&mut file)? else {
            return Ok(None);
        };
        part(&mut file, next, PICTURE, LARGEST_PICTURE)
    };
    let (data, _) = read().ok()??;
    let limits = png::Limits {
        bytes: LARGEST_PICTURE as usize,
    };
    let mut reader = png::Decoder::new_with_limits(io::Cursor::new(data), limits)
        .read_info()
        .ok()?;
    let info = reader.info();
    let size = [info.width, info.height];
    let is_known = info.color_type == png::ColorType::Rgb && info.bit_depth == png::BitDepth::Eight;
    if !is_known || size.iter().any(|side| *side > LONGEST_SIDE) {
        return None;
    }
    let mut colors = vec![0; reader.output_buffer_size()?];
    reader.next_frame(&mut colors).ok()?;
    let pixels = colors.as_chunks().0.iter();
    let pixels = pixels.flat_map(|[r, g, b]| [*r, *g, *b, 255]).collect();
    Some(Rc::new(Image { size, pixels }))
}

/// Everything that a save needs besides its picture.
pub struct Writer {
    folder: PathBuf,
    kind: Kind,
    game: String,
    text: String,
    state: Option<Full>,
    /// Otherwise something that has come along with the player is missing at the entrance.
    pub is_whole: bool,
    /// The number that it has already, and the one after which it comes.
    number: Option<u32>,
    after: u32,
}

impl Writer {
    fn next_number(&self) -> Option<u32> {
        let last = files(&self.folder).last().map_or(0, |(number, _)| *number);
        last.max(self.after).checked_add(1)
    }

    /// Decides now which saves are older than this one, though it is written later.
    pub fn take_number(&mut self) {
        self.number = self.next_number();
    }

    /// Counts as newer than one that has its number but is not written yet.
    pub fn come_after(&mut self, other: &Self) {
        self.after = other.number.unwrap_or_default();
    }

    /// Writes the save and tells where. The picture has the size [`SIZE`], red, green and blue for each
    /// pixel.
    pub fn write(&self, picture: Option<&[u8]>) -> Result<PathBuf, String> {
        self.store(&[&self.file(picture.map(|own| png_of(SIZE, own)).transpose()?.as_deref())])
    }

    /// The content of the file with this picture in the format of PNG.
    pub fn file(&self, picture: Option<&[u8]>) -> Vec<u8> {
        let mut parts = vec![(SMALL, self.text.as_bytes())];
        parts.extend(picture.map(|picture| (PICTURE, picture)));
        let state = self.state.as_ref().map(Full::write);
        parts.extend(state.as_deref().map(|state| (STATE, state)));
        let mut body = Vec::new();
        for (name, data) in &parts {
            body.extend(*name);
            body.extend((data.len() as u64).to_be_bytes());
            body.extend(crc32(data).to_be_bytes());
            body.extend(*data);
        }
        let mut file = SIGNATURE.to_vec();
        file.extend(VERSION.to_be_bytes());
        file.extend((parts.len() as u32).to_be_bytes());
        file.extend(((HEADER + body.len()) as u64).to_be_bytes());
        file.extend(crc32(&body).to_be_bytes());
        file.resize(HEADER, 0);
        file.extend(body);
        file
    }

    /// Writes the pieces of a file, and then removes the oldest saves of its kind that are too many.
    /// Whatever happens in between, all saves are whole.
    ///
    /// shortcut: two programs at once could take the same number, and one save would be lost. Lock the
    /// folder if anybody ever plays the same game twice at the same time.
    fn store(&self, pieces: &[&[u8]]) -> Result<PathBuf, String> {
        let number = self.number.or_else(|| self.next_number());
        let number = number.ok_or("there are no numbers left for saves")?;
        let path = self.folder.join(format!("{number}.hws"));
        disk::replace(&path, pieces)
            .map_err(|error| format!("{}: nothing is saved: {error}", path.display()))?;
        self.remove_old();
        Ok(path)
    }

    /// Damaged files and those of other kinds and games stay.
    fn remove_old(&self) {
        let is_same = |path: &PathBuf| {
            let small = small_of(path).ok().flatten();
            small.is_some_and(|small| small.kind == self.kind && small.game == self.game)
        };
        let files = files(&self.folder).into_iter().rev().map(|(_, path)| path);
        for path in files.filter(is_same).skip(self.kind.kept()) {
            // Another try comes with the next save.
            let _ = fs::remove_file(path);
        }
    }
}

/// A picture in the format of PNG, from red, green and blue for each pixel.
pub fn png_of([width, height]: [u32; 2], pixels: &[u8]) -> Result<Vec<u8>, String> {
    let mut data = Vec::new();
    let mut encoder = png::Encoder::new(&mut data, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_compression(png::Compression::Fast);
    let written = encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(pixels));
    written.map_err(|error| format!("the picture of this moment: {error}"))?;
    Ok(data)
}

#[cfg(test)]
mod tests {
    use glam::dvec3;
    use headwater_formats::bsp::Entity;
    use headwater_test_game::{GAME, MAP, TempDir, temporary};

    use super::*;
    use crate::travel::Memory;

    fn small(kind: Kind, map: &str) -> Small {
        let entrance = Entrance {
            landmark: "from \"here\"".replace('"', "'"),
            place: dvec3(-12.123_456_789_012_3, 1e-9, 77.25),
            velocity: dvec3(0.1, -300.0, 5.0),
            is_crouched: true,
            kit: Kit {
                poisoned: 0.0,
                cures_in: 0,
                health: 41.5,
                has_suit: true,
                armor: 15.0,
                lamp: Lamp::On,
                weapons: [
                    ("weapon_pistol".to_owned(), 7),
                    ("weapon_crowbar".to_owned(), 0),
                ]
                .into(),
                ammo: [("pistol".to_owned(), 33)].into(),
                in_hands: Some("weapon_pistol".to_owned()),
            },
            globals: [
                ("gordon_invulnerable".to_owned(), false),
                ("ветер".to_owned(), true),
            ]
            .into(),
            doors: [(
                "door_one".to_owned(),
                Ajar {
                    share: -0.75,
                    is_open: true,
                    is_locked: false,
                },
            )]
            .into(),
            gone: ["glass // 2".to_owned()].into(),
            switched: [("field".to_owned(), false)].into(),
            places: [(
                "crate".to_owned(),
                (DAffine3::from_translation(dvec3(1.5, -2.25, 1e-3)), true),
            )]
            .into(),
            company: vec![
                vec![
                    ("classname".to_owned(), "npc_alyx".to_owned()),
                    ("OnDeath".to_owned(), "a,Kill,,0,-1".to_owned()),
                    (
                        "OnDeath".to_owned(),
                        "b\u{1b}Kill\u{1b}\u{1b}0\u{1b}-1".to_owned(),
                    ),
                ],
                vec![("classname".to_owned(), "prop_physics".to_owned())],
            ],
            held: Some((1, [0.0, 0.6, 0.0, 0.8, 41.25, 1.0])),
        };
        Small {
            kind,
            date: 1_766_689_200,
            seconds: 4321,
            chapter: "9a".to_owned(),
            map: map.to_owned(),
            game: format!("{GAME} 0"),
            look: [-5.25, 179.5],
            entrance: Some(entrance),
        }
    }

    fn game() -> (TempDir, Game) {
        let dir = temporary();
        let game = Game::open(dir.path(), GAME).unwrap();
        (dir, game)
    }

    /// The saves in a folder of their own, and that folder.
    fn saves(game: &Game) -> (TempDir, Saves, PathBuf) {
        let user = TempDir::new();
        let (saves, result) = Saves::of(Some(user.path().join("saves")), game);
        assert_eq!(result, Ok(()));
        let folder = user.path().join(format!("saves/{GAME}-0"));
        (user, saves, folder)
    }

    fn colors() -> Vec<u8> {
        let count = SIZE[0] * SIZE[1] * 3;
        (0..count).map(|n| (n / 7 % 251) as u8).collect()
    }

    #[test]
    fn a_save_is_read_as_it_was_written() {
        let (_dir, game) = game();
        let (_user, saves, folder) = saves(&game);
        assert!(saves.list().is_empty());
        let first = small(Kind::Quick, MAP);
        let start = Small {
            entrance: None,
            look: [0.0; 2],
            ..small(Kind::Automatic, MAP)
        };
        let write = |small: &Small, picture: Option<&[u8]>| {
            saves.writer(small, None).unwrap().write(picture).unwrap();
        };
        write(&first, Some(&colors()));
        write(&start, None);
        let list = saves.list();
        // The newest one comes first.
        assert_eq!(list[0].small, Some(start));
        assert_eq!(list[1].small.as_ref(), Some(&first));
        let picture = picture(&list[1].path).unwrap();
        let seen = picture.pixels.as_chunks::<4>().0.iter();
        let seen: Vec<_> = seen.flat_map(|pixel| pixel[..3].to_vec()).collect();
        assert_eq!((picture.size, seen), (SIZE, colors()));
        assert!(super::picture(&list[0].path).is_none());
        // "Записать, загрузить, записать: файлы одинаковы".
        let again = list[1].small.clone().unwrap();
        write(&again, Some(&colors()));
        let files = ["1.hws", "3.hws"].map(|name| fs::read(folder.join(name)).unwrap());
        assert_eq!(files[0], files[1]);
    }

    #[test]
    fn only_the_oldest_of_the_same_kind_go() {
        let (_dir, game) = game();
        let (_user, saves, folder) = saves(&game);
        let write = |kind: Kind| {
            let writer = saves.writer(&small(kind, MAP), None).unwrap();
            writer.write(None).unwrap();
        };
        let numbers = || {
            let files = files(&folder).into_iter();
            files.map(|(number, _)| number).collect::<Vec<_>>()
        };
        write(Kind::Quick);
        write(Kind::Other);
        fs::write(folder.join("3.hws"), "damaged").unwrap();
        fs::write(folder.join("notes.txt"), "of the user").unwrap();
        for _ in 0..5 {
            write(Kind::Automatic);
        }
        assert_eq!(numbers(), [1, 2, 3, 6, 7, 8]);
        write(Kind::Quick);
        write(Kind::Quick);
        assert_eq!(numbers(), [2, 3, 6, 7, 8, 9, 10]);
        assert!(folder.join("notes.txt").exists());
        assert!(saves.list()[5].small.is_none(), "it is told of");
    }

    /// Scenario "Папка игры не меняется" of `openspec/changes/menu-saves/specs/settings/spec.md`.
    #[test]
    fn nothing_is_saved_in_the_folder_of_the_game() {
        let (dir, game) = game();
        let before = dir.snapshot();
        let (saves, result) = Saves::of(Some(dir.path().join(GAME).join("save")), &game);
        assert!(result.is_err_and(|reason| reason.contains("folder of the game")));
        assert!(saves.writer(&small(Kind::Quick, MAP), None).is_err());
        assert!(saves.list().is_empty());
        assert_eq!(dir.snapshot(), before);
        // A disk without room or rights is told of.
        let user = TempDir::new();
        fs::write(user.path().join("file"), "").unwrap();
        let (saves, _) = Saves::of(Some(user.path().join("file")), &game);
        let writer = saves.writer(&small(Kind::Quick, MAP), None).unwrap();
        assert!(writer.write(None).unwrap_err().contains("nothing is saved"));
    }

    /// Requirement "Целость записей" of `openspec/changes/menu-saves/specs/saves/spec.md`.
    #[test]
    fn no_damage_stops_the_engine() {
        let (_dir, game) = game();
        let (user, saves, folder) = saves(&game);
        let own = small(Kind::Quick, MAP);
        // A small picture, so that much of the damage hits the rest.
        let writer = saves.writer(&own, Some(full())).unwrap();
        writer.write(Some(&colors())).unwrap();
        let whole = fs::read(folder.join("1.hws")).unwrap();
        let path = user.path().join("damaged.hws");
        let mut random = 1_u32;
        let mut next = |most: usize| {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (random >> 4) as usize % most
        };
        let mut good = 0;
        let mut check = |data: &[u8]| {
            fs::write(&path, data).unwrap();
            // Either as it was or not at all: that is what the checksum is for.
            if let Some(small) = small_of(&path).ok().flatten() {
                assert_eq!(small, own);
                good += 1;
            }
            if let Some(picture) = picture(&path) {
                assert_eq!(picture.size, SIZE);
            }
            if let Ok(Some(state)) = Full::open(&path) {
                assert_eq!(state.logic, full().logic);
            }
        };
        for _ in 0..100 {
            check(&whole[..next(whole.len())]);
        }
        let small_end = HEADER + PART_HEADER + own.write().len();
        for _ in 0..500 {
            let mut data = whole.clone();
            for _ in 0..=next(3) {
                let place = if next(2) == 0 {
                    next(small_end)
                } else {
                    next(data.len())
                };
                data[place] = next(256) as u8;
            }
            check(&data);
        }
        // Lengths that promise too much ask for no memory.
        for place in [HEADER + 4, small_end + 4] {
            let mut data = whole.clone();
            data[place..place + 8].fill(0xff);
            check(&data);
        }
        // What only hits the picture leaves the rest usable.
        assert!((50..550).contains(&good), "{good}");
    }

    fn full() -> Full {
        let mut memories = Memories::default();
        let somebody = Entity {
            pairs: vec![(b"classname".to_vec(), b"npc_alyx".to_vec())],
            model: None,
        };
        let memory = Memory {
            company: vec![somebody],
            sounds: None,
            marks: Vec::new(),
            logic: vec![7; 900],
        };
        memories.add("before".to_owned(), memory);
        Full {
            around: Around {
                look: [-12.5, 170.0],
                sounds: None,
                captions: vec![(3, "Привет!".to_owned(), 7.5)],
                marks: Vec::new(),
            },
            memories,
            logic: (0..5000).map(|n| (n % 253) as u8).collect(),
        }
    }

    /// The small part stays usable whatever is wrong with the full one.
    #[test]
    fn a_state_is_read_as_it_was_written_or_not_at_all() {
        let (_dir, game) = game();
        let (_user, saves, folder) = saves(&game);
        let own = small(Kind::Quick, MAP);
        for picture in [None, Some(colors())] {
            let writer = saves.writer(&own, Some(full())).unwrap();
            writer.write(picture.as_deref()).unwrap();
            let save = &saves.list()[0];
            assert!(save.is_full && save.small.as_ref() == Some(&own));
            let read = Full::open(&save.path).unwrap().unwrap();
            assert_eq!(read.around.look, [-12.5, 170.0]);
            assert_eq!(read.around.captions, full().around.captions);
            assert_eq!(read.logic, full().logic);
            let before = read.memories.of("before").unwrap();
            assert_eq!((&before.logic, before.company.len()), (&vec![7; 900], 1));
        }
        let write = |state| {
            let writer = saves.writer(&own, state).unwrap();
            writer.write(None).unwrap();
            saves.list().remove(0)
        };
        let save = write(None);
        assert!(!save.is_full && Full::open(&save.path).unwrap().is_none());
        // Of another version.
        let mut other = full().write();
        other[0] ^= 1;
        let reason = Full::read(&other).err().unwrap();
        assert!(reason.contains("another version"), "{reason}");
        // Damaged at its end.
        let save = write(Some(full()));
        let mut data = fs::read(&save.path).unwrap();
        *data.last_mut().unwrap() ^= 1;
        let path = folder.join("9.hws");
        fs::write(&path, data).unwrap();
        let reason = Full::open(&path).err().unwrap();
        assert!(reason.contains("damaged"), "{reason}");
        assert_eq!(small_of(&path).unwrap(), Some(own.clone()));
    }

    /// Whatever a map calls its things: a save that was written can be read.
    #[test]
    fn nothing_is_written_that_cannot_be_read() {
        let (_dir, game) = game();
        let (_user, saves, _) = saves(&game);
        let mut own = small(Kind::Quick, MAP);
        let entrance = own.entrance.as_mut().unwrap();
        let thing = vec![("classname".to_owned(), "prop_physics".to_owned())];
        entrance.company.resize(300, thing);
        entrance.held.as_mut().unwrap().0 = 299;
        let writer = saves.writer(&own, None).unwrap();
        assert!(writer.is_whole);
        writer.write(None).unwrap();
        assert_eq!(saves.list()[0].small.as_ref(), Some(&own));

        let too_long = "x".repeat(LONGEST_TEXT + 1);
        own.entrance.as_mut().unwrap().gone.insert(too_long.clone());
        assert!(!saves.writer(&own, None).unwrap().is_whole);
        own.entrance.as_mut().unwrap().landmark = too_long;
        assert!(saves.writer(&own, None).is_err());
    }

    /// Somebody has put a save of another game into the folder: it is neither shown nor removed.
    #[test]
    fn saves_of_other_games_stay_and_are_not_shown() {
        let (_dir, game) = game();
        let (_user, saves, folder) = saves(&game);
        let own = small(Kind::Quick, MAP);
        let other = Small {
            game: "other 42".to_owned(),
            ..own.clone()
        };
        for small in [&other, &own, &own, &own] {
            saves.writer(small, None).unwrap().write(None).unwrap();
        }
        assert!(folder.join("1.hws").exists() && !folder.join("2.hws").exists());
        assert_eq!(saves.list().len(), 2);
    }

    #[test]
    fn a_number_that_is_too_large_is_no_look() {
        let text = small(Kind::Quick, MAP).write();
        assert!(Small::read(text.as_bytes()).is_some());
        let text = text.replace("-5.25 179.5", "-5.25 1e100");
        assert!(text.contains("1e100") && Small::read(text.as_bytes()).is_none());
    }

    /// The text can be anything if somebody has made a checksum for it.
    #[test]
    fn no_text_stops_the_engine() {
        let (_dir, _) = game();
        let text = small(Kind::Quick, MAP).write();
        let change = |from: &str, to: &str| {
            assert!(text.contains(from), "{text}");
            Small::read(text.replace(from, to).as_bytes())
        };
        assert_eq!(change("4321", "4321"), Some(small(Kind::Quick, MAP)));
        for (from, to) in [
            ("\"map\"\t\"cellar\"", ""),
            ("\"map\"\t\"cellar\"", &format!("map {}", "x".repeat(300))),
            ("41.5", "NaN"),
            ("77.25", "inf"),
            ("77.25", "1 2"),
            ("179.5", ""),
            ("\"entrance\"\n{", "\"entrance\"\n"),
        ] {
            assert_eq!(change(from, to), None, "{from} {to}");
        }
        let kit = |from: &str, to: &str| change(from, to).unwrap().entrance.unwrap().kit;
        assert_eq!(kit("41.5", "1e300").health, 100.0);
        assert_eq!(kit("41.5", "-5").health, 1.0);
        assert_eq!(kit("\"33\"", "\"4000000000\"").ammo["pistol"], MOST_ROUNDS);
        assert!(!kit("\"33\"", "\"-1\"").ammo.contains_key("pistol"));
        assert_eq!(kit("\"weapon_pistol\"\t\"7\"", "").in_hands, None);
        let none = change("\"1 0 0.6", "\"2 0 0.6").unwrap().entrance.unwrap();
        assert!(none.held.is_none() && none.company.len() == 2);

        // The first saves did not know who came along, and they are good all the same.
        let end = text.find("\t\"places\"").unwrap();
        let older = Small::read(format!("{}}}\n", &text[..end]).as_bytes()).unwrap();
        let mut expected = small(Kind::Quick, MAP);
        let own = expected.entrance.as_mut().unwrap();
        (own.places, own.company, own.held) = Default::default();
        assert_eq!(older, expected);

        let mut random = 7_u32;
        let mut next = |most: usize| {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (random >> 4) as usize % most
        };
        for _ in 0..3000 {
            let mut data = text.clone().into_bytes();
            for _ in 0..=next(4) {
                let place = next(data.len());
                match next(3) {
                    0 => data[place] = next(256) as u8,
                    1 => data[place] = b"\"{}-9e."[next(7)],
                    _ => drop(data.splice(place..place, *b"99999")),
                }
            }
            if let Some(small) = Small::read(&data) {
                assert!(small.look.iter().all(|angle| angle.is_finite()));
                let own = small
                    .entrance
                    .map(|own| (own.kit.health, own.place.is_finite()));
                assert!(own.is_none_or(|(health, is_finite)| {
                    is_finite && (1.0..=100.0).contains(&health)
                }));
            }
        }
    }

    /// Tells the other process the folders of the game and of the saves.
    const CHILD: [&str; 2] = ["HEADWATER_TEST_GAME", "HEADWATER_TEST_SAVES"];

    /// Instead of a picture. Large enough that writing it takes a moment.
    fn large() -> Vec<u8> {
        (0..300_000_u32).map(|n| (n / 7) as u8).collect()
    }

    /// Writes saves until somebody kills it. Only for the test below.
    #[test]
    #[ignore = "is started by another test"]
    fn write_until_killed() {
        let [Some(game), Some(folder)] = CHILD.map(std::env::var_os) else {
            return;
        };
        let game = Game::open(Path::new(&game), GAME).unwrap();
        let (saves, _) = Saves::of(Some(folder.into()), &game);
        let writer = saves.writer(&small(Kind::Automatic, MAP), None).unwrap();
        // In so many pieces that most kills come between two of them.
        let file = writer.file(Some(&large()));
        let pieces: Vec<_> = file.chunks(500).collect();
        println!("begins");
        loop {
            writer.store(&pieces).unwrap();
            println!("saved");
        }
    }

    /// "Убить процесс 100 раз" of `docs/behaviour/menu-saves.md`, section 7.
    #[test]
    #[cfg(unix)]
    fn a_kill_at_any_moment_leaves_whole_saves() {
        use std::io::BufRead;
        use std::process::{Command, Stdio};
        use std::time::{Duration, Instant};

        let (dir, game) = game();
        // On a real disk, where it takes a while until everything is there.
        let place = std::env::current_exe().unwrap();
        let user = place.with_file_name(format!("saves-of-test-{}", std::process::id()));
        let folder = user.join(format!("{GAME}-0"));
        let (own, large) = (small(Kind::Automatic, MAP), large());
        let (mut highest, mut half_done) = (0, 0);
        // How long a save takes here and now: a busy disk needs many times as long.
        let mut took = Duration::ZERO;
        for round in 0..100 {
            let mut child = Command::new(std::env::current_exe().unwrap())
                .args(["--ignored", "--exact", "--nocapture"])
                .arg("saves::tests::write_until_killed")
                .env(CHILD[0], dir.path())
                .env(CHILD[1], &user)
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let mut lines = io::BufReader::new(child.stdout.take().unwrap()).lines();
            let mut wait_for = |word: &str| {
                let is_it =
                    |line: &io::Result<String>| line.as_ref().is_ok_and(|l| l.contains(word));
                assert!(
                    lines.any(|line| is_it(&line)),
                    "it has ended without \"{word}\""
                );
            };
            wait_for("begins");
            // Every other time in the first save, and otherwise in the one after that.
            if round % 2 == 1 {
                let begin = Instant::now();
                wait_for("saved");
                took = begin.elapsed();
            }
            // From its start until a little after its end.
            std::thread::sleep(took.mul_f64(f64::from(round % 24) / 20.0));
            child.kill().unwrap();
            child.wait().unwrap();

            let all = files(&folder);
            let last = all.last().map_or(0, |(number, _)| *number);
            assert!(last >= highest, "the newest one is gone");
            highest = last;
            // More than usual if it was killed before the oldest ones were removed, but never fewer.
            assert!(all.len() >= 3.min(last as usize), "{all:?}");
            for (_, path) in &all {
                let mut file = File::open(path).unwrap();
                let (text, next) = small_part(&mut file).unwrap().unwrap();
                assert_eq!(Small::read(&text).as_ref(), Some(&own));
                let picture = part(&mut file, next, PICTURE, LARGEST_PICTURE).unwrap();
                assert!(picture.is_some_and(|(data, _)| data == large), "{path:?}");
            }
            // The first one may be killed before it has made the folder.
            let left = fs::read_dir(&folder).into_iter().flatten().flatten();
            half_done += left
                .filter(|file| file.path().extension().unwrap() == "tmp")
                .count();
        }
        println!("{highest} saves, {half_done} kills in the middle of one");
        let (saves, _) = Saves::of(Some(user.clone()), &game);
        saves.writer(&own, None).unwrap().write(None).unwrap();
        assert_eq!(files(&folder).len(), 3);
        fs::remove_dir_all(user).unwrap();
        // Otherwise the kills missed the moments that count.
        assert!(highest > 5 && half_done > 5, "{highest} {half_done}");
    }
}
