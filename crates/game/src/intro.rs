//! `script_intro`: how the map mixes what the player sees with something else and paints over it. Rules:
//! `docs/behaviour/opening.md`, section 2.

use headwater_world::air::Fog;
use headwater_world::films::{Blend, Lens};
use headwater_world::keep;

use crate::Game;
use crate::gaze::view_of;
use crate::object::{Id, Kind, number};

/// In degrees, of a second picture before the map says another one.
const USUAL_FIELD: f64 = 75.0;
/// At 180 everything would be infinitely small. The widest of all maps is 170.
const WIDEST: f64 = 175.0;

/// A number on its way from one value to another, as evenly as time goes by.
#[derive(Clone, Copy, Default)]
struct Slide {
    from: f64,
    to: f64,
    since: u64,
    /// In seconds.
    length: f64,
}
keep!(struct Slide { from, to, since, length });

impl Slide {
    fn still(to: f64) -> Self {
        Self {
            from: to,
            to,
            ..Self::default()
        }
    }

    /// How much of the way is behind it.
    fn share(&self, seconds: f64) -> f64 {
        let passed = seconds - crate::seconds(self.since);
        if self.length > 0.0 {
            (passed / self.length).clamp(0.0, 1.0)
        } else {
            1.0
        }
    }

    fn at(&self, seconds: f64) -> f64 {
        self.from + (self.to - self.from) * self.share(seconds)
    }

    fn go(&mut self, to: f64, now: u64, length: f64) {
        *self = Self {
            from: self.at(crate::seconds(now)),
            to,
            since: now,
            length: length.max(0.0),
        };
    }
}

pub struct Intro {
    is_on: bool,
    /// From one way of mixing to another, by their numbers.
    modes: [u32; 2],
    /// From 0 to 1 on the way between them.
    change: Slide,
    next_mode: Option<u32>,
    /// The name of the thing from where the second picture is taken.
    camera: String,
    /// How much that shows, in degrees.
    field: Slide,
    next_field: Option<f64>,
    /// Red, green and blue from 0 to 1.
    color: [f64; 3],
    /// How much of it covers the picture.
    cover: Slide,
}
keep!(struct Intro { is_on, modes, change, next_mode, camera, field, next_field, color, cover });

impl Intro {
    pub fn new() -> Self {
        Self {
            is_on: false,
            modes: [0; 2],
            change: Slide::still(1.0),
            next_mode: None,
            camera: String::new(),
            field: Slide::still(USUAL_FIELD),
            next_field: None,
            color: [0.0; 3],
            cover: Slide::default(),
        }
    }

    /// Returns `false` for an input that is not known.
    pub(crate) fn tell(&mut self, input: &str, parameter: &str, now: u64) -> bool {
        let numbers: Vec<_> = parameter.split_whitespace().map(number).collect();
        let first = numbers.first().copied().flatten();
        let mode = first.filter(|mode| (0.0..=9.0).contains(mode));
        let mode = mode.map(|mode| mode as u32);
        match input {
            "activate" => self.is_on = true,
            "deactivate" => self.is_on = false,
            "setblendmode" => {
                self.modes = [mode.unwrap_or(self.modes[1]); 2];
                self.next_mode = None;
            }
            "setnextblendmode" => {
                self.next_mode = mode;
                // One that is still on its way ends now.
                self.modes = [self.modes[1]; 2];
            }
            "setnextblendtime" => {
                if let Some(next) = self.next_mode.take() {
                    self.modes = [self.modes[1], next];
                    self.change = Slide::still(0.0);
                    self.change.go(1.0, now, first.unwrap_or_default());
                }
            }
            "setcameraviewentity" => self.camera = parameter.trim().to_ascii_lowercase(),
            "setfov" => {
                if let Some(field) = first {
                    self.field = Slide::still(field.clamp(1.0, WIDEST));
                    self.next_field = None;
                }
            }
            "setnextfov" => self.next_field = first,
            "setfovblendtime" => {
                if let Some(next) = self.next_field.take() {
                    let length = first.unwrap_or_default();
                    self.field.go(next.clamp(1.0, WIDEST), now, length);
                }
            }
            "setfadecolor" => {
                if let [Some(r), Some(g), Some(b)] = numbers[..] {
                    self.color = [r, g, b].map(|part| (part / 255.0).clamp(0.0, 1.0));
                }
            }
            "fadeto" => {
                if let [Some(strength), Some(length)] = numbers[..] {
                    let strength = (strength / 255.0).clamp(0.0, 1.0);
                    self.cover.go(strength, now, length);
                }
            }
            _ => return false,
        }
        true
    }
}

impl Game {
    /// The one that is at work.
    pub(crate) fn intro(&self) -> Option<&Intro> {
        let mut intros = self
            .objects
            .values()
            .filter_map(|object| match &object.kind {
                Kind::Intro(intro) => Some(&**intro),
                _ => None,
            });
        intros.find(|intro| intro.is_on)
    }

    /// How the picture is mixed at the moment of [`Game::time`], if it is not just what the player sees.
    pub fn blend(&self, share: f64) -> Option<Blend> {
        let intro = self.intro()?;
        let blend = Blend {
            modes: intro.modes,
            share: intro.change.at(self.time(share)) as f32,
            has_second: self.taken_from(intro).is_some(),
        };
        (!blend.is_plain()).then_some(blend)
    }

    fn taken_from(&self, intro: &Intro) -> Option<Id> {
        if intro.camera.is_empty() {
            return None;
        }
        self.find(&intro.camera).first().copied()
    }

    /// From where the second picture of [`Self::blend`] is taken, if there is one.
    pub fn second_view(&self, share: f64) -> Option<Lens> {
        self.blend(share).filter(|blend| blend.has_second)?;
        let intro = self.intro()?;
        let id = self.taken_from(intro)?;
        let object = &self.objects[&id];
        let place = if object.point.is_some() {
            self.seen_at(id)
        } else {
            object.place_at(share)
        };
        Some(Lens {
            id,
            view: view_of(place),
            field: intro.field.at(self.time(share)) as f32,
            // Both pictures have that of the map.
            fog: Fog::default(),
            hides: Some(object.entity),
        })
    }

    /// What lies over the picture and below all numbers and texts then: red, green, blue and how opaque.
    pub fn paint_over(&self, share: f64) -> Option<[f64; 4]> {
        let intro = self.intro()?;
        let cover = intro.cover.at(self.time(share));
        let [r, g, b] = intro.color;
        (cover > 0.0).then_some([r, g, b, cover])
    }
}
