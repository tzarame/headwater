//! Things that the map leaves for the player: what one picks up, crates, chargers, and what turns
//! into the thing that is needed most. `docs/behaviour/weapons.md`, section 3.

use glam::{DAffine3, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::Player;
use headwater_world::arms::USABLE;
use headwater_world::decisions::{
    CHARGE_RATE, FULL_ARMOR, FULL_HEALTH, KIT_FROM, PICKUP_REACH, RESUPPLY_LOOKS_EVERY,
    RESUPPLY_REACH, RESUPPLY_SHARES, RESUPPLY_WAITS,
};
use headwater_world::items::{self, CLOSE, EMPTY, FULL, OPEN, RESUPPLY};
use headwater_world::keep;

use crate::kit::{most_ammo, number};
use crate::object::{Id, Keys, Kind, PLAYER};
use crate::signals::steps;
use crate::{Event, Game};

/// Bits of `spawnflags`.
const SMALL_CHARGE: u32 = 16_384;
const CITADEL: u32 = 8192;
const TAKES_SHARES_OF_MASTER: u32 = 1;
const IS_MASTER: u32 = 2;
const GIVES_SOMETHING: u32 = 4;
const GIVES_HEALTH: u32 = 8;

/// A box of ammunition: kind and rounds. The numbers are those of the ordinary difficulty (2.2).
const BOXES: [(&str, &str, u32); 16] = [
    ("item_ammo_pistol", "pistol", 20),
    ("item_ammo_pistol_large", "pistol", 100),
    ("item_box_srounds", "pistol", 20),
    ("item_ammo_smg1", "smg1", 45),
    ("item_ammo_smg1_large", "smg1", 225),
    ("item_box_mrounds", "smg1", 45),
    ("item_ammo_smg1_grenade", "smg1_grenade", 1),
    ("item_ar2_grenade", "smg1_grenade", 1),
    ("item_ammo_357", "357", 6),
    ("item_ammo_357_large", "357", 12),
    ("item_box_buckshot", "buckshot", 20),
    ("item_ammo_ar2", "ar2", 20),
    ("item_ammo_ar2_large", "ar2", 60),
    ("item_ammo_ar2_altfire", "ar2altfire", 1),
    ("item_ammo_crossbow", "xbowbolt", 6),
    ("item_rpg_round", "rpg_round", 1),
];

/// Kinds of ammunition by the key `AmmoType` (3.3).
const TYPES: [&str; 10] = [
    "pistol",
    "smg1",
    "ar2",
    "rpg_round",
    "buckshot",
    "grenade",
    "357",
    "xbowbolt",
    "ar2altfire",
    "smg1_grenade",
];

const TAKES_AMMO: &str = "BaseCombatCharacter.AmmoPickup";
/// The event of an ammunition crate at which it hands out rounds.
const HANDS_OUT: f64 = 1.0;
/// How long its lid takes, if nothing tells it.
const LID: f64 = 1.13;

/// On a wall, for health or for the suit.
pub struct Charger {
    is_for_suit: bool,
    stock: f64,
    /// `None` until somebody uses it.
    left: Option<f64>,
    /// The suit gets no more than this.
    most: f64,
    /// The step from which on it gives the next unit.
    next: u64,
    /// The step in which it was used last.
    used: u64,
    is_humming: bool,
}
keep!(struct Charger { is_for_suit, stock, left, most, next, used, is_humming });

/// `item_ammo_crate`.
pub struct Chest {
    kind: &'static str,
    /// The step in which it began to open.
    opened: Option<u64>,
}
keep!(struct Chest { kind, opened });

/// `item_dynamic_resupply`.
pub struct Resupply {
    flags: u32,
    shares: Shares,
    /// `BecomeMaster` came to no other one after this.
    is_called: bool,
    /// The step in which it looks again. `None`: it has not found out yet what the player lacks.
    looks: Option<u64>,
}
keep!(struct Resupply { flags, shares, is_called, looks });

/// How much of all the player has or ought to have: health, charge, and then in the order of [`SUPPLIED`].
type Shares = [f64; 2 + SUPPLIED.len()];

/// Ammunition that [`Resupply`] can turn into: its kind, the weapon for it, the key with the share, and what appears.
const SUPPLIED: [(&str, &str, &str, &str); 9] = [
    (
        "pistol",
        "weapon_pistol",
        "DesiredAmmoPistol",
        "item_ammo_pistol",
    ),
    ("smg1", "weapon_smg1", "DesiredAmmoSMG1", "item_ammo_smg1"),
    (
        "smg1_grenade",
        "weapon_smg1",
        "DesiredAmmoSMG1_Grenade",
        "item_ammo_smg1_grenade",
    ),
    ("357", "weapon_357", "DesiredAmmo357", "item_ammo_357"),
    ("grenade", THROWN, "DesiredAmmoGrenade", THROWN),
    ("ar2", "weapon_ar2", "DesiredAmmoAR2", "item_ammo_ar2"),
    (
        "buckshot",
        "weapon_shotgun",
        "DesiredAmmoBuckshot",
        "item_box_buckshot",
    ),
    (
        "rpg_round",
        "weapon_rpg",
        "DesiredAmmoRPG_Round",
        "item_rpg_round",
    ),
    (
        "xbowbolt",
        "weapon_crossbow",
        "DesiredAmmoCrossbow",
        "item_ammo_crossbow",
    ),
];
/// It is its own weapon.
const THROWN: &str = "weapon_frag";
/// Who has to give something and finds nothing missing gives rounds for one of these: pistol, SMG1 and .357.
const ALWAYS_OF_USE: [usize; 3] = [2, 3, 5];

impl Charger {
    pub fn new(class: &str, flags: u32) -> Self {
        Self {
            is_for_suit: class == "item_suitcharger",
            stock: match flags {
                flags if flags & CITADEL != 0 => -1.0,
                flags if flags & SMALL_CHARGE != 0 => 25.0,
                _ => 0.0,
            },
            left: None,
            most: 0.0,
            next: 0,
            used: 0,
            is_humming: false,
        }
    }

    fn sound(&self, what: &str) -> String {
        match self.is_for_suit {
            true => format!("SuitRecharge.{what}"),
            false => format!("WallHealth.{what}"),
        }
    }

    fn hum(&self) -> String {
        self.sound(match self.is_for_suit {
            true => "ChargingLoop",
            false => "LoopingContinueCharge",
        })
    }
}

impl Chest {
    pub fn new(entity: &Entity) -> Self {
        let kind = TYPES.get(entity.whole("AmmoType") as usize);
        Self {
            kind: kind.copied().unwrap_or_default(),
            opened: None,
        }
    }
}

impl Resupply {
    pub fn new(entity: &Entity) -> Self {
        let ammo = SUPPLIED.map(|(_, _, key, _)| key);
        let keys = ["DesiredHealth", "DesiredArmor"].into_iter().chain(ammo);
        let mut shares = [0.0; 2 + SUPPLIED.len()];
        for (share, key) in shares.iter_mut().zip(keys) {
            *share = entity.number(key).unwrap_or_default();
        }
        Self {
            flags: entity.flags(),
            shares,
            is_called: false,
            looks: None,
        }
    }

    /// Whether it only tells others what the player ought to have.
    fn is_master(&self) -> bool {
        self.is_called || self.flags & IS_MASTER != 0
    }
}

/// `None` for classes that have nothing for the player.
pub fn kind_of(class: &str, entity: &Entity) -> Option<Kind> {
    Some(match class {
        "item_healthcharger" | "item_suitcharger" => {
            Kind::Charger(Charger::new(class, entity.flags()))
        }
        "item_ammo_crate" => Kind::Chest(Chest::new(entity)),
        RESUPPLY => Kind::Resupply(Resupply::new(entity)),
        _ => return None,
    })
}

/// Whether things of a class (in lower case) do what the map asks of them.
pub fn is_known(class: &str) -> bool {
    let others = [
        "item_healthkit",
        "item_healthvial",
        "item_battery",
        "item_suit",
        "item_item_crate",
        "item_healthcharger",
        "item_suitcharger",
        "item_ammo_crate",
        RESUPPLY,
    ];
    others.contains(&class) || USABLE.contains(&class) || BOXES.iter().any(|b| b.0 == class)
}

/// Names of the sounds of a class.
pub fn sounds(class: &str) -> &'static [&'static str] {
    match class {
        "item_healthkit" => &["HealthKit.Touch"],
        "item_healthvial" => &["HealthVial.Touch"],
        "item_battery" => &["ItemBattery.Touch"],
        "item_healthcharger" => &[
            "WallHealth.Start",
            "WallHealth.LoopingContinueCharge",
            "WallHealth.Deny",
        ],
        "item_ammo_crate" => &[TAKES_AMMO],
        "item_suitcharger" => &[
            "SuitRecharge.Start",
            "SuitRecharge.ChargingLoop",
            "SuitRecharge.Deny",
        ],
        _ if BOXES.iter().any(|(own, ..)| *own == class) => &[TAKES_AMMO],
        _ => &[],
    }
}

impl Game {
    /// The box around a thing, or its place if it has no body.
    pub(crate) fn box_of(&self, id: Id) -> [DVec3; 2] {
        let object = &self.objects[&id];
        let mover = object.mover.map(|mover| self.world.bounds(mover));
        mover.unwrap_or([object.place.translation; 2])
    }

    /// Takes whatever the player touches and needs.
    pub(crate) fn pick_up(&mut self, player: &Player) {
        if player.is_flying() {
            return;
        }
        let (body, feet) = (player.body(), player.feet());
        let side = DVec3::new(body.width / 2.0, body.width / 2.0, 0.0) + PICKUP_REACH;
        let mut reach = [feet - side, feet + side + DVec3::Z * body.height];
        if let Some(boat) = self.ridden().filter(|id| !self.is_crane(*id)) {
            // Whatever the boat gets hold of.
            let [min, max] = self.box_of(boat);
            reach = [min - PICKUP_REACH, max + PICKUP_REACH];
        }
        let [low, high] = reach;
        let is_near = |id: &&Id| {
            let [min, max] = self.box_of(**id);
            let mut seen = [min, max];
            if self.objects[*id].mover.is_none() {
                // The suit has no body, so it is only the place of its feet. Maps sink that into the floor.
                seen = seen.map(|place| place.with_z(place.z.max(feet.z)));
            }
            min.cmple(high).all()
                && max.cmpge(low).all()
                && self.objects[*id].is_visible
                && self.sees_box(player.eyes(), seen)
        };
        let near: Vec<_> = self.items.iter().filter(is_near).copied().collect();
        for id in near {
            self.take(id);
        }
    }

    /// What a map writes to the console of the player. Only `give` and something for the player counts
    /// (`docs/behaviour/way-eli-town.md`, 2.1).
    pub(crate) fn obey(&mut self, command: &str) {
        let words: Vec<_> = command.split_whitespace().collect();
        match words[..] {
            [give, class]
                if give.eq_ignore_ascii_case("give") && is_known(&class.to_ascii_lowercase()) =>
            {
                let there = DAffine3::from_translation(self.player_feet);
                let class = class.to_ascii_lowercase();
                if let Some(id) = self.make(&class, there) {
                    self.take(id);
                }
            }
            [menu, ..] if menu.eq_ignore_ascii_case("startupmenu") => self.is_over = true,
            [done] if done.eq_ignore_ascii_case("creditsdone") => self.end_credits(),
            _ => {
                let note = format!("the map tells the console: {command:?}, nothing is done");
                self.notes.push(note);
            }
        }
    }

    /// Whether no wall is between a point and a thing: its middle, or just above it.
    fn sees_box(&self, eyes: DVec3, [min, max]: [DVec3; 2]) -> bool {
        let middle = min.midpoint(max);
        let points = [middle, middle.with_z(max.z + 1.0)];
        points.iter().any(|point| self.world.is_open(eyes, *point))
    }

    /// Gives a thing to the player, if there is any need for it.
    fn take(&mut self, id: Id) {
        let class = self.objects[&id].class.clone();
        let skill = |name: &str| number(&self.arms.skill, name);
        let mut ammo = None;
        let amount = match &class[..] {
            "item_healthkit" => self.kit.heal(skill("sk_healthkit")),
            "item_healthvial" => self.kit.heal(skill("sk_healthvial")),
            "item_battery" => self.kit.charge(skill("sk_battery"), FULL_ARMOR),
            "item_suit" => f64::from(u8::from(!std::mem::replace(&mut self.kit.has_suit, true))),
            _ if class.starts_with("weapon_") => {
                if self.kit.weapons.contains_key(&class) {
                    let known = self.arms.weapons.iter().find(|own| own.class == class);
                    ammo = known.and_then(|own| own.script.ammo[0].clone());
                }
                self.take_weapon(&class).into()
            }
            _ => {
                let own = BOXES.iter().find(|(own, ..)| *own == class);
                own.map_or(0.0, |(_, kind, count)| {
                    ammo = Some((*kind).to_owned());
                    let count = self.difficulty.rounds(kind, *count);
                    self.kit.add_ammo(&self.arms, kind, count).into()
                })
            }
        };
        if amount <= 0.0 {
            return;
        }
        for name in sounds(&class) {
            self.tell(PLAYER, Event::Plays((*name).to_owned()));
        }
        let touch = if class.starts_with("weapon_") {
            "OnPlayerPickup"
        } else {
            "OnPlayerTouch"
        };
        self.fire(id, touch, "", PLAYER);
        self.fire(id, "OnCacheInteraction", "", PLAYER);
        let amount = amount.ceil() as u32;
        let taken = Event::Took {
            class,
            ammo,
            amount,
        };
        self.tell(PLAYER, taken);
        self.remove(id, false);
    }

    /// Puts what a crate holds where it stood (3.3).
    pub(crate) fn open_crate(&mut self, id: Id) {
        let object = &self.objects[&id];
        let [min, max] = self.box_of(id);
        let entity = &self.entities[object.entity];
        let class = entity.name("ItemClass");
        let count = entity.whole("ItemCount").clamp(0, 16);
        self.fire(id, "OnCacheInteraction", "", PLAYER);
        // Beside each other, so that they do not lie in one another.
        let room = (max - min).truncate().min_element() / 4.0;
        for number in 0..count {
            let turn = std::f64::consts::TAU * number as f64 / count as f64;
            let aside = if count > 1 { room } else { 0.0 };
            let aside = DVec3::new(turn.cos(), turn.sin(), 0.0) * aside;
            let there = DAffine3::from_translation(min.midpoint(max) + aside);
            if class == RESUPPLY {
                // The first one has to hold something.
                let flags = if number == 0 { GIVES_SOMETHING } else { 0 };
                self.resupply(there, flags, None);
            } else {
                self.make(&class, there);
            }
        }
    }

    /// Creates a thing that no text of the map places. Returns `None` if there is none to create.
    pub(crate) fn make(&mut self, class: &str, place: DAffine3) -> Option<Id> {
        let entities = self.entities.clone();
        let is_it =
            |entity: &Entity| items::is_plain_pattern(entity) && entity.name("classname") == class;
        let Some(number) = entities.iter().position(is_it) else {
            self.notes
                .push(format!("nothing of the class {class} can be made here"));
            return None;
        };
        let id = self.create(number, &entities[number], place);
        self.sort_out(&[id]);
        Some(id)
    }

    /// `BecomeMaster`.
    pub(crate) fn call_master(&mut self, own: &mut Resupply) {
        for object in self.objects.values_mut() {
            if let Kind::Resupply(other) = &mut object.kind {
                other.is_called = false;
            }
        }
        own.is_called = true;
    }

    /// Decides what to give as soon as the player is near, or soon after a signal has made it. If nothing is missing it
    /// tries again later, but never where the player looks (3.4).
    pub(crate) fn wait_for_need(&mut self, id: Id, own: &mut Resupply, player: &Player) {
        let object = &self.objects[&id];
        let (place, born) = (object.place, object.born);
        let is_near = place.translation.distance(player.feet()) < RESUPPLY_REACH;
        let is_time = match own.looks {
            None if born > 0 => self.now >= born + steps(RESUPPLY_WAITS),
            None => is_near,
            Some(step) => self.now >= step,
        };
        if own.is_master() || !is_time {
            return;
        }
        let is_first = own.looks.is_none();
        own.looks = Some(self.now + steps(RESUPPLY_LOOKS_EVERY));
        let shares = (own.flags & TAKES_SHARES_OF_MASTER == 0).then_some(own.shares);
        let is_hidden = || is_near && !self.is_watched(place.translation, player);
        if (is_first || is_hidden()) && self.resupply(place, own.flags, shares) {
            self.remove(id, false);
        }
    }

    /// The ones of the last that was called, or else of the first in the map.
    fn shares_of_master(&self) -> Option<Shares> {
        let all = self
            .objects
            .values()
            .filter_map(|object| match &object.kind {
                Kind::Resupply(own) if own.is_master() => Some(own),
                _ => None,
            });
        let master = all.min_by_key(|own| !own.is_called);
        master.map(|own| own.shares)
    }

    /// Which row of [`Shares`] a thing for the player adds to, and how much.
    fn worth(&self, class: &str) -> Option<(usize, f64)> {
        let skill = |name: &str| number(&self.arms.skill, name);
        Some(match class {
            "item_healthkit" => (0, skill("sk_healthkit") / FULL_HEALTH),
            "item_healthvial" => (0, skill("sk_healthvial") / FULL_HEALTH),
            "item_battery" => (1, skill("sk_battery") / FULL_ARMOR),
            _ => {
                let row = SUPPLIED.iter().position(|row| row.3 == class)?;
                let kind = SUPPLIED[row].0;
                let own = BOXES.iter().find(|(own, ..)| *own == class);
                let count = own.map_or(1, |own| self.difficulty.rounds(kind, own.2));
                (2 + row, f64::from(count) / self.most_of(kind))
            }
        })
    }

    fn most_of(&self, kind: &str) -> f64 {
        f64::from(most_ammo(&self.arms, kind)).max(1.0)
    }

    /// Creates the one thing that the player lacks most. Without shares of its own those of the master count. Returns
    /// whether there is anything.
    fn resupply(&mut self, place: DAffine3, flags: u32, shares: Option<Shares>) -> bool {
        let shares = shares.or_else(|| self.shares_of_master());
        let shares = shares.unwrap_or(RESUPPLY_SHARES);
        let mut has: Shares = std::array::from_fn(|row| match row {
            0 => self.kit.health / FULL_HEALTH,
            1 => self.kit.armor / FULL_ARMOR,
            _ => f64::from(self.kit.ammo(SUPPLIED[row - 2].0)) / self.most_of(SUPPLIED[row - 2].0),
        });
        // What others have given counts as taken.
        let lies = |id: &Id| self.items.contains(id);
        let lying: Vec<_> = self.supplied.iter().copied().filter(lies).collect();
        for object in lying.iter().map(|id| &self.objects[id]) {
            let far = object.place.translation.distance(self.player_feet);
            if far < RESUPPLY_REACH
                && let Some((row, share)) = self.worth(&object.class)
            {
                has[row] += share;
            }
        }
        self.supplied = lying.into_iter().collect();
        let is_of_use = |row: &usize| match row {
            0 => true,
            1 => self.kit.has_suit,
            _ => {
                let weapon = SUPPLIED[row - 2].1;
                weapon == THROWN || self.kit.weapons.contains_key(weapon)
            }
        };
        // The keys of the map are not exact: 0.4 is a little more than 40 of 100.
        let lack = |row: usize| ((shares[row] - has[row]) * 1e6).round();
        // The last of several that are equal wins, and that shall be the first row.
        let rows = (0..shares.len()).rev().filter(is_of_use);
        let most = rows.max_by(|a, b| lack(*a).total_cmp(&lack(*b)));
        let row = most.filter(|row| lack(*row) > 0.0);
        let class = match row {
            Some(0) if (1.0 - has[0]) * FULL_HEALTH >= KIT_FROM => "item_healthkit",
            Some(0) => "item_healthvial",
            Some(1) => "item_battery",
            Some(row) => SUPPLIED[row - 2].3,
            None if flags & GIVES_SOMETHING == 0 => return false,
            None => {
                let rows = ALWAYS_OF_USE.into_iter().filter(is_of_use);
                let rows = rows.filter(|row| has[*row] < 1.0 && flags & GIVES_HEALTH == 0);
                let least = rows.min_by(|a, b| has[*a].total_cmp(&has[*b]));
                least.map_or("item_healthvial", |row| SUPPLIED[row - 2].3)
            }
        };
        let made = self.make(class, place);
        self.supplied.extend(made);
        true
    }

    /// One step with the use key held on a charger.
    pub(crate) fn use_charger(&mut self, id: Id, charger: &mut Charger, is_pressed: bool) {
        let skill = |name: &str| number(&self.arms.skill, name);
        let left = *charger.left.get_or_insert_with(|| {
            charger.stock = match charger.stock {
                stock if stock > 0.0 => stock,
                stock if stock < 0.0 => {
                    charger.most = skill("sk_suitcharger_citadel_maxarmor");
                    skill("sk_suitcharger_citadel")
                }
                _ if charger.is_for_suit => skill("sk_suitcharger"),
                _ => skill("sk_healthcharger"),
            };
            charger.stock
        });
        if is_pressed {
            self.fire(id, "OnPlayerUse", "", PLAYER);
        }
        // A thing counts as let go if it was not used in the step before.
        let has_begun = charger.used + 1 < self.now || charger.used == 0;
        charger.used = self.now;
        if self.now < charger.next {
            return;
        }
        let unit = left.min(1.0);
        let given = if charger.is_for_suit {
            self.kit.charge(unit, charger.most)
        } else {
            self.kit.heal(unit)
        };
        if given <= 0.0 {
            if is_pressed {
                self.tell(id, Event::Plays(charger.sound("Deny")));
            }
            self.quiet(id, charger);
            return;
        }
        charger.next = self.now + steps(1.0 / CHARGE_RATE);
        if has_begun {
            self.tell(id, Event::Plays(charger.sound("Start")));
        }
        if !std::mem::replace(&mut charger.is_humming, true) {
            self.tell(id, Event::Hums(charger.hum()));
        }
        let half = charger.stock / 2.0;
        charger.left = Some(left - given);
        let rest = left - given;
        let share = (rest / charger.stock).to_string();
        if charger.is_for_suit {
            self.fire(id, "OutRemainingCharge", &share, PLAYER);
            if left > half && rest <= half {
                self.fire(id, "OnHalfEmpty", "", PLAYER);
            }
        } else {
            self.fire(id, "OutRemainingHealth", &share, PLAYER);
        }
        if rest <= 0.0 && charger.is_for_suit {
            self.fire(id, "OnEmpty", "", PLAYER);
        }
        self.show_level(id, charger);
    }

    /// The movement of a charger is not one: its frames show how much is left.
    fn show_level(&mut self, id: Id, charger: &Charger) {
        let share = 1.0 - charger.left.unwrap_or_default() / charger.stock.max(1.0);
        let name = if share < 1.0 { FULL } else { EMPTY };
        let length = self.pace(id, name).map_or(0.0, |pace| pace.seconds);
        if let Some(object) = self.objects.get_mut(&id) {
            object.movement = Some((name.to_owned(), self.now));
            object.held_at = Some(share * length);
        }
    }

    fn quiet(&mut self, id: Id, charger: &mut Charger) {
        if std::mem::take(&mut charger.is_humming) {
            self.tell(id, Event::Quiet(charger.hum()));
        }
    }

    pub(crate) fn watch_charger(&mut self, id: Id, charger: &mut Charger) {
        if charger.used + 1 < self.now {
            self.quiet(id, charger);
        }
    }

    pub(crate) fn open_chest(&mut self, id: Id, chest: &mut Chest) {
        if chest.opened.is_none() {
            chest.opened = Some(self.now);
            self.fire(id, "OnUsed", "", PLAYER);
            self.show(id, "setanimation", OPEN);
        }
    }

    /// Hands out rounds when the lid is up, and closes it.
    pub(crate) fn watch_chest(&mut self, id: Id, chest: &mut Chest) {
        let Some(opened) = chest.opened else {
            return;
        };
        let passed = self.now - opened;
        if passed == steps(HANDS_OUT) {
            let added = self.kit.add_ammo(&self.arms, chest.kind, u32::MAX);
            if added > 0 {
                self.tell(PLAYER, Event::Plays(TAKES_AMMO.to_owned()));
                let class = BOXES.iter().find(|(_, kind, _)| *kind == chest.kind);
                let class = class
                    .map_or("item_ammo_crate", |(class, ..)| class)
                    .to_owned();
                self.tell(
                    PLAYER,
                    Event::Took {
                        class,
                        ammo: Some(chest.kind.to_owned()),
                        amount: added,
                    },
                );
            }
        }
        let length = self
            .pace(id, OPEN)
            .map_or(LID, |pace| pace.seconds.max(LID));
        if passed >= steps(length) {
            chest.opened = None;
            self.show(id, "setanimation", CLOSE);
        }
    }
}
