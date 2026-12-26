//! What the player has and takes along from map to map. `docs/behaviour/weapons.md`, sections 1.2, 2.2
//! and 3.1.

use std::collections::BTreeMap;

use headwater_world::arms::{Arsenal, Skill};
use headwater_world::decisions::{FULL_ARMOR, FULL_HEALTH};
use headwater_world::keep;

use crate::suit::Lamp;

#[derive(Clone, Debug, PartialEq)]
pub struct Kit {
    pub health: f64,
    /// So much of it has poison taken that will come back.
    pub poisoned: f64,
    /// Steps until the next point of that.
    pub cures_in: u64,
    /// Without it there is no charge, and the screen shows no numbers.
    pub has_suit: bool,
    pub armor: f64,
    pub lamp: Lamp,
    /// By class: rounds in the magazine.
    pub weapons: BTreeMap<String, u32>,
    /// By kind of ammunition: rounds outside of magazines.
    pub ammo: BTreeMap<String, u32>,
    /// Class of the weapon in the hands.
    pub in_hands: Option<String>,
}
keep!(struct Kit { health, poisoned, cures_in, has_suit, armor, lamp, weapons, ammo, in_hands });

impl Default for Kit {
    fn default() -> Self {
        Self {
            health: FULL_HEALTH,
            poisoned: 0.0,
            cures_in: 0,
            has_suit: false,
            armor: 0.0,
            lamp: Lamp::Off,
            weapons: BTreeMap::new(),
            ammo: BTreeMap::new(),
            in_hands: None,
        }
    }
}

/// Numbers of the game for files that do not have them (2.2, 3.1, 3.2, 6.1; `enemies.md`, 1.2).
const USUAL: [(&str, f64); 65] = [
    ("sk_plr_dmg_crowbar", 10.0),
    ("sk_plr_dmg_pistol", 5.0),
    ("sk_plr_dmg_smg1", 4.0),
    ("sk_plr_dmg_357", 40.0),
    ("sk_plr_dmg_buckshot", 8.0),
    ("sk_plr_dmg_ar2", 8.0),
    ("sk_plr_dmg_airboat", 3.0),
    ("sk_plr_dmg_smg1_grenade", 100.0),
    ("sk_smg1_grenade_radius", 250.0),
    ("sk_plr_dmg_fraggrenade", 125.0),
    ("sk_fraggrenade_radius", 250.0),
    ("sk_max_pistol", 150.0),
    ("sk_max_smg1", 225.0),
    ("sk_max_smg1_grenade", 3.0),
    ("sk_max_357", 12.0),
    ("sk_max_buckshot", 30.0),
    ("sk_max_ar2", 60.0),
    ("sk_max_grenade", 5.0),
    ("sk_healthkit", 25.0),
    ("sk_healthvial", 10.0),
    ("sk_battery", 15.0),
    ("sk_healthcharger", 50.0),
    ("sk_suitcharger", 75.0),
    ("sk_suitcharger_citadel", 500.0),
    ("sk_suitcharger_citadel_maxarmor", 200.0),
    ("sk_vortigaunt_armor_charge", 30.0),
    ("sk_npc_head", 3.0),
    ("sk_npc_chest", 1.0),
    ("sk_npc_stomach", 1.0),
    ("sk_npc_arm", 1.0),
    ("sk_npc_leg", 1.0),
    ("sk_npc_dmg_pistol", 3.0),
    ("sk_npc_dmg_smg1", 3.0),
    ("sk_npc_dmg_ar2", 3.0),
    ("sk_npc_dmg_buckshot", 3.0),
    ("sk_npc_dmg_fraggrenade", 75.0),
    ("sk_npc_dmg_sniper_round", 100.0),
    ("sk_combine_s_kick", 10.0),
    ("sk_plr_dmg_crossbow", 100.0),
    ("sk_max_ar2_altfire", 3.0),
    ("sk_max_crossbow", 10.0),
    ("sk_max_rpg_round", 3.0),
    ("sk_gunship_burst_size", 15.0),
    ("sk_npc_dmg_dropship", 2.0),
    ("sk_npc_dmg_helicopter", 6.0),
    ("sk_npc_dmg_helicopter_to_plr", 3.0),
    ("sk_npc_dmg_gunship", 40.0),
    ("sk_npc_dmg_gunship_to_plr", 3.0),
    ("sk_plr_dmg_rpg_round", 100.0),
    ("sk_npc_dmg_rpg_round", 50.0),
    ("sk_combineball_seek_angle", 15.0),
    ("sk_headcrab_melee_dmg", 5.0),
    ("sk_manhack_melee_dmg", 20.0),
    ("sk_zombie_dmg_one_slash", 10.0),
    ("sk_zombie_dmg_both_slash", 25.0),
    ("sk_zombie_poison_dmg_spit", 20.0),
    ("sk_dmg_take_scale3", 1.5),
    ("sk_rollermine_shock", 10.0),
    ("sk_apc_health", 750.0),
    ("sk_npc_dmg_strider", 15.0),
    ("sk_npc_dmg_strider_to_plr", 5.0),
    ("sk_strider_num_missiles1", 5.0),
    ("sk_strider_num_missiles2", 7.0),
    ("sk_strider_num_missiles3", 7.0),
    ("sk_rollermine_stun_delay", 3.0),
];

/// A number of the game. 0 for one that nobody knows.
pub fn number(skill: &Skill, name: &str) -> f64 {
    let usual = USUAL.iter().find(|(own, _)| *own == name);
    skill.get(name).or(usual.map(|(_, n)| *n)).unwrap_or(0.0)
}

/// The most rounds of a kind outside of magazines.
pub fn most_ammo(arms: &Arsenal, kind: &str) -> u32 {
    // Two of them are not called like the rounds (2.2).
    let kind = match kind {
        "ar2altfire" => "ar2_altfire",
        "xbowbolt" => "crossbow",
        _ => kind,
    };
    number(&arms.skill, &format!("sk_max_{kind}")) as u32
}

impl Kit {
    pub fn ammo(&self, kind: &str) -> u32 {
        self.ammo.get(kind).copied().unwrap_or_default()
    }

    /// Adds rounds up to the limit. Returns how many there was room for.
    pub fn add_ammo(&mut self, arms: &Arsenal, kind: &str, count: u32) -> u32 {
        let own = self.ammo.entry(kind.to_owned()).or_default();
        let added = count.min(most_ammo(arms, kind).saturating_sub(*own));
        *own += added;
        added
    }

    /// The same for health and for the charge of the suit.
    pub fn heal(&mut self, amount: f64) -> f64 {
        let added = amount.min(FULL_HEALTH - self.health).max(0.0);
        self.health += added;
        self.poisoned = (self.poisoned - added).max(0.0);
        added
    }

    pub fn charge(&mut self, amount: f64, most: f64) -> f64 {
        if !self.has_suit {
            return 0.0;
        }
        let added = amount.min(most.max(FULL_ARMOR) - self.armor).max(0.0);
        self.armor += added;
        added
    }
}
