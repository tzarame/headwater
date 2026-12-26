//! Eyes that nobody sees: `npc_enemyfinder`. They tell the map, a gun or their squad whom they have found.
//! `docs/behaviour/enemies.md`, 2.4, and `docs/behaviour/helicopter.md`, 15.

use glam::DVec3;
use headwater_formats::bsp::Entity;
use headwater_movement::Player;
use headwater_world::keep;

use super::numbers::{LOOKS_EVERY, SIGHT};
use super::senses::Feeling;
use super::{Enemy, Mind, breed};
use crate::Game;
use crate::object::{Id, Keys, Kind, PLAYER};
use crate::signals::steps;

pub const FINDER: &str = "npc_enemyfinder";
/// Bit of `spawnflags`: walls are in the way.
const HAS_WALLS: u32 = 65536;

/// Our own: as seldom as those look around who are far away.
const TELLS_EVERY: f64 = 1.0;

/// What one of them can see.
pub struct Gaze {
    /// The least and the most distance.
    reach: [f64; 2],
    /// The cosine of half of its angle.
    angle: f64,
    is_blocked: bool,
    /// Who was hidden for the first of these times can be seen for the second one without being found, if he has not
    /// gone farther than the third number.
    pass: Option<[f64; 3]>,
    /// Where the player was seen last, and when, and since when the player is in sight again.
    seen: Option<(DVec3, u64)>,
    again: Option<u64>,
    /// Who lives of its squad.
    mates: Vec<Id>,
}
keep!(struct Gaze { reach, angle, is_blocked, pass, seen, again, mates });

impl Gaze {
    fn new(entity: &Entity) -> Self {
        let number = |key: &str| entity.number(key).filter(|own| *own > 0.0);
        let pass = [
            "freepass_timetotrigger",
            "freepass_duration",
            "freepass_movetolerance",
        ];
        let pass = pass.map(number);
        Self {
            reach: [
                number("minsearchdist").unwrap_or_default(),
                number("maxsearchdist").unwrap_or(SIGHT),
            ],
            angle: entity.number("fieldofview").unwrap_or(-1.0),
            is_blocked: entity.flags() & HAS_WALLS != 0,
            pass: match pass {
                [Some(hidden), Some(lasts), Some(far)] => Some([hidden, lasts, far]),
                _ => None,
            },
            seen: None,
            again: None,
            mates: Vec::new(),
        }
    }

    /// Whether something that far away in this direction can be seen, and whether walls matter.
    pub(super) fn catches(&self, way: DVec3, ahead: DVec3) -> Option<bool> {
        let [least, most] = self.reach;
        let is_near = (least..=most).contains(&way.length());
        (is_near && way.normalize_or_zero().dot(ahead) >= self.angle).then_some(self.is_blocked)
    }

    pub(super) fn most(&self) -> f64 {
        self.reach[1]
    }
}

pub struct Finder {
    enemy: Enemy,
    is_on: bool,
}
keep!(struct Finder { enemy, is_on });

impl Finder {
    pub fn new(entity: &Entity, place: glam::DAffine3) -> Option<Self> {
        let mut enemy = Enemy::new(breed(FINDER)?, entity, place);
        enemy.mind = Mind::Finder(Gaze::new(entity));
        Some(Self {
            enemy,
            is_on: entity.is_on("starton"),
        })
    }
}

impl Game {
    pub(crate) fn tell_finder(&mut self, id: Id, input: &str, parameter: &str) -> bool {
        let Some(finder) = self.finders.get_mut(&id) else {
            return false;
        };
        match input {
            "turnon" => finder.is_on = true,
            "turnoff" => {
                finder.is_on = false;
                finder.enemy.senses.foe = None;
            }
            "setrelationship" => self.relate(id, parameter),
            _ => return false,
        }
        true
    }

    /// One step of all of them.
    pub(crate) fn work_finders(&mut self, player: &Player) {
        for id in self.finders.keys().copied().collect::<Vec<_>>() {
            let Some(mut finder) = self.finders.remove(&id) else {
                continue;
            };
            if !self.objects.contains_key(&id) {
                continue;
            }
            if finder.is_on && self.has_company(&mut finder.enemy) {
                self.sense(id, &mut finder.enemy, player);
                // Whoever joins the squad later hears of him as well.
                let foe = finder.enemy.senses.foe.filter(|foe| foe.is_seen);
                if let Some(foe) = foe
                    && self.now.is_multiple_of(steps(TELLS_EVERY))
                {
                    self.tell_squad(&finder.enemy.squad, foe.id, foe.place);
                }
            }
            self.finders.insert(id, finder);
        }
    }

    /// Counts its squad before it looks around. With a squad of which nobody lives it does not look: it has nobody to
    /// tell, and begins anew when somebody comes.
    fn has_company(&self, eyes: &mut Enemy) -> bool {
        let Mind::Finder(gaze) = &mut eyes.mind else {
            return false;
        };
        if eyes.squad.is_empty() {
            return true;
        }
        if self.now >= eyes.senses.next {
            gaze.mates = self.mates_of(&eyes.squad);
            if gaze.mates.is_empty() {
                eyes.senses.begin_anew();
                eyes.senses.next = self.now + steps(LOOKS_EVERY);
            }
        }
        !gaze.mates.is_empty()
    }

    /// Whoever lives of a squad. Other hidden eyes do not count.
    fn mates_of(&self, squad: &str) -> Vec<Id> {
        let all = self.objects.iter().filter(|(id, object)| {
            let Kind::Enemy(enemy) = &object.kind else {
                return false;
            };
            // Nobody sees the driver of an APC.
            let lives = self.people.contains(id) || matches!(enemy.mind, Mind::Driver(_));
            enemy.squad == squad && lives
        });
        all.map(|(id, _)| *id).collect()
    }

    /// Whom hidden eyes look for (2.4): whom the map tells them, or else whom somebody of their squad hates, and
    /// without a squad only the player.
    pub(super) fn eyes_hate(&self, id: Id, enemy: &Enemy, gaze: &Gaze, whom: Id) -> bool {
        if let Some(feeling) = self.feels_as_told(id, whom) {
            return feeling == Feeling::Hates;
        }
        if enemy.squad.is_empty() {
            return whom == PLAYER;
        }
        let hates = |mate: &Id| match self.objects.get(mate).map(|object| &object.kind) {
            Some(Kind::Enemy(other)) => self.hates(*mate, other, whom),
            _ => false,
        };
        !gaze.mates.contains(&whom) && gaze.mates.iter().any(hates)
    }

    /// Whether the player, who is in sight, still passes: whoever was hidden long enough comes out for a moment
    /// before he is found.
    pub(super) fn has_free_pass(&self, gaze: &mut Gaze, is_seen: bool, feet: DVec3) -> bool {
        let Some([hidden, lasts, far]) = gaze.pass else {
            return false;
        };
        if !is_seen {
            gaze.again = None;
            return false;
        }
        let was_hidden = |seen: u64| self.now >= seen + steps(hidden);
        if gaze.again.is_none() && gaze.seen.is_some_and(|(_, seen)| was_hidden(seen)) {
            gaze.again = Some(self.now);
        }
        let is_new = gaze
            .again
            .is_some_and(|since| self.now < since + steps(lasts));
        let is_near = gaze
            .seen
            .is_some_and(|(place, _)| place.distance(feet) <= far);
        if is_new && is_near {
            return true;
        }
        gaze.again = None;
        gaze.seen = Some((feet, self.now));
        false
    }
}
