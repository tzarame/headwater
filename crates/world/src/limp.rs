//! Bodies that fall: the parts of a model and how they hang together, and what is seen of somebody who
//! has fallen. `docs/behaviour/map-physics.md`, 3.8, and `docs/formats/animation.md`, section 8.

use glam::{Affine3A, DAffine3, DQuat, DVec3, Mat3};
use headwater_formats::model::{Bone, HitBox, Phy};

use crate::matter::{Matter, Tables};
use crate::pose::places;

/// So many bits has [`Part::meets`]. The files of the game have 23 parts at most.
const MOST_PARTS: usize = 64;

/// What a model falls apart into, but for its joints.
#[derive(Debug, PartialEq)]
pub struct Ragdoll {
    pub parts: Vec<Part>,
    pub ties: Vec<Tie>,
    /// It is made of flesh. Others are cars, carts and mattresses.
    pub is_somebody: bool,
}

#[derive(Debug, PartialEq)]
pub struct Part {
    /// Number of the bone in whose space it is.
    pub bone: usize,
    pub pieces: Vec<Vec<DVec3>>,
    pub matter: Matter,
    /// Which part of the body it is, as in [`HitBox::group`].
    pub group: u32,
    /// A bit for each other part that stops it.
    pub meets: u64,
}

/// A joint. Its place is where the bone of the child begins.
#[derive(Debug, PartialEq)]
pub struct Tie {
    /// Numbers of two parts.
    pub parent: usize,
    pub child: usize,
    /// How the child is turned in the space of the parent when nothing bends.
    pub rest: DQuat,
    /// How far it can turn from there around each of its axes, in radians.
    pub limits: [[f64; 2]; 3],
}

/// Somebody who has fallen, at the moment of a picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Limp<'a> {
    /// Where the parts are in the map.
    pub parts: Vec<DAffine3>,
    /// For each bone the part that it goes with, and where it is there.
    pub bones: &'a [(usize, DAffine3)],
}

impl Tie {
    /// How far the child is turned from there now, around each of its axes, while the parts are at
    /// `places`.
    pub fn bend(&self, places: &[DAffine3]) -> DVec3 {
        let turn = |part: usize| places[part].to_scale_rotation_translation().1;
        let now = turn(self.parent).inverse() * turn(self.child);
        let turn = self.rest.inverse() * now;
        // Two quaternions stand for each turn. This one is the shorter way.
        let turn = if turn.w < 0.0 { -turn } else { turn };
        turn.to_scaled_axis()
    }
}

impl Limp<'_> {
    pub(crate) fn places(&self) -> Vec<Affine3A> {
        let bones = self.bones.iter();
        let places = bones.map(|(part, own)| (self.parts[*part] * *own).as_affine3a());
        places.collect()
    }

    /// The middle of all parts and how far the farthest one is from there.
    pub(crate) fn ball(&self) -> (DVec3, f64) {
        let places = || self.parts.iter().map(|part| part.translation);
        let middle = places().sum::<DVec3>() / self.parts.len().max(1) as f64;
        let far = places().map(|place| place.distance(middle));
        (middle, far.fold(0.0, f64::max))
    }
}

impl Ragdoll {
    /// `None` if there is nothing that could fall in parts. `rest` holds the bones as the file has them.
    pub(crate) fn new(
        phy: &Phy,
        bones: &[Bone],
        boxes: &[HitBox],
        tables: &Tables,
    ) -> Option<Self> {
        let rest = places(bones, bones.iter().map(|bone| bone.rest).collect(), &[]);
        let mut parts = Vec::new();
        // For each solid the number of its part.
        let mut numbers = Vec::new();
        for solid in &phy.solids {
            let bone = bones.iter().position(|bone| bone.name == solid.name);
            let bone = bone.filter(|_| !solid.bodies.is_empty());
            numbers.push(bone.map(|_| parts.len()));
            let Some(bone) = bone else {
                continue;
            };
            let corners = |body: &Vec<[f32; 3]>| {
                let corners = body.iter();
                corners.map(|c| DVec3::from(c.map(f64::from))).collect()
            };
            let substance = solid.substance.clone().unwrap_or_default();
            let own = boxes.iter().find(|own| own.bone == bone);
            parts.push(Part {
                bone,
                pieces: solid.bodies.iter().map(corners).collect(),
                matter: tables.of(&substance),
                group: own.map_or(0, |own| own.group),
                meets: 0,
            });
        }
        if !(2..=MOST_PARTS).contains(&parts.len()) {
            return None;
        }
        let number = |solid: usize| numbers.get(solid).copied().flatten();
        let turn = |part: usize| turn_of(&rest[parts[part].bone]);
        let ties = phy.ties.iter().filter_map(|tie| {
            let (parent, child) = (number(tie.parent)?, number(tie.child)?);
            Some(Tie {
                parent,
                child,
                rest: turn(parent).inverse() * turn(child),
                limits: tie.limits.map(|limits| limits.map(f64::to_radians)),
            })
        });
        let ties: Vec<_> = ties.collect();
        let is_joined = |one: usize, other: usize| {
            let is_it = |tie: &Tie| [[one, other], [other, one]].contains(&[tie.parent, tie.child]);
            ties.iter().any(is_it)
        };
        let all = (0..parts.len()).flat_map(|one| (0..one).map(move |other| [one, other]));
        let pairs: Vec<_> = match &phy.pairs {
            Some(pairs) => {
                let pairs = pairs.iter();
                let pairs = pairs.filter_map(|[a, b]| Some([number(*a)?, number(*b)?]));
                pairs.collect()
            }
            None => all.collect(),
        };
        for [one, other] in pairs {
            if one != other && !is_joined(one, other) {
                parts[one].meets |= 1 << other;
                parts[other].meets |= 1 << one;
            }
        }
        let mut substances = phy
            .solids
            .iter()
            .filter_map(|solid| solid.substance.as_ref());
        Some(Self {
            parts,
            ties,
            is_somebody: substances.any(|own| own.surface.contains("flesh")),
        })
    }

    /// For each bone the part that carries it, its own or that of the nearest bone above it, and where it
    /// is there while the bones are at `places`.
    pub fn carried(
        &self,
        parents: &[Option<usize>],
        places: &[DAffine3],
    ) -> Vec<(usize, DAffine3)> {
        let mut carriers: Vec<usize> = Vec::with_capacity(places.len());
        for (bone, parent) in parents.iter().enumerate() {
            let own = self.parts.iter().position(|part| part.bone == bone);
            // Parents always come first. What is above the first part goes with it.
            carriers.push(own.unwrap_or_else(|| parent.map_or(0, |parent| carriers[parent])));
        }
        let bones = carriers.into_iter().zip(places);
        let bones = bones.map(|(part, place)| {
            let carrier = places[self.parts[part].bone];
            (part, carrier.inverse() * *place)
        });
        bones.collect()
    }
}

fn turn_of(place: &Affine3A) -> DQuat {
    let turn = Mat3::from(place.matrix3);
    glam::Quat::from_mat3(&turn).as_dquat().normalize()
}
