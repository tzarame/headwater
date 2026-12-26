//! What citizens with a gun do for the player between fights: they heal, and hand out ammunition.
//! `docs/behaviour/enemies.md`, 15.1, 15.2 and 15.4.
//!
//! What it leaves open is decided here: a player who walks away meanwhile gets nothing, and he tries it again.

use headwater_movement::Player;
use headwater_world::enemies::ARMED_CITIZEN;
use headwater_world::keep;

use super::Enemy;
use super::allies::{AR2_SHOT, RIFLE_SHOT, ROCKET_SHOT, RUNS, SMG_SHOT};
use super::numbers::LOOKS_EVERY;
use super::police::Officer;
use crate::Game;
use crate::kit::most_ammo;
use crate::object::{Id, Keys};
use crate::signals::steps;

/// Bits of `spawnflags`.
pub const IS_MEDIC: u32 = 131_072;
pub const HAS_AMMO: u32 = 524_288;

/// He comes to a player who has less health than this and is so near, if no foe is this near.
const HEALS_BELOW: f64 = 75.0;
const COMES_FROM: f64 = 200.0;
const FOES_AWAY: f64 = 300.0;
/// From so near he gives something.
const REACHES: f64 = 48.0;
const HEALS: f64 = 25.0;
/// Not more often than this, and the rockets that the way depends on more often.
const EVERY: f64 = 20.0;
const ROCKETS: &str = "rpg_round";
const ROCKETS_EVERY: f64 = 8.0;

const GIVES: &str = "heal";
const HANDS_OVER: &str = "ae_citizen_heal";
/// If no movement tells it.
const LASTS: f64 = 1.67;
const HANDS_OVER_AT: f64 = 1.03;

const OF_HEALTH: [&str; 5] = [
    "npc_citizen.health01",
    "npc_citizen.health02",
    "npc_citizen.health03",
    "npc_citizen.health04",
    "npc_citizen.health05",
];
const OF_AMMO: [&str; 5] = [
    "npc_citizen.ammo01",
    "npc_citizen.ammo02",
    "npc_citizen.ammo03",
    "npc_citizen.ammo04",
    "npc_citizen.ammo05",
];
/// Of a citizen with a gun.
pub const SOUNDS: [&str; 14] = [
    SMG_SHOT,
    ROCKET_SHOT,
    AR2_SHOT,
    RIFLE_SHOT,
    OF_HEALTH[0],
    OF_HEALTH[1],
    OF_HEALTH[2],
    OF_HEALTH[3],
    OF_HEALTH[4],
    OF_AMMO[0],
    OF_AMMO[1],
    OF_AMMO[2],
    OF_AMMO[3],
    OF_AMMO[4],
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gift {
    Health,
    Ammo,
}
keep!(
    enum Gift {
        Health,
        Ammo,
    }
);

/// What he does for the player, and since which step he stands there and gives it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Help {
    gift: Gift,
    since: Option<u64>,
}
keep!(struct Help { gift, since });

impl Game {
    /// The kind of rounds that he has, and how many he gives at once.
    fn rounds_of(&self, id: Id) -> (String, u32) {
        let text = &self.entities[self.objects[&id].entity];
        let count = text.number("ammoamount").unwrap_or(1.0).max(1.0);
        (text.name("ammosupply"), count as u32)
    }

    fn wanted_gift(&self, id: Id, enemy: &Enemy, officer: &Officer) -> Option<Gift> {
        let can = |bit: u32, gift: Gift| {
            enemy.flags & bit != 0 && self.now >= officer.helped[gift as usize]
        };
        if can(IS_MEDIC, Gift::Health) && self.kit.health < HEALS_BELOW {
            return Some(Gift::Health);
        }
        let (kind, _) = self.rounds_of(id);
        let own = self.kit.ammo(&kind);
        let is_short = if kind == ROCKETS {
            own == 0
        } else {
            own < most_ammo(&self.arms, &kind)
        };
        (can(HAS_AMMO, Gift::Ammo) && is_short).then_some(Gift::Ammo)
    }

    /// Goes to the player and gives what is wanted. Returns whether he is busy with that.
    pub(super) fn help_player(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        player: &mut Player,
    ) -> bool {
        if enemy.breed.class != ARMED_CITIZEN || officer.halts.is_some() {
            return false;
        }
        let own = self.objects[&id].place.translation;
        let far = own.distance(player.feet());
        let Some(help) = officer.helps else {
            let is_look = (self.now + u64::from(id)).is_multiple_of(steps(LOOKS_EVERY));
            let is_near = is_look && far < COMES_FROM && !self.is_dead();
            let gift = is_near
                .then(|| self.wanted_gift(id, enemy, officer))
                .flatten();
            let gift = gift.filter(|_| {
                let is_far = |place| own.distance(place) >= FOES_AWAY;
                self.foes_of(id, enemy)
                    .all(|foe| is_far(self.objects[&foe].place.translation))
                    && self.is_visible(self.eyes_of(id, enemy), player.eyes())
            });
            officer.helps = gift.map(|gift| Help { gift, since: None });
            return gift.is_some();
        };
        let Some(since) = help.since else {
            let is_wanted = self.wanted_gift(id, enemy, officer) == Some(help.gift);
            if !is_wanted || far >= COMES_FROM || self.is_dead() {
                officer.helps = None;
                self.halt(id);
                return false;
            }
            if far > REACHES {
                self.go(id, enemy, player.feet(), RUNS, player);
                return true;
            }
            self.halt(id);
            self.show_anew(enemy, GIVES);
            let words = match help.gift {
                Gift::Health => &OF_HEALTH,
                Gift::Ammo => &OF_AMMO,
            };
            self.utter_one(id, words);
            officer.helps = Some(Help {
                since: Some(self.now),
                ..help
            });
            return true;
        };
        self.face(id, player.feet(), player);
        if self.happens(id, enemy, &[HANDS_OVER], HANDS_OVER_AT) && far < 2.0 * REACHES {
            self.hand_over(id, officer, help.gift);
        }
        if self.now >= since + self.length_of(id, GIVES, LASTS) {
            officer.helps = None;
            self.keep_showing(enemy, "");
        }
        true
    }

    fn hand_over(&mut self, id: Id, officer: &mut Officer, gift: Gift) {
        let mut every = EVERY;
        match gift {
            Gift::Health => _ = self.kit.heal(HEALS),
            Gift::Ammo => {
                let (kind, count) = self.rounds_of(id);
                self.kit.add_ammo(&self.arms, &kind, count);
                if kind == ROCKETS {
                    every = ROCKETS_EVERY;
                }
            }
        }
        officer.helped[gift as usize] = self.now + steps(every);
    }
}
