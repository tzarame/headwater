//! Harm: whom, how much, of what kind and from where. Everything that harms somebody or something goes
//! through [`Game::hurt`]. `docs/behaviour/weapons.md`, section 6.

use glam::DVec3;
use headwater_world::decisions::{FULL_HEALTH, SUIT_SHARE};
use headwater_world::keep;
use headwater_world::panes::Pane;
use headwater_world::pieces;
use headwater_world::toughness::Toughness;

use crate::decisions::{CANNON_PUSHES, CURES, CURES_AFTER};
use crate::fire::BURNS_PLAYER;
use crate::object::{Id, Keys, Kind, PLAYER, number};
use crate::signals::steps;
use crate::tanks::THROWS_OFF;
use crate::{Event, Game};

/// `damagetype`: bits that maps use too (6.3).
pub mod harm {
    pub const CRUSH: u32 = 1;
    pub const BULLET: u32 = 2;
    pub const CLAWS: u32 = 4;
    pub const FIRE: u32 = 8;
    pub const FALL: u32 = 32;
    pub const BLAST: u32 = 64;
    pub const CLUB: u32 = 128;
    pub const SHOCK: u32 = 256;
    pub const DROWNING: u32 = 16_384;
    pub const POISON: u32 = 131_072;
    pub const RADIATION: u32 = 262_144;
    /// A push with the gravity gun.
    pub const PULSE: u32 = 8_388_608;

    /// Two branches once gave the same bit to different kinds, twice, and nothing told of it.
    macro_rules! own {
        ($($(#[$about:meta])* $name:ident = $bit:literal;)*) => {
            $($(#[$about])* pub const $name: u32 = 1 << $bit;)*
            const _: () = assert!(
                0 $(+ (1_u64 << $bit))* == 0 $(| (1_u64 << $bit))*,
                "two kinds of harm share a bit"
            );
        };
    }

    // No kinds of the maps.
    own! {
        /// Together with [`BLAST`]: only that hurts a gunship.
        ROCKET = 26;
        /// Whoever gets into that is meant to die.
        DEADLY = 27;
        /// The gun of the airboat, and guns like that.
        BOAT_GUN = 28;
        /// Whoever dies of it is gone, and leaves nothing but the weapon.
        DISSOLVE = 29;
        /// A blade that turns fast.
        BLADE = 30;
        /// A bullet that has met the head of an enemy.
        HEAD = 31;
    }
}

/// Kinds of harm that the suit takes a part of (6.4).
const SUIT_STOPS: u32 = harm::BULLET | harm::CLAWS | harm::CLUB | harm::BLAST;

/// The state of the map in which nothing harms the player.
const INVULNERABLE: &str = "gordon_invulnerable";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blow {
    pub amount: f64,
    /// See [`harm`].
    pub kind: u32,
    /// `None` if it comes from nowhere.
    pub from: Option<DVec3>,
    /// Where it meets something. `None` if that is all of it.
    pub at: Option<DVec3>,
    pub by: Id,
}

impl Blow {
    /// How hard it pushes: like an ordinary one that harms so much.
    pub fn weight(&self) -> f64 {
        let is_heavy = self.kind & harm::BOAT_GUN != 0;
        self.amount * if is_heavy { CANNON_PUSHES } else { 1.0 }
    }
}

/// Something that blows and signals break. Loose things are `things::Thing`.
#[derive(Debug, Default)]
pub struct Breakable {
    /// Blows do nothing to it.
    pub only_signals: bool,
    /// What is left of its health. `None`: nothing has happened to it yet.
    pub health: Option<f64>,
    /// Somebody has stepped on it, and soon it breaks.
    pub gives_way: bool,
    /// Which cells of it are left, once it has a hole.
    pub pane: Option<Pane>,
}
keep!(struct Breakable { only_signals, health, gives_way, pane });

/// A filter for the ways to be hurt.
pub(crate) const OF_KIND: &str = "filter_damage_type";

impl Game {
    /// Harms somebody or something. Returns whether that was the end of it.
    pub fn hurt(&mut self, id: Id, blow: Blow) -> bool {
        // Damaged maps ask for any number.
        if !(blow.amount > 0.0 && blow.amount.is_finite()) {
            return false;
        }
        if id == PLAYER {
            return self.hurt_player(blow);
        }
        if !self.lets_harm(id, &blow) {
            return false;
        }
        let own = self.objects.get(&id).map(|own| &self.entities[own.entity]);
        let least = own.and_then(|own| own.number("minhealthdmg"));
        if least.is_some_and(|least| blow.amount < least) {
            return false;
        }
        if self.apcs.contains_key(&id) {
            return self.hurt_apc(id, blow);
        }
        if self.turrets.contains_key(&id) {
            self.hurt_turret(id, blow);
            return false;
        }
        if self.rollers.contains_key(&id) {
            self.hurt_roller(id, blow);
            return false;
        }
        if self.hoppers.contains_key(&id) {
            self.hurt_hopper(id, blow);
            return false;
        }
        // That of a dropship.
        let is_blast = blow.kind & harm::BLAST != 0;
        if self.is_container(id) && (!is_blast || self.is_kept_whole(id)) {
            return false;
        }
        if blow.kind & harm::FIRE != 0 && self.catches_fire(id) {
            self.ignite(id, blow.by, None);
        }
        if matches!(self.objects.get(&id), Some(object) if matches!(object.kind, Kind::Enemy(_))) {
            return self.with_kind(id, |game, kind| match kind {
                Kind::Enemy(enemy) => game.wound(id, enemy, blow),
                _ => false,
            });
        }
        if self.people.contains(&id) {
            // shortcut: people who are no enemies feel it but never die: scenes may need them. Give
            // them health when it is known who is in a scene.
            self.fire(id, "OnDamaged", "", blow.by);
            if blow.by == PLAYER {
                self.fire(id, "OnDamagedByPlayer", "", blow.by);
            }
            return false;
        }
        let before = self.struck.replace(blow);
        let is_over = self.with_kind(id, |game, kind| match kind {
            Kind::Breakable(thing) if thing.pane.is_some() => game.strike_pane(id, thing, &blow),
            Kind::Breakable(thing) if !thing.only_signals => {
                let left = game.left_after(id, thing.health, &blow);
                if game.is_pane(id) && left.is_some_and(|left| left <= 0.0) {
                    return game.strike_pane(id, thing, &blow);
                }
                left.is_some_and(|left| game.set_health(id, thing, left, blow.by))
            }
            Kind::Thing(thing) => {
                game.shove(id, thing, &blow);
                let tough = game.toughness(id).filter(|_| !thing.only_signals_break);
                let fuel = tough.map(|tough| tough.fuel).unwrap_or_default();
                if fuel.resists_blasts && blow.kind & harm::BLAST != 0 {
                    if fuel.burns {
                        game.ignite(id, blow.by, None);
                    }
                    return false;
                }
                let left = tough.and_then(|_| game.left_after(id, thing.health, &blow));
                let is_half = |left: &f64| tough.is_some_and(|tough| *left <= tough.health / 2.0);
                if fuel.ignites_at_half && left.filter(is_half).is_some_and(|left| left > 0.0) {
                    game.ignite(id, blow.by, None);
                }
                left.is_some_and(|left| game.set_health_of_thing(id, thing, left, blow.by))
            }
            _ => false,
        });
        self.struck = before;
        if !is_over && blow.kind & (harm::CLUB | harm::BULLET | harm::CRUSH | harm::BLAST) != 0 {
            let entity = self.objects.get(&id).map(|own| &self.entities[own.entity]);
            if let Some([sound, _]) = entity.and_then(pieces::brush_sounds) {
                self.tell(id, Event::Plays(sound.to_owned()));
            }
        }
        is_over
    }

    /// Whether the filter of a thing lets blows of somebody through (6.9). Without one, or if the map has
    /// taken it away, all of them count.
    pub(crate) fn lets_harm(&self, id: Id, blow: &Blow) -> bool {
        let Some(filter) = self.damage_filters.get(&id) else {
            return true;
        };
        // `filter_damage_type`: how it is hurt counts, and not by whom.
        let kinds = self.find(filter).into_iter().find_map(|own| {
            let own = &self.objects[&own];
            let is_of_kind = own.class == OF_KIND;
            is_of_kind.then(|| self.entities[own.entity].whole("damagetype"))
        });
        match kinds {
            Some(kinds) => i64::from(blow.kind) & kinds != 0,
            None => self.passes(filter, blow.by),
        }
    }

    /// The health that a blow leaves. `health` is what was left before, if it was harmed already.
    /// `None` for what no blow breaks.
    fn left_after(&self, id: Id, health: Option<f64>, blow: &Blow) -> Option<f64> {
        let tough = self.toughness(id)?;
        let factor = match blow.kind {
            kind if kind & harm::CLUB != 0 => tough.club,
            kind if kind & harm::BULLET != 0 => tough.bullet,
            kind if kind & harm::BLAST != 0 => tough.blast,
            _ => 1.0,
        };
        Some(health.unwrap_or(tough.health) - blow.amount * factor)
    }

    /// `None` for what no blow breaks.
    pub(crate) fn toughness(&self, id: Id) -> Option<Toughness> {
        let object = self.objects.get(&id)?;
        let entity = object.entity;
        let of_map = || {
            let health = self.entities[entity].number("health")?;
            // The key means nothing for an ordinary prop.
            let counts = health > 0.0 && object.class != "prop_physics";
            counts.then_some(Toughness {
                health,
                ..Toughness::default()
            })
        };
        let known = self.arms.toughness.get(&entity).copied();
        known.or_else(of_map)
    }

    fn set_health(&mut self, id: Id, thing: &mut Breakable, health: f64, by: Id) -> bool {
        thing.health = Some(health);
        self.fire(id, "OnHealthChanged", &health.max(0.0).to_string(), by);
        if health <= 0.0 {
            self.break_thing(id, by);
        }
        health <= 0.0
    }

    pub(crate) fn tell_breakable(
        &mut self,
        id: Id,
        thing: &mut Breakable,
        input: &str,
        parameter: &str,
        activator: Id,
    ) -> bool {
        match input {
            "break" | "shatter" if self.is_pane(id) => {
                // Only the second one says where.
                let place = if input == "break" { "" } else { parameter };
                self.shatter(id, thing, place, activator);
            }
            "break" => self.break_thing(id, activator),
            "sethealth" => {
                if let Some(health) = number(parameter) {
                    self.set_health(id, thing, health, activator);
                }
            }
            _ => return false,
        }
        true
    }

    /// A black headcrab bites (`docs/behaviour/enemies.md`, 12.4): one point of health is left. What it takes
    /// from the player comes back.
    pub(crate) fn poison(&mut self, id: Id, by: Id, from: DVec3) {
        let left = if id == PLAYER {
            if self.is_player_safe() {
                return;
            }
            self.kit.cures_in = steps(CURES_AFTER + 1.0 / CURES);
            self.kit.health
        } else {
            self.with_kind(id, |game, kind| match kind {
                Kind::Enemy(enemy) => game.health_of(enemy),
                _ => 0.0,
            })
        };
        let blow = Blow {
            amount: (left - 1.0).max(0.0),
            kind: harm::POISON,
            from: Some(from),
            at: None,
            by,
        };
        if id != PLAYER {
            self.hurt(id, blow);
            return;
        }
        // The charge of the suit neither helps nor suffers.
        self.kit.health -= blow.amount;
        self.kit.poisoned += blow.amount;
        self.tell(PLAYER, Event::Hurt(blow));
    }

    /// What poison has taken from the player comes back after a while, in whole points: the screen would
    /// round up what is left over.
    pub(crate) fn cure(&mut self) {
        self.kit.cures_in = self.kit.cures_in.saturating_sub(1);
        if self.kit.poisoned <= 0.0 || self.kit.cures_in > 0 {
            return;
        }
        self.kit.cures_in = steps(1.0 / CURES);
        let back = self.kit.poisoned.min(1.0);
        self.kit.poisoned -= back;
        self.kit.health = (self.kit.health + back).min(FULL_HEALTH);
        if self.kit.health >= FULL_HEALTH {
            self.kit.poisoned = 0.0;
        }
    }

    /// Whether no blow reaches the player.
    pub(crate) fn is_player_safe(&self) -> bool {
        self.died.is_some() || self.globals.get(INVULNERABLE) == Some(&true)
    }

    fn hurt_player(&mut self, mut blow: Blow) -> bool {
        if self.is_player_safe() {
            return false;
        }
        blow.amount *= self
            .difficulty
            .share_for_player(blow.kind, &self.arms.skill);
        let taken = if blow.kind & SUIT_STOPS != 0 && self.kit.has_suit {
            (blow.amount * SUIT_SHARE).min(self.kit.armor)
        } else {
            0.0
        };
        self.kit.armor -= taken;
        self.kit.health = (self.kit.health - (blow.amount - taken)).max(0.0);
        self.tell(PLAYER, Event::Hurt(blow));
        if blow.amount > THROWS_OFF {
            self.leave_tank();
        }
        if blow.kind & harm::FIRE != 0 {
            self.tell(PLAYER, Event::Plays(BURNS_PLAYER.to_owned()));
        }
        if self.kit.health <= 0.0 {
            self.die();
        }
        self.died.is_some()
    }
}
