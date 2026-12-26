//! Writes `scenes/scenes.image` as described in `docs/behaviour/map-logic.md`, 6.2, with whole scenes as
//! in `docs/behaviour/acting.md`, section 1.

use crate::map::pack;
use crate::vpk::crc32;

pub const SCENES: &str = "scenes/scenes.image";

/// Kinds of events.
pub const PAUSE: u8 = 1;
pub const LOOK: u8 = 3;
pub const WALK: u8 = 4;
pub const SPEAK: u8 = 5;
pub const GESTURE: u8 = 6;
pub const SEQUENCE: u8 = 7;
pub const FACE: u8 = 8;
pub const SIGNAL: u8 = 9;
pub const LOOP: u8 = 12;
pub const END: u8 = 14;
pub const ORDER: u8 = 16;
/// With curves for the face.
pub const GRIMACE: u8 = 10;

/// Flag of an event: a pause waits for it.
pub const HOLDS: u8 = 1;

#[derive(Clone)]
pub struct SceneFile {
    /// With `\` and in lower case, as the game looks for it.
    pub path: String,
    pub milliseconds: u32,
    pub events: Vec<EventFile>,
    pub is_packed: bool,
    /// One byte too many: such a scene cannot be read as a whole.
    pub is_damaged: bool,
}

#[derive(Clone, Default)]
pub struct EventFile {
    /// Empty for what the scene does by itself.
    pub actor: String,
    pub kind: u8,
    pub start: f32,
    /// -1 for a moment.
    pub end: f32,
    pub parameters: [String; 2],
    /// Seconds after the start and a share from 0 to 255.
    pub ramp: Vec<(f32, u8)>,
    pub flags: u8,
    pub near: f32,
    /// Name, and the place in the event and in the gesture, up to 4096.
    pub tags: Vec<(String, u16, u16)>,
    /// Of a loop.
    pub times: i8,
    /// Of words.
    pub caption: String,
    /// Its row is switched off.
    pub is_off: bool,
    /// Of a grimace.
    pub face: Vec<CurveFile>,
}

/// How one control of a face moves.
#[derive(Clone)]
pub struct CurveFile {
    pub control: &'static str,
    /// 1: it is used; 2: there is a second one, which leads to the right or to the left.
    pub flags: u8,
    /// What 0 and 255 mean.
    pub limits: [f32; 2],
    pub points: Vec<(f32, u8)>,
}

/// What somebody does from one time to another one.
pub fn event(actor: &str, kind: u8, start: f32, end: f32, parameter: &str) -> EventFile {
    EventFile {
        actor: actor.to_owned(),
        kind,
        start,
        end,
        parameters: [parameter.to_owned(), String::new()],
        times: -1,
        ..EventFile::default()
    }
}

/// What a scene does by itself at one time.
pub fn moment(kind: u8, time: f32, parameter: &str) -> EventFile {
    event("", kind, time, -1.0, parameter)
}

/// One with these signals: time and number. Complete at its end unless `completion` tells when.
pub fn scene(
    path: &str,
    milliseconds: u32,
    signals: &[(f32, u8)],
    completion: Option<f32>,
) -> SceneFile {
    // The rows of somebody who is not there are as good as any.
    let signals = signals
        .iter()
        .map(|(time, n)| event("nobody", SIGNAL, *time, -1.0, &n.to_string()));
    let end = completion.map(|time| moment(END, time, "noaction"));
    SceneFile {
        path: path.to_owned(),
        milliseconds,
        events: signals.chain(end).collect(),
        is_packed: false,
        is_damaged: false,
    }
}

/// One where people do these things.
pub fn play(path: &str, milliseconds: u32, events: &[EventFile]) -> SceneFile {
    SceneFile {
        events: events.to_vec(),
        ..scene(path, milliseconds, &[], None)
    }
}

/// All strings of all scenes.
struct Strings(Vec<String>);

impl Strings {
    fn number(&mut self, text: &str) -> [u8; 2] {
        let known = self.0.iter().position(|own| own == text);
        let number = known.unwrap_or_else(|| {
            self.0.push(text.to_owned());
            self.0.len() - 1
        });
        (number as u16).to_le_bytes()
    }
}

impl EventFile {
    fn write(&self, strings: &mut Strings) -> Vec<u8> {
        let mut data = vec![self.kind];
        data.extend(strings.number("label"));
        data.extend([self.start, self.end].map(f32::to_le_bytes).as_flattened());
        let [first, second] = &self.parameters;
        for text in [first, second, ""] {
            data.extend(strings.number(text));
        }
        data.push(self.ramp.len() as u8);
        for (time, share) in &self.ramp {
            data.extend(time.to_le_bytes());
            data.push(*share);
        }
        data.push(if self.flags == 0 { 8 } else { self.flags });
        data.extend(self.near.to_le_bytes());
        // A word with its place, as those of speech, and nothing for the face.
        let words = if self.kind == SPEAK {
            &["word"][..]
        } else {
            &[]
        };
        data.push(words.len() as u8);
        for word in words {
            data.extend(strings.number(word));
            data.push(100);
        }
        data.push(0);
        for own in [false, true] {
            data.push(self.tags.len() as u8);
            for (name, wanted, there) in &self.tags {
                data.extend(strings.number(name));
                data.extend(if own { there } else { wanted }.to_le_bytes());
            }
        }
        if self.kind == GESTURE {
            data.extend(1.5_f32.to_le_bytes());
        }
        data.push(0);
        data.push(self.face.len() as u8);
        for curve in &self.face {
            data.extend(strings.number(curve.control));
            data.push(curve.flags);
            data.extend(curve.limits.map(f32::to_le_bytes).as_flattened());
            let second = (curve.flags & 2 != 0).then_some(&[(0.5, 77)][..]);
            for points in [&curve.points[..]].into_iter().chain(second) {
                data.extend((points.len() as u16).to_le_bytes());
                for (time, value) in points {
                    data.extend(time.to_le_bytes());
                    data.extend([*value, 1, 1]);
                }
            }
        }
        if self.kind == LOOP {
            data.push(self.times as u8);
        }
        if self.kind == SPEAK {
            data.push(1);
            data.extend(strings.number(&self.caption));
            data.push(4);
        }
        data
    }
}

impl SceneFile {
    fn write(&self, strings: &mut Strings) -> Vec<u8> {
        let mut data = b"bvcd\x04 sum".to_vec();
        let own = |actor: &str| {
            let events = self.events.iter();
            let events = events.filter(move |event| event.actor == actor);
            events.collect::<Vec<_>>()
        };
        let of_scene = own("");
        data.push(of_scene.len() as u8);
        for event in of_scene {
            data.extend(event.write(strings));
        }
        let mut actors: Vec<_> = self.events.iter().map(|event| &event.actor).collect();
        actors.retain(|actor| !actor.is_empty());
        let mut known = Vec::new();
        for actor in actors {
            if !known.contains(&actor) {
                known.push(actor);
            }
        }
        data.push(known.len() as u8 + 1);
        for actor in known {
            data.extend(strings.number(actor));
            let (off, on): (Vec<_>, Vec<_>) = own(actor).into_iter().partition(|e| e.is_off);
            data.push(2);
            for (row, is_on) in [(off, 0), (on, 1)] {
                data.extend(strings.number("row"));
                data.push(row.len() as u8);
                for event in row {
                    data.extend(event.write(strings));
                }
                data.push(is_on);
            }
            data.push(1);
        }
        // Somebody who is switched off with everything.
        data.extend(strings.number("ghost"));
        data.push(1);
        data.extend(strings.number("row"));
        data.push(1);
        data.extend(event("ghost", GRIMACE, 0.1, 0.2, "").write(strings));
        data.extend([1, 0]);
        // A curve for the whole scene with one point, and nothing more.
        data.push(1);
        data.extend(1.0_f32.to_le_bytes());
        data.extend([255, 0]);
        data.extend(vec![9; usize::from(self.is_damaged)]);
        if self.is_packed { pack(&data) } else { data }
    }
}

pub fn scenes_image(scenes: &[SceneFile]) -> Vec<u8> {
    let mut sorted: Vec<_> = scenes.iter().collect();
    sorted.sort_by_key(|scene| crc32(scene.path.as_bytes()));
    // The empty one is not the first.
    let mut strings = Strings(vec!["door".to_owned(), String::new()]);
    let written: Vec<_> = sorted
        .iter()
        .map(|scene| scene.write(&mut strings))
        .collect();

    let mut texts = Vec::new();
    let mut offsets = Vec::new();
    let texts_start = 20 + 4 * strings.0.len();
    for text in &strings.0 {
        offsets.extend(((texts_start + texts.len()) as u32).to_le_bytes());
        texts.extend(text.bytes().chain([0]));
    }
    let table = texts_start + texts.len();
    let start = table + 16 * scenes.len();
    let (mut entries, mut content) = (Vec::new(), Vec::new());
    for (scene, data) in sorted.iter().zip(written) {
        let summary = start + content.len();
        // No sounds.
        content.extend([scene.milliseconds, 0].map(u32::to_le_bytes).as_flattened());
        let numbers = [
            crc32(scene.path.as_bytes()),
            (start + content.len()) as u32,
            data.len() as u32,
            summary as u32,
        ];
        entries.extend(numbers.map(u32::to_le_bytes).as_flattened());
        content.extend(data);
    }

    let header = [2, scenes.len(), strings.0.len(), table].map(|n| (n as u32).to_le_bytes());
    [
        b"VSIF",
        header.as_flattened(),
        &offsets,
        &texts,
        &entries,
        &content,
    ]
    .concat()
}
