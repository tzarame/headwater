//! Mixes the sounds that go on. Runs on the thread of the sound output, so it never waits, never
//! asks for memory and never gives any back: whatever is over goes back to the [`Stage`].
//!
//! [`Stage`]: crate::stage::Stage

use std::sync::Arc;
use std::sync::mpsc::{Receiver, SyncSender, TrySendError};

use headwater_formats::sound::{Mp3Reader, Samples, Sound};

use crate::decisions::{CEILING, MOST_HEARD, MOST_VOICES, RATE, RECOVERY, SMOOTH};

/// Frames mixed at once, about 6 milliseconds. Changes count from the next block, so what is mixed
/// does not depend on how much the output asks for at once.
const BLOCK: usize = 256;
/// Frames of a file that make one frame of the output, at most.
pub const FASTEST: f64 = 6.0;
const SCRATCH: usize = BLOCK * FASTEST as usize + WINDOW + 1;
/// A frame between two of the file is made from two on each side.
const WINDOW: usize = 4;

/// How much of the left and the right channel of a file goes to the left one of the output, and the
/// same for the right one. A file with a single channel has only a left one.
pub type Gains = [f32; 4];

pub enum Command {
    Start(Box<Voice>),
    /// New gains and a new speed for a voice.
    Change(u64, Gains, f64),
    /// Fades out at once, but without a click.
    Stop(u64),
}

/// One sound that goes on.
pub struct Voice {
    pub id: u64,
    sound: Arc<Sound>,
    /// The frame from which it goes on after its end.
    repeat: Option<usize>,
    /// Frames of the file for one of the output.
    speed: f64,
    gains: Gains,
    wanted: Gains,
    change: Gains,
    /// Frames until the gains are as wanted.
    change_left: usize,
    is_stopping: bool,
    /// Whether it is among the loudest, and how much of it was heard before: a voice that makes room
    /// for a louder one fades within a block. `None` before the first block.
    is_heard: bool,
    presence: Option<f32>,

    /// The next frame of the file. An MP3 counts for itself.
    at: usize,
    mp3: Option<Box<Mp3Reader>>,
    /// The next frame of the output lies between the second and the third of these.
    window: [[f32; 2]; WINDOW],
    /// From 0 to 1.
    between: f64,
    /// Frames of silence after the end.
    silence: usize,
}

impl Voice {
    pub fn new(
        id: u64,
        sound: Arc<Sound>,
        repeat: Option<usize>,
        gains: Gains,
        speed: f64,
    ) -> Box<Self> {
        let mp3 = matches!(sound.samples, Samples::Mp3(_)).then(Mp3Reader::new);
        let mut voice = Box::new(Self {
            id,
            sound,
            repeat,
            speed: speed.clamp(0.0, FASTEST),
            gains,
            wanted: gains,
            change: [0.0; 4],
            change_left: 0,
            is_stopping: false,
            is_heard: false,
            presence: None,
            at: 0,
            mp3,
            window: [[0.0; 2]; WINDOW],
            between: 0.0,
            silence: 0,
        });
        voice.fill_window();
        voice
    }

    /// Begins so many frames later in the file, or in its loop. An MP3 has to be read up to there.
    pub fn go_to(&mut self, frames: usize) {
        let Some(length) = self.sound.frames() else {
            let mut left = frames;
            let mut unheard = [[0.0; 2]; BLOCK];
            while left > 0 && self.silence == 0 {
                let count = left.min(BLOCK);
                self.read(&mut unheard[..count]);
                left -= count;
            }
            return self.fill_window();
        };
        self.at = match self.repeat {
            Some(repeat) if frames >= length && repeat < length => {
                repeat + (frames - length) % (length - repeat)
            }
            _ => frames,
        };
        self.fill_window();
    }

    fn fill_window(&mut self) {
        let mut first = [[0.0; 2]; WINDOW - 1];
        self.read(&mut first);
        self.window[1..].copy_from_slice(&first);
    }

    fn change(&mut self, gains: Gains) {
        let frames = (SMOOTH * f64::from(RATE)) as usize;
        self.wanted = gains;
        self.change_left = frames;
        for ((change, wanted), now) in self.change.iter_mut().zip(gains).zip(self.gains) {
            *change = (wanted - now) / frames as f32;
        }
    }

    fn loudness(&self) -> f32 {
        let largest = |gains: Gains| gains.into_iter().fold(0.0, f32::max);
        largest(self.gains).max(largest(self.wanted))
    }

    fn is_over(&self) -> bool {
        let has_faded = self.is_stopping && self.change_left == 0;
        has_faded || self.silence >= WINDOW
    }

    /// The next frames of the file, silence after its end.
    fn read(&mut self, frames: &mut [[f32; 2]]) {
        let channels = self.sound.channels;
        let mut filled = 0;
        let mut is_new_round = false;
        while filled < frames.len() {
            let left = &mut frames[filled..];
            let count = match &self.sound.samples {
                Samples::Bytes(bytes) => copy(bytes, channels, self.at, left, |byte| {
                    (f32::from(byte) - 128.0) / 128.0
                }),
                Samples::Words(words) => copy(words, channels, self.at, left, |word| {
                    f32::from(word) / 32768.0
                }),
                Samples::Mp3(data) => match &mut self.mp3 {
                    Some(reader) => reader.read(data, channels, left),
                    None => 0,
                },
            };
            self.at += count;
            filled += count;
            if count > 0 {
                is_new_round = false;
                continue;
            }
            // A file without any sound would go round forever.
            let Some(repeat) = self.repeat.filter(|_| !is_new_round) else {
                frames[filled..].fill([0.0; 2]);
                self.silence += frames.len() - filled;
                return;
            };
            self.at = repeat;
            if let Some(reader) = &mut self.mp3 {
                reader.restart();
            }
            is_new_round = true;
        }
    }

    /// Goes on without being heard.
    fn skip(&mut self, scratch: &mut [[f32; 2]]) {
        let end = self.between + self.speed * BLOCK as f64;
        self.between = end.fract();
        let count = end as usize;
        self.gains = self.wanted;
        self.change_left = 0;
        self.presence = Some(0.0);
        let Some(frames) = self.sound.frames() else {
            self.read(&mut scratch[..count]);
            return;
        };
        self.at += count;
        if self.at < frames {
            return;
        }
        match self.repeat {
            Some(repeat) if repeat < frames => {
                self.at = repeat + (self.at - frames) % (frames - repeat);
            }
            _ => self.silence += self.at - frames + 1,
        }
    }

    fn mix(&mut self, scratch: &mut [[f32; 2]], mixed: &mut [[f32; 2]; BLOCK]) {
        let end = self.between + self.speed * BLOCK as f64;
        let count = end as usize;
        scratch[..WINDOW].copy_from_slice(&self.window);
        self.read(&mut scratch[WINDOW..WINDOW + count]);
        let presence = f32::from(u8::from(self.is_heard));
        let before = self.presence.replace(presence).unwrap_or(presence);
        for (number, out) in mixed.iter_mut().enumerate() {
            let place = self.between + self.speed * number as f64;
            let [a, b, c, d] = scratch[place as usize..]
                .first_chunk()
                .unwrap_or(&[[0.0; 2]; 4]);
            let share = place.fract() as f32;
            let frame = [0, 1].map(|n| curve([a[n], b[n], c[n], d[n]], share));
            if self.change_left > 0 {
                self.change_left -= 1;
                for (gain, change) in self.gains.iter_mut().zip(self.change) {
                    *gain += change;
                }
                if self.change_left == 0 {
                    self.gains = self.wanted;
                }
            }
            let present = (number + 1) as f32 / BLOCK as f32;
            let present = before + (presence - before) * present;
            let [ll, rl, lr, rr] = self.gains.map(|gain| gain * present);
            out[0] += frame[0] * ll + frame[1] * rl;
            out[1] += frame[0] * lr + frame[1] * rr;
        }
        self.window.copy_from_slice(&scratch[count..count + WINDOW]);
        self.between = end.fract();
    }
}

fn copy<T: Copy>(
    samples: &[T],
    channels: usize,
    at: usize,
    frames: &mut [[f32; 2]],
    read: impl Fn(T) -> f32,
) -> usize {
    let samples = samples.get(at * channels..).unwrap_or_default();
    if channels == 1 {
        for (frame, sample) in frames.iter_mut().zip(samples) {
            *frame = [read(*sample), 0.0];
        }
    } else {
        for (frame, [left, right]) in frames.iter_mut().zip(samples.as_chunks().0) {
            *frame = [read(*left), read(*right)];
        }
    }
    frames.len().min(samples.len() / channels)
}

/// A smooth curve through four points (Catmull-Rom), at a place between the second and the third.
fn curve([a, b, c, d]: [f32; 4], share: f32) -> f32 {
    let bend = 2.0 * a - 5.0 * b + 4.0 * c - d + (3.0 * (b - c) + d - a) * share;
    b + 0.5 * share * (c - a + bend * share)
}

pub struct Mixer {
    commands: Receiver<Command>,
    over: SyncSender<Box<Voice>>,
    voices: Box<[Option<Box<Voice>>]>,
    /// Numbers of those that could be heard now.
    order: Vec<usize>,
    scratch: Box<[[f32; 2]]>,
    mixed: [[f32; 2]; BLOCK],
    /// How many frames of `mixed` were taken.
    taken: usize,
    /// What everything is multiplied with to stay below [`CEILING`].
    limit: f32,
    volume: f32,
}

impl Mixer {
    /// `volume` is what the user wants, 1 is the usual one.
    pub(crate) fn new(
        commands: Receiver<Command>,
        over: SyncSender<Box<Voice>>,
        volume: f32,
    ) -> Self {
        Self {
            commands,
            over,
            voices: (0..MOST_VOICES).map(|_| None).collect(),
            order: Vec::with_capacity(MOST_VOICES),
            scratch: vec![[0.0; 2]; SCRATCH].into(),
            mixed: [[0.0; 2]; BLOCK],
            taken: BLOCK,
            limit: 1.0,
            volume,
        }
    }

    /// The next frames: left and right, [`RATE`] of them in a second.
    pub fn mix(&mut self, mut frames: &mut [[f32; 2]]) {
        while !frames.is_empty() {
            if self.taken == BLOCK {
                self.next_block();
                self.taken = 0;
            }
            let count = frames.len().min(BLOCK - self.taken);
            let (now, later) = frames.split_at_mut(count);
            now.copy_from_slice(&self.mixed[self.taken..][..count]);
            self.taken += count;
            frames = later;
        }
    }

    /// How many sounds go on, and how many of them are heard.
    pub fn counts(&self) -> [usize; 2] {
        let voices = || self.voices.iter().flatten();
        [voices().count(), voices().filter(|v| v.is_heard).count()]
    }

    fn next_block(&mut self) {
        self.obey();
        self.choose();
        self.mixed.fill([0.0; 2]);
        for place in &mut self.voices {
            let Some(voice) = place else {
                continue;
            };
            if voice.is_heard || voice.presence.is_some_and(|presence| presence > 0.0) {
                voice.mix(&mut self.scratch, &mut self.mixed);
            } else {
                voice.skip(&mut self.scratch);
            }
            if voice.is_over() {
                // Without room it stays and tries again.
                *place = place.take().and_then(|voice| give_back(&self.over, voice));
            }
        }
        self.finish();
    }

    fn obey(&mut self) {
        // No more than there is room for, so that it ends even if new ones come all the time.
        for _ in 0..crate::stage::MOST_COMMANDS {
            let Ok(command) = self.commands.try_recv() else {
                break;
            };
            match command {
                Command::Start(voice) => {
                    let place = self.voices.iter_mut().find(|place| place.is_none());
                    if let Some(place) = place {
                        *place = Some(voice);
                    } else if let Some(voice) = give_back(&self.over, voice) {
                        // Never happens: the stage does not start more than there are places.
                        std::mem::forget(voice);
                    }
                }
                Command::Change(id, gains, speed) => {
                    if let Some(voice) = self.find(id).filter(|voice| !voice.is_stopping) {
                        voice.change(gains);
                        voice.speed = speed.clamp(0.0, FASTEST);
                    }
                }
                Command::Stop(id) => {
                    if let Some(voice) = self.find(id) {
                        voice.change([0.0; 4]);
                        voice.is_stopping = true;
                    }
                }
            }
        }
    }

    fn find(&mut self, id: u64) -> Option<&mut Voice> {
        let mut voices = self.voices.iter_mut().flatten();
        voices
            .find(|voice| voice.id == id)
            .map(|voice| &mut **voice)
    }

    /// Only the loudest are heard. The others go on, so that they come back in the right place.
    fn choose(&mut self) {
        let loudness = |n: usize| self.voices[n].as_ref().map_or(0.0, |v| v.loudness());
        self.order.clear();
        self.order
            .extend((0..MOST_VOICES).filter(|n| loudness(*n) > 0.0));
        if self.order.len() > MOST_HEARD {
            self.order.select_nth_unstable_by(MOST_HEARD, |a, b| {
                loudness(*b).total_cmp(&loudness(*a)).then(a.cmp(b))
            });
            self.order.truncate(MOST_HEARD);
        }
        for voice in self.voices.iter_mut().flatten() {
            voice.is_heard = false;
        }
        for number in &self.order {
            if let Some(voice) = &mut self.voices[*number] {
                voice.is_heard = true;
            }
        }
    }

    /// Keeps the sum of all sounds in its limits.
    fn finish(&mut self) {
        let samples = self.mixed.as_flattened().iter();
        let peak = samples.fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
        let wanted = (CEILING / peak.max(CEILING)).min(1.0);
        let next = if wanted < self.limit {
            wanted
        } else {
            let share = 1.0 - (-(BLOCK as f32) / (RATE as f32 * RECOVERY)).exp();
            self.limit + (wanted - self.limit) * share
        };
        let step = (next - self.limit) / BLOCK as f32;
        for (number, frame) in self.mixed.iter_mut().enumerate() {
            let limit = self.limit + step * (number + 1) as f32;
            *frame = frame.map(|sample| bounded(sample * limit) * self.volume);
        }
        self.limit = next;
    }
}

/// Returns the voice if nobody can take it: it must not be dropped here.
fn give_back(over: &SyncSender<Box<Voice>>, voice: Box<Voice>) -> Option<Box<Voice>> {
    match over.try_send(voice) {
        Ok(()) => None,
        Err(TrySendError::Full(voice) | TrySendError::Disconnected(voice)) => Some(voice),
    }
}

/// Bends what is still above the ceiling, never above 1.
fn bounded(sample: f32) -> f32 {
    let over = sample.abs() - CEILING;
    if over <= 0.0 {
        return sample;
    }
    let room = 1.0 - CEILING;
    (CEILING + room * (over / room).tanh()).copysign(sample)
}
