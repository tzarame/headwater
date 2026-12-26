//! What the physics has to know about a thing apart from its shape: how much it weighs, how rough it
//! is. How easily it breaks: `toughness`. Rules: `docs/behaviour/map-physics.md`, sections 1.2, 1.3, 2
//! and 6.3.

use glam::DVec3;
use headwater_files::Game;
use headwater_formats::Substance;
use headwater_formats::bsp::{Entity, Map};
use headwater_formats::keyvalues::{self, Pair, Value};
use headwater_formats::sound::Surfaces;

use crate::keep;
use crate::objects::{LIES, is_meant};
use crate::vehicles::{AIRBOAT, JEEP, MAGNET};
use crate::{enemies, items};

/// Classes whose things move by themselves when nothing holds them, apart from items.
const LOOSE: [&str; 10] = [
    AIRBOAT,
    JEEP,
    "prop_physics",
    "prop_physics_override",
    "func_physbox",
    "item_item_crate",
    enemies::ROLLER,
    enemies::HOPPER,
    enemies::FLOOR_TURRET,
    MAGNET,
];

/// The magnet of a crane, whatever its files and the map say, in kilograms (`docs/behaviour/vehicles.md`, 15.10).
const MASS_OF_MAGNET: f64 = 1000.0;
/// The letters of what sticks to it: metal and computers.
const MAGNETIC: [&str; 2] = ["M", "P"];

const SURFACES: &str = "scripts/surfaceproperties_manifest.txt";
const LARGEST_SCRIPT: u64 = 4 << 20;

/// Metres in a unit of the map (2.1).
const METRE: f64 = 0.0254;
/// `default` as the files of the game have it, for games without such files (2.3).
const FRICTION: f64 = 0.8;
const ELASTICITY: f64 = 0.25;
/// In kilograms per cubic metre.
const DENSITY: f64 = 2000.0;

/// The tables of the game.
#[derive(Default)]
pub struct Tables {
    surfaces: Surfaces,
}

/// Units, kilograms, seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matter {
    pub mass: f64,
    /// How many times harder it is to turn than its shape and mass tell.
    pub inertia: f64,
    pub damping: f64,
    pub spin_damping: f64,
    /// From 0 to 2.
    pub friction: f64,
    /// From 0 to 1.
    pub elasticity: f64,
    /// Of what it is made of, in kilograms per cubic metre. Only water asks for it: its mass has nothing to
    /// do with that (2.9).
    pub density: f64,
}
keep!(struct Matter { mass, inertia, damping, spin_damping, friction, elasticity, density });

/// Whether the things of a class are loose.
pub fn is_loose(class: &[u8]) -> bool {
    let class = String::from_utf8_lossy(class).to_ascii_lowercase();
    // Bait that lies there does not roll away, and the gravity gun does not take it (`weapons.md`, 4.8).
    let is_item = items::is_item(&class) && class != "weapon_bugbait";
    LOOSE.contains(&&*class) || is_item || class == items::GRENADE
}

/// `phys_convert`: a signal makes a loose thing of the one that it names (`docs/behaviour/way-eli-town.md`, 4).
pub const CONVERTER: &str = "phys_convert";

/// Whether a signal can make a loose thing of something in the map.
pub(crate) fn gets_loose(map: &Map, entity: &Entity) -> bool {
    let mut converters = map.entities.iter();
    converters.any(|own| {
        own.class().eq_ignore_ascii_case(CONVERTER.as_bytes())
            && is_meant(own.get("target").unwrap_or_default(), entity)
    })
}

impl Tables {
    /// Reads the tables if anything in the map needs them.
    pub fn load(game: &Game, map: &Map, warnings: &mut Vec<String>) -> Self {
        let falls = |class: &[u8]| class.eq_ignore_ascii_case(LIES);
        let converts = |class: &[u8]| class.eq_ignore_ascii_case(CONVERTER.as_bytes());
        let needs_them = |entity: &Entity| {
            let class = entity.class();
            is_loose(class) || falls(class) || converts(class) || enemies::is_fighter(entity)
        };
        if !map.entities.iter().any(needs_them) {
            return Self::default();
        }
        Self {
            surfaces: surfaces(game, warnings),
        }
    }

    /// What a loose thing is made of.
    pub fn matter(
        &self,
        entity: &Entity,
        substance: Option<&Substance>,
        pieces: &[Vec<DVec3>],
    ) -> Matter {
        let text = |key: &str| String::from_utf8_lossy(entity.get(key).unwrap_or_default());
        let number = |key: &str| entity.numbers::<1>(key).map(|[number]| f64::from(number));
        let scale = |key: &str| number(key).filter(|scale| *scale > 0.0).unwrap_or(1.0);
        let density = self.surfaces.number("default", "density");
        let density = density.unwrap_or(DENSITY).clamp(1.0, 1e5);
        let mut substance = substance.cloned().unwrap_or_else(|| Substance {
            // The box around it: this happens only in damaged maps.
            mass: (size(pieces).element_product() * METRE.powi(3) * density).max(1.0),
            ..Substance::default()
        });
        substance.change(&text("overridescript"));
        substance.mass *= scale("massscale");
        substance.inertia *= scale("inertiascale");
        if entity.class() == MAGNET.as_bytes() {
            substance.mass = MASS_OF_MAGNET;
        }
        self.of(&substance)
    }

    /// Whether it sticks to a magnet.
    pub(crate) fn is_magnetic(&self, substance: &Substance) -> bool {
        let letter = self.surfaces.letter(&substance.surface).unwrap_or_default();
        MAGNETIC.iter().any(|own| own.eq_ignore_ascii_case(letter))
    }

    /// The same for what nothing in the map changes.
    pub(crate) fn of(&self, substance: &Substance) -> Matter {
        let number = |key: &str, usual: f64| {
            let number = self.surfaces.number(&substance.surface, key);
            number.unwrap_or(usual)
        };
        Matter {
            mass: substance.mass.clamp(1e-3, 1e6),
            inertia: substance.inertia.clamp(1e-3, 1e3),
            damping: substance.damping,
            spin_damping: substance.spin_damping,
            friction: number("friction", FRICTION).clamp(0.0, 2.0),
            elasticity: number("elasticity", ELASTICITY).clamp(0.0, 1.0),
            // The lightest that a game has is 150, and what is lighter still would leap about in water.
            density: number("density", DENSITY).clamp(50.0, 1e5),
        }
    }
}

fn size(pieces: &[Vec<DVec3>]) -> DVec3 {
    let corners = || pieces.iter().flatten().copied();
    let min = corners().reduce(DVec3::min).unwrap_or_default();
    corners().reduce(DVec3::max).unwrap_or_default() - min
}

/// The kinds of surfaces of a game. A file that is missing or damaged costs only what it says.
pub(crate) fn surfaces(game: &Game, warnings: &mut Vec<String>) -> Surfaces {
    let mut surfaces = Surfaces::default();
    let mut warn = |name: &str, reason: String| {
        let warning = format!("{name}: {reason}");
        // Whoever needs them reads them, so it can happen twice.
        if !warnings.contains(&warning) {
            warnings.push(warning);
        }
    };
    let list = game.load(SURFACES, LARGEST_SCRIPT);
    let list = match list.and_then(|data| keyvalues::parse(&data)) {
        Ok(list) => list.pairs,
        Err(reason) => {
            warn(SURFACES, reason);
            return surfaces;
        }
    };
    for Pair { key, value, .. } in list.iter().flat_map(Pair::inside) {
        if let Value::Text(name) = value
            && key.eq_ignore_ascii_case("file")
        {
            let data = game.load(name, LARGEST_SCRIPT);
            if let Err(reason) = data.and_then(|data| surfaces.add(&data)) {
                warn(name, reason);
            }
        }
    }
    surfaces
}
