//! The sounds that go on, how loud each is where the player stands and from which side it comes.
//! `docs/behaviour/sound.md`, section 6. Tells the [`Mixer`] about every change.

use std::collections::{BTreeMap, VecDeque};
use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

use glam::{DVec2, DVec3};
use headwater_formats::sound::Channel;
use headwater_game::{Game, Id, PLAYER};
use headwater_movement::TICK;

use crate::decisions::{
    BESIDE, EDGE, FULL_UP_TO, MOST_OF_ONE, MOST_VOICES, MUSIC, NEAR_AND_FAR, NO_MUSIC, RATE,
};
use crate::library::Cue;
use crate::mixer::{Command, Gains, Mixer, Voice};
use crate::random::Random;

/// Commands on their way to the mixer.
pub const MOST_COMMANDS: usize = 4096;
/// If more than this wait, nobody has mixed for a long time.
const MOST_WAITING: usize = 4 * MOST_COMMANDS;
/// Smaller changes of loudness are not worth a command.
const SMALLEST_CHANGE: f32 = 1e-4;

/// Number of a sound that goes on or did so.
pub type VoiceId = u64;

/// Who makes a sound. A channel belongs to one of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Thing(Id),
    /// One of several sounds that a thing makes all the time.
    Part(Id, usize),
    /// The steps of the player.
    Feet,
    /// Where bullets and blows meet something, and where things break.
    Impact,
    Scape,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Everywhere,
    /// The nearest point of the box around a thing, wherever it goes.
    Thing(Id),
    /// The mouth of somebody, or the thing if it has none.
    Mouth(Id),
    /// Yaw in the map, in radians. Any distance.
    Direction(f64),
    Point(DVec3),
}

/// What to play and how.
pub struct Start<'a> {
    pub cue: &'a Cue,
    pub source: Source,
    pub place: Place,
    /// Both are multiplied with what the entry says.
    pub volume: f64,
    pub pitch: f64,
    /// 0 if the distance does not matter.
    pub attenuation: f64,
    /// It is silent from here on, in units.
    pub radius: Option<f64>,
    /// Goes on from the start after its end, even if the file does not say so.
    pub repeats: bool,
    /// Cuts off nothing.
    pub adds: bool,
    /// Begins with this share of its loudness and reaches the whole of it after so many seconds.
    pub fade: Option<(f64, f64)>,
    /// Seconds of it that are over already.
    pub played: f64,
}

impl<'a> Start<'a> {
    pub fn new(cue: &'a Cue, source: Source, place: Place) -> Self {
        Self {
            cue,
            source,
            place,
            volume: 1.0,
            pitch: 1.0,
            attenuation: cue.attenuation(),
            radius: None,
            repeats: false,
            adds: false,
            fade: None,
            played: 0.0,
        }
    }
}

/// A number on its way to another one.
#[derive(Clone, Copy)]
struct Slide {
    now: f64,
    goal: f64,
    /// Every tick, never negative.
    step: f64,
}

impl Slide {
    fn at(now: f64) -> Self {
        Self {
            now,
            goal: now,
            step: 0.0,
        }
    }

    fn go(&mut self, goal: f64, seconds: f64) {
        self.goal = goal;
        self.step = (goal - self.now).abs() * TICK.as_secs_f64() / seconds;
        if self.step.is_nan() || seconds <= 0.0 {
            *self = Self::at(goal);
        }
    }

    fn tick(&mut self) {
        self.now += (self.goal - self.now).clamp(-self.step, self.step);
    }
}

/// A voice of the mixer as the stage knows it.
struct Live {
    source: Source,
    channel: Channel,
    place: Place,
    /// Where it was heard last: things can go away.
    bounds: [DVec3; 2],
    /// Which of the two groups it belongs to.
    is_music: bool,
    /// Of the entry.
    loudness: Slide,
    /// What the thing makes of it.
    volume: f64,
    fade: Slide,
    /// Frames of the file for one of the output at the usual pitch.
    speed: f64,
    pitch: Slide,
    attenuation: f64,
    radius: Option<f64>,
    is_mono: bool,
    has_distance: bool,
    /// The mixer was told to stop it, or it stops as soon as both slides have arrived.
    is_stopped: bool,
    is_ending: bool,
    /// What the mixer knows.
    told: (Gains, f64),
}

/// Where the player hears.
#[derive(Clone, Copy, Default)]
struct Ears {
    place: DVec3,
    /// In radians, counterclockwise.
    yaw: f64,
}

pub struct Stage {
    commands: SyncSender<Command>,
    over: Receiver<Box<Voice>>,
    /// Those for which there was no room.
    waiting: VecDeque<Command>,
    voices: BTreeMap<VoiceId, Live>,
    next: VoiceId,
    ears: Ears,
    /// What the user wants to hear of everything but music, and of music. 1 is the usual one.
    pub volumes: [f64; 2],
    pub random: Random,
    /// Names of what began in the last step.
    pub started: Vec<Rc<str>>,
    /// Nobody mixes any more.
    is_lost: bool,
}

impl Stage {
    /// `volume`: 1 is the usual one.
    pub fn new(volume: f32) -> (Self, Mixer) {
        let (commands, taken) = sync_channel(MOST_COMMANDS);
        // Every voice comes back once, and there is room for all of them.
        let (give, over) = sync_channel(MOST_VOICES);
        let stage = Self {
            commands,
            over,
            waiting: VecDeque::new(),
            voices: BTreeMap::new(),
            next: 0,
            ears: Ears::default(),
            volumes: [1.0; 2],
            random: Random::new(),
            started: Vec::new(),
            is_lost: false,
        };
        (stage, Mixer::new(taken, give, volume))
    }

    /// Starts a sound. `None` if too many go on already.
    pub fn start(&mut self, start: Start, game: &Game) -> Option<VoiceId> {
        let Start { cue, source, .. } = start;
        if let Channel::Single(_) = cue.channel
            && !start.adds
            && source != Source::Scape
        {
            let same = |live: &Live| live.source == source && live.channel == cue.channel;
            self.stop_all(same);
        }
        if source != Source::Scape {
            let own = self.voices.iter();
            let own = own.filter(|(_, live)| live.source == source && !live.is_stopped);
            let own: Vec<_> = own.map(|(id, _)| *id).collect();
            let surplus = (own.len() + 1).saturating_sub(MOST_OF_ONE);
            own[..surplus].iter().for_each(|id| self.stop(*id));
        }
        if self.voices.len() >= MOST_VOICES || self.is_lost {
            return None;
        }
        let wave = cue.pick(&mut self.random);
        let loudness = Slide::at(self.random.within(cue.volume));
        let pitch = self.random.within(cue.pitch) / 100.0;
        let sound = wave.sound.clone();
        let mut fade = Slide::at(1.0);
        if let Some((from, seconds)) = start.fade {
            fade = Slide::at(from);
            fade.go(1.0, seconds);
        }
        let mut live = Live {
            source,
            channel: cue.channel,
            place: start.place,
            bounds: [self.ears.place; 2],
            is_music: wave.is_music,
            loudness,
            volume: start.volume,
            fade,
            speed: f64::from(sound.rate) / f64::from(RATE) * pitch,
            pitch: Slide::at(start.pitch),
            attenuation: start.attenuation,
            radius: start.radius,
            is_mono: sound.channels == 1,
            has_distance: wave.has_distance,
            is_stopped: false,
            is_ending: false,
            told: ([0.0; 4], 0.0),
        };
        if let Place::Point(point) = start.place {
            live.bounds = [point; 2];
        }
        live.follow(game);
        live.told = live.now(self.ears, self.volumes);
        let repeat = sound.loop_start.or(start.repeats.then_some(0));
        let (gains, speed) = live.told;
        self.next += 1;
        let played = (start.played * f64::from(sound.rate) * pitch * start.pitch) as usize;
        let mut voice = Voice::new(self.next, sound, repeat, gains, speed);
        if played > 0 {
            voice.go_to(played);
        }
        self.send(Command::Start(voice));
        self.voices.insert(self.next, live);
        self.started.push(cue.name.clone());
        Some(self.next)
    }

    /// How much of a sound is left for the player if it comes from there.
    pub fn share_at(&self, attenuation: f64, place: DVec3) -> f64 {
        fallen(attenuation, self.ears.place.distance(place))
    }

    /// Whether it goes on and nobody has told it to end.
    pub fn is_on(&self, id: VoiceId) -> bool {
        let live = self.voices.get(&id);
        live.is_some_and(|live| !live.is_stopped && !live.is_ending)
    }

    /// Ends a sound at once.
    pub fn stop(&mut self, id: VoiceId) {
        if let Some(live) = self.voices.get_mut(&id)
            && !std::mem::replace(&mut live.is_stopped, true)
        {
            self.send(Command::Stop(id));
        }
    }

    fn stop_all(&mut self, is_meant: impl Fn(&Live) -> bool) {
        let meant = self.voices.iter().filter(|(_, live)| is_meant(live));
        let meant: Vec<_> = meant.map(|(id, _)| *id).collect();
        meant.into_iter().for_each(|id| self.stop(id));
    }

    /// Ends every sound at once, also if there is no other step for a long time.
    pub(crate) fn end_all(&mut self) {
        self.stop_all(|_| true);
        self.flush();
        self.started.clear();
    }

    /// Lets a sound fade out within some seconds.
    pub fn end(&mut self, id: VoiceId, seconds: f64) {
        if let Some(live) = self.voices.get_mut(&id) {
            live.fade.go(0.0, seconds);
            live.is_ending = true;
        }
    }

    /// Another loudness than that of the entry it was started with.
    pub fn change_loudness(&mut self, id: VoiceId, loudness: f64, seconds: f64) {
        if let Some(live) = self.voices.get_mut(&id) {
            live.loudness.go(loudness, seconds);
        }
    }

    pub fn set_volume(&mut self, id: VoiceId, volume: f64) {
        if let Some(live) = self.voices.get_mut(&id) {
            live.volume = volume;
        }
    }

    /// Moves a sound that belongs to a point of the map.
    pub fn put(&mut self, id: VoiceId, point: DVec3) {
        if let Some(live) = self.voices.get_mut(&id) {
            live.bounds = [point; 2];
        }
    }

    /// 1 is the pitch of the entry.
    pub fn set_pitch(&mut self, id: VoiceId, pitch: f64, seconds: f64) {
        if let Some(live) = self.voices.get_mut(&id) {
            live.pitch.go(pitch, seconds);
        }
    }

    /// Ends a sound once its pitch is where it goes.
    pub fn end_with_pitch(&mut self, id: VoiceId) {
        if let Some(live) = self.voices.get_mut(&id) {
            live.is_ending = true;
        }
    }

    /// Where the player hears from now on. `yaw` in degrees.
    pub fn listen(&mut self, eyes: DVec3, yaw: f64) {
        self.ears = Ears {
            place: eyes,
            yaw: yaw.to_radians(),
        };
        self.started.clear();
        for voice in self.over.try_iter() {
            self.voices.remove(&voice.id);
        }
    }

    /// One step of everything that changes by itself.
    pub fn tick(&mut self, game: &Game) {
        let mut done = Vec::new();
        let mut changes = Vec::new();
        for (id, live) in &mut self.voices {
            live.loudness.tick();
            live.fade.tick();
            live.pitch.tick();
            if live.is_stopped {
                continue;
            }
            let is_silent = live.fade.goal == 0.0 && live.fade.now == 0.0;
            let has_spun = live.pitch.now == live.pitch.goal;
            if live.is_ending && has_spun && (is_silent || live.fade.goal > 0.0) {
                done.push(*id);
                continue;
            }
            live.follow(game);
            let (gains, speed) = live.now(self.ears, self.volumes);
            let (known, known_speed) = live.told;
            let difference = |(a, b): (&f32, &f32)| (a - b).abs() > SMALLEST_CHANGE;
            // Silence has to be exact: such a voice costs nothing.
            let ends = gains == [0.0; 4] && known != gains;
            if ends || speed != known_speed || gains.iter().zip(&known).any(difference) {
                live.told = (gains, speed);
                changes.push(Command::Change(*id, gains, speed));
            }
        }
        done.into_iter().for_each(|id| self.stop(id));
        changes.into_iter().for_each(|change| self.send(change));
        self.flush();
    }

    fn send(&mut self, command: Command) {
        self.waiting.push_back(command);
    }

    /// Hands over as many commands as there is room for, in their order.
    fn flush(&mut self) {
        while let Some(command) = self.waiting.pop_front() {
            if let Err(error) = self.commands.try_send(command) {
                let (std::sync::mpsc::TrySendError::Full(command)
                | std::sync::mpsc::TrySendError::Disconnected(command)) = error;
                self.waiting.push_front(command);
                break;
            }
        }
        if self.waiting.len() > MOST_WAITING {
            // The output has died without a word. The game goes on in silence.
            self.is_lost = true;
            self.voices.clear();
            self.waiting.clear();
        }
    }

    /// Sounds that go on, heard or not.
    pub fn count(&self) -> usize {
        self.voices.len()
    }
}

impl Live {
    fn follow(&mut self, game: &Game) {
        let (Place::Thing(id) | Place::Mouth(id)) = self.place else {
            return;
        };
        let mouth = game.mouth_of(id).filter(|_| self.place == Place::Mouth(id));
        let there = || game.whereabouts(id).map(|there| there.bounds);
        if let Some(bounds) = mouth.map(|mouth| [mouth; 2]).or_else(there) {
            self.bounds = bounds;
        }
    }

    /// How loud it is in each channel, and how fast it plays.
    fn now(&self, ears: Ears, [others, music]: [f64; 2]) -> (Gains, f64) {
        let (distance, angle) = match self.place {
            Place::Everywhere | Place::Thing(PLAYER) => (0.0, None),
            Place::Direction(yaw) => (0.0, Some(ears.yaw - yaw)),
            Place::Thing(_) | Place::Mouth(_) | Place::Point(_) => {
                let [min, max] = self.bounds;
                let way = ears.place.clamp(min, max) - ears.place;
                (way.length(), self.side(way.truncate(), ears))
            }
        };
        let edge = self.radius.map_or(1.0, |radius| {
            ((radius - distance) / (radius * (1.0 - EDGE))).clamp(0.0, 1.0)
        });
        let group = if self.is_music {
            MUSIC * music
        } else {
            NO_MUSIC * others
        };
        let loudness = group * self.loudness.now * self.volume * self.fade.now;
        let loudness = loudness * fallen(self.attenuation, distance) * edge;
        let is_placed = self.place != Place::Everywhere;
        let [left, right] = match angle {
            Some(angle) => sides(angle),
            None => [FRAC_1_SQRT_2; 2],
        };
        // How much both channels of the file count.
        let gains = if self.is_mono {
            [left, 0.0, right, 0.0]
        } else if self.has_distance {
            let [near, far] = NEAR_AND_FAR;
            let far = ((distance - near) / (far - near)).clamp(0.0, 1.0);
            [
                left * (1.0 - far),
                left * far,
                right * (1.0 - far),
                right * far,
            ]
        } else if is_placed {
            [left / 2.0, left / 2.0, right / 2.0, right / 2.0]
        } else {
            [1.0, 0.0, 0.0, 1.0]
        };
        let gains = gains.map(|gain| (gain * loudness) as f32);
        (gains, self.speed * self.pitch.now)
    }

    /// The angle to a place, to the right, in radians. `None` if it is too near to have a side.
    fn side(&self, way: DVec2, ears: Ears) -> Option<f64> {
        let [middle, aside] = BESIDE;
        let share = ((way.length() - middle) / (aside - middle)).clamp(0.0, 1.0);
        if share == 0.0 {
            return None;
        }
        let angle = folded(ears.yaw - way.to_angle());
        Some(angle * share)
    }
}

/// The share of its loudness that a sound keeps over a distance.
fn fallen(attenuation: f64, distance: f64) -> f64 {
    if attenuation > 0.0 && distance > 0.0 {
        (FULL_UP_TO / (attenuation * distance)).min(1.0)
    } else {
        1.0
    }
}

/// The same angle between straight left and straight right: what is behind sounds as if it were
/// ahead.
fn folded(angle: f64) -> f64 {
    let angle = (angle + PI).rem_euclid(2.0 * PI) - PI;
    if angle > FRAC_PI_2 {
        PI - angle
    } else if angle < -FRAC_PI_2 {
        -PI - angle
    } else {
        angle
    }
}

/// How loud a sound from this side is in the left and in the right channel.
fn sides(angle: f64) -> [f64; 2] {
    let (right, left) = ((folded(angle) / PI + 0.5) * FRAC_PI_2).sin_cos();
    [left, right]
}
