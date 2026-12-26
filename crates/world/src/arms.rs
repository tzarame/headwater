//! Weapons: what their scripts say, and how they move in the hands of the player.
//! `docs/behaviour/weapons.md`, sections 2 and 4.

use std::collections::HashMap;
use std::rc::Rc;

use glam::Affine3A;
use headwater_files::Game;
use headwater_formats::GamePath;
use headwater_formats::model::Handling;
pub use headwater_formats::weapon::{Script, Skill};

use crate::acting::Own;
use crate::marks::Table;
use crate::models::Model;
use crate::objects::{Choice, Shown};
use crate::panes::Teeth;
use crate::pose::{Library, Motion};
use crate::toughness::Toughness;

const SCRIPTS: &str = "scripts/weapon_manifest.txt";
const NUMBERS: &str = "cfg/skill.cfg";
const LARGEST_SCRIPT: u64 = 1 << 20;

/// Those that the engine can use, in lower case. Others lie where the map has them.
pub const USABLE: [&str; 11] = [
    "weapon_crowbar",
    "weapon_physcannon",
    "weapon_pistol",
    "weapon_357",
    "weapon_smg1",
    "weapon_ar2",
    "weapon_shotgun",
    "weapon_crossbow",
    "weapon_rpg",
    "weapon_frag",
    "weapon_bugbait",
];

/// How activities of the hands begin.
const OF_HANDS: [&str; 2] = ["act_vm_", "act_shotgun_"];

/// The pictures of a shot. One of them is shown each time (5.3).
pub(crate) const FLASHES: [&str; 4] = [
    "effects/muzzleflash1",
    "effects/muzzleflash2",
    "effects/muzzleflash3",
    "effects/muzzleflash4",
];
/// The same for weapons whose event calls it by this word (4.9): in the hands of the player, and of others.
pub(crate) const COMBINE: &str = "combine";
pub(crate) const FLASHES_OF_COMBINE: [&str; 2] =
    ["effects/combinemuzzle1_noz", "effects/combinemuzzle2_noz"];
pub(crate) const FLASHES_OF_SOLDIERS: [&str; 2] =
    ["effects/combinemuzzle1", "effects/combinemuzzle2"];
/// What the beam of a sniper is made of (`docs/behaviour/enemies.md`, 20).
pub(crate) const SNIPER_BEAM: &str = "effects/bluelaser1";
/// The light around the ball of the AR2, and what it draws behind itself.
pub(crate) const BALL_GLOWS: &str = "sprites/combineball_glow_blue_1";
pub(crate) const BALL_TRAIL: &str = "sprites/combineball_trail_blue_1";
/// The fire of an explosion.
pub(crate) const CLOUDS: [&str; 2] = ["effects/fire_cloud1", "effects/fire_cloud2"];
/// Where the laser of the launcher of rockets meets something.
pub(crate) const LASER: &str = "sprites/laserdot";
/// The light in the gravity gun and its beam. shortcut: the document names these pictures without saying
/// when each is shown, so this choice, their sizes and where they are is our own.
pub(crate) const CORE: &str = "sprites/orangecore1";
pub(crate) const PULL: &str = "sprites/physbeam";
/// The point of a weapon where they are.
pub(crate) const MUZZLE: &str = "muzzle";

/// Everything that fighting needs to know about the game and the map.
#[derive(Default)]
pub struct Arsenal {
    pub skill: Skill,
    pub weapons: Vec<Weapon>,
    /// By number of the entity, for all that a blow can break.
    pub toughness: HashMap<usize, Toughness>,
    /// By number of the entity, for all that is not handled like everything else.
    pub handling: HashMap<usize, Handling>,
    /// By number of the entity, for all enemies: which part of the body each of their pieces is, as
    /// [`HitBox::group`](headwater_formats::model::HitBox::group).
    pub groups: HashMap<usize, Vec<u32>>,
    pub marks: Table,
    /// Only for a map with panes that break cell by cell.
    pub teeth: Teeth,
}

#[derive(Default)]
pub struct Weapon {
    /// In lower case.
    pub class: String,
    pub script: Script,
    /// What the hands can do with it. Empty if its model cannot be shown.
    pub movements: Vec<Movement>,
    /// Number in [`Models::models`](crate::models::Models::models).
    pub(crate) view: Option<usize>,
    /// Bone of the end of the barrel, and the way from there.
    pub(crate) muzzle: Option<(usize, Affine3A)>,
    /// What opens its claws, if it has any (`docs/behaviour/weapons.md`, 4.6).
    pub(crate) claws: Option<Own>,
}

/// A movement of the hands with a weapon.
#[derive(Clone, Default)]
pub struct Movement {
    /// Both in lower case. The activity starts with one of [`OF_HANDS`].
    pub name: String,
    pub activity: String,
    pub seconds: f64,
    pub loops: bool,
    /// Second, name or number, and text of what happens meanwhile.
    pub events: Vec<(f64, String, String)>,
    pub(crate) motion: Option<Rc<Motion>>,
}

impl Weapon {
    /// The end of the barrel. `matrices` come from the movement that it shows.
    pub(crate) fn muzzle(&self, motion: &Motion, matrices: &[crate::Matrix]) -> Option<Affine3A> {
        let (bone, place) = self.muzzle?;
        (bone < motion.bones()).then(|| motion.bone(bone, matrices) * place)
    }
}

impl Arsenal {
    /// Reads the texts. A game that has no list of weapons is one without weapons.
    pub(crate) fn load(game: &Game, warnings: &mut Vec<String>) -> Self {
        let mut arsenal = Self::default();
        let Ok(list) = game.load(SCRIPTS, LARGEST_SCRIPT) else {
            return arsenal;
        };
        let list = String::from_utf8_lossy(&list).to_ascii_lowercase();
        match game.load(NUMBERS, LARGEST_SCRIPT) {
            Ok(data) => arsenal.skill = Skill::read(&data),
            Err(reason) => warnings.push(format!("{NUMBERS}: {reason}; usual numbers are used")),
        }
        for class in USABLE {
            let name = format!("scripts/{class}.txt");
            if !list.contains(&name) {
                continue;
            }
            let script = game.load(&name, LARGEST_SCRIPT);
            let script = script.and_then(|data| Script::read(&data));
            match script {
                Ok(script) => arsenal.weapons.push(Weapon {
                    class: class.to_owned(),
                    script,
                    ..Weapon::default()
                }),
                Err(reason) => warnings.push(format!("{name}: {reason}")),
            }
        }
        arsenal.marks = Table::load(game, warnings);
        arsenal
    }

    /// Names of the materials that shots and blows need, as maps name them.
    pub(crate) fn materials(&self) -> Vec<&str> {
        if self.weapons.is_empty() {
            return Vec::new();
        }
        let mut names = self.marks.sheets();
        names.extend(FLASHES);
        if self.weapon("weapon_ar2").is_some() {
            names.extend(FLASHES_OF_COMBINE);
            names.extend(FLASHES_OF_SOLDIERS);
            names.extend([BALL_GLOWS, BALL_TRAIL]);
        }
        names.extend(CLOUDS);
        if self.weapon("weapon_physcannon").is_some() {
            names.extend([CORE, PULL]);
        }
        if self.weapon("weapon_rpg").is_some() {
            names.push(LASER);
        }
        names
    }

    /// Loads what the player sees of the weapons, behind the other models of the map.
    pub(crate) fn load_views(
        &mut self,
        models: &mut Vec<Option<Model>>,
        library: &mut Library,
        warnings: &mut Vec<String>,
    ) {
        for weapon in &mut self.weapons {
            if let Err(reason) = weapon.load_view(models, library, warnings) {
                let name = &weapon.script.view_model;
                warnings.push(format!("{name} is not seen in the hands: {reason}"));
            }
        }
    }

    /// Numbers in `Models::models` of what is seen in the hands.
    pub(crate) fn views(&self) -> impl Iterator<Item = usize> {
        self.weapons.iter().filter_map(|weapon| weapon.view)
    }

    pub fn weapon(&self, class: &str) -> Option<&Weapon> {
        self.weapons.iter().find(|weapon| weapon.class == class)
    }
}

impl Weapon {
    fn load_view(
        &mut self,
        models: &mut Vec<Option<Model>>,
        library: &mut Library,
        warnings: &mut Vec<String>,
    ) -> Result<(), String> {
        let path = GamePath::new(&self.script.view_model)?;
        library.game.find(&path).ok_or("the file is not found")?;
        let sequences = library.activities(&path, &mut |_| {});
        self.claws = library.always(&path);
        let mut first = None;
        for (name, activity) in sequences {
            if !OF_HANDS.iter().any(|own| activity.starts_with(own)) {
                continue;
            }
            let choice = Choice::Named(name.clone().into_bytes());
            let mut say = |warning: &str| warnings.push(format!("{path}: {warning}"));
            let pose = library.pose(&path, &choice, false, |_| Vec::new(), &mut say)?;
            let Some(clip) = pose.clip else {
                continue;
            };
            let motion = Motion::new(Vec::new(), pose.bones, clip);
            let seconds = motion.round();
            if !seconds.is_finite() {
                continue;
            }
            let own = motion.clip.events.iter().map(|event| {
                let when = f64::from(event.share) * seconds;
                (when, event.name.clone(), event.text.clone())
            });
            self.movements.push(Movement {
                seconds,
                loops: motion.length().is_none(),
                events: own.collect(),
                motion: Some(Rc::new(motion)),
                name,
                activity,
            });
            first.get_or_insert(choice);
        }
        let choice = first.ok_or("it has no movements for the hands")?;
        let shown = Shown {
            choice,
            ..Shown::plain(&path)
        };
        let mut model = Model::load(&path, &shown, library, warnings);
        if model.motion.is_none() {
            self.movements.clear();
            return Err("it cannot move".to_owned());
        }
        model.skins.insert(0);
        let muzzle = model.points().find(|(name, _)| *name == MUZZLE);
        self.muzzle = muzzle.map(|(_, place)| place);
        self.view = Some(models.len());
        models.push(Some(model));
        Ok(())
    }
}
