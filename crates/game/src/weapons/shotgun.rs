//! The shotgun: many pellets at once, a pump after each shot, and rounds that go in one by one.
//! `docs/behaviour/weapons.md`, section 4.7.

use std::collections::BTreeMap;

use glam::DVec3;
use headwater_movement::Player;
use headwater_world::decisions::{
    CLICK_TIME, PELLET_RANGE, PELLET_SPREAD, PELLETS, PUMP_TIME, ROUND_GOES_IN, SHOTGUN_CLOSES,
    SHOTGUN_FIRES, SHOTGUN_OPENS,
};

use super::{BULLET, State, number_of};
use crate::damage::{Blow, harm};
use crate::enemies::Noise;
use crate::hands::ahead;
use crate::object::PLAYER;
use crate::{Event, Game};

pub(super) const CLASS: &str = "weapon_shotgun";

impl Game {
    /// The keys tell about the first barrel and about both: held now, and pressed just now.
    pub(super) fn work_shotgun(
        &mut self,
        number: usize,
        player: &Player,
        look: [f32; 2],
        [held, pressed]: [[bool; 2]; 2],
        wants_reload: bool,
    ) {
        let wanted = |[one, both]: [bool; 2]| if both { 2 } else { u32::from(one) };
        match self.hands.state {
            State::Ready => {}
            // It shoots as soon as the round is in that goes in now.
            State::Opens | State::TakesRound => {
                self.hands.asked = self.hands.asked.max(wanted(pressed));
                return;
            }
            _ => return,
        }
        let class = self.arms.weapons[number].class.clone();
        let rounds = self.rounds(&self.arms.weapons[number]);
        let asked = std::mem::take(&mut self.hands.asked).max(wanted(held));
        if asked == 0 {
            if wants_reload {
                self.reload();
            }
            return;
        }
        if rounds == 0 {
            self.sound(number, "empty");
            let time = self.move_hands("act_vm_dryfire", CLICK_TIME);
            self.enter(State::Clicks, time);
            return;
        }
        // The last round leaves by one barrel, whichever key it was.
        let barrels = asked.min(rounds);
        self.kit.weapons.insert(class, rounds - barrels);
        let (sound, activity) = match barrels {
            1 => ("single_shot", "act_vm_primaryattack"),
            _ => ("double_shot", "act_vm_secondaryattack"),
        };
        self.sound(number, sound);
        self.make_noise(Noise::Shot, player.feet());
        let kind = barrels as usize - 1;
        let time = self.move_hands(activity, SHOTGUN_FIRES[kind]);
        self.enter(State::Strikes, time);
        self.hands.must_pump = true;
        self.shoot_pellets(player.eyes(), look, PELLETS[kind], PELLET_SPREAD[kind]);
    }

    /// Whatever several of them meet gets one blow with the harm of all: it is pushed by their sum, and
    /// whoever falls has not let the last ones through.
    fn shoot_pellets(&mut self, eyes: DVec3, look: [f32; 2], count: usize, spread: f64) {
        let ahead = ahead(look);
        let harm = number_of(self, "sk_plr_dmg_buckshot");
        let mut blows = BTreeMap::new();
        for _ in 0..count {
            let way = self.scatter(ahead, spread).normalize() * PELLET_RANGE;
            let strike = self.trace(BULLET, eyes, way);
            self.shoot_missiles(eyes, strike.map_or(eyes + way, |own| own.place));
            let Some(strike) = strike else {
                continue;
            };
            self.tell(PLAYER, Event::Struck(strike));
            if let Some((id, _)) = strike.thing {
                let (amount, kind) = self.on_part(&strike, harm, harm::BULLET);
                let (sum, kinds, places, met) =
                    blows.entry(id).or_insert((0.0, 0, DVec3::ZERO, 0.0));
                *sum += amount;
                *kinds |= kind;
                *places += strike.place;
                *met += 1.0;
            }
        }
        for (id, (amount, kind, places, met)) in blows {
            let blow = Blow {
                amount,
                kind,
                from: Some(eyes),
                at: Some(places / met),
                by: PLAYER,
            };
            self.hurt(id, blow);
        }
    }

    /// Whether the end of a state of the hands leads to something that only a shotgun does.
    pub(super) fn goes_on_with_shotgun(&mut self, number: usize, ended: State) -> bool {
        match ended {
            State::Strikes | State::Closes if self.hands.must_pump => self.pump(number),
            State::Pumps => self.hands.must_pump = false,
            State::Opens => self.take_round(number),
            State::TakesRound => {
                self.load(1);
                let weapon = &self.arms.weapons[number];
                let kind = weapon.script.ammo[0].as_deref().unwrap_or_default();
                let is_full = weapon.script.clip <= Some(self.rounds(weapon));
                if self.hands.asked == 0 && !is_full && self.kit.ammo(kind) > 0 {
                    self.take_round(number);
                } else if self.hands.asked == 0 {
                    let time = self.move_hands("act_shotgun_reload_finish", SHOTGUN_CLOSES);
                    self.enter(State::Closes, time);
                } else if self.hands.must_pump {
                    self.pump(number);
                }
            }
            _ => return false,
        }
        true
    }

    /// Opens it for new rounds. One that was empty has to be pumped after that.
    pub(super) fn open_shotgun(&mut self, was_empty: bool) {
        self.hands.asked = 0;
        self.hands.must_pump = was_empty;
        let time = self.move_hands("act_shotgun_reload_start", SHOTGUN_OPENS);
        self.enter(State::Opens, time);
    }

    fn take_round(&mut self, number: usize) {
        self.sound(number, "reload");
        let time = self.move_hands("act_vm_reload", ROUND_GOES_IN);
        self.enter(State::TakesRound, time);
    }

    fn pump(&mut self, number: usize) {
        self.sound(number, "special1");
        let time = self.move_hands("act_shotgun_pump", PUMP_TIME);
        self.enter(State::Pumps, time);
    }
}
