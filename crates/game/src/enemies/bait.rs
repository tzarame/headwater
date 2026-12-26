//! Bait: antlions come to where it falls, and after the player when he squeezes it.
//! `docs/behaviour/enemies.md`, 13.5, and `docs/behaviour/weapons.md`, 4.8.
//!
//! shortcut: antlions of the player do not come along into the next map: there the map makes its own.

use glam::DVec3;
use headwater_movement::Player;

use super::antlion::Obeys;
use super::sand::Sand;
use super::{Enemy, Mind};
use crate::Game;
use crate::object::{Id, Kind, PLAYER};

/// Bits of a `point_bugbait`: no antlion comes there, nothing happens when bait falls there, and nothing when
/// it is squeezed there.
const FOILS: u32 = 1;
const NOT_THROWN: u32 = 2;
const NOT_SQUEEZED: u32 = 4;

/// So near a soldier can do nothing for so long.
const STUNS_WITHIN: f64 = 40.0;
const STUNNED: &str = "bugbait_hit";
const STUNNED_FOR: f64 = 4.33;

impl Game {
    /// Bait has fallen.
    pub(crate) fn land_bait(&mut self, place: DVec3, player: &Player) {
        let is_foiled = self.bait_points(place, NOT_THROWN);
        for id in self.people.clone() {
            let near = self.box_around(id, player);
            let far = place.distance(place.clamp(near[0], near[1]));
            let own = self.objects[&id].place.translation;
            self.with_kind(id, |game, kind| {
                let Kind::Enemy(enemy) = kind else {
                    return;
                };
                if enemy.breed.class == "npc_combine_s" && far < STUNS_WITHIN {
                    game.bait_hits(id, enemy);
                }
                if !is_foiled
                    && let Mind::Antlion(lion) = &mut enemy.mind
                    // The same sense with which it feels others, through walls.
                    && place.distance(own) < lion.reach()
                {
                    lion.smells_bait(place);
                }
            });
        }
    }

    /// The player squeezes it: all of them come, however far away they are.
    pub(crate) fn squeeze_bait(&mut self, player: &Player) {
        if self.bait_points(player.feet(), NOT_SQUEEZED) || !self.are_antlions_friends() {
            return;
        }
        for id in self.people.clone() {
            self.with_kind(id, |_, kind| {
                if let Kind::Enemy(enemy) = kind
                    && let Mind::Antlion(lion) = &mut enemy.mind
                {
                    lion.is_called_back();
                }
            });
        }
    }

    /// Tells the points of the map that bait is there. Returns whether one of them keeps antlions away.
    /// `without` is the bit of those that do not want to know of it.
    fn bait_points(&mut self, place: DVec3, without: u32) -> bool {
        let points = self.objects.iter().filter_map(|(id, object)| {
            let Kind::Sand(Sand::Lure {
                is_on: true,
                radius,
                flags,
            }) = object.kind
            else {
                return None;
            };
            let is_there = object.place.translation.distance(place) < radius;
            (is_there && flags & without == 0).then_some((*id, flags))
        });
        let points: Vec<_> = points.collect();
        for (id, _) in &points {
            self.fire(*id, "OnBaited", "", PLAYER);
        }
        points.iter().any(|(_, flags)| flags & FOILS != 0)
    }

    fn bait_hits(&mut self, id: Id, enemy: &mut Enemy) {
        self.halt(id);
        self.act_like(id, STUNNED);
        enemy.stunned = self.now + self.length_of(id, STUNNED, STUNNED_FOR);
        if let Mind::Police(officer) = &mut enemy.mind {
            officer.stop();
        }
        enemy.seeks = self.now;
        // He goes on with what he did afterwards.
        enemy.is_new = true;
    }

    /// Where an antlion of the player walks when there is nobody to fight: behind him, each at another place.
    pub(super) fn place_beside_player(&self, id: Id, player: &Player) -> DVec3 {
        /// In degrees from his look, and how far away.
        const PLACES: [f64; 4] = [150.0, 210.0, 110.0, 250.0];
        const BESIDE: f64 = 175.0;
        let others = self.people.iter().filter(|other| {
            matches!(&self.objects[other].kind, Kind::Enemy(own)
                if matches!(&own.mind, Mind::Antlion(lion) if lion.obeys == Obeys::Follows))
        });
        let rank = others.take_while(|other| **other < id).count();
        let yaw = f64::from(self.look[1]) + PLACES[rank % PLACES.len()];
        let (sin, cos) = yaw.to_radians().sin_cos();
        let there = player.feet() + DVec3::new(cos, sin, 0.0) * BESIDE;
        let up = DVec3::Z * 30.0;
        // Not behind a wall, and not down from a ledge.
        let floor = self.floor_at(there);
        let floor = floor.filter(|floor| self.is_clear(player.feet() + up, *floor + up));
        floor.unwrap_or(player.feet())
    }
}
