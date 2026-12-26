//! Faces: who says what, blinks and grimaces, and where the vertices of the face are then.
//! Rules: `docs/behaviour/acting.md`, 6.3 and 6.4, and `docs/formats/animation.md`, 4.10.

use std::collections::HashMap;

use glam::Vec3;
use headwater_formats::model::{Face, Shift};
use headwater_formats::sound::{Phoneme, Visemes};

use crate::acting::Stance;
use crate::chance::share;
use crate::props::{MovingVertex, Props};

/// From farther away nobody sees how a face moves, in units (6.4).
pub const SEEN_FROM: f32 = 500.0;

/// Sounds of speech blend into each other within this time, in seconds (6.3).
const EDGE: f64 = 0.05;

/// How much of the sound `aa` a mouth shows if nothing tells more (6.3), and how often in a second.
/// shortcut: like a clock. By the loudness, once somebody looks at one of the 154 sounds without a text.
const MOST_OPEN: f64 = 0.5;
const SYLLABLES: f64 = 4.0;

/// The light inside of a mouth that is shut (`docs/formats/materials.md`, 10.8).
pub(crate) const DARK: f32 = 0.1;

/// How long it takes to shut and open the eyes, and how often somebody does it, in seconds (6.4).
const BLINK: f64 = 0.2;
const BLINKS: [f64; 2] = [3.0, 6.0];

/// What the mouth does while somebody says a sound with this name: a man, and a woman.
pub type Words = [HashMap<String, Vec<Phoneme>>; 2];

/// The face of a model.
pub(crate) struct Features {
    face: Face,
    shifts: Vec<Shift>,
    /// Numbers of the controls by name. A name without a side has two.
    controls: HashMap<String, Vec<usize>>,
    /// Number in the model of the first of the vertices around the face.
    first: usize,
    /// These vertices while the face shows nothing, for each skin.
    calm: HashMap<usize, Grimace>,
}

/// The vertices around a face.
#[derive(Clone, Debug, PartialEq)]
pub struct Grimace {
    /// Place in [`Props::moving_vertices`](crate::props::Props::moving_vertices) of those that they
    /// replace.
    pub first: usize,
    pub vertices: Vec<MovingVertex>,
}

impl Features {
    /// The face of a model with this number. `None` if no part of it can move.
    pub fn new(face: Face, shifts: Vec<Shift>, number: usize, props: &Props) -> Option<Self> {
        let looks = props.faces.range((number, 0)..=(number, usize::MAX));
        let calm = looks.clone().map(|((_, skin), (_, place))| {
            let vertices = props.moving_vertices[place.clone()].to_vec();
            let first = place.start;
            (*skin, Grimace { first, vertices })
        });
        let calm = calm.collect();
        let (_, (first, _)) = looks.last()?;
        let mut controls: HashMap<_, Vec<_>> = HashMap::new();
        for (number, control) in face.controls.iter().enumerate() {
            let name = String::from_utf8_lossy(&control.name).into_owned();
            let mut sides = ["right_", "left_"].iter();
            if let Some(both) = sides.find_map(|side| name.strip_prefix(side)) {
                controls.entry(both.to_owned()).or_default().push(number);
            }
            controls.entry(name).or_default().push(number);
        }
        Some(Self {
            face,
            shifts,
            controls,
            first: *first,
            calm,
        })
    }

    /// What the face shows at a moment. `words` are those that belong to [`Stance::words`], `None` if
    /// no recording tells them, and `blink` how far the eyes are shut by themselves, from 0 to 1.
    /// Returns `None` for a face that is calm, and how much light falls into the mouth.
    pub fn show(
        &self,
        skin: usize,
        stance: &Stance,
        words: Option<&[Phoneme]>,
        visemes: &Visemes,
        blink: f64,
    ) -> (Option<Grimace>, f32) {
        let mut values = vec![0.0; self.face.controls.len()];
        let mut add = |name: &str, value: f64| {
            for number in self.controls.get(name).into_iter().flatten() {
                values[*number] += value as f32;
            }
        };
        add("blink", blink);
        for (name, value) in &stance.face {
            add(name, *value);
        }
        if let Some(said) = &stance.words {
            let open = visemes.open.and_then(|code| visemes.faces.get(&code));
            let open = open.filter(|_| words.is_none() && said.seconds < said.length);
            for (name, value) in open.into_iter().flatten() {
                add(name, f64::from(*value) * chatter(said.seconds));
            }
            for (phoneme, share) in spoken(words.unwrap_or_default(), said.seconds) {
                for (name, value) in visemes.faces.get(&phoneme.code).into_iter().flatten() {
                    add(name, f64::from(*value * phoneme.strength) * share);
                }
            }
        }
        for (value, control) in values.iter_mut().zip(&self.face.controls) {
            *value = value.clamp(control.limits[0], control.limits[1]);
        }
        let shares = self.face.shares(&values);
        let mouth = self.face.mouth.map_or(DARK, |shape| shares[shape]);
        (self.grimace(skin, &shares), mouth.clamp(DARK, 1.0))
    }

    fn grimace(&self, skin: usize, shares: &[f32]) -> Option<Grimace> {
        let mut changed: Option<Grimace> = None;
        for shift in &self.shifts {
            let [right, left] = shift.sides(shares);
            if right == 0.0 && left == 0.0 {
                continue;
            }
            if changed.is_none() {
                changed = Some(self.calm.get(&skin)?.clone());
            }
            let vertices = &mut changed.as_mut()?.vertices;
            for own in &shift.vertices {
                let share = right + (left - right) * own.left;
                let vertex = &mut vertices[own.vertex as usize - self.first];
                for axis in 0..3 {
                    vertex.position[axis] += own.place[axis] * share;
                    vertex.normal[axis] += own.normal[axis] * share;
                }
            }
        }
        let mut changed = changed?;
        for vertex in &mut changed.vertices {
            vertex.normal = Vec3::from(vertex.normal).normalize_or(Vec3::Z).into();
        }
        Some(changed)
    }
}

/// The sounds that are heard so many seconds after the start, and how much each of them counts.
fn spoken(words: &[Phoneme], seconds: f64) -> impl Iterator<Item = (&Phoneme, f64)> {
    words.iter().filter_map(move |phoneme| {
        // At its ends there is one half of it, so that neighbours are one whole together.
        let part = |inside: f64| (inside / EDGE + 0.5).clamp(0.0, 1.0);
        let [start, end] = [phoneme.start, phoneme.end].map(f64::from);
        let share = part(seconds - start) * part(end - seconds);
        (share > 0.0).then_some((phoneme, share))
    })
}

/// How far a mouth is open of which only is known that it speaks: with the sound off, or with a
/// recording that tells nothing.
fn chatter(seconds: f64) -> f64 {
    MOST_OPEN / 2.0 * (1.0 - (seconds * SYLLABLES * std::f64::consts::TAU).cos())
}

/// How far the eyes are shut so many seconds after they began to blink, from 0 to 1.
pub fn blink(seconds: f64) -> f64 {
    let half = BLINK / 2.0;
    (1.0 - (seconds - half).abs() / half).max(0.0)
}

/// The same for somebody who blinks now and then without being told, at a time after the start of
/// the map. Everybody does it at other times.
pub(crate) fn blinks_by_itself(id: u32, now: f64) -> f64 {
    // Once in every circle, somewhere in its first part, so two of them are as far apart as wanted.
    let [least, most] = BLINKS;
    let circle = least.midpoint(most);
    let own = f64::from(id) * 0.618_034;
    let time = now + own.fract() * circle;
    let number = (time / circle).floor();
    let start = f64::from(share(number, id.into())) * (most - least) / 2.0;
    blink(time - number * circle - start)
}

#[cfg(test)]
mod tests {
    use super::blinks_by_itself;

    #[test]
    fn everybody_blinks_at_other_times() {
        let starts = |id: u32| {
            let shut = (0..6000).map(|n| blinks_by_itself(id, f64::from(n) * 0.01) > 0.0);
            let shut: Vec<_> = shut.collect();
            let pairs = shut.windows(2).enumerate();
            let starts = pairs.filter(|(_, pair)| !pair[0] && pair[1]);
            starts.map(|(n, _)| n).collect::<Vec<_>>()
        };
        let all: Vec<_> = (1..=8).map(starts).collect();
        for (n, one) in all.iter().enumerate() {
            assert!((10..=20).contains(&one.len()), "{one:?}");
            for other in &all[..n] {
                // Two may do it together now and then.
                let same = one.iter().filter(|start| other.contains(start)).count();
                assert!(same <= 2, "{one:?} {other:?}");
            }
        }
    }
}
