//! What is left of a thing that breaks. `docs/behaviour/map-physics.md`, 2.8 and 2.10; which pieces there
//! are is in `headwater_world::pieces`.
//!
//! What the document leaves open is decided here:
//! - Pieces are kept in a save like everything else, though it wants to leave them out: so nothing vanishes
//!   by loading, and nobody has to take them out of all lists.
//! - Those that the player does not look at go first if there are too many.

use std::f64::consts::TAU;

use glam::{DAffine3, DQuat, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::PLACEHOLDERS;
use headwater_world::pieces::{self, BURST, Chunks, FADES, OF, OFFSET};
use headwater_world::placement::rotation;

use crate::Game;
use crate::damage::harm;
use crate::decisions::{
    FASTEST_AFTER_BLOW, FLIES, FLIES_ALONG, FLIES_ASIDE, FLIES_AWAY, FLIES_IN_BLAST,
    FLIES_UNEVENLY, MOST_DEBRIS, PIECE_COVERS, PIECES_OF_BRUSH, PUSH_OF_HARM,
};
use crate::hands::ahead;
use crate::object::{Id, Keys, Kind};
use crate::signals::steps;
use crate::weapons::BULLET;

/// How long a piece gets paler before it is gone, in seconds.
const PALE: f64 = 1.0;
/// How fast it turns at most, in radians a second.
const TURNS: f64 = 3.0;
/// So often a place inside of a brush is looked for.
const TRIES: usize = 8;

/// A piece that is about to be made.
pub(crate) struct Piece {
    /// Of its text.
    pub number: usize,
    pub place: DAffine3,
    pub along: DVec3,
    pub around: DVec3,
    /// In seconds. `None`: what its text says.
    pub lasts: Option<f64>,
    pub burns: bool,
}

/// The lowest and the highest corner.
pub(crate) fn bounds(points: impl Iterator<Item = DVec3>) -> Option<[DVec3; 2]> {
    points.fold(None, |found, point| {
        let [min, max] = found.unwrap_or([point; 2]);
        Some([min.min(point), max.max(point)])
    })
}

/// The axis along which a box is shortest.
fn thin([min, max]: [DVec3; 2]) -> DVec3 {
    let size = max - min;
    [DVec3::X, DVec3::Y, DVec3::Z]
        .into_iter()
        .min_by(|a, b| size.dot(*a).total_cmp(&size.dot(*b)))
        .unwrap_or(DVec3::Z)
}

impl Game {
    /// What a thing falls into, while it is still there.
    pub(crate) fn pieces_of(&mut self, id: Id) -> Vec<Piece> {
        let entities = self.entities.clone();
        let entity = &entities[self.objects[&id].entity];
        let of = |what: &str| -> Vec<usize> {
            let all = entities.iter().enumerate();
            let all = all.filter(|(_, own)| own.get(OF) == Some(what.as_bytes()));
            all.map(|(number, _)| number).collect()
        };
        let own = pieces::whole(entity).map(|file| of(&file));
        if let Some(own) = own.filter(|own| !own.is_empty()) {
            return self.fall_apart(id, &own);
        }
        let of_kind = self.toughness(id).and_then(|own| own.chunks);
        let of_brush = || Some((Chunks::of_brush(entity)?, None));
        let is_brush = entity.model.is_some();
        let kind = of_kind.map(|(kind, count)| (kind, Some(count)));
        let kind = kind.or_else(|| of_brush().filter(|_| is_brush));
        let Some((kind, count)) = kind else {
            return Vec::new();
        };
        self.splinter(id, entity, &of(kind.name()), (kind, count))
    }

    pub(crate) fn vector(&mut self) -> DVec3 {
        let [a, b, c] = [(); 3].map(|()| self.random() * 2.0 - 1.0);
        DVec3::new(a, b, c)
    }

    /// How fast a point of it moves. What stood still gets what a blow gives to a loose thing.
    fn pace_of(&self, id: Id, point: DVec3) -> DVec3 {
        let object = &self.objects[&id];
        let body = object.body.filter(|body| self.bodies.is_loose(*body));
        if let Some(body) = body {
            return self.bodies.velocity_at(body, point);
        }
        let mass = match &object.kind {
            Kind::Thing(thing) => thing.matter.mass,
            _ => return DVec3::ZERO,
        };
        let push = self.struck.and_then(|blow| {
            let speed = blow.weight() * PUSH_OF_HARM / mass.max(1.0);
            Some((point - blow.from?).normalize_or_zero() * speed.min(FASTEST_AFTER_BLOW))
        });
        push.unwrap_or_default()
    }

    /// The pieces that its model has.
    fn fall_apart(&mut self, id: Id, own: &[usize]) -> Vec<Piece> {
        let object = &self.objects[&id];
        let (place, spin) = (object.place, object.body);
        let spin = spin.map(|body| self.bodies.spin(body)).unwrap_or_default();
        let entities = self.entities.clone();
        let offset = |number: usize| {
            let offset = entities[number].numbers::<3>(OFFSET).unwrap_or_default();
            DVec3::from(offset.map(f64::from))
        };
        let shapes = &self.shapes;
        let points = |number: usize| {
            let shape = shapes.get(&number).into_iter();
            shape.flat_map(|shape| shape.pieces.iter().flatten().copied())
        };
        let whole = bounds(points(object.entity));
        // Some are drawn around their own middle and would lie half in the floor.
        let all = own.iter().flat_map(|number| {
            let offset = offset(*number);
            points(*number).map(move |point| point + offset)
        });
        let shift = whole.zip(bounds(all)).map(|([low, high], [min, max])| {
            // Files round.
            let fits = (max - min).cmple(high - low + 0.1);
            let inside = (low - min).max(DVec3::ZERO) + (high - max).min(DVec3::ZERO);
            DVec3::select(fits, inside, DVec3::ZERO)
        });
        let shift = shift.unwrap_or_default();
        let middle = whole.map(|[min, max]| min.midpoint(max));
        let middle = place.transform_point3(middle.unwrap_or_default());
        let places: Vec<_> = own
            .iter()
            .map(|number| {
                let there = place * DAffine3::from_translation(offset(*number) + shift);
                let own = bounds(points(*number)).map(|[min, max]| min.midpoint(max));
                (
                    *number,
                    there,
                    there.transform_point3(own.unwrap_or_default()),
                )
            })
            .collect();
        let mut made = Vec::new();
        for (number, there, own) in places {
            let burst = self.entities[number].number(BURST).unwrap_or_default();
            made.push(Piece {
                number,
                place: there,
                along: self.pace_of(id, own) + (own - middle).normalize_or_zero() * burst,
                around: spin + self.tumble(),
                lasts: None,
                burns: false,
            });
        }
        made
    }

    /// Pieces that many things share, anywhere inside of it.
    fn splinter(
        &mut self,
        id: Id,
        entity: &Entity,
        own: &[usize],
        (kind, count): (Chunks, Option<u32>),
    ) -> Vec<Piece> {
        let Some(there) = self.whereabouts(id).filter(|_| !own.is_empty()) else {
            return Vec::new();
        };
        let (mover, box_) = (self.objects[&id].mover, there.bounds);
        let [min, max] = box_;
        let size = max - min;
        let [fewest, most] = PIECES_OF_BRUSH;
        let count = match count {
            Some(count) => f64::from(count),
            None => {
                let largest = size.x * size.y * size.z / size.min_element().max(0.1);
                (largest / PIECE_COVERS).round().max(fewest)
            }
        };
        // What 3 means is unknown, and no map of the game has it.
        let count = if entity.whole("performancemode") == 1 {
            0.0
        } else {
            count.min(most)
        };
        let is_brush = entity.model.is_some();
        let mut made = Vec::new();
        for _ in 0..count as usize {
            let number = own[(self.random() * own.len() as f64) as usize];
            let mut at = min.midpoint(max);
            for _ in 0..TRIES {
                let point = min + size * (self.vector() + 1.0) / 2.0;
                let holds = |mover| self.world.meet(mover, BULLET, point, DVec3::ZERO).is_some();
                if mover.is_none_or(holds) {
                    at = point;
                    break;
                }
            }
            let turn = DQuat::from_axis_angle(DVec3::Z, self.random() * TAU);
            let turn = if kind == Chunks::Glass {
                // Flat in the pane, whichever way it has fallen there.
                let (flat, pane) = (self.flat_side(number), thin(box_));
                DQuat::from_axis_angle(pane, self.random() * TAU)
                    * DQuat::from_rotation_arc(flat, pane)
            } else {
                let axis = self.vector().try_normalize().unwrap_or(DVec3::X);
                DQuat::from_axis_angle(axis, self.random() * TAU) * turn
            };
            let mut along = self.pace_of(id, at);
            if is_brush {
                along += self.flies_apart(entity, at);
            }
            made.push(Piece {
                number,
                place: DAffine3::from_rotation_translation(turn, at),
                along,
                around: self.tumble(),
                lasts: None,
                burns: false,
            });
        }
        made
    }

    /// How fast a piece of a brush leaves its place, besides what the brush did itself.
    fn flies_apart(&mut self, entity: &Entity, at: DVec3) -> DVec3 {
        let blow = self.struck;
        let from = blow.and_then(|blow| blow.from);
        let is_blast = blow.is_some_and(|blow| blow.kind & harm::BLAST != 0);
        let [away, along] = FLIES_ASIDE;
        let (way, aside, speed) = match (entity.whole("explosion"), from) {
            (2, _) => {
                let angles = entity.numbers("gibdir").unwrap_or_default();
                let way = (rotation(angles) * glam::Vec3::X).as_dvec3();
                (way, along, FLIES_ALONG)
            }
            (_, Some(from)) if is_blast => {
                let share = self
                    .blast_reach
                    .map_or(0.0, |reach| at.distance(from) / reach);
                let speed = FLIES_IN_BLAST + (FLIES - FLIES_IN_BLAST) * share.min(1.0);
                (at - from, 0.0, speed)
            }
            (1, Some(from)) => (at - from, away, FLIES_AWAY),
            _ => (self.vector(), 0.0, FLIES),
        };
        let around = way.cross(self.vector()).try_normalize();
        let turn = aside * self.random();
        let turn = around.map(|around| DQuat::from_axis_angle(around, turn.to_radians()));
        let uneven = 1.0 + FLIES_UNEVENLY * (2.0 * self.random() - 1.0);
        turn.unwrap_or_default() * way.normalize_or_zero() * speed * uneven
    }

    pub(crate) fn tumble(&mut self) -> DVec3 {
        self.vector() * TURNS / 3.0_f64.sqrt()
    }

    /// The axis along which the thing of a text is thinnest.
    pub(crate) fn flat_side(&self, number: usize) -> DVec3 {
        let shape = self.shapes.get(&number).into_iter();
        let points = shape.flat_map(|own| own.pieces.iter().flatten());
        thin(bounds(points.copied()).unwrap_or_default())
    }

    /// Puts the pieces where the thing was, which is gone by now.
    pub(crate) fn strew(&mut self, pieces: Vec<Piece>) {
        let entities = self.entities.clone();
        for piece in pieces {
            let entity = &entities[piece.number];
            let id = self.create(piece.number, entity, piece.place);
            self.sort_out(&[id]);
            // Somebody who falls has a body for each part.
            let parts = self.limps.get(&id).map(|limp| limp.parts.clone());
            for body in parts
                .unwrap_or_default()
                .into_iter()
                .chain(self.objects[&id].body)
            {
                self.bodies.set_velocity(body, piece.along, piece.around);
            }
            let fades = piece
                .lasts
                .or_else(|| entity.number(FADES))
                .filter(|seconds| *seconds > 0.0);
            let ends = fades.map_or(u64::MAX, |seconds| self.now.saturating_add(steps(seconds)));
            self.debris.insert(id, ends);
            if piece.burns {
                self.burn_piece(id);
            }
        }
        let surplus = self.debris.len().saturating_sub(MOST_DEBRIS);
        if surplus == 0 {
            return;
        }
        let eyes = self.player_moves[0] + DVec3::Z * PLACEHOLDERS.standing_eyes;
        let ahead = ahead(self.look);
        let rank = |(id, ends): (&Id, &u64)| {
            let way = self.objects[id].place.translation - eyes;
            (way.normalize_or_zero().dot(ahead) > 0.5, *ends, *id)
        };
        let mut ranks: Vec<_> = self.debris.iter().map(rank).collect();
        ranks.sort_unstable();
        for (.., id) in &ranks[..surplus] {
            self.remove(*id, false);
        }
    }

    /// Pieces get paler at last, and then they are gone.
    pub(crate) fn clear_debris(&mut self) {
        let pale = steps(PALE);
        let last: Vec<_> = self
            .debris
            .iter()
            .map(|(id, ends)| (*id, ends.saturating_sub(self.now)))
            .filter(|(_, left)| *left < pale)
            .collect();
        for (id, left) in last {
            if left == 0 {
                self.remove(id, false);
            } else if let Some(object) = self.objects.get_mut(&id) {
                object.told.alpha = Some(left as f32 / pale as f32);
            }
        }
    }
}
