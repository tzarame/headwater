//! Enemies: what all of them have. Health, pain and death, corpses, walking.
//! `docs/behaviour/enemies.md`, sections 1.2, 2.1 and 2.5. How they behave is our own design, the one
//! that the document proposes; `numbers` holds what it leaves open.
//!
//! Only the player, other enemies and things that lie around are ever touched here. People are left
//! alone: they never die, because scenes may need them.
//!
//! Whoever walks does so on the ways of `people` and `ways`, and shows it like everybody else. Only
//! jumping, falling and flying is done here.
//!
//! shortcut: all ways are those for bodies as large as people, also for headcrabs, who would fit into
//! more places. Read the other sizes of the links when one of them gets stuck in a map.

mod allies;
mod antlion;
mod apc;
mod bait;
mod barnacle;
mod bombs;
mod cameras;
mod canisters;
mod downing;
mod drivers;
mod dropship;
mod fast;
mod finders;
mod flight;
mod goals;
pub(crate) mod guard;
mod gunners;
mod gunship;
mod headcrab;
mod helicopter;
mod helping;
mod hoppers;
mod launchers;
mod leading;
mod makers;
mod manhack;
mod numbers;
mod police;
mod radio;
mod rollers;
mod room;
mod rope;
mod sand;
mod scanner;
mod senses;
mod shelter;
mod snipers;
mod soldiers;
mod squad;
mod strider;
mod turrets;
mod wary;
mod zombie;

use std::collections::BTreeSet;

use glam::{DAffine3, DQuat, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::{Body, Controls, Numbers, PLACEHOLDERS, Player, TICK, Who};
use headwater_world::enemies::{
    APC, ARMED_ALYX, ARMED_BARNEY, ARMED_CITIZEN, BARE_TORSO, CAMERA, CANISTER, CEILING_TURRET,
    FIXED, FLOOR_TURRET, GROUND_TURRET, HOPPER, LAUNCHER, LEGS, ROLLER, SKINS_OF_ANTLIONS, TORSO,
    armed_mark, fighter, half_of,
};
use headwater_world::items::PATTERN;
use headwater_world::keep;
use headwater_world::keep::{Keep, Reader, Shape, Writer};
use headwater_world::particles;
use headwater_world::timing::Pace;

use crate::Game;
use crate::balls;
use crate::damage::{Blow, harm};
use crate::decisions::{PULSE_HARM, PULSE_TAKES, PUSHES_COUNT_FOR, STEP_OF_PEOPLE};
use crate::kit::number as skill;
use crate::limp::push_of;
use crate::object::{Id, Keys, Kind, Object, PLAYER, number};
use crate::people::{shortest, standing, yaw_of};
use crate::signals::steps;
use crate::sounds::Event;
use crate::tanks;
use crate::ways::FEET;
use crate::weapons::Strike;

pub(crate) use allies::is_grigori;
use allies::takes_at_most;
pub use apc::Apc;
pub use bombs::Bomb;
pub use cameras::Camera;
pub use canisters::{Canister, CanisterStatus};
pub use finders::{FINDER, Finder};
pub use goals::{Mission, hangs_on_rope};
pub use gunship::FALLS_TO;
pub use hoppers::Hopper;
pub use launchers::{Launcher, sounds_of};
pub use makers::Spawner;
use numbers::*;
pub use numbers::{PERSONAL_SPACE, PUTS_AWAY_AFTER, SOFT_FALL};
pub use police::{Hint, hints};
pub use radio::Radios;
pub use rollers::Roller;
pub use rope::Loose;
use rope::Rope;
pub use sand::Sand;
use senses::{Feeling, Senses, Side, Sleep};
pub use senses::{Noise, Relation};
pub(crate) use squad::SQUAD;
pub use squad::{Manager, Squad, SquadStatus};
pub use strider::CLASS as STRIDER;
pub use turrets::Turret;

/// Bits of `spawnflags` (2.1).
const LEAVES_VIAL: u32 = 8;
const IS_BLIND: u32 = 16;
const LEAVES_NO_CORPSE: u32 = 512;
/// Tells how many bodies of those may lie at once.
const BODIES: &str = "game_ragdoll_manager";
const KEEPS_WEAPON: u32 = 8192;
/// Of a policeman: a simple one.
const IS_WEAK: u32 = 131_072;
const WEAK_HEALTH: f64 = 26.0;

/// A point that nobody sees and at which signals let somebody shoot (2.4). Bits of its `spawnflags`: bullets
/// go through it, and nothing hurts it.
pub const TARGET: &str = "npc_bullseye";
const IS_NOT_SOLID: u32 = 65_536;
const IS_INVULNERABLE: u32 = 131_072;

/// What is alike for all enemies of a class (1.2).
pub struct Breed {
    class: &'static str,
    side: Side,
    /// The name of its health in `cfg/skill.cfg`, and what that usually is.
    health: (&'static str, f64),
    /// What moves through the map, and how far it reaches below the place of the enemy.
    body: Body,
    below: f64,
    /// Height of its eyes above its place.
    eyes: f64,
    /// One of them is heard when it notices somebody, when it is hurt and when it dies.
    alert: &'static [&'static str],
    pain: &'static [&'static str],
    death: &'static [&'static str],
    /// All others that it can make.
    sounds: &'static [&'static str],
    /// How it shows heavy blows.
    flinches: &'static [&'static str],
    /// One blow with a club is enough.
    dies_of_club: bool,
}

const HUMAN: Body = Body {
    width: 26.0,
    height: 72.0,
};

/// Nobody sees them, and what hurts their car does not hurt them.
const fn driver(class: &'static str) -> Breed {
    Breed {
        class,
        side: Side::Police,
        health: ("", 1.0),
        body: Body {
            width: 16.0,
            height: 16.0,
        },
        below: 8.0,
        eyes: 0.0,
        alert: &[],
        pain: &[],
        death: &[],
        sounds: &drivers::SOUNDS,
        flinches: &[],
        dies_of_club: false,
    }
}

const TURRET: Breed = Breed {
    class: FLOOR_TURRET,
    side: Side::Police,
    // It only falls over.
    health: ("", 1.0),
    body: Body {
        width: 32.0,
        height: 64.0,
    },
    below: 0.0,
    eyes: 52.0,
    alert: &[turrets::ALERT],
    pain: &[],
    death: &[],
    sounds: &turrets::SOUNDS,
    flinches: &[],
    dies_of_club: false,
};

const BLACK_CRAB: Breed = Breed {
    class: "npc_headcrab_black",
    side: Side::Beast,
    health: ("sk_headcrab_poison_health", 35.0),
    body: Body {
        width: 20.0,
        height: 16.0,
    },
    below: 0.0,
    eyes: 10.0,
    alert: &["NPC_BlackHeadcrab.Alert"],
    pain: &["NPC_BlackHeadcrab.Pain"],
    death: &["NPC_BlackHeadcrab.Die"],
    sounds: &headcrab::BLACK_SOUNDS,
    flinches: &[],
    dies_of_club: false,
};

static BREEDS: [Breed; 32] = [
    Breed {
        class: strider::CLASS,
        side: Side::Police,
        health: ("sk_strider_health", 350.0),
        // Its body, far above its feet.
        body: Body {
            width: 65.0,
            height: 70.0,
        },
        below: 35.0,
        eyes: 0.0,
        alert: &[strider::ALERT],
        pain: &[],
        death: &[],
        sounds: &strider::SOUNDS,
        flinches: &[],
        dies_of_club: false,
    },
    TURRET,
    Breed {
        class: GROUND_TURRET,
        eyes: -19.0,
        below: 27.0,
        ..TURRET
    },
    Breed {
        class: CEILING_TURRET,
        eyes: -65.0,
        below: 72.0,
        ..TURRET
    },
    Breed {
        class: FINDER,
        eyes: 0.0,
        below: 0.0,
        alert: &[],
        sounds: &[],
        ..TURRET
    },
    Breed {
        class: CAMERA,
        eyes: -65.0,
        below: 72.0,
        alert: &[],
        sounds: &[],
        ..TURRET
    },
    Breed {
        class: guard::CLASS,
        side: Side::Antlion,
        health: ("sk_antlionguard_health", 500.0),
        body: guard::BODY,
        below: 0.0,
        eyes: 90.0,
        alert: &[],
        pain: &[],
        death: &[],
        sounds: &guard::SOUNDS,
        flinches: &[],
        dies_of_club: false,
    },
    Breed {
        class: antlion::CLASS,
        side: Side::Antlion,
        health: ("sk_antlion_health", 30.0),
        body: antlion::BODY,
        below: 0.0,
        eyes: 24.0,
        alert: &[],
        pain: &["NPC_Antlion.Pain"],
        // It cries like that also when it dies.
        death: &["NPC_Antlion.Pain"],
        sounds: &antlion::SOUNDS,
        flinches: &[],
        dies_of_club: false,
    },
    Breed {
        class: "npc_barnacle",
        side: Side::Barnacle,
        health: ("sk_barnacle_health", 35.0),
        body: Body {
            width: 22.0,
            height: 35.0,
        },
        below: 35.0,
        eyes: 0.0,
        alert: &[],
        pain: &[],
        death: &["NPC_Barnacle.Die"],
        sounds: &barnacle::SOUNDS,
        flinches: &["flinch1", "flinch2"],
        dies_of_club: true,
    },
    Breed {
        class: TARGET,
        side: Side::Target,
        health: ("", 1.0),
        body: Body {
            width: TARGET_WIDTH,
            height: TARGET_WIDTH,
        },
        below: TARGET_WIDTH / 2.0,
        eyes: 0.0,
        alert: &[],
        pain: &[],
        death: &[],
        sounds: &[],
        flinches: &[],
        dies_of_club: false,
    },
    Breed {
        class: ARMED_ALYX,
        side: Side::Ally,
        // The game has no number for her: as much as the player (16.3).
        health: ("", 100.0),
        body: HUMAN,
        below: 0.0,
        eyes: 64.0,
        alert: &[],
        pain: &[],
        death: &[],
        sounds: &[police::PISTOL_SHOT],
        flinches: &[],
        dies_of_club: false,
    },
    Breed {
        class: ARMED_BARNEY,
        side: Side::Ally,
        health: ("sk_barney_health", 35.0),
        body: HUMAN,
        below: 0.0,
        eyes: 64.0,
        alert: &[],
        pain: &[],
        death: &[],
        sounds: &[allies::AR2_SHOT],
        flinches: &[],
        dies_of_club: false,
    },
    Breed {
        class: ARMED_CITIZEN,
        side: Side::Ally,
        health: ("sk_citizen_health", 40.0),
        body: HUMAN,
        below: 0.0,
        eyes: 64.0,
        alert: &[],
        pain: &allies::PAINS,
        death: &["npc_citizen.die"],
        sounds: &helping::SOUNDS,
        flinches: &[],
        dies_of_club: false,
    },
    Breed {
        class: "npc_combine_s",
        side: Side::Police,
        health: ("sk_combine_s_health", 50.0),
        body: HUMAN,
        below: 0.0,
        eyes: 64.0,
        alert: &[],
        // He has whole sentences for that (`radio`).
        pain: &[],
        death: &[],
        sounds: &soldiers::SOUNDS,
        flinches: &["flinchbig"],
        dies_of_club: false,
    },
    Breed {
        class: "npc_cscanner",
        side: Side::Scanner,
        health: ("sk_scanner_health", 30.0),
        body: Body {
            width: 16.0,
            height: 16.0,
        },
        below: 8.0,
        eyes: 0.0,
        alert: &[],
        pain: &["NPC_CScanner.Pain"],
        death: &["NPC_CScanner.Die"],
        sounds: &scanner::SOUNDS,
        flinches: &[],
        dies_of_club: false,
    },
    // Neither the health nor the harm of this one stands in the file: 50 is a decision (12.2).
    Breed {
        class: "npc_fastzombie",
        side: Side::Beast,
        health: ("", 50.0),
        body: HUMAN,
        below: 0.0,
        eyes: 64.0,
        alert: &[],
        pain: &["NPC_FastZombie.Pain"],
        death: &["NPC_FastZombie.Die"],
        sounds: &fast::SOUNDS,
        flinches: &[],
        dies_of_club: false,
    },
    Breed {
        class: "npc_headcrab",
        side: Side::Beast,
        health: ("sk_headcrab_health", 10.0),
        body: Body {
            width: 20.0,
            height: 16.0,
        },
        below: 0.0,
        eyes: 10.0,
        alert: &["NPC_HeadCrab.Alert"],
        pain: &["NPC_HeadCrab.Pain"],
        death: &["NPC_HeadCrab.Die"],
        sounds: &headcrab::SOUNDS,
        flinches: &[],
        dies_of_club: true,
    },
    BLACK_CRAB,
    Breed {
        class: "npc_headcrab_fast",
        health: ("sk_headcrab_fast_health", 10.0),
        alert: &["NPC_FastHeadcrab.Alert"],
        pain: &["NPC_FastHeadcrab.Pain"],
        death: &["NPC_FastHeadcrab.Die"],
        sounds: &headcrab::FAST_SOUNDS,
        ..BLACK_CRAB
    },
    // The same under the name that those get whom a poison zombie throws (12.4).
    Breed {
        class: "npc_headcrab_poison",
        ..BLACK_CRAB
    },
    Breed {
        class: helicopter::CLASS,
        side: Side::Police,
        // No file has a number: with that a fight on `d1_canals_13` takes a minute and a half.
        health: ("", 3000.0),
        body: Body {
            width: 194.0,
            height: 148.0,
        },
        below: 97.0,
        eyes: -85.0,
        alert: &[],
        pain: &[],
        death: &[],
        sounds: &helicopter::SOUNDS,
        flinches: &[],
        dies_of_club: false,
    },
    driver(drivers::DRIVERS[0]),
    driver(drivers::DRIVERS[1]),
    Breed {
        class: dropship::CLASS,
        side: Side::Police,
        // Nothing hurts it.
        health: ("", 100.0),
        // Its middle part: nothing of the map stops it.
        body: Body {
            width: 150.0,
            height: 105.0,
        },
        below: 22.0,
        eyes: 60.0,
        alert: &[],
        pain: &[],
        death: &[],
        sounds: &dropship::SOUNDS,
        flinches: &[],
        dies_of_club: false,
    },
    Breed {
        class: gunship::CLASS,
        side: Side::Police,
        // Its wounds are counted, see `wound_gunship`.
        health: ("", 100.0),
        body: Body {
            width: 150.0,
            height: 105.0,
        },
        below: 52.0,
        eyes: -30.0,
        alert: &["NPC_CombineGunship.SeeEnemy"],
        pain: &[],
        death: &[],
        sounds: &gunship::SOUNDS,
        flinches: &[],
        dies_of_club: false,
    },
    Breed {
        class: "npc_manhack",
        side: Side::Police,
        health: ("sk_manhack_health", 25.0),
        body: manhack::BODY,
        below: manhack::BODY.height / 2.0,
        eyes: 0.0,
        alert: &[],
        pain: &[],
        death: &["NPC_Manhack.Die"],
        sounds: &manhack::SOUNDS,
        flinches: &[],
        dies_of_club: false,
    },
    Breed {
        class: "npc_metropolice",
        side: Side::Police,
        health: ("sk_metropolice_health", 40.0),
        body: HUMAN,
        below: 0.0,
        eyes: 64.0,
        // He has whole sentences for that (`radio`).
        alert: &[],
        pain: &[],
        death: &[],
        sounds: &police::SOUNDS,
        flinches: &["flinch_stomach1", "flinch_stomach2"],
        dies_of_club: false,
    },
    Breed {
        class: "npc_monk",
        side: Side::Ally,
        // The game has no number for him. The map sends him this one.
        health: ("", 100.0),
        body: HUMAN,
        below: 0.0,
        eyes: 64.0,
        alert: &[],
        pain: &[],
        death: &[],
        sounds: &allies::SOUNDS,
        flinches: &[],
        dies_of_club: false,
    },
    Breed {
        class: "npc_poisonzombie",
        side: Side::Beast,
        health: ("sk_zombie_poison_health", 175.0),
        body: HUMAN,
        below: 0.0,
        eyes: 64.0,
        alert: &["NPC_PoisonZombie.Alert"],
        pain: &["NPC_PoisonZombie.Pain"],
        death: &["NPC_PoisonZombie.Die"],
        sounds: &zombie::POISON_SOUNDS,
        flinches: &["flinchl", "flinchr", "flinchc"],
        dies_of_club: false,
    },
    // Only explosions near his window count, so his health does not.
    Breed {
        class: "npc_sniper",
        side: Side::Police,
        health: ("", 1.0),
        body: Body {
            width: 16.0,
            height: 16.0,
        },
        below: 8.0,
        eyes: 0.0,
        alert: &[],
        pain: &[],
        death: &snipers::DIES,
        sounds: &snipers::SOUNDS,
        flinches: &[],
        dies_of_club: false,
    },
    Breed {
        class: "npc_zombie",
        side: Side::Beast,
        health: ("sk_zombie_health", 50.0),
        body: HUMAN,
        below: 0.0,
        eyes: 62.0,
        alert: &["Zombie.Alert"],
        pain: &["Zombie.Pain"],
        death: &["Zombie.Die"],
        sounds: &zombie::SOUNDS,
        flinches: &["physflinch1", "physflinch2", "physflinch3"],
        dies_of_club: false,
    },
    Breed {
        class: "npc_zombie_torso",
        side: Side::Beast,
        health: ("sk_zombie_health", 50.0),
        body: Body {
            width: 24.0,
            height: 24.0,
        },
        below: 0.0,
        eyes: 16.0,
        alert: &["Zombie.Alert"],
        pain: &["Zombie.Pain"],
        death: &["Zombie.Die"],
        sounds: &zombie::SOUNDS,
        flinches: &[],
        dies_of_club: false,
    },
];

impl Breed {
    /// The middle of the lower side of its body, if it is at this place.
    fn feet(&self, place: DVec3) -> DVec3 {
        place - DVec3::Z * self.below
    }
}

fn breed(class: &str) -> Option<&'static Breed> {
    BREEDS.iter().find(|breed| breed.class == class)
}

/// A save keeps only the name.
impl Keep for &'static Breed {
    fn shape(shape: &mut Shape) {
        shape.begin::<Self>("Breed");
    }

    fn put(&self, to: &mut Writer) {
        self.class.put(to);
    }

    fn take(from: &mut Reader) -> Result<Self, String> {
        breed(&String::take(from)?).ok_or("there is no such enemy".to_owned())
    }
}

/// What only enemies of one kind do.
enum Mind {
    /// While somebody else thinks of it.
    Stands,
    Antlion(antlion::Antlion),
    Barnacle(barnacle::Tongue),
    Fast(fast::Runner),
    Finder(finders::Gaze),
    Guard(guard::Guard),
    Headcrab(headcrab::Crab),
    Helicopter(Box<helicopter::Chopper>),
    Driver(drivers::Driver),
    Dropship(Box<dropship::Dropship>),
    Gunship(Box<gunship::Gunship>),
    Manhack(manhack::Flight),
    Police(Box<police::Officer>),
    Scanner(scanner::Eye),
    Sniper(snipers::Sniper),
    Strider(Box<strider::Strider>),
    Zombie(zombie::Zombie),
}
keep!(
    enum Mind {
        Stands,
        Antlion(lion),
        Barnacle(tongue),
        Fast(runner),
        Finder(gaze),
        Guard(guard),
        Headcrab(crab),
        Helicopter(chopper),
        Driver(driver),
        Dropship(ship),
        Gunship(gunship),
        Manhack(flight),
        Police(officer),
        Scanner(eye),
        Sniper(sniper),
        Strider(strider),
        Zombie(zombie),
    }
);

pub struct Enemy {
    breed: &'static Breed,
    flags: u32,
    squad: String,
    /// `None` until something happens to it: the numbers of the game come after the map.
    pub(crate) health: Option<f64>,
    senses: Senses,
    sleep: Option<Sleep>,
    mind: Mind,
    /// What goes through the air when it jumps, falls or flies.
    flyer: Option<Player>,
    /// The step from which on it can look for a way again.
    seeks: u64,
    /// Where it wants to be, and where it has to jump first: from there to there.
    detour: Option<[DVec3; 3]>,
    /// The movement that it wants to show, since which step, and whether nobody has begun it yet.
    shows: &'static str,
    since: u64,
    is_new: bool,
    /// What it shows when it stands around, empty for how the map has it.
    calm: &'static str,
    /// It crouches.
    is_low: bool,
    /// It flinches until this step.
    stunned: u64,
    last_pain: Option<u64>,
    /// How much harm its head has taken, without what makes it more there.
    head: f64,
    /// Where the last blows push it, and when they began.
    pub(crate) push: (u64, DVec3),
    /// Sounds that go on.
    hums: &'static [&'static str],
    /// It has fallen out of the map.
    is_lost: bool,
    /// A maker has made it.
    is_made: bool,
    corpse: Option<Corpse>,
}
keep!(struct Enemy {
    breed, flags, squad, health, senses, sleep, mind, flyer, seeks, detour, shows, since, is_new, calm,
    is_low, stunned, last_pain, head, push, hums, is_lost, is_made, corpse,
});

impl Enemy {
    /// It has never seen anybody.
    pub fn calm_down(&mut self) {
        self.senses = Senses::default();
        if let Mind::Police(officer) = &mut self.mind {
            officer.calm_down();
        }
    }
}

/// Most of the dead fall as `limp` says. Those whose model cannot do that topple over in one piece, and a
/// barnacle hangs where it was.
struct Corpse {
    died: u64,
    /// How it stood, and around what it topples. `None`: a movement shows its end.
    stood: DAffine3,
    axis: Option<DVec3>,
    /// Units in a second downwards, `None` when it lies.
    fall: Option<f64>,
    /// There are too many.
    is_surplus: bool,
    /// The step in which it is gone. It fades before.
    goes: Option<u64>,
}
keep!(struct Corpse { died, stood, axis, fall, is_surplus, goes });

/// How a step through the air ended.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Free,
    Blocked,
    /// The player is there.
    Player,
}

/// All that a class sounds like.
pub fn sounds(class: &str) -> Vec<&'static str> {
    let Some(breed) = breed(class) else {
        return [
            rollers::sounds(class),
            hoppers::sounds(class),
            sand::sounds(class),
            tanks::sounds(class),
            canisters::sounds(class),
            crate::mortar::sounds(class),
        ]
        .concat();
    };
    let own = breed.alert.iter().chain(breed.pain).chain(breed.death);
    let own = own.chain(breed.sounds).copied();
    let words = (breed.class == ARMED_CITIZEN).then(squad::sounds);
    let words = words.into_iter().flatten();
    own.chain(words)
        .chain(wary::sounds(class).iter().copied())
        .collect()
}

pub fn is_known(class: &str) -> bool {
    let others = [
        "npc_maker",
        "npc_template_maker",
        "ai_relationship",
        "ai_goal_assault",
        "ai_goal_follow",
        "ai_goal_lead",
        "ai_goal_lead_weapon",
        "ai_goal_standoff",
        "ai_changehintgroup",
        squad::MANAGER,
        BODIES,
        "assault_rallypoint",
        "assault_assaultpoint",
        APC,
        "info_apc_missile_hint",
        ROLLER,
        HOPPER,
        CANISTER,
        LAUNCHER,
    ];
    others.contains(&class) || sand::is_known(class) || breed(class).is_some()
}

impl Enemy {
    /// How the parts of its model are turned, this share of a step after the last one.
    pub fn dials(&self, share: f64) -> Vec<(&'static str, f64)> {
        match &self.mind {
            Mind::Helicopter(chopper) => chopper.dials(share),
            Mind::Gunship(gunship) => gunship.dials(share),
            Mind::Strider(strider) => strider.dials(share),
            _ => Vec::new(),
        }
    }

    fn new(breed: &'static Breed, entity: &Entity, place: DAffine3) -> Self {
        let flags = entity.flags();
        Self {
            breed,
            flags,
            squad: entity.name("squadname"),
            health: match breed.class {
                TARGET => entity.number("health"),
                _ => None,
            },
            senses: Senses::default(),
            sleep: Sleep::new(entity),
            mind: match breed.class {
                antlion::CLASS => Mind::Antlion(antlion::Antlion::new(entity)),
                guard::CLASS => Mind::Guard(guard::Guard::new(entity)),
                "npc_barnacle" => Mind::Barnacle(barnacle::Tongue::new(entity)),
                "npc_cscanner" => Mind::Scanner(scanner::Eye::new(entity, place)),
                "npc_fastzombie" => Mind::Fast(fast::Runner::new()),
                class if class.starts_with("npc_headcrab") => {
                    Mind::Headcrab(headcrab::Crab::new(class, entity))
                }
                helicopter::CLASS => Mind::Helicopter(Box::new(helicopter::Chopper::new(entity))),
                class if drivers::DRIVERS.contains(&class) => Mind::Driver(drivers::Driver::new()),
                dropship::CLASS => Mind::Dropship(Box::new(dropship::Dropship::new(entity))),
                gunship::CLASS => Mind::Gunship(Box::new(gunship::Gunship::new(entity))),
                "npc_manhack" => Mind::Manhack(manhack::Flight::new(flags, place)),
                // They have the same points of the map, and their own guns.
                ARMED_ALYX | ARMED_BARNEY | ARMED_CITIZEN | "npc_combine_s" | "npc_metropolice"
                | "npc_monk" => Mind::Police(Box::new(police::Officer::new(entity))),
                strider::CLASS => Mind::Strider(Box::new(strider::Strider::new())),
                "npc_sniper" => Mind::Sniper(snipers::Sniper::new(entity, place)),
                class @ ("npc_poisonzombie" | "npc_zombie" | "npc_zombie_torso") => {
                    Mind::Zombie(zombie::Zombie::new(class, entity))
                }
                _ => Mind::Stands,
            },
            flyer: None,
            seeks: 0,
            detour: None,
            shows: "",
            since: 0,
            is_new: false,
            calm: "",
            is_low: false,
            stunned: 0,
            last_pain: None,
            head: 0.0,
            push: (0, DVec3::ZERO),
            hums: &[],
            is_lost: false,
            is_made: false,
            corpse: None,
        }
    }
}

/// `None` for classes that have nothing to do with enemies.
pub fn kind_of(class: &str, entity: &Entity, place: DAffine3) -> Option<Kind> {
    if let Some(goal) = Mission::of(class, entity) {
        return Some(Kind::Mission(goal));
    }
    if let Some(sand) = Sand::of(class, entity) {
        return Some(Kind::Sand(sand));
    }
    Some(match class {
        // They are neither people nor things: `turrets` and `cameras` think for them.
        _ if FIXED.contains(&class) || class == FINDER => Kind::Other,
        "npc_maker" | "npc_template_maker" | sand::MAKER => Kind::Spawner(Spawner::new(entity)),
        squad::MANAGER => Kind::Manager(Manager::new(entity)),
        BODIES => Kind::Bodies(entity.number("maxragdollcount").unwrap_or(-1.0)),
        "ai_relationship" => {
            Kind::Relation(Relation::of(entity)?, entity.whole("StartActive") == 1)
        }
        _ => Kind::Enemy(Box::new(Enemy::new(
            breed(&fighter(entity))?,
            entity,
            place,
        ))),
    })
}

/// Where a straight way meets a box, as a share of the way.
pub(crate) fn crosses([min, max]: [DVec3; 2], from: DVec3, way: DVec3) -> Option<f64> {
    // Nothing is divided by zero, and nobody notices the difference.
    let way = way + DVec3::splat(1e-9);
    let [a, b] = [min, max].map(|corner| (corner - from) / way);
    let (enter, leave) = (a.min(b).max_element(), a.max(b).min_element());
    (enter <= leave && enter <= 1.0 && leave >= 0.0).then_some(enter.max(0.0))
}

fn do_touch(a: [DVec3; 2], b: [DVec3; 2], reach: f64) -> bool {
    a[0].cmple(b[1] + reach).all() && b[0].cmple(a[1] + reach).all()
}

fn box_of_body(body: Body, feet: DVec3) -> [DVec3; 2] {
    let side = DVec3::new(body.width / 2.0, body.width / 2.0, 0.0);
    [feet - side, feet + side + DVec3::Z * body.height]
}

/// When these events happen, as shares of the time.
fn events<'a>(pace: &'a Pace, wanted: &'a [&str]) -> impl Iterator<Item = f64> + 'a {
    let own = pace.events.iter();
    let own = own.filter(|(_, name)| wanted.contains(&&**name));
    own.map(|(time, _)| *time)
}

impl Game {
    /// A citizen whom the map gives a weapon fights with it from now on.
    pub(crate) fn arm(&mut self, id: Id, weapon: &str) {
        let object = &self.objects[&id];
        let mark = armed_mark(object.entity, weapon);
        let entities = self.entities.clone();
        let is_it = |own: &Entity| own.get(PATTERN) == Some(mark.as_bytes());
        let Some(number) = entities.iter().position(is_it) else {
            return;
        };
        let Some(Kind::Enemy(mut enemy)) = kind_of(&object.class, &entities[number], object.place)
        else {
            return;
        };
        self.halt(id);
        let object = self.objects.get_mut(&id).expect("it is there");
        object.entity = number;
        self.enroll(id, &mut enemy);
        let object = self.objects.get_mut(&id).expect("it is there");
        object.kind = Kind::Enemy(enemy);
        self.acting.insert(id);
    }

    /// What the text of a new enemy asks for besides its place.
    pub(crate) fn enroll(&mut self, id: Id, enemy: &mut Enemy) {
        let entity = self.objects[&id].entity;
        let relations = self.entities[entity].text("relationship");
        self.relate(id, &relations);
        if let Mind::Police(officer) = &enemy.mind {
            self.empty_hands(id, !officer.is_drawn());
        }
        if enemy.breed.class == antlion::CLASS {
            let skin = (self.random() * f64::from(SKINS_OF_ANTLIONS)) as i32;
            let object = self.objects.get_mut(&id).expect("it is new");
            object.skin.get_or_insert(skin);
        }
        // Not all of them look around in the same step.
        enemy.senses.next = self.now + u64::from(id) % steps(LOOKS_EVERY);
    }

    /// Does something while the walls are there that hold somebody like that.
    pub(crate) fn with_walls_for<T>(&mut self, who: Who, act: impl FnOnce(&mut Self) -> T) -> T {
        let before = self.world.set_who(who);
        let result = act(self);
        self.world.set_who(before);
        result
    }

    /// Does something while the walls are there that hold an enemy, if it is one that goes somewhere, and
    /// not those that hold only the player.
    pub(crate) fn past_player_walls<T>(&mut self, id: Id, act: impl FnOnce(&mut Self) -> T) -> T {
        // A barnacle does not go anywhere, but it moves the player.
        let class = self.objects.get(&id).map(|object| &object.class[..]);
        let goes = class.is_some_and(|own| breed(own).is_some() && own != "npc_barnacle");
        self.with_walls_for(if goes { Who::Person } else { Who::Player }, act)
    }

    /// One step of what an enemy wants. Where its errands lead it `people` takes care of afterwards.
    pub(crate) fn think(&mut self, id: Id, enemy: &mut Enemy, player: &mut Player) {
        self.past_player_walls(id, |game| game.decide_step(id, enemy, player));
    }

    fn decide_step(&mut self, id: Id, enemy: &mut Enemy, player: &mut Player) {
        if enemy.breed.class == TARGET {
            return;
        }
        if enemy.corpse.is_some() {
            self.lie(id, enemy, player);
            return;
        }
        match enemy.breed.class {
            "npc_combine_s" => self.sound_steps(id, soldiers::STEPS),
            "npc_metropolice" => self.sound_steps(id, police::STEPS),
            _ => {}
        }
        let mut mind = std::mem::replace(&mut enemy.mind, Mind::Stands);
        if let Mind::Police(officer) = &mut mind
            && officer.rope.is_some()
        {
            self.slide_down(id, enemy, officer, player);
            enemy.mind = mind;
            if std::mem::take(&mut enemy.is_lost) {
                self.remove(id, false);
            }
            return;
        }
        // His car leads him all the time.
        let is_driver = matches!(mind, Mind::Driver(_));
        enemy.mind = mind;
        if !is_driver && (self.is_led(id) || self.is_stepping_aside(id)) {
            // It goes on with its own movement afterwards.
            enemy.is_new |= !enemy.shows.is_empty();
            self.aim_gun(id, None);
            return;
        }
        if self.is_asleep(id, enemy, player) {
            return;
        }
        self.sense(id, enemy, player);
        let mut mind = std::mem::replace(&mut enemy.mind, Mind::Stands);
        let is_stunned = self.now < enemy.stunned;
        match &mut mind {
            Mind::Barnacle(tongue) => self.hang(id, enemy, tongue, player),
            Mind::Manhack(flight) => self.hover(id, enemy, flight, player),
            Mind::Helicopter(chopper) => self.fly_chopper(id, enemy, chopper, player),
            Mind::Driver(driver) => self.man_apc(id, enemy, driver, player),
            Mind::Dropship(ship) => self.fly_dropship(id, enemy, ship, player),
            Mind::Gunship(gunship) => self.fly_gunship(id, enemy, gunship, player),
            Mind::Scanner(eye) => self.scan(id, enemy, eye, player),
            Mind::Sniper(sniper) => self.snipe(id, enemy, sniper, player),
            Mind::Strider(strider) => self.walk_strider(id, enemy, strider, player),
            _ if is_stunned => {}
            Mind::Fast(runner) => self.sprint(id, enemy, runner, player),
            Mind::Headcrab(crab) => self.creep(id, enemy, crab, player),
            Mind::Zombie(zombie) => self.shamble(id, enemy, zombie, player),
            Mind::Antlion(lion) => self.swarm(id, enemy, lion, player),
            Mind::Guard(guard) => self.prowl(id, enemy, guard, player),
            Mind::Police(officer) => {
                self.patrol(id, enemy, officer, player);
                self.talk_over(id, enemy, officer);
            }
            Mind::Stands | Mind::Finder(_) => {}
        }
        enemy.mind = mind;
        if std::mem::take(&mut enemy.is_lost) {
            self.remove(id, false);
        } else if enemy.corpse.is_none() && !is_stunned && std::mem::take(&mut enemy.is_new) {
            self.act_like(id, enemy.shows);
        }
    }

    /// Lets an enemy begin a movement, also if it shows that one already. Without a name it stands.
    fn show_anew(&self, enemy: &mut Enemy, movement: &'static str) {
        enemy.shows = movement;
        enemy.since = self.now;
        enemy.is_new = true;
    }

    fn keep_showing(&self, enemy: &mut Enemy, movement: &'static str) {
        if enemy.shows != movement {
            self.show_anew(enemy, movement);
        }
    }

    /// Changes the parts of the model of an enemy.
    fn dress(&mut self, id: Id, parts: Option<&'static str>) {
        let now = self.now;
        if let Some(object) = self.objects.get_mut(&id) {
            object.movement = parts.map(|parts| (parts.to_owned(), now));
        }
    }

    /// How long a movement takes, in steps.
    fn length_of(&self, id: Id, movement: &str, usual: f64) -> u64 {
        let own = self.pace(id, movement).map(|pace| pace.seconds);
        let own = own.filter(|seconds| *seconds > 0.0).unwrap_or(usual);
        steps(own).max(1)
    }

    /// Whether one of these events happens in this step of the movement that an enemy shows.
    /// `usual` is its second if the movement has none of them.
    fn happens(&self, id: Id, enemy: &Enemy, wanted: &[&str], usual: f64) -> bool {
        let pace = self.pace(id, enemy.shows);
        if !pace.is_some_and(|pace| pace.seconds > 0.0 && events(pace, wanted).next().is_some()) {
            return self.now - enemy.since == steps(usual).max(1);
        }
        let loops = pace.is_some_and(|pace| pace.loops);
        let shown = self.circles(id, enemy.shows, enemy.since, loops);
        shown
            .is_some_and(|(pace, times)| events(pace, wanted).any(|time| Pace::is_due(time, times)))
    }

    /// What is heard of the feet of somebody who walks: events of the walk and their sounds.
    fn sound_events(&mut self, id: Id, sounds: &[(&str, &str)]) {
        for (event, sound) in sounds {
            let is_due = self.steps_of(id).is_some_and(|(pace, times)| {
                events(pace, &[event]).any(|time| Pace::is_due(time, times))
            });
            if is_due {
                self.utter(id, sound);
            }
        }
    }

    fn utter(&mut self, id: Id, name: &str) {
        self.tell(id, Event::Plays(name.to_owned()));
    }

    /// One of several, if there are any.
    fn utter_one(&mut self, id: Id, names: &[&str]) {
        match names {
            [] => {}
            [name] => self.utter(id, name),
            _ => {
                let one = (self.random() * names.len() as f64) as usize;
                self.utter(id, names[one]);
            }
        }
    }

    /// Lets these sounds go on, and no others.
    fn hum(&mut self, id: Id, enemy: &mut Enemy, wanted: &'static [&'static str]) {
        let before = std::mem::replace(&mut enemy.hums, wanted);
        for name in before.iter().filter(|name| !wanted.contains(name)) {
            self.tell(id, Event::Quiet((*name).to_owned()));
        }
        for name in wanted.iter().filter(|name| !before.contains(name)) {
            self.tell(id, Event::Hums((*name).to_owned()));
        }
    }

    pub(crate) fn tell_enemy(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        input: &str,
        parameter: &str,
        activator: Id,
    ) -> bool {
        if enemy.corpse.is_some() {
            return true;
        }
        match (input, &mut enemy.mind) {
            ("sethealth", _) => {
                if let Some(health) = number(parameter) {
                    enemy.health = Some(health);
                    if health <= 0.0 {
                        let blow = Blow {
                            amount: 1.0,
                            kind: 0,
                            from: None,
                            at: None,
                            by: activator,
                        };
                        self.end(id, enemy, blow);
                    }
                }
            }
            ("setrelationship", _) => self.relate(id, parameter),
            ("wake", _) => self.wake(id, enemy),
            ("unpack", Mind::Manhack(flight)) => flight.unpack(),
            ("droptongue", Mind::Barnacle(tongue)) => tongue.drop_down(),
            ("enablemanhacktoss", Mind::Police(_)) => enemy.flags &= !police::KEEPS_MANHACK,
            ("setsquad", _) => self.set_squad(id, enemy, parameter),
            ("removefromplayersquad", _) => self.set_squad(id, enemy, ""),
            ("setcommandable", _) => enemy.flags &= !squad::IS_DEAF,
            ("setmedicon", Mind::Police(_)) => enemy.flags |= helping::IS_MEDIC,
            ("setmedicoff", Mind::Police(_)) => enemy.flags &= !helping::IS_MEDIC,
            ("setammoresupplieron", Mind::Police(_)) => enemy.flags |= helping::HAS_AMMO,
            ("setammoresupplieroff", Mind::Police(_)) => enemy.flags &= !helping::HAS_AMMO,
            ("perfectaccuracyon", Mind::Police(officer)) => officer.is_exact = true,
            ("perfectaccuracyoff", Mind::Police(officer)) => officer.is_exact = false,
            ("ignoredangersounds", Mind::Police(officer)) => {
                officer.ignore_dangers(self.now, parameter);
            }
            ("beginrappel", Mind::Police(officer)) => {
                officer.rope = officer.rope.map(|_| Rope::Slides);
            }
            (_, Mind::Antlion(lion)) => return lion.tell(input, parameter),
            ("omniscienton", Mind::Gunship(_)) => enemy.flags |= helicopter::KNOWS_PLAYER,
            ("omniscientoff", Mind::Gunship(_)) => enemy.flags &= !helicopter::KNOWS_PLAYER,
            (_, Mind::Driver(driver)) => return self.tell_driver(id, driver, input, parameter),
            (_, Mind::Dropship(ship)) => {
                return self.tell_dropship(id, ship, input, parameter);
            }
            (_, Mind::Gunship(gunship)) => {
                return self.tell_gunship(id, gunship, input, parameter);
            }
            (_, Mind::Helicopter(chopper)) => {
                return self.tell_chopper(id, chopper, input, parameter);
            }
            (_, Mind::Guard(guard)) => return guard.tell(input, parameter),
            ("equipmine", Mind::Scanner(_)) => self.equip_mine(id),
            ("deploymine", Mind::Scanner(_)) => {
                if self.deploy_mine(id) {
                    self.utter(id, scanner::DEPLOYS);
                }
            }
            (_, Mind::Scanner(eye)) => return self.tell_scanner(eye, input, parameter, activator),
            (_, Mind::Sniper(sniper)) => return self.tell_sniper(sniper, input, parameter),
            (_, Mind::Strider(strider)) => {
                return self.tell_strider(id, strider, input, parameter);
            }
            _ => return false,
        }
        true
    }

    // Harm.

    /// What a push with the gravity gun takes from somebody (`docs/behaviour/weapons.md`, 4.6).
    pub(crate) fn harm_of_pulse(&self, enemy: &Enemy) -> f64 {
        match enemy.breed.class {
            class if class.starts_with("npc_headcrab") => self.full_health(enemy) * PULSE_TAKES,
            _ => PULSE_HARM,
        }
    }

    pub(crate) fn health_of(&self, enemy: &Enemy) -> f64 {
        enemy.health.unwrap_or_else(|| self.full_health(enemy))
    }

    fn full_health(&self, enemy: &Enemy) -> f64 {
        let (name, usual) = enemy.breed.health;
        if enemy.breed.class == "npc_metropolice" && enemy.flags & IS_WEAK != 0 {
            return WEAK_HEALTH;
        }
        match skill(&self.arms.skill, name) {
            health if health > 0.0 => health,
            _ => usual,
        }
    }

    /// What a bullet of the player does to the part of an enemy that it meets: how much harm, and of
    /// what kind.
    pub(crate) fn on_part(&self, strike: &Strike, amount: f64, kind: u32) -> (f64, u32) {
        let enemy = strike.thing.filter(|(id, _)| self.is_living_enemy(*id));
        let groups = enemy.and_then(|(_, entity)| self.arms.groups.get(&entity));
        let groups = groups.filter(|_| strike.is_bullet);
        let (part, more) = match groups.and_then(|groups| groups.get(strike.piece)) {
            Some(1) => ("sk_npc_head", harm::HEAD),
            Some(2) => ("sk_npc_chest", 0),
            Some(3) => ("sk_npc_stomach", 0),
            Some(4 | 5) => ("sk_npc_arm", 0),
            Some(6 | 7) => ("sk_npc_leg", 0),
            _ => return (amount, kind),
        };
        (amount * skill(&self.arms.skill, part), kind | more)
    }

    /// Whether somebody is an enemy of the player, who does not let the player pass.
    pub(crate) fn fights_player(&self, id: Id) -> bool {
        let breed = breed(&self.objects[&id].class);
        breed.is_some_and(|breed| self.feels(id, breed, PLAYER) == Feeling::Hates)
    }

    /// All enemies that live and can be seen: class, and the part of the body that has to be free, with
    /// the middle of its lower side. Feet may be a little inside of a step.
    pub fn enemies(&self) -> impl Iterator<Item = (Id, &'static str, DVec3, Body)> {
        self.people.iter().filter_map(|id| {
            let object = &self.objects[id];
            let breed = breed(&object.class).filter(|own| own.side != Side::Ally);
            let breed = breed.filter(|_| object.is_visible)?;
            let feet = breed.feet(object.place.translation);
            let Body { width, height } = breed.body;
            let (lift, width) = match height - STEP_OF_PEOPLE {
                _ if breed.below > 0.0 => (0.0, width),
                left if left > 0.0 => (STEP_OF_PEOPLE, width),
                // Only the middle of somebody who is that low.
                _ => (1.0, FEET.width),
            };
            let height = height - lift;
            Some((
                *id,
                breed.class,
                feet + DVec3::Z * lift,
                Body { width, height },
            ))
        })
    }

    /// The health of a living enemy. For tests.
    pub fn health_left(&self, id: Id) -> Option<f64> {
        match &self.objects.get(&id)?.kind {
            Kind::Enemy(enemy) => Some(self.health_of(enemy)),
            _ => None,
        }
    }

    /// Whom an enemy fights now. For tests.
    pub fn foe_of(&self, id: Id) -> Option<Id> {
        match &self.objects.get(&id)?.kind {
            Kind::Enemy(enemy) => enemy.senses.foe.map(|foe| foe.id),
            _ => None,
        }
    }

    /// Whether somebody fights now.
    pub(crate) fn has_foe(&self, id: Id) -> bool {
        matches!(&self.objects[&id].kind, Kind::Enemy(enemy) if enemy.senses.foe.is_some())
    }

    pub(crate) fn is_enemy(&self, id: Id) -> bool {
        breed(&self.objects[&id].class).is_some()
    }

    /// The first point that somebody shall shoot at on the way of a bullet, no farther than this. Returns
    /// whether it stops the bullet.
    fn hit_target(
        &mut self,
        id: Id,
        enemy: &Enemy,
        [from, way]: [DVec3; 2],
        far: f64,
        blow: Blow,
    ) -> bool {
        let half = DVec3::splat(TARGET_WIDTH / 2.0);
        let near = self.targets.iter().filter_map(|target| {
            let place = self.objects[target].place.translation;
            let share = crosses([place - half, place + half], from, way)?;
            let is_met = share * way.length() < far && self.hates(id, enemy, *target);
            is_met.then_some((share, *target))
        });
        let Some((_, target)) = near.min_by(|a, b| a.0.total_cmp(&b.0)) else {
            return false;
        };
        let flags = self.entities[self.objects[&target].entity].flags();
        self.hurt(target, blow);
        flags & IS_NOT_SOLID == 0
    }

    /// What somebody is who can be fought. A citizen has to have a gun for that.
    fn breed_of(object: &Object) -> Option<&'static Breed> {
        match &object.kind {
            Kind::Enemy(own) => Some(own.breed),
            _ => breed(&object.class),
        }
    }

    /// Whether somebody holds on to a wall now, or leaps down from one.
    pub(crate) fn climbs(&self, id: Id) -> bool {
        matches!(&self.objects[&id].kind, Kind::Enemy(enemy)
            if matches!(&enemy.mind, Mind::Fast(runner) if runner.climbs())
                || matches!(&enemy.mind, Mind::Police(officer) if officer.does == police::Does::Leaps))
    }

    /// Whether somebody is an enemy that lives.
    pub(crate) fn is_living_enemy(&self, id: Id) -> bool {
        let is_there = self.people.contains(&id) || self.targets.contains(&id);
        is_there && matches!(self.objects[&id].kind, Kind::Enemy(_))
    }

    /// Whether something heavy kills him instead of stopping at him: enemies of the player, but nobody whom a
    /// scene needs and nobody whom things do not hurt (`docs/behaviour/weapons.md`, 4.6).
    pub(crate) fn falls_under_things(&self, id: Id) -> bool {
        let Some(Kind::Enemy(enemy)) = self.objects.get(&id).map(|own| &own.kind) else {
            return false;
        };
        self.feels(id, enemy.breed, PLAYER) == senses::Feeling::Hates
            && !self.is_scripted(id)
            && self.share_of_hits(id) > 0.0
    }

    /// The same for whatever others can fight.
    pub(crate) fn can_be_fought(&self, id: Id) -> bool {
        self.is_living_enemy(id) || self.is_turret_up(id)
    }

    /// Harms an enemy. Returns whether that was its end.
    pub(crate) fn wound(&mut self, id: Id, enemy: &mut Enemy, mut blow: Blow) -> bool {
        let is_friendly = self.is_ally(enemy) && blow.by == PLAYER;
        // His medicine helps against poison (`docs/behaviour/way-ravenholm.md`, 3.4).
        // Our choice: he may shoot at a canister beside him.
        let is_own = blow.by == id && blow.kind & harm::BLAST != 0;
        let is_harmless = blow.kind & harm::POISON != 0 || is_own;
        let is_harmless = is_grigori(enemy) && is_harmless;
        let is_friendly = is_friendly && !self.hates(id, enemy, PLAYER);
        if enemy.corpse.is_some() || is_friendly || is_harmless {
            return false;
        }
        let is_target = enemy.breed.class == TARGET;
        if is_target && enemy.flags & IS_INVULNERABLE != 0 {
            return false;
        }
        if matches!(enemy.mind, Mind::Driver(_) | Mind::Dropship(_)) {
            return false;
        }
        if let Mind::Helicopter(chopper) = &enemy.mind
            && !Self::hurts_chopper(chopper, blow)
        {
            return false;
        }
        if matches!(enemy.mind, Mind::Gunship(_)) {
            let mut mind = std::mem::replace(&mut enemy.mind, Mind::Stands);
            if let Mind::Gunship(gunship) = &mut mind {
                self.wound_gunship(id, gunship, enemy, blow);
            }
            enemy.mind = mind;
            return false;
        }
        if matches!(enemy.mind, Mind::Strider(_)) {
            let mut mind = std::mem::replace(&mut enemy.mind, Mind::Stands);
            if let Mind::Strider(strider) = &mut mind {
                self.wound_strider(id, enemy, strider, blow);
            }
            enemy.mind = mind;
            return false;
        }
        if blow.by == PLAYER {
            blow.amount *= self.difficulty.share_for_enemy(blow.kind, &self.arms.skill);
        }
        if let Mind::Antlion(lion) = &enemy.mind {
            let Some(felt) = lion.feels(blow, self.now - enemy.since) else {
                return false;
            };
            blow = felt;
            // The player shoots at his own ones by mistake.
            if blow.by == PLAYER && blow.kind & harm::BULLET != 0 && self.are_antlions_friends() {
                blow.amount /= 2.0;
            }
        }
        if let Mind::Guard(guard) = &enemy.mind
            && (guard.is_below() || guard.is_dying())
        {
            return false;
        }
        if let Some(most) = takes_at_most(enemy)
            && !self.may_hurt_companion(id, enemy, &mut blow, most)
        {
            return false;
        }
        self.fire(id, "OnDamaged", "", blow.by);
        if blow.by == PLAYER {
            self.fire(id, "OnDamagedByPlayer", "", blow.by);
        }
        let feet = enemy.breed.feet(self.objects[&id].place.translation);
        let push = push_of(&blow, feet + DVec3::Z * enemy.breed.body.height / 2.0);
        if self.now > enemy.push.0 + steps(PUSHES_COUNT_FOR) {
            enemy.push = (self.now, DVec3::ZERO);
        }
        enemy.push.1 += push;
        let full = self.full_health(enemy);
        let before = enemy.health.unwrap_or(full);
        let is_enough = blow.kind & harm::CLUB != 0 && enemy.breed.dies_of_club;
        let left = if is_enough { 0.0 } else { before - blow.amount };
        enemy.health = Some(left);
        if blow.kind & harm::HEAD != 0 {
            // shortcut: all pellets of a shot count if one of them has met the head. Give each part its own
            // blow when that is seen.
            let is_shot = blow.kind & harm::BULLET != 0;
            let more = is_shot.then(|| skill(&self.arms.skill, "sk_npc_head"));
            enemy.head += blow.amount / more.unwrap_or(1.0).max(1.0);
        }
        if before > full / 2.0 && left <= full / 2.0 {
            self.fire(id, "OnHalfHealth", "", blow.by);
        }
        if matches!(enemy.mind, Mind::Helicopter(_)) {
            // It ends when it has fallen down.
            return self.feel_chopper(id, enemy, left / full, blow.by);
        }
        if left <= 0.0 {
            if !self.begin_death(id, enemy) {
                self.end(id, enemy, blow);
            }
            return true;
        }
        self.wake(id, enemy);
        self.feel_blow(id, enemy, blow);
        let every = if blow.kind & harm::FIRE != 0 {
            BURNS_CRYING
        } else {
            PAIN_EVERY
        };
        let is_calm = |last: u64| self.now >= last + steps(every);
        if enemy.last_pain.is_none_or(is_calm) {
            enemy.last_pain = Some(self.now);
            self.utter_one(id, enemy.breed.pain);
            self.cry(id, enemy, &blow, left / full);
        }
        let mut mind = std::mem::replace(&mut enemy.mind, Mind::Stands);
        if let Mind::Manhack(flight) = &mut mind {
            self.knock(id, enemy, flight, blow);
        }
        if let Mind::Headcrab(crab) = &mut mind {
            crab.is_struck(self.objects[&id].place.translation, blow);
        }
        if let Mind::Fast(runner) = &mut mind {
            runner.strike(blow);
        }
        if let Mind::Antlion(lion) = &mut mind {
            lion.is_struck(self.objects[&id].place.translation, blow);
        }
        if let Mind::Guard(guard) = &mut mind {
            guard.is_struck(blow);
        }
        if let Mind::Scanner(eye) = &mut mind
            && left < full * DIVES_BELOW
        {
            self.begin_dive(id, eye, blow.by);
        }
        let flinches = enemy.breed.flinches;
        if let Mind::Police(officer) = &mut mind {
            officer.is_hurt();
            officer.feels_shot(&blow, self.now);
        }
        // Whoever crouches has no movement for it.
        let heavy = match enemy.breed.class {
            "npc_poisonzombie" => POISON_FLINCHES,
            _ => full * HEAVY_SHARE,
        };
        let is_heavy = blow.amount > heavy && !enemy.is_low;
        if is_heavy && !flinches.is_empty() && !self.is_led(id) {
            let own = flinches[(self.random() * flinches.len() as f64) as usize];
            self.halt(id);
            enemy.stunned = self.now + self.length_of(id, own, FLINCH);
            self.act_like(id, own);
            match &mut mind {
                Mind::Zombie(zombie) => zombie.stop(),
                Mind::Police(officer) => officer.stop(),
                _ => {}
            }
            // It looks for its way again.
            enemy.seeks = self.now;
            // It goes on with this afterwards.
            enemy.is_new = true;
        }
        enemy.mind = mind;
        false
    }

    /// It has been in water for too long. Returns whether that was its end.
    fn drown(&mut self, id: Id, enemy: &mut Enemy) -> bool {
        let blow = Blow {
            amount: f64::MAX,
            kind: harm::DROWNING,
            from: None,
            at: None,
            by: id,
        };
        self.wound(id, enemy, blow)
    }

    /// An enemy dies (2.5).
    fn end(&mut self, id: Id, enemy: &mut Enemy, blow: Blow) {
        self.fire(id, "OnDeath", "", blow.by);
        self.leave_squad(id, enemy);
        self.deploy_mine(id);
        if enemy.breed.class == TARGET {
            self.remove(id, false);
            return;
        }
        self.hum(id, enemy, &[]);
        let dissolves = blow.kind & harm::DISSOLVE != 0;
        if dissolves && enemy.breed.side == Side::Police && enemy.breed.body == HUMAN {
            self.utter(id, balls::SCREAMS);
        } else {
            self.utter_one(id, enemy.breed.death);
        }
        self.report_death(id, enemy, blow.by, dissolves);
        self.leaders.remove(&id);
        if let Mind::Police(officer) = &mut enemy.mind {
            self.let_rope_fall(id, officer);
        }
        if enemy.breed.class == "npc_fastzombie" {
            self.anger_the_fast(id);
        }
        self.set_solid(id, false);
        let velocity = enemy.flyer.as_ref().map(Player::velocity);
        let velocity = velocity.unwrap_or_else(|| self.walks(id));
        if dissolves {
            for share in [0.2, 0.5, 0.8] {
                let height = DVec3::Z * enemy.breed.body.height * share;
                let feet = enemy.breed.feet(self.objects[&id].place.translation);
                self.sparks.push((feet + height, DVec3::Z, self.now));
            }
        }
        if dissolves
            || self.cut_through(id, enemy, &blow, velocity)
            || self.burst_antlion(id, enemy, &blow)
        {
            self.release(id);
            self.drop_belongings(id, enemy);
            self.remove(id, false);
            return;
        }
        if enemy.breed.class == "npc_barnacle" {
            let place = self.jaws_of(id);
            let effect = particles::VOMIT;
            self.tell(id, Event::Sprays { effect, place });
        }
        let bursts = enemy.breed.class == "npc_manhack" && blow.kind & manhack::BURSTS != 0;
        let is_limp = !bursts && self.fall(id, velocity, &blow, enemy.push.1);
        // Its scene and its script go on without it.
        let person = self.persons.remove(&id);
        if person.is_some_and(|person| person.speaks_until > self.now) {
            self.tell(id, Event::Hushes);
        }
        // Whatever hangs on its tongue falls.
        self.release(id);
        self.people.remove(&id);
        self.pushed.remove(&id);
        self.detach(id);
        self.drop_belongings(id, enemy);
        self.drop_grenade(id, enemy, blow.by);

        let object = self.objects.get_mut(&id).expect("it has just died");
        // No signal and no script finds it any more, unless the map needs it.
        let stays = enemy.breed.class == guard::CLASS && enemy.flags & guard::STAYS != 0;
        if !stays {
            self.names.remove(&(std::mem::take(&mut object.name), id));
        }
        object.class = "corpse".to_owned();
        object.told.tongue = None;
        object.held_at = Some(0.0);
        let stood = object.place;
        let mut corpse = Corpse {
            died: self.now,
            stood,
            axis: None,
            fall: Some(0.0),
            is_surplus: false,
            goes: None,
        };
        match enemy.breed.class {
            "npc_barnacle" => {
                // It stays where it hangs.
                corpse.fall = None;
                let own = if self.random() < 0.5 {
                    "death"
                } else {
                    "death2"
                };
                self.act_like(id, own);
            }
            "npc_manhack" if bursts => {
                let object = self.objects.get_mut(&id).expect("as above");
                object.is_visible = false;
                corpse.goes = Some(self.now + steps(CORPSE_GOES));
            }
            class => {
                match class {
                    "npc_manhack" => self.dress(id, None),
                    class if headwater_world::enemies::crab_of(class).is_some() => {
                        self.leave_crab(id, enemy, blow);
                    }
                    _ => {}
                }
                if is_limp {
                    corpse.fall = None;
                } else {
                    corpse.axis = Some(self.topples_around(enemy.breed.body, stood, blow));
                }
            }
        }
        enemy.corpse = Some(corpse);
        enemy.flyer = None;
        self.forget_relations_of(id);
        if !stays {
            self.lay_among_corpses(id, enemy.flags & LEAVES_NO_CORPSE != 0);
        }
    }

    /// A blade or a large explosion tears somebody in two who dies of it (12.5): both halves lie there,
    /// or the upper one crawls on. `false` if that does not happen, or cannot.
    fn cut_through(&mut self, id: Id, enemy: &mut Enemy, blow: &Blow, velocity: DVec3) -> bool {
        let is_blade = blow.kind & harm::BLADE != 0;
        let is_blast = blow.kind & harm::BLAST != 0 && blow.amount > BLAST_CUTS;
        let class = enemy.breed.class;
        let entities = self.entities.clone();
        let half = |which: &str| half_of(class, which, &entities);
        let (Some(legs), Some(torso)) = (half(LEGS), half(TORSO)) else {
            return false;
        };
        if !(is_blade || is_blast) || !self.has_room_to_fall() {
            return false;
        }
        let place = self.objects[&id].place;
        let height = blow.at.map_or(enemy.breed.body.height * CHEST, |at| {
            at.z - place.translation.z
        });
        // Whoever loses the legs goes on without them, but there is no such half of a fast one.
        let crawls = is_blade && height < HIPS && class == "npc_zombie";
        let is_crab_alive = self.is_crab_alive(id, enemy, blow);
        // The game may lack these models.
        if !self.make_half(id, enemy, legs, velocity) {
            return false;
        }
        let spray = Event::Sprays {
            effect: particles::TORN,
            place: place.translation + DVec3::Z * height,
        };
        self.tell(id, spray);
        if crawls && let Some(torso) = self.make("npc_zombie_torso", place) {
            let foe = enemy.senses.foe;
            let health = enemy.health.unwrap_or_default().max(TORSO_LIVES);
            self.with_kind(torso, |_, kind| {
                if let Kind::Enemy(own) = kind {
                    (own.health, own.senses.foe) = (Some(health), foe);
                    own.squad.clone_from(&enemy.squad);
                }
            });
        } else {
            let gets_away = is_crab_alive && self.leave_head(id);
            let bare = half(BARE_TORSO).filter(|_| gets_away);
            let up = DVec3::Z * TORSO_LIFTS;
            self.make_half(id, enemy, bare.unwrap_or(torso), velocity + up);
        }
        true
    }

    /// The body of a half falls from where that half of somebody is now.
    fn make_half(&mut self, id: Id, whole: &Enemy, number: usize, velocity: DVec3) -> bool {
        let entities = self.entities.clone();
        let place = self.objects[&id].place;
        let half = self.create(number, &entities[number], place);
        if !self.fall_as(half, id, velocity) {
            self.remove(half, false);
            return false;
        }
        let mut dead = Enemy::new(whole.breed, &entities[number], place);
        dead.flags = whole.flags & LEAVES_NO_CORPSE;
        dead.mind = Mind::Stands;
        dead.corpse = Some(Corpse {
            died: self.now,
            stood: place,
            axis: None,
            fall: None,
            is_surplus: false,
            goes: None,
        });
        let object = self.objects.get_mut(&half).expect("it was just made");
        object.kind = Kind::Enemy(Box::new(dead));
        object.class = "corpse".to_owned();
        self.acting.insert(half);
        self.lay_among_corpses(half, whole.flags & LEAVES_NO_CORPSE != 0);
        true
    }

    /// One more corpse. The map does not want those that are marked to lie for long.
    fn lay_among_corpses(&mut self, id: Id, is_marked: bool) {
        self.corpses.push_back((id, is_marked));
        let most = self.objects.values().find_map(|object| match object.kind {
            Kind::Bodies(most) => Some(most),
            _ => None,
        });
        self.thin_out_corpses(most.unwrap_or(-1.0));
    }

    /// If there are too many, the oldest ones go. `most`: of those that are marked, or less than 0 for the usual number.
    pub(crate) fn thin_out_corpses(&mut self, most: f64) {
        let most = if most < 0.0 {
            MOST_MARKED
        } else {
            most as usize
        };
        let surplus = self.corpses.len().saturating_sub(MOST_CORPSES);
        let marked = self.corpses.iter().filter(|(_, is_marked)| *is_marked);
        let too_many = marked.clone().count().saturating_sub(most);
        let doomed = self.corpses.iter().take(surplus);
        let doomed: BTreeSet<_> = doomed.chain(marked.take(too_many)).copied().collect();
        self.corpses.retain(|own| !doomed.contains(own));
        for (id, _) in doomed {
            self.with_kind(id, |game, kind| {
                if let Kind::Enemy(enemy) = kind
                    && let Some(corpse) = &mut enemy.corpse
                {
                    corpse.is_surplus = true;
                    game.acting.insert(id);
                }
            });
        }
    }

    /// What an enemy held and what the map gave it lies there now.
    fn drop_belongings(&mut self, id: Id, enemy: &Enemy) {
        let object = &self.objects[&id];
        let held = self.held_by(id);
        let weapon = held.map(|held| self.objects[&held].class.clone());
        let weapon = weapon.unwrap_or_default();
        let feet = enemy.breed.feet(object.place.translation);
        let middle = feet + DVec3::Z * enemy.breed.body.height / 2.0;
        let there = DAffine3::from_translation(middle);
        if let Some(held) = held {
            self.remove(held, false);
        }
        // The player never has the rifle.
        let is_dropped = enemy.flags & KEEPS_WEAPON == 0 && !self.is_ally(enemy);
        if weapon.starts_with("weapon_") && is_dropped {
            self.make(&weapon, there);
        }
        if enemy.flags & LEAVES_VIAL != 0 {
            self.make("item_healthvial", there);
        }
    }

    /// Away from the blow, or the nearest direction to that in which there is room.
    fn topples_around(&self, body: Body, stood: DAffine3, blow: Blow) -> DVec3 {
        let feet = stood.translation;
        let away = blow.from.map(|from| (feet - from).with_z(0.0));
        let away = away.and_then(DVec3::try_normalize);
        let away = away
            .unwrap_or_else(|| DQuat::from_rotation_z(yaw_of(&stood).to_radians()) * DVec3::NEG_X);
        let thin = Body {
            width: 8.0,
            height: 8.0,
        };
        let from = feet + DVec3::Z * 4.0;
        let turns = [0.0, 45.0, -45.0, 90.0, -90.0, 135.0, -135.0, 180.0_f64];
        let ways = turns.map(|turn| DQuat::from_rotation_z(turn.to_radians()) * away);
        let has_room = |way: &&DVec3| self.world.sweep(thin, from, **way * body.height).is_none();
        DVec3::Z.cross(*ways.iter().find(has_room).unwrap_or(&away))
    }

    /// One step of a corpse.
    fn lie(&mut self, id: Id, enemy: &mut Enemy, player: &Player) {
        let corpse = enemy.corpse.as_mut().expect("it is dead");
        let is_marked = enemy.flags & LEAVES_NO_CORPSE != 0;
        let place = self.objects[&id].place.translation;
        let passed = (self.now - corpse.died) as f64 * TICK.as_secs_f64();
        if corpse.goes.is_none() && self.now.is_multiple_of(steps(LOOKS_EVERY)) {
            let [hidden, seen] = MARKED_GOES;
            let is_due = is_marked && (corpse.is_surplus || passed >= seen);
            let may_go = corpse.is_surplus || is_marked && passed >= hidden;
            if is_due || may_go && !self.is_watched(place, player) {
                corpse.goes = Some(self.now + steps(CORPSE_GOES));
            }
        }
        if let Some(step) = corpse.goes {
            let left = step.saturating_sub(self.now);
            if left == 0 {
                self.corpses.retain(|(own, _)| *own != id);
                self.remove(id, false);
                return;
            }
            if let Some(object) = self.objects.get_mut(&id) {
                object.told.alpha = Some(left as f32 / steps(CORPSE_GOES) as f32);
            }
        }
        if let Some(speed) = &mut corpse.fall {
            let time = TICK.as_secs_f64();
            *speed += PLACEHOLDERS.gravity * time;
            let way = DVec3::NEG_Z * *speed * time;
            let thin = Body {
                width: 4.0,
                height: 4.0,
            };
            let hit = self.world.sweep(thin, corpse.stood.translation, way);
            let is_lost = self
                .world
                .bottom()
                .is_none_or(|bottom| corpse.stood.translation.z < bottom);
            corpse.stood.translation += way * hit.map_or(1.0, |hit| hit.share);
            if hit.is_some() || is_lost {
                corpse.fall = None;
            }
        }
        let share = (passed / TOPPLES).min(1.0);
        let place = corpse.axis.map(|axis| {
            // Faster and faster, and at the end it lies on its side and not in the floor.
            let angle = share * share * std::f64::consts::FRAC_PI_2;
            let lift = enemy.breed.body.width / 4.0 * angle.sin();
            let mut place = corpse.stood;
            place.matrix3 = glam::DMat3::from_axis_angle(axis, angle) * place.matrix3;
            place.translation.z += lift;
            place
        });
        if let Some(place) = place {
            self.shift(id, place);
        }
        let is_waiting = corpse.goes.is_some() || corpse.is_surplus || is_marked;
        if corpse.fall.is_none() && share >= 1.0 && !is_waiting {
            self.acting.remove(&id);
        }
    }

    // Moving.

    /// Moves a thing and all that hangs on it, whoever is there.
    fn shift(&mut self, id: Id, place: DAffine3) {
        let family = self.family(id, place);
        for (mover, place) in self.movers(&family) {
            self.world.put(mover, place);
        }
        self.take_places(&family);
    }

    /// The same, but not into the player. Returns whether it has moved.
    pub(crate) fn shift_past(&mut self, id: Id, place: DAffine3, player: &Player) -> bool {
        let before = self.objects[&id].place;
        let own = self.objects[&id].mover;
        let own = own.filter(|own| self.world.is_solid(*own) && !player.is_apart());
        if let Some(own) = own {
            self.world.put(own, place);
            let (body, feet) = (player.body(), player.feet());
            if self.world.meet(own, body, feet, DVec3::ZERO).is_some() {
                self.world.put(own, before);
                return false;
            }
        }
        self.shift(id, place);
        true
    }

    /// Does something as if the body of an enemy were not there: it is not in its own way.
    pub(crate) fn without<T>(&mut self, id: Id, act: impl FnOnce(&mut Self) -> T) -> T {
        let own = self.objects[&id].mover;
        let own = own.filter(|own| self.world.is_solid(*own));
        own.iter().for_each(|own| self.world.set_solid(*own, false));
        let result = act(self);
        own.iter().for_each(|own| self.world.set_solid(*own, true));
        result
    }

    /// The same for its flight: light things that it has pushed along do not stop it either.
    fn without_pushed<T>(&mut self, id: Id, act: impl FnOnce(&mut Self) -> T) -> T {
        let own = self.objects[&id].mover;
        let mut pushed = self.yielding();
        pushed.retain(|thing| own.is_some_and(|own| self.world.do_overlap(own, *thing)));
        let set = |game: &mut Self, is_solid: bool| {
            let pushed = pushed.iter();
            pushed.for_each(|thing| game.world.set_solid(*thing, is_solid));
        };
        set(self, false);
        let result = self.without(id, act);
        set(self, true);
        result
    }

    /// The nearest place in which a body fits, no farther than a step away and on the same side of
    /// every wall.
    fn room_near(&self, body: Body, feet: DVec3) -> Option<DVec3> {
        let middle = DVec3::Z * body.height / 2.0;
        let distances = [0.0, 1.0, 4.0, 8.0, 16.0, 24.0, 32.0];
        let places = distances.into_iter().flat_map(|distance| {
            let around = (0..8).map(move |n| {
                let angle = f64::from(n) * std::f64::consts::FRAC_PI_4;
                DVec3::new(angle.cos(), angle.sin(), 0.0) * distance
            });
            [DVec3::Z * distance].into_iter().chain(around)
        });
        let mut places = places.map(|aside| feet + aside);
        places.find(|place| {
            self.world.is_free(body, *place) && self.world.is_open(feet + middle, *place + middle)
        })
    }

    /// What moves an enemy through the air, where it is now. `None` if it is stuck in something. To be
    /// called within [`Self::without`].
    fn flyer(&self, enemy: &mut Enemy, feet: DVec3, gravity: f64) -> Option<Player> {
        if let Some(own) = enemy.flyer.take()
            && own.feet().distance(feet) < 1e-6
            && self.world.is_free(enemy.breed.body, feet)
        {
            return Some(own);
        }
        let body = enemy.breed.body;
        let numbers = Numbers {
            width: body.width,
            standing_height: body.height,
            crouched_height: body.height,
            gravity,
            // Whoever flies goes over nothing.
            step_height: 0.0,
            ..PLACEHOLDERS
        };
        Some(Player::new(numbers, self.room_near(body, feet)?))
    }

    /// One step through the air, with this yaw in degrees. `velocity` takes the place of the one that
    /// it has. Whoever has come down has a flyer on the floor.
    fn drift(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        (gravity, velocity): (f64, Option<DVec3>),
        yaw: f64,
        player: &Player,
    ) -> Way {
        let below = DVec3::Z * enemy.breed.below;
        let feet = self.objects[&id].place.translation - below;
        let moved = self.without_pushed(id, |game| {
            let mut flyer = game.flyer(enemy, feet, gravity)?;
            if let Some(velocity) = velocity {
                flyer.teleport(flyer.feet(), velocity, &game.world);
            }
            let (from, velocity) = (flyer.feet(), flyer.velocity());
            flyer.tick(&Controls::default(), &game.world);
            Some((flyer, from, velocity))
        });
        let Some((flyer, from, velocity)) = moved else {
            return Way::Blocked;
        };
        let (to, bottom) = (flyer.feet(), self.world.bottom());
        if bottom.is_none_or(|bottom| to.z < bottom) {
            // There is nothing below it.
            enemy.is_lost = true;
            return Way::Blocked;
        }
        if !self.shift_past(id, standing(yaw, to + below), player) {
            // It stays where it was.
            return Way::Player;
        }
        enemy.flyer = Some(flyer);
        let wanted = velocity * TICK.as_secs_f64();
        if (to - from).distance(wanted) > wanted.length() / 2.0 + 0.1 {
            Way::Blocked
        } else {
            Way::Free
        }
    }

    /// Where a place is from an enemy, in degrees to the left of its look.
    fn bearing(&self, id: Id, to: DVec3) -> f64 {
        let place = &self.objects[&id].place;
        let way = (to - place.translation).truncate();
        if way.length() < 1.0 {
            return 0.0;
        }
        shortest(way.to_angle().to_degrees() - yaw_of(place))
    }

    /// Turns a little towards a place, on the floor.
    fn face(&mut self, id: Id, to: DVec3, player: &mut Player) {
        let yaw = yaw_of(&self.objects[&id].place) + self.bearing(id, to);
        self.turn_farther(id, yaw, player);
    }

    /// Where its foe is, as far as it knows.
    fn target(&self, enemy: &Enemy, player: &Player) -> Option<DVec3> {
        let foe = enemy.senses.foe?;
        Some(if foe.is_seen {
            self.feet_of(foe.id, player)
        } else {
            foe.place
        })
    }

    /// Goes to a foe, or to where one may be, or stands there.
    fn approach(&mut self, id: Id, enemy: &mut Enemy, movement: &'static str, player: &mut Player) {
        let target = self.target(enemy, player);
        // He goes there when he has said that he has heard something.
        let speaks = self.speaks_until(id, &enemy.squad);
        if let Some(lead) = &mut enemy.senses.lead
            && lead.goes == self.now
        {
            lead.goes = speaks.unwrap_or(lead.goes);
        }
        let lead = enemy.senses.lead;
        let walked = lead.filter(|lead| lead.is_walked(self.now));
        let Some(to) = target.or(walked.map(|lead| lead.place)) else {
            // A walk that is left from a scene goes on.
            if self.own_goal(id).is_some() {
                self.halt(id);
            }
            self.keep_showing(enemy, enemy.calm);
            if let Some(lead) = lead {
                self.face(id, lead.place, player);
                self.follow_lead(id, enemy, false);
            }
            return;
        };
        let is_blocked = !self.go(id, enemy, to, movement, player);
        if is_blocked {
            self.keep_showing(enemy, enemy.calm);
            self.face(id, to, player);
        }
        if target.is_none() {
            self.follow_lead(id, enemy, is_blocked);
        }
    }

    /// Sends an enemy to a place, unless it is on its way there or has just looked for one. Returns
    /// whether it walks.
    fn go(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        to: DVec3,
        movement: &'static str,
        player: &Player,
    ) -> bool {
        let is_near = |a: DVec3, b: DVec3| a.distance(b) < FOLLOWS;
        enemy.detour.take_if(|[goal, ..]| !is_near(*goal, to));
        let next = enemy.detour.map_or(to, |[_, edge, _]| edge);
        let goal = self.own_goal(id);
        let is_on_its_way = goal.is_some_and(|goal| is_near(goal, next));
        if !is_on_its_way && self.now >= enemy.seeks && self.searched != self.now {
            self.searched = self.now;
            self.make_room(id, enemy, player);
            enemy.detour = None;
            self.send(id, id, to, movement, 0.0);
            let mut is_found = self.own_goal(id).is_some();
            let from = self.objects[&id].place.translation;
            if !is_found
                && self.is_ally(enemy)
                && let Some([edge, below]) = self.jump_on_the_way(from, to)
            {
                enemy.detour = Some([to, edge, below]);
                // The search in vain was for another place. After one the next begins farther away.
                self.persons.entry(id).or_default().vain = 0;
                self.send(id, id, edge, movement, 0.0);
                is_found = self.own_goal(id).is_some();
            }
            let pause = if is_found { SEEKS_EVERY } else { SEEKS_IN_VAIN };
            enemy.seeks = self.now + steps(pause);
        }
        let walks = self.own_goal(id).is_some();
        if walks {
            // Its legs show that already.
            (enemy.shows, enemy.is_new) = ("", false);
        }
        walks
    }

    /// Maps put some enemies a little into a wall. From there no way leads anywhere.
    fn make_room(&mut self, id: Id, enemy: &Enemy, player: &Player) {
        let mut place = self.objects[&id].place;
        if self.has_room(id, place.translation) {
            return;
        }
        let near = |game: &Self| {
            let walls = game.room_near(HUMAN, place.translation)?;
            game.floor_at(walls)
        };
        if let Some(feet) = self
            .without_people(|game| near(game))
            .filter(|_| enemy.breed.below == 0.0)
        {
            place.translation = feet;
            self.shift_past(id, place, player);
        }
    }

    /// The box around the player or an enemy.
    pub(crate) fn box_around(&self, who: Id, player: &Player) -> [DVec3; 2] {
        if who == PLAYER {
            return box_of_body(player.body(), player.feet());
        }
        self.box_of(who)
    }

    /// Whoever walks is heard, the farther the faster that is: as loud as the sound of the steps.
    pub(crate) fn hear_steps(&mut self, player: &Player) {
        let speed = player.velocity().truncate().length();
        if player.is_on_floor() && speed > STANDS_STILL {
            let share = (speed / LOUDEST_STEP).min(1.0);
            self.make_low_noise(Noise::Step, player.feet(), share);
        }
    }

    /// Whether a barnacle holds the player, who does not move alone then.
    pub(crate) fn holds_player(&mut self) -> bool {
        let is_held = self.leaders.contains_key(&PLAYER);
        self.falls_softly |= is_held;
        is_held
    }
}
