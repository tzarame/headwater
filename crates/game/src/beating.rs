//! Cops with a baton who run to the player and strike. `docs/behaviour/acting.md`, 7.5, and
//! `docs/behaviour/enemies.md`, 2.2 and 3.
//!
//! Whom they fight is decided in `enemies`. A post alone makes nobody an enemy: the guards of the
//! station carry batons too and are no danger. A blow turns the look of the player aside, and it stays
//! there.

use glam::DVec3;
use headwater_formats::bsp::Entity;
use headwater_movement::Player;
use headwater_world::keep;
use headwater_world::objects::{BATON, RUN, SWING};

use crate::damage::{Blow, harm};
use crate::decisions::{
    BATON_BLOW, BATON_COMES_AGAIN, BATON_JERK, BATON_MOMENT, BATON_REACH, BATON_REST,
    FORGETS_AFTER, LOOKS_EVERY, STRIKES_WITHIN, STUNS_AFTER, WALKER,
};
use crate::enemies::{PERSONAL_SPACE, PUTS_AWAY_AFTER};
use crate::object::{Id, Keys, PLAYER};
use crate::signals::{Connection, steps};
use crate::{Event, Game, Jump};

const STUNS: &str = "OnStunnedPlayer";
const SWINGS: &str = "Weapon_StunStick.Swing";
const HITS: &str = "Weapon_StunStick.Melee_Hit";
const TURNS_ON: &str = "Weapon_StunStick.Activate";
const TURNS_OFF: &str = "Weapon_StunStick.Deactivate";
/// All that a baton sounds like.
pub const SOUNDS: [&str; 4] = [SWINGS, HITS, TURNS_ON, TURNS_OFF];

/// Somebody with a baton.
#[derive(Default)]
pub struct Baton {
    /// The errand to the player, who stood there.
    hunt: Option<(u64, DVec3)>,
    /// The steps in which it began and in which the player was seen last.
    since: Option<[u64; 2]>,
    /// The step in which the blow began, and whether it has hit.
    swing: Option<(u64, bool)>,
    rests_until: u64,
    /// The last step in which the player was near or an enemy, if he has taken it out.
    is_out: Option<u64>,
}
keep!(struct Baton { hunt, since, swing, rests_until, is_out });

impl Baton {
    /// Whether it leaves no time for anything else.
    pub fn is_busy(&self) -> bool {
        self.since.is_some() || self.swing.is_some()
    }
}

pub fn has_baton(class: &str, entity: &Entity) -> bool {
    class == "npc_metropolice" && entity.name("additionalequipment") == BATON
}

/// Whether somebody that far away is near enough, and neither above nor below.
fn reaches(way: DVec3, within: f64) -> bool {
    way.truncate().length() < within && way.z.abs() < WALKER.height
}

impl Game {
    /// One step of everybody with a baton.
    pub(crate) fn beat(&mut self, player: &mut Player, look: [f32; 2]) {
        for id in self.people.clone() {
            let person = self.persons.get_mut(&id);
            let Some(mut baton) = person.and_then(|person| person.baton.take()) else {
                continue;
            };
            self.hunt(id, &mut baton, player, look);
            if let Some(person) = self.persons.get_mut(&id) {
                person.baton = Some(baton);
            }
        }
    }

    /// After the last warning.
    pub(crate) fn take_out_baton(&mut self, id: Id) {
        let person = self.persons.get_mut(&id);
        if let Some(mut baton) = person.and_then(|person| person.baton.take()) {
            self.wield(id, &mut baton, true);
            if let Some(person) = self.persons.get_mut(&id) {
                person.baton = Some(baton);
            }
        }
    }

    /// shortcut: that is only heard. Let him move too, with `activatebaton` and `deactivatebaton`, if anybody
    /// misses it.
    fn wield(&mut self, id: Id, baton: &mut Baton, is_on: bool) {
        let was_on = baton.is_out.is_some();
        baton.is_out = is_on.then_some(self.now);
        if was_on != is_on {
            let (sound, topic) = if is_on {
                (TURNS_ON, "activate_baton")
            } else {
                (TURNS_OFF, "deactivate_baton")
            };
            self.tell(id, Event::Plays(sound.to_owned()));
            self.speak(id, topic);
        }
    }

    /// Whether somebody with a baton is after the player now.
    pub(crate) fn is_beating(&self, id: Id) -> bool {
        let person = self.persons.get(&id);
        let baton = person.and_then(|person| person.baton.as_ref());
        baton.is_some_and(Baton::is_busy)
    }

    /// Somebody has never seen the player, and so does not go anywhere because of that.
    pub(crate) fn end_hunt(&mut self, id: Id) {
        if self.own_goal(id).is_some() {
            self.halt(id);
        }
        let baton = self.persons.get_mut(&id).and_then(|own| own.baton.as_mut());
        if let Some(baton) = baton.filter(|baton| baton.is_busy()) {
            *baton = Baton::default();
            self.act_like(id, "");
        }
    }

    fn hunt(&mut self, id: Id, baton: &mut Baton, player: &mut Player, look: [f32; 2]) {
        if let Some(swing) = baton.swing {
            self.swing_baton(id, baton, swing, player, look);
            return;
        }
        let is_free = !self.is_led(id) && !self.is_dead();
        let is_time = self.now.is_multiple_of(steps(LOOKS_EVERY));
        let fights = is_free && is_time && self.fights_player(id);
        if fights && self.is_visible(self.face_of(id), player.eyes()) {
            let since = baton.since.map_or(self.now, |[since, _]| since);
            baton.since = Some([since, self.now]);
            self.wield(id, baton, true);
        }
        let is_lost = |[_, seen]: [u64; 2]| self.now > seen + steps(FORGETS_AFTER);
        if !is_free || baton.since.is_some_and(is_lost) || is_time && !fights {
            baton.since = None;
            if baton.hunt.take().is_some() && is_free {
                self.halt(id);
            }
        }
        let Some([since, _]) = baton.since else {
            let own = self.objects[&id].place.translation;
            let is_near = own.distance(player.feet()) < PERSONAL_SPACE;
            match baton.is_out {
                Some(_) if is_near => baton.is_out = Some(self.now),
                Some(near) if self.now >= near + steps(PUTS_AWAY_AFTER) => {
                    self.wield(id, baton, false);
                }
                _ => {}
            }
            return;
        };
        if self.now + steps(BATON_COMES_AGAIN) < baton.rests_until {
            self.look_aside(id, player.feet());
            return;
        }
        let way = player.feet() - self.objects[&id].place.translation;
        // Nobody may hold up the map by running away.
        let stuns = |connection: &Connection| connection.output.eq_ignore_ascii_case(STUNS);
        let is_late = self.now > since + steps(STUNS_AFTER)
            && self.objects[&id].connections.iter().any(stuns);
        if reaches(way, STRIKES_WITHIN) || is_late {
            baton.hunt = None;
            self.halt(id);
            let yaw = way.y.atan2(way.x).to_degrees();
            if !self.turn_farther(id, yaw, player) && self.now >= baton.rests_until {
                baton.swing = Some((self.now, is_late));
                self.act_like(id, SWING);
                self.tell(id, Event::Plays(SWINGS.to_owned()));
                if is_late {
                    baton.since = None;
                    self.stun(id, player, look);
                }
            }
            return;
        }
        let is_near = |goal: DVec3| goal.distance(player.feet()) < STRIKES_WITHIN / 2.0;
        let is_going = baton.hunt.is_some_and(|(errand, goal)| {
            self.is_under_way(id, errand) && (is_near(goal) || !is_time)
        });
        // Only one of all looks for a way at once.
        if !is_going && self.searched != self.now && (is_time || baton.hunt.is_none()) {
            self.searched = self.now;
            let errand = self.send(id, id, player.feet(), RUN, STRIKES_WITHIN / 2.0);
            baton.hunt = Some((errand, player.feet()));
        }
    }

    fn swing_baton(
        &mut self,
        id: Id,
        baton: &mut Baton,
        (since, has_hit): (u64, bool),
        player: &mut Player,
        look: [f32; 2],
    ) {
        let pace = self.pace(id, SWING);
        let hit = pace.and_then(|pace| Some(pace.hits.first()? * pace.seconds));
        let end = pace.map_or(BATON_MOMENT, |pace| pace.seconds);
        let passed = |seconds: f64| self.now >= since + steps(seconds);
        if !has_hit && passed(hit.unwrap_or(BATON_MOMENT)) {
            baton.swing = Some((since, true));
            let way = player.feet() - self.objects[&id].place.translation;
            // A door can close while he swings.
            let is_clear = self.is_clear(self.face_of(id), player.eyes());
            if reaches(way, BATON_REACH) && is_clear {
                baton.since = None;
                self.stun(id, player, look);
            }
        } else if passed(end) {
            baton.swing = None;
            baton.rests_until = self.now + steps(BATON_REST);
            self.act_like(id, "");
            self.step_back_from(id, player);
        }
    }

    /// The baton hits the player.
    fn stun(&mut self, id: Id, player: &Player, [pitch, yaw]: [f32; 2]) {
        self.tell(id, Event::Plays(HITS.to_owned()));
        self.fire(id, STUNS, "", PLAYER);
        let blow = Blow {
            amount: BATON_BLOW,
            kind: harm::CLUB,
            from: Some(self.face_of(id)),
            at: None,
            by: id,
        };
        self.hurt(PLAYER, blow);
        if !player.is_flying() {
            let [up, aside] = BATON_JERK;
            let aside = if self.random() < 0.5 { aside } else { -aside };
            let look = Some([(pitch - up).max(-89.0), yaw + aside]);
            self.jump = Some(Jump { look });
        }
    }
}
