//! Scenes: what people say and do and when, from `scenes/scenes.image`. Layout of the file:
//! `docs/behaviour/map-logic.md`, 6.2; of a scene: `docs/behaviour/acting.md`, section 1.

use crate::bsp::unpack;
use crate::crc32;
use crate::record::Record;

const HEADER: usize = 20;
const ENTRY: usize = 16;
const MARK: usize = 29;

const PAUSE: u8 = 1;
const LOOK: u8 = 3;
const WALK: u8 = 4;
const SPEAK: u8 = 5;
const GESTURE: u8 = 6;
const SEQUENCE: u8 = 7;
const FACE: u8 = 8;
const SIGNAL: u8 = 9;
const GRIMACE: u8 = 10;
const LOOP: u8 = 12;
const END: u8 = 14;
const ORDER: u8 = 16;
/// What a mark holds from byte 17 on.
const MARK_TAIL: [u8; 12] = [0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

/// Flag of an event: a pause waits until it is done.
const HOLDS: u8 = 1;
/// Flag of a curve of the face: there is a second one.
const HAS_SECOND: u8 = 2;
const IS_USED: u8 = 1;

/// Names of signals are numbers up to this.
const MOST_SIGNALS: u8 = 16;
/// Far above any sensible scene. The largest of the game has 46 KB, the longest takes 230 seconds.
const MAX_SIZE: u64 = 16 << 20;
const MAX_SECONDS: f32 = 3600.0;

/// The scenes of a game, not yet unpacked.
pub struct Scenes {
    data: Vec<u8>,
    strings: usize,
    count: usize,
    table: usize,
}

/// All times are in seconds after the start of the scene.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub length: f64,
    /// Names, in lower case.
    pub actors: Vec<String>,
    /// In the order in which they start, those of the same time as in the file.
    pub events: Vec<Event>,
    /// Why nothing but the signals and the end is known, if that is so.
    pub damage: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// Number in [`Scene::actors`]. `None` for what the scene does by itself.
    pub actor: Option<usize>,
    pub start: f64,
    /// `None` for a moment.
    pub end: Option<f64>,
    /// How much of it counts: seconds after its start, and a share from 0 to 1.
    pub ramp: Vec<[f64; 2]>,
    /// A pause waits until it is done.
    pub holds: bool,
    pub action: Action,
}

/// Names are in lower case.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// From 1 to 16.
    Signal(u8),
    /// The scene says that it is complete. More can follow.
    End,
    /// Goes on by itself after so many seconds, if that is told.
    Pause(Option<f64>),
    /// Back to an earlier time, so many times or for ever.
    Loop {
        to: f64,
        times: Option<u8>,
    },
    Walk {
        to: String,
        /// Name of a movement.
        how: String,
        /// So far away from the goal one stops.
        distance: f64,
    },
    /// The whole body turns there.
    Face(String),
    Look(String),
    Sequence(String),
    Gesture {
        name: String,
        /// Shares of the event and of the gesture that belong together, both growing.
        tags: Vec<[f64; 2]>,
    },
    Speak {
        sound: String,
        /// A loudness or a level in decibels in place of that of the sound.
        volume: String,
        /// The name under which the text of the words is found.
        caption: String,
    },
    Grimace(Vec<FaceCurve>),
    /// The eyes shut and open again at the start.
    Blink,
    /// Nothing that the engine follows yet.
    Other(u8),
}

/// How one control of a face moves.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceCurve {
    /// Its name, in lower case. One without a side means both.
    pub control: String,
    /// Seconds after the start of the event and values. Never empty, in the order of time.
    pub points: Vec<[f64; 2]>,
}

impl FaceCurve {
    /// The value so many seconds after the start of the event. The ends are held.
    pub fn at(&self, seconds: f64) -> f64 {
        let next = self.points.partition_point(|point| point[0] <= seconds);
        let point = |n: usize| self.points[n.min(self.points.len() - 1)];
        let ([from, a], [to, b]) = (point(next.max(1) - 1), point(next));
        if to <= from || seconds <= from {
            return a;
        }
        a + (b - a) * ((seconds - from) / (to - from)).min(1.0)
    }
}

impl Scene {
    /// Time and number of each signal.
    pub fn signals(&self) -> impl Iterator<Item = (f64, u8)> {
        self.events.iter().filter_map(|event| match event.action {
            Action::Signal(number) => Some((event.start, number)),
            _ => None,
        })
    }

    /// When it says that it is complete, if not at the end.
    pub fn completion(&self) -> Option<f64> {
        let mut events = self.events.iter();
        Some(events.find(|event| event.action == Action::End)?.start)
    }
}

impl Event {
    /// How much of it counts so many seconds after its start (3.2). 0 before and after it.
    pub fn share(&self, seconds: f64) -> f64 {
        let end = self.end.map_or(0.0, |end| end - self.start);
        if seconds < 0.0 || seconds > end {
            return 0.0;
        }
        let (Some([first, _]), Some([last, _])) = (self.ramp.first(), self.ramp.last()) else {
            return 1.0;
        };
        // Without a point there it starts and ends with nothing.
        let edges = |is_missing: bool, time: f64| is_missing.then_some([time, 0.0]);
        let points = edges(*first > 0.0, 0.0).into_iter();
        let points = points.chain(self.ramp.iter().copied());
        let points = points.chain(edges(*last < end, end));
        let mut before = [0.0, 0.0];
        for point in points {
            if point[0] >= seconds {
                let way = point[0] - before[0];
                if way <= 0.0 {
                    return point[1];
                }
                let s = (seconds - before[0]) / way;
                return before[1] + (point[1] - before[1]) * s * s * (3.0 - 2.0 * s);
            }
            before = point;
        }
        before[1]
    }
}

impl Scenes {
    pub fn read(data: Vec<u8>) -> Result<Self, String> {
        let header = data.get(..HEADER).map(Record).ok_or("it is cut off")?;
        if header.bytes(0) != *b"VSIF" {
            return Err("it holds no scenes, the signature is wrong".to_owned());
        }
        let version = header.u32(4);
        if version != 2 {
            return Err(format!("unsupported version {version}"));
        }
        let [count, strings, table] = [8, 12, 16].map(|at| header.u32(at) as usize);
        let fits = |start: usize, count: usize, size: usize| {
            let end = count
                .checked_mul(size)
                .and_then(|all| all.checked_add(start));
            end.is_some_and(|end| end <= data.len())
        };
        if !fits(HEADER, strings, 4) || !fits(table, count, ENTRY) {
            return Err("its tables are cut off".to_owned());
        }
        Ok(Self {
            data,
            strings,
            count,
            table,
        })
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The scene with this path, `None` if there is none.
    pub fn get(&self, path: &[u8]) -> Result<Option<Scene>, String> {
        let path = path.to_ascii_lowercase();
        let path: Vec<_> = path
            .into_iter()
            .map(|byte| if byte == b'/' { b'\\' } else { byte })
            .collect();
        let name = crc32(&path);
        let mut entries = self.entries();
        let entry = entries.find(|entry| entry.u32(0) == name);
        entry.map(|entry| self.scene(entry)).transpose()
    }

    /// Every scene, without its path: the file does not have it.
    pub fn all(&self) -> impl Iterator<Item = Result<Scene, String>> {
        self.entries().map(|entry| self.scene(entry))
    }

    fn entries(&self) -> impl Iterator<Item = Record<'_>> {
        let (entries, _) = self.data[self.table..].as_chunks::<ENTRY>();
        entries[..self.count].iter().map(|entry| Record(entry))
    }

    fn scene(&self, entry: Record) -> Result<Scene, String> {
        let [start, length, summary] = [4, 8, 12].map(|at| entry.u32(at) as usize);
        let part = |start: usize, length: usize| {
            let end = start.checked_add(length);
            let part = end.and_then(|end| self.data.get(start..end));
            part.ok_or("it lies outside of the file")
        };
        let milliseconds = Record(part(summary, 4)?).u32(0);
        let data = part(start, length)?;
        let unpacked;
        let data = if data.starts_with(b"LZMA") {
            (unpacked, _) = unpack(data, &mut { MAX_SIZE })?;
            &unpacked[..]
        } else {
            data
        };
        if !data.starts_with(b"bvcd\x04") {
            return Err("its data has a wrong signature".to_owned());
        }
        let mut scene = Reader::new(self, data).scene().or_else(|reason| {
            Ok::<_, String>(Scene {
                events: self.marks(data)?,
                damage: Some(reason),
                ..Scene::default()
            })
        })?;
        scene.length = seconds(milliseconds as f32 / 1000.0)?;
        scene.events.sort_by(|a, b| a.start.total_cmp(&b.start));
        Ok(scene)
    }

    /// Signals and ends in data that cannot be read as a whole. They are known by their look.
    fn marks(&self, data: &[u8]) -> Result<Vec<Event>, String> {
        let marks = data.windows(MARK).map(Record);
        let marks = marks.filter(|mark| self.is_mark(*mark));
        let event = |mark: Record| {
            let action = self.action(mark.u8(0), [11, 13, 15].map(|at| mark.u16(at)))?;
            Ok(Event {
                actor: None,
                start: seconds(mark.f32(3))?,
                end: None,
                ramp: Vec::new(),
                holds: false,
                action,
            })
        };
        marks.map(event).collect()
    }

    fn is_mark(&self, mark: Record) -> bool {
        [SIGNAL, END].contains(&mark.u8(0))
            && mark.bytes(17) == MARK_TAIL
            && mark.f32(7) == -1.0
            && self.text(mark.u16(1)).is_some()
            && [13, 15].map(|at| self.text(mark.u16(at))) == [Some(&b""[..]); 2]
    }

    /// Without what only some kinds of events have after all others.
    fn action(&self, kind: u8, parameters: [u16; 3]) -> Result<Action, String> {
        let [first, second, _] = parameters.map(|number| self.word(number));
        let (first, second) = (first?, second?);
        Ok(match kind {
            SIGNAL => match first.trim().parse() {
                Ok(number) if (1..=MOST_SIGNALS).contains(&number) => Action::Signal(number),
                _ => Action::Other(kind),
            },
            END => Action::End,
            PAUSE => {
                let words = format!("{first} {second}");
                let mut words = words.split_whitespace();
                let is_told = words.any(|word| word == "resume");
                let wait = words.next().and_then(|word| word.parse::<f32>().ok());
                let wait = wait.filter(|_| is_told).map(seconds);
                Action::Pause(wait.transpose()?)
            }
            LOOP => Action::Loop {
                to: seconds(first.trim().parse().map_err(|_| "a circle leads nowhere")?)?,
                times: None,
            },
            WALK => Action::Walk {
                to: first.trim().to_owned(),
                how: second
                    .split_whitespace()
                    .next()
                    .unwrap_or_default()
                    .to_owned(),
                distance: 0.0,
            },
            FACE => Action::Face(first.trim().to_owned()),
            LOOK => Action::Look(first.trim().to_owned()),
            SEQUENCE => Action::Sequence(first.trim().to_owned()),
            GESTURE => Action::Gesture {
                name: first.trim().to_owned(),
                tags: Vec::new(),
            },
            SPEAK => Action::Speak {
                caption: first.trim().to_owned(),
                sound: first.trim().to_owned(),
                volume: second.trim().to_owned(),
            },
            GRIMACE => Action::Grimace(Vec::new()),
            ORDER if first.trim() == "ai_blink" => Action::Blink,
            _ => Action::Other(kind),
        })
    }

    fn word(&self, number: u16) -> Result<String, String> {
        let text = self
            .text(number)
            .ok_or_else(|| format!("there is no string {number}"))?;
        Ok(String::from_utf8_lossy(text).to_ascii_lowercase())
    }

    fn text(&self, number: u16) -> Option<&[u8]> {
        let number = usize::from(number);
        if number >= self.strings {
            return None;
        }
        let place = Record(&self.data[HEADER + 4 * number..]).u32(0);
        let text = self.data.get(place as usize..)?;
        text.split(|byte| *byte == 0).next()
    }
}

/// Reads the data of one scene from the start to the last byte.
struct Reader<'a> {
    scenes: &'a Scenes,
    left: &'a [u8],
    scene: Scene,
}

impl<'a> Reader<'a> {
    fn new(scenes: &'a Scenes, data: &'a [u8]) -> Self {
        Self {
            scenes,
            left: data,
            scene: Scene::default(),
        }
    }

    fn scene(mut self) -> Result<Scene, String> {
        // The signature and a checksum.
        self.take(4 + 1 + 4)?;
        for _ in 0..self.u8()? {
            self.event(None)?;
        }
        for _ in 0..self.u8()? {
            let name = self.word()?;
            let number = self.scene.actors.len();
            self.scene.actors.push(name.trim().to_owned());
            for _ in 0..self.u8()? {
                self.take(2)?;
                for _ in 0..self.u8()? {
                    self.event(Some(number))?;
                }
                // Whether the row is switched on, and the same for the actor. Nothing hangs on it:
                // the story goes through those that are not.
                self.take(1)?;
            }
            self.take(1)?;
        }
        self.ramp()?;
        self.take(1)?;
        match self.left.len() {
            0 => Ok(self.scene),
            left => Err(format!("{left} bytes are left after its end")),
        }
    }

    fn event(&mut self, actor: Option<usize>) -> Result<(), String> {
        let kind = self.u8()?;
        self.take(2)?;
        let [start, end] = [self.f32()?, self.f32()?];
        let numbers = self.take(6)?;
        let parameters = [0, 2, 4].map(|at| numbers.u16(at));
        let ramp = self.ramp()?;
        let flags = self.u8()?;
        let near = self.f32()?;
        // Words and their places, and something that only the face needs.
        for _ in 0..2 {
            let count = usize::from(self.u8()?);
            self.take(3 * count)?;
        }
        let [wanted, own] = [self.tags()?, self.tags()?];
        if kind == GESTURE {
            self.take(4)?;
        }
        if self.u8()? != 0 {
            self.take(4)?;
        }
        let curves = self.u8()?;
        let curves = (0..curves).map(|_| self.face_curve());
        let curves = curves.collect::<Result<Vec<_>, _>>()?;
        let mut action = self.scenes.action(kind, parameters)?;
        match &mut action {
            Action::Walk { distance, .. } => *distance = f64::from(near.max(0.0)),
            Action::Gesture { tags, .. } => *tags = pairs(&wanted, &own),
            Action::Grimace(all) => *all = curves.into_iter().flatten().collect(),
            _ => {}
        }
        // Every loop and every speech has them, whatever became of its parameters.
        if kind == LOOP {
            let count = self.u8()? as i8;
            if let Action::Loop { times, .. } = &mut action {
                *times = u8::try_from(count).ok();
            }
        }
        if kind == SPEAK {
            let last = self.take(4)?;
            let name = self.scenes.word(last.u16(1))?;
            if let Action::Speak { caption, .. } = &mut action
                && !name.trim().is_empty()
            {
                *caption = name.trim().to_owned();
            }
        }
        // A few begin a little before the scene.
        let start = not_before(start)?;
        let is_moment = end == -1.0;
        let end = not_before(end)?;
        self.scene.events.push(Event {
            actor,
            start,
            end: (!is_moment).then_some(end.max(start)),
            ramp,
            holds: flags & HOLDS != 0,
            action,
        });
        Ok(())
    }

    fn ramp(&mut self) -> Result<Vec<[f64; 2]>, String> {
        let count = usize::from(self.u8()?);
        let points = self.take(5 * count)?;
        let point = |n: usize| {
            let share = f64::from(points.u8(5 * n + 4)) / 255.0;
            Ok([not_before(points.f32(5 * n))?, share])
        };
        let ramp: Vec<_> = (0..count).map(point).collect::<Result<_, String>>()?;
        if !ramp.is_sorted_by(|a, b| a[0] <= b[0]) {
            return Err("the points of a curve are out of order".to_owned());
        }
        Ok(ramp)
    }

    /// Names and shares of a length.
    fn tags(&mut self) -> Result<Vec<(u16, f64)>, String> {
        let count = usize::from(self.u8()?);
        let tags = self.take(4 * count)?;
        let share = |n: usize| f64::from(tags.u16(4 * n + 2)) / 4096.0;
        Ok((0..count).map(|n| (tags.u16(4 * n), share(n))).collect())
    }

    /// `None` if it does nothing.
    fn face_curve(&mut self) -> Result<Option<FaceCurve>, String> {
        let control = self.word()?.trim().to_owned();
        let flags = self.u8()?;
        let [low, high] = [self.f32()?, self.f32()?].map(f64::from);
        let count = usize::from(self.take(2)?.u16(0));
        let points = self.take(7 * count)?;
        if flags & HAS_SECOND != 0 {
            // How much more the one side of the face has. Which one is unknown (6.4).
            let count = usize::from(self.take(2)?.u16(0));
            self.take(7 * count)?;
        }
        let point = |n: usize| {
            let share = f64::from(points.u8(7 * n + 4)) / 255.0;
            [points.f32(7 * n).into(), low + (high - low) * share]
        };
        let points: Vec<[f64; 2]> = (0..count).map(point).collect();
        let is_usable = points.as_flattened().iter().all(|v| v.is_finite())
            && points.is_sorted_by(|a, b| a[0] <= b[0]);
        if flags & IS_USED == 0 || points.is_empty() || !is_usable {
            return Ok(None);
        }
        Ok(Some(FaceCurve { control, points }))
    }

    fn take(&mut self, count: usize) -> Result<Record<'a>, String> {
        let (now, later) = self.left.split_at_checked(count).ok_or("it is cut off")?;
        self.left = later;
        Ok(Record(now))
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?.u8(0))
    }

    fn f32(&mut self) -> Result<f32, String> {
        Ok(self.take(4)?.f32(0))
    }

    fn word(&mut self) -> Result<String, String> {
        let number = self.take(2)?.u16(0);
        self.scenes.word(number)
    }
}

/// Tags that both rows have in the same order. None at all if they do not fit each other.
fn pairs(wanted: &[(u16, f64)], own: &[(u16, f64)]) -> Vec<[f64; 2]> {
    let is_same = wanted.len() == own.len() && wanted.iter().zip(own).all(|(a, b)| a.0 == b.0);
    let grows = |tags: &[(u16, f64)]| tags.is_sorted_by(|a, b| a.1 <= b.1);
    if !is_same || !grows(wanted) || !grows(own) {
        return Vec::new();
    }
    let pairs = wanted.iter().zip(own);
    pairs.map(|(a, b)| [a.1.min(1.0), b.1.min(1.0)]).collect()
}

/// What lies a little before the start counts from there.
fn not_before(time: f32) -> Result<f64, String> {
    let is_early = (-MAX_SECONDS..0.0).contains(&time);
    seconds(if is_early { 0.0 } else { time })
}

fn seconds(time: f32) -> Result<f64, String> {
    // False for what is not a number too.
    if (0.0..=MAX_SECONDS).contains(&time) {
        Ok(f64::from(time))
    } else {
        Err(format!("a time in it is {time} seconds"))
    }
}
