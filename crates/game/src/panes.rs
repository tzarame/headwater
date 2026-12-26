//! Panes that break cell by cell: what knocks cells out and what comes of it. The cells themselves are in
//! `headwater_world::panes`. `docs/behaviour/map-physics.md`, 2.11.
//!
//! What the document leaves open is decided here:
//! - What flies out has the speed that the authors give to shards of glass, along the blow.
//! - Whoever walks into a pane is stopped by it, and only who runs breaks it.
//! - The first two numbers of `Shatter` count from below, and from the side with the smaller x and y.

use std::rc::Rc;

use glam::{DAffine3, DQuat, DVec3};
use headwater_world::panes::{CLASS, PIECE_KINDS, Pane};
use headwater_world::pieces::OF;

use crate::damage::{Blow, Breakable, harm};
use crate::decisions::{BREAKS_AROUND, FLIES_APART, MOST_CELLS_FLYING};
use crate::object::{Id, Kind, number};
use crate::wrecks::Piece;
use crate::{Event, Game};

impl Game {
    /// All panes that have holes: the number of the entity, and where it is.
    pub fn panes(&self) -> impl Iterator<Item = (usize, &Pane, DAffine3)> {
        self.objects
            .values()
            .filter_map(|object| match &object.kind {
                Kind::Breakable(own) => Some((object.entity, own.pane.as_ref()?, object.place)),
                _ => None,
            })
    }

    pub(crate) fn is_pane(&self, id: Id) -> bool {
        self.objects.get(&id).is_some_and(|own| own.class == CLASS)
    }

    /// A blow has met a pane that does not stand it. Returns whether it goes through.
    pub(crate) fn strike_pane(&mut self, id: Id, own: &mut Breakable, blow: &Blow) -> bool {
        // A bullet has no other effect than its hole.
        let radius = match blow.kind & harm::BULLET {
            0 => BREAKS_AROUND,
            _ => 0.0,
        };
        let point = blow.at.or(blow.from);
        self.crack(id, own, (point, blow.from), radius, blow.by)
    }

    /// `Shatter`: shares of the width and of the height, and a radius. Without that all of it breaks.
    pub(crate) fn shatter(&mut self, id: Id, own: &mut Breakable, text: &str, by: Id) {
        let numbers: Option<Vec<f64>> = text.split_whitespace().map(number).collect();
        let place = match numbers.as_deref() {
            Some([x, y, radius, ..]) => {
                let pane = self.pane_of(id, own);
                let shares = [x, y].map(|share| share.clamp(0.0, 1.0));
                let at = |pane: &Pane| self.objects[&id].place.transform_point3(pane.at(shares));
                pane.as_ref().map(|pane| (at(pane), radius.max(0.0)))
            }
            _ => None,
        };
        let (point, radius) = place.map_or((None, f64::INFINITY), |(at, own)| (Some(at), own));
        self.crack(id, own, (point, None), radius, by);
    }

    /// As it is now. `None` if it has another form than a pane.
    fn pane_of(&self, id: Id, own: &Breakable) -> Option<Pane> {
        let shape = || self.shapes.get(&self.objects.get(&id)?.entity);
        let new = || Pane::new(shape()?.pieces.first()?);
        own.pane.clone().or_else(new)
    }

    /// Knocks out everything around a point, or around the middle if there is none. `from`: where the blow
    /// comes from.
    pub(crate) fn crack(
        &mut self,
        id: Id,
        own: &mut Breakable,
        (point, from): (Option<DVec3>, Option<DVec3>),
        radius: f64,
        by: Id,
    ) -> bool {
        let Some(mut pane) = self.pane_of(id, own) else {
            self.break_thing(id, by);
            return true;
        };
        let (entity, place) = (self.objects[&id].entity, self.objects[&id].place);
        let middle = place.transform_point3(pane.at([0.5; 2]));
        let point = point.unwrap_or(middle);
        let is_first = pane.is_whole();
        let cells = pane.knock(place.inverse().transform_point3(point), radius);
        if cells.is_empty() {
            return false;
        }
        let cells: Vec<_> = cells
            .iter()
            .map(|cell| place.transform_point3(*cell))
            .collect();
        if is_first {
            self.fire(id, "OnBreak", "", by);
        }
        if is_first || radius > 0.0 {
            let place = cells[0];
            self.tell(id, Event::Broke { entity, place });
        }
        let flying = self.fly_out(&cells, from, &pane, place);
        if pane.is_gone() {
            self.remove(id, false);
        } else {
            self.reshape(id, Rc::new(pane.pieces()));
            // The brush itself is not drawn any more, only what is left of it.
            if let Some(object) = self.objects.get_mut(&id) {
                object.is_visible = false;
            }
            own.pane = Some(pane);
        }
        self.strew(flying);
        true
    }

    /// The pieces that come out of these cells.
    fn fly_out(
        &mut self,
        cells: &[DVec3],
        from: Option<DVec3>,
        pane: &Pane,
        place: DAffine3,
    ) -> Vec<Piece> {
        let entities = self.entities.clone();
        let all = entities.iter().enumerate();
        let own = all.filter(|(_, own)| own.get(OF) == Some(CLASS.as_bytes()));
        let own: Vec<_> = own.map(|(number, _)| number).take(PIECE_KINDS).collect();
        if own.is_empty() {
            return Vec::new();
        }
        let through = place.transform_vector3(pane.through());
        // Not always those at the lower edge.
        let step = cells.len().div_ceil(MOST_CELLS_FLYING);
        let mut made = Vec::new();
        for cell in cells.iter().step_by(step) {
            let number = own[(self.random() * own.len() as f64) as usize];
            let flat = self.flat_side(number);
            let way = from
                .map_or(through, |from| *cell - from)
                .normalize_or_zero();
            made.push(Piece {
                number,
                place: DAffine3::from_rotation_translation(
                    DQuat::from_rotation_arc(flat, through),
                    *cell,
                ),
                along: way * FLIES_APART * (0.7 + 0.6 * self.random()),
                around: self.tumble(),
                lasts: None,
                burns: false,
            });
        }
        made
    }
}
