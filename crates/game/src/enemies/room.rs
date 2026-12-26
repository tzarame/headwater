//! Nobody who fights shuts the player in: whoever strikes with a stick steps back after it, and whoever
//! shoots does not do that from very near or from a passage. All of it is our own decision. That
//! the player gets past whoever stands in the way all the same is in `passing`.

use super::police::{Does, Officer};
use super::*;
use headwater_world::objects::RUN;

use crate::decisions::{BATON_STEPS_BACK, WALKER};
use crate::ways::above_steps;

impl Game {
    /// Whether the player does not get by somebody who stands there: walls are near on both sides.
    fn shuts_passage(&self, place: DVec3) -> bool {
        let thin = Body {
            width: 4.0,
            ..above_steps().0
        };
        let feet = place + above_steps().1;
        let needs = WALKER.width / 2.0 + PLACEHOLDERS.width + thin.width;
        (0..4).any(|n| {
            let angle = f64::from(n) * std::f64::consts::FRAC_PI_4;
            let side = DVec3::new(angle.cos(), angle.sin(), 0.0) * needs;
            let is_near = |way: DVec3| self.world.sweep(thin, feet, way).is_some();
            is_near(side) && is_near(-side)
        })
    }

    /// The nearest good place around somebody, away from the foe or to a side, with a straight way there.
    pub(super) fn place_aside(
        &mut self,
        who: Id,
        foe: DVec3,
        distances: &[f64],
        is_good: impl Fn(&Self, DVec3) -> bool,
    ) -> Option<DVec3> {
        let own = self.objects[&who].place.translation;
        let away = (own - foe).with_z(0.0).try_normalize();
        let away = away.unwrap_or(DVec3::X);
        let (body, step) = above_steps();
        self.without_people(|game| {
            let turns = [0.0, 45.0, -45.0, 90.0, -90.0_f64];
            let ways = distances.iter().flat_map(|distance| {
                turns.map(|turn| DQuat::from_rotation_z(turn.to_radians()) * away * *distance)
            });
            let mut places = ways.filter_map(|way| {
                let place = game.floor_at(own + way)?;
                let is_level = (place.z - own.z).abs() <= STEP_OF_PEOPLE;
                let is_open = || game.world.sweep(body, own + step, place - own).is_none();
                (is_level && is_open()).then_some(place)
            });
            places.find(|place| !game.is_taken(who, *place) && is_good(game, *place))
        })
    }

    /// After a blow he goes a step back, best to where the player gets by.
    pub(crate) fn step_back_from(&mut self, id: Id, player: &Player) {
        let feet = player.feet();
        let open = |game: &Self, place| !game.shuts_passage(place);
        let place = self
            .place_aside(id, feet, &BATON_STEPS_BACK, open)
            .or_else(|| self.place_aside(id, feet, &BATON_STEPS_BACK, |_, _| true));
        if let Some(place) = place {
            self.send(id, id, place, RUN, 0.0);
        }
    }

    /// Somebody with a gun stands where he would shut the player in: he goes away from there. Returns
    /// whether he does.
    pub(super) fn make_way(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        player: &Player,
    ) -> bool {
        let own = self.objects[&id].place.translation;
        let (feet, eyes) = (player.feet(), player.eyes());
        let far = own.distance(feet);
        let is_foe = enemy.senses.foe.is_some_and(|foe| foe.id == PLAYER);
        if !is_foe || officer.stays || self.now < officer.makes_way || far >= PASSAGE_WITHIN {
            return false;
        }
        let is_far = |place: DVec3| place.distance(feet) >= CLEAR_OF_FOE;
        let height = DVec3::Z * enemy.breed.eyes;
        // Somebody in between does not count: he would come past them.
        let is_in_way = self.world.is_open(own + height, eyes)
            && (!is_far(own) || self.without_people(|game| game.shuts_passage(own)));
        if !is_in_way {
            return false;
        }
        let open = |game: &Self, place| is_far(place) && !game.shuts_passage(place);
        let sees = |game: &Self, place| open(game, place) && game.is_visible(place + height, eyes);
        let mut place = self.place_aside(id, feet, &OUT_OF_THE_WAY, sees);
        if place.is_none() {
            // Then he waits there for a while before he comes again.
            place = self.place_aside(id, feet, &OUT_OF_THE_WAY, open);
            if place.is_none() && !is_far(own) {
                place = self.place_aside(id, feet, &OUT_OF_THE_WAY, |_, place| is_far(place));
            }
            if place.is_some() {
                officer.waits = self.now + steps(WAITS_OUTSIDE);
            }
        }
        match place {
            Some(place) => self.set_out(id, enemy, officer, place, Does::Backs),
            None => officer.makes_way = self.now + steps(MAKES_WAY_EVERY),
        }
        place.is_some()
    }
}
