//! `func_tankmortar`, the great mortar of `d3_c17_10a`. `docs/behaviour/helicopter.md`, section 15.
//!
//! It shoots at whom somebody else tells it, seen or not. Its shell takes a while, and until it lands a red spot shows
//! where.

use glam::DVec3;
use headwater_formats::bsp::Entity;
use headwater_movement::{Body, Player, TICK};
use headwater_world::enemies::MORTAR_SPOT;
use headwater_world::keep;

use crate::damage::harm;
use crate::grenades::Charge;
use crate::object::{Id, Keys, PLAYER};
use crate::signals::steps;
use crate::{Event, Game};

pub const CLASS: &str = "func_tankmortar";
/// Bit of `spawnflags`: it works from the start.
const IS_ON: u32 = 1;
const SHOOTS: &str = "Weapon_Mortar.Single";
const COMES: &str = "Weapon_Mortar.Incomming";
const LANDS: &str = "Weapon_Mortar.Impact";
/// Not where somebody will be: whoever runs on gets away.
const LEADS: f64 = 0.5;
/// In the middle, and nothing so far away. That is farther than somebody runs in the last second.
const HURTS: f64 = 100.0;
const REACH: f64 = 200.0;
/// It goes off so high, as explosions are measured to the middle of somebody: who stands there dies.
const CHEST: f64 = 36.0;
/// What its text says, if there is nothing else.
const FLIES: f64 = 1.5;
const WARNS: f64 = 1.0;
/// Our own: the spot grows to this scale, `spritescale` of the map, and the flash above is there for so long.
const GROWS_TO: f64 = 6.0;
const FLASHES: f64 = 0.1;
const POINT: Body = Body {
    width: 0.0,
    height: 0.0,
};

struct Shell {
    place: DVec3,
    lands: u64,
    spot: Option<Id>,
    /// An `npc_bullseye`: it goes off right there, not on the ground below, and no spot shows it.
    bullseye: Option<Id>,
}
keep!(struct Shell { place, lands, spot, bullseye });

pub struct Mortar {
    is_on: bool,
    /// Shots in a second, and how many seconds earlier or later one can come.
    rate: f64,
    varies: f64,
    /// Before this step it does not shoot.
    next: u64,
    target: Option<Id>,
    /// Where that was a step ago.
    before: Option<DVec3>,
    shells: Vec<Shell>,
    flash: Option<(Id, u64)>,
}
keep!(struct Mortar { is_on, rate, varies, next, target, before, shells, flash });

impl Mortar {
    pub fn new(entity: &Entity) -> Self {
        let number = |key: &str| entity.number(key).unwrap_or_default().max(0.0);
        Self {
            is_on: entity.flags() & IS_ON != 0,
            rate: number("firerate"),
            varies: number("firevariance"),
            next: 0,
            target: None,
            before: None,
            shells: Vec::new(),
            flash: None,
        }
    }
}

impl Game {
    pub(crate) fn tell_mortar(
        &mut self,
        id: Id,
        input: &str,
        parameter: &str,
        activator: Id,
    ) -> bool {
        let named = self.find(parameter.trim()).first().copied();
        let now = self.now;
        let Some(mortar) = self.mortars.get_mut(&id) else {
            return false;
        };
        match input {
            // The map sends `FireAtWill` right after that, and only that one brings a shot at once.
            "activate" if !mortar.is_on => {
                mortar.is_on = true;
                mortar.next = now + steps(1.0 / mortar.rate.max(0.01));
            }
            "activate" => {}
            "deactivate" => mortar.is_on = false,
            "fireatwill" => (mortar.is_on, mortar.next) = (true, now),
            // The next shot comes when it would have come.
            "setfirerate" => {
                let rate = parameter
                    .trim()
                    .parse()
                    .ok()
                    .filter(|rate: &f64| *rate > 0.0);
                mortar.rate = rate.unwrap_or(mortar.rate);
            }
            "settargetentity" => (mortar.target, mortar.before) = (Some(activator), None),
            "settargetentityname" => (mortar.target, mortar.before) = (named, None),
            "cleartargetentity" => mortar.target = None,
            _ => return false,
        }
        true
    }

    /// Where shells come down soon, for whoever runs from them.
    pub(crate) fn shells_near(&self) -> impl Iterator<Item = DVec3> + '_ {
        let shells = self.mortars.values().flat_map(|own| &own.shells);
        shells.filter(|own| own.spot.is_some()).map(|own| own.place)
    }

    /// One step of all of them.
    pub(crate) fn work_mortars(&mut self, player: &Player) {
        for id in self.mortars.keys().copied().collect::<Vec<_>>() {
            let Some(mut mortar) = self.mortars.remove(&id) else {
                continue;
            };
            let Some(object) = self.objects.get(&id) else {
                continue;
            };
            let entity = self.entities[object.entity].clone();
            let place = object.place;
            self.land_shells(id, &mut mortar, &entity, player);
            if let Some((flash, _)) = mortar.flash.take_if(|(_, until)| self.now >= *until) {
                self.remove(flash, false);
            }
            let target = mortar.target.and_then(|target| {
                let own = self.objects.get(&target)?.place.translation;
                Some(if target == PLAYER { player.feet() } else { own })
            });
            let before = std::mem::replace(&mut mortar.before, target);
            let range = ["minrange", "maxrange"].map(|key| entity.number(key).unwrap_or_default());
            let is_near = |target: &DVec3| {
                let far = target.distance(place.translation);
                far >= range[0] && (range[1] <= 0.0 || far <= range[1])
            };
            let is_time = mortar.is_on && mortar.rate > 0.0 && self.now >= mortar.next;
            if let Some(target) = target.filter(is_near).filter(|_| is_time) {
                let velocity =
                    before.map_or(DVec3::ZERO, |own| (target - own) / TICK.as_secs_f64());
                self.shoot_mortar(id, &mut mortar, &entity, target + velocity * LEADS);
            }
            self.mortars.insert(id, mortar);
        }
    }

    fn shoot_mortar(&mut self, id: Id, mortar: &mut Mortar, entity: &Entity, target: DVec3) {
        let bullseye = mortar.target.filter(|target| {
            let object = self.objects.get(target);
            object.is_some_and(|object| object.class == "npc_bullseye")
        });
        let pause = 1.0 / mortar.rate + mortar.varies * (2.0 * self.random() - 1.0);
        mortar.next = self.now + steps(pause.max(0.0)).max(1);
        let place = self.objects[&id].place;
        // It comes from above, and a roof is in its way.
        let start = target.with_z(place.translation.z.max(target.z));
        let way = target - start - DVec3::Z * 2.0 * REACH;
        let hit = self.trace(POINT, start, way).filter(|_| bullseye.is_none());
        let flies = entity.number("firedelay").unwrap_or(FLIES).clamp(0.0, 60.0);
        mortar.shells.push(Shell {
            place: hit.map_or(target, |hit| hit.place),
            lands: self.now + steps(flies),
            spot: None,
            bullseye,
        });
        self.tell(id, Event::Plays(SHOOTS.to_owned()));
        self.fire(id, "OnFire", "", id);
        let barrel =
            ["barrel", "barrely", "barrelz"].map(|key| entity.number(key).unwrap_or_default());
        let muzzle = place * glam::DAffine3::from_translation(barrel.into());
        if mortar.flash.is_none()
            && let Some(flash) = self.make_marked(MORTAR_SPOT, muzzle)
        {
            self.paint(flash, "setscale", &GROWS_TO.to_string());
            mortar.flash = Some((flash, self.now + steps(FLASHES)));
        }
    }

    fn land_shells(&mut self, id: Id, mortar: &mut Mortar, entity: &Entity, player: &Player) {
        let warns = steps(entity.number("warningtime").unwrap_or(WARNS).max(0.0));
        for shell in &mut mortar.shells {
            let left = shell.lands.saturating_sub(self.now);
            if left > warns {
                continue;
            }
            if let Some(bullseye) = shell.bullseye {
                if left == warns {
                    self.tell(bullseye, Event::Plays(COMES.to_owned()));
                }
                continue;
            }
            if shell.spot.is_none() {
                let above = glam::DAffine3::from_translation(shell.place + DVec3::Z);
                shell.spot = self.make_marked(MORTAR_SPOT, above);
                self.tell(shell.spot.unwrap_or(id), Event::Plays(COMES.to_owned()));
            }
            if let Some(spot) = shell.spot {
                let share = 1.0 - left as f64 / warns.max(1) as f64;
                self.paint(spot, "setscale", &(GROWS_TO * share).to_string());
            }
        }
        let landed: Vec<_> = mortar
            .shells
            .extract_if(.., |own| self.now >= own.lands)
            .collect();
        for shell in landed {
            if let Some(spot) = shell.spot {
                self.remove(spot, false);
            }
            let charge = Charge {
                amount: HURTS,
                radius: REACH,
                by: id,
                without: 0,
                kind: harm::BLAST,
            };
            let height = if shell.bullseye.is_some() { 0.0 } else { CHEST };
            self.explode(shell.place + DVec3::Z * height, charge, LANDS, player);
        }
    }
}

pub fn sounds(class: &str) -> &'static [&'static str] {
    if class == CLASS {
        &[SHOOTS, COMES, LANDS]
    } else {
        &[]
    }
}
