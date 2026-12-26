//! The policeman: he shoots in bursts, hides behind things to load, lets the others of his squad have
//! their turn, and runs from grenades. How he strikes with a stick is in `beating`. `docs/behaviour/enemies.md`, sections 3.1
//! to 3.4.
//!
//! shortcut: he holds his gun level, whoever is above or below him. Let him aim up and down when it is
//! described how his model does that.

use glam::{DAffine3, DQuat, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::{Player, TICK};
use headwater_world::decisions::ROCKET_REACH;
use headwater_world::enemies::{AIMS, Aim, WITHOUT_MANHACK, fighter};
use headwater_world::keep;
use headwater_world::keep::{Keep, Reader, Shape, Writer};
use headwater_world::timing::Pace;

use super::allies::{is_grigori, takes_at_most};
use super::goals::{Attack, Manner, Reaction, USUAL, hangs_on_rope};
use super::helping::Help;
use super::numbers::*;
use super::radio::Noted;
use super::rope::Rope;
use super::soldiers::{self, Drill};
use super::{Enemy, Mind, allies, box_of_body, crosses};
use crate::Game;
use crate::damage::{Blow, harm};
use crate::kit::number;
use crate::object::{Id, Keys, Kind, PLAYER};
use crate::signals::steps;
use crate::weapons::BULLET;

pub const PISTOL_SHOT: &str = "Weapon_Pistol.NPC_Single";
const SMG_SHOT: &str = "Weapon_SMG1.NPC_Single";
/// Of a walk and of a run: with the left and with the right foot.
pub const STEPS: [[&str; 2]; 2] = [
    [
        "NPC_MetroPolice.FootstepLeft",
        "NPC_MetroPolice.FootstepRight",
    ],
    [
        "NPC_MetroPolice.RunFootstepLeft",
        "NPC_MetroPolice.RunFootstepRight",
    ],
];
const STEP_EVENTS: [&str; 2] = ["6004", "6005"];
pub const SOUNDS: [&str; 6] = [
    PISTOL_SHOT,
    SMG_SHOT,
    STEPS[0][0],
    STEPS[0][1],
    STEPS[1][0],
    STEPS[1][1],
];

const DRAWN: &str = "ae_metropolice_draw_pistol";
/// The second one is that of the rifle, the third one that of soldiers.
const LOADED: [&str; 3] = ["3018", "3015", "2"];
const LETS_GO: &str = "ae_metropolice_deploy_manhack";

/// Bit of `spawnflags`: he keeps his manhack until `EnableManhackToss`.
pub const KEEPS_MANHACK: u32 = 8_388_608;

pub struct Gun {
    pub aim: &'static Aim,
    pub run: &'static str,
    pub shot: &'static str,
    /// Standing and crouched.
    pub loads: [&'static str; 2],
    pub sound: &'static str,
    /// The name of its harm in `cfg/skill.cfg`.
    pub harm: &'static str,
    /// The magazine, if its script does not tell it.
    pub clip: u32,
    /// How many shots are in a burst, usually and at the two boldest steps of the table in 3.5, and the
    /// seconds from one to the next. A burst of the pistol takes as long as one of the SMG1.
    pub bursts: [[u32; 2]; 3],
    pub every: f64,
    pub range: f64,
    /// Degrees that a bullet leaves its aim at most, and how many leave the barrel at once.
    pub spread: f64,
    pub pellets: u32,
    /// The shot takes the whole body: he stands and shows this, and the bullet leaves with this event.
    pub whole: Option<(&'static str, &'static str)>,
}

impl Gun {
    fn shoots_rockets(&self) -> bool {
        self.aim.weapon == "weapon_rpg"
    }
}

static GUNS: [Gun; 3] = [
    Gun {
        aim: &AIMS[0],
        run: "run_aiming_pistol_all",
        shot: "gesture_shoot_pistol",
        loads: ["reload_pistol", "crouch_reload_pistol"],
        sound: PISTOL_SHOT,
        harm: "sk_npc_dmg_pistol",
        clip: 18,
        bursts: [[1, 3], [3, 5], [3, 5]],
        every: 0.3,
        range: PISTOL_RANGE,
        spread: SPREAD,
        pellets: 1,
        whole: None,
    },
    Gun {
        aim: &AIMS[1],
        run: "run_aiming_smg1_all",
        shot: "gesture_shoot_smg1",
        loads: ["reload_smg1", "crouch_reload_smg1"],
        sound: SMG_SHOT,
        harm: "sk_npc_dmg_smg1",
        clip: 45,
        bursts: [[2, 7], [7, 15], [10, 10]],
        every: 0.1,
        range: SMG_RANGE,
        spread: SPREAD,
        pellets: 1,
        whole: None,
    },
    Gun {
        aim: &AIMS[2],
        run: allies::RUNS,
        shot: "",
        loads: ["reload_smg1"; 2],
        sound: allies::RIFLE_SHOT,
        harm: "sk_npc_dmg_357",
        clip: 2,
        bursts: [[1, 1]; 3],
        every: RIFLE_TIME,
        range: SIGHT,
        spread: SPREAD,
        pellets: 1,
        whole: Some(("shoot_gun", "50")),
    },
];

fn gun_of(who: &str, weapon: &str) -> Option<&'static Gun> {
    let mut guns = GUNS.iter().chain(&soldiers::GUNS).chain(&allies::GUNS);
    guns.find(|gun| gun.aim.who == who && gun.aim.weapon == weapon)
}

/// A save keeps only the names of who has it and of the weapon.
impl Keep for &'static Gun {
    fn shape(shape: &mut Shape) {
        shape.begin::<Self>("Gun");
    }

    fn put(&self, to: &mut Writer) {
        self.aim.who.put(to);
        self.aim.weapon.put(to);
    }

    fn take(from: &mut Reader) -> Result<Self, String> {
        let (who, weapon) = (String::take(from)?, String::take(from)?);
        gun_of(&who, &weapon).ok_or("there is no such gun".to_owned())
    }
}

#[derive(Clone, Copy)]
pub enum Holds {
    Gun(&'static Gun),
    Stick,
    Nothing,
}
keep!(
    enum Holds {
        Gun(own),
        Stick,
        Nothing,
    }
);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Does {
    #[default]
    Ready,
    Draws,
    Shoots,
    Loads,
    Deploys,
    /// On the way to something to hide behind, and there.
    Hides,
    Sits,
    /// On the way to another place to shoot from.
    Moves,
    /// Out of the way of the player, and he shoots meanwhile.
    Backs,
    /// Away from a grenade.
    Flees,
    /// Down from an edge. The movement carries him.
    Leaps,
    /// What only soldiers do.
    Drills,
    /// He goes to a gun on a stand, or is there.
    Mans,
}
keep!(
    enum Does {
        Ready,
        Draws,
        Shoots,
        Loads,
        Deploys,
        Hides,
        Sits,
        Moves,
        Backs,
        Flees,
        Leaps,
        Drills,
        Mans,
    }
);

pub struct Officer {
    /// Of a soldier.
    pub drill: Option<Box<Drill>>,
    pub holds: Holds,
    pub is_drawn: bool,
    has_manhack: bool,
    /// The only points of the map where he hides and to which he moves, if there are any with this
    /// name (3.6), and whether he stays near them also when his foe is farther away.
    pub group: String,
    is_bound: bool,
    /// The group is over with the attack.
    pub group_ends: bool,
    /// The fight has changed, so another place may be better.
    is_unsettled: bool,
    /// How near he has come to a foe out of his reach, and when. If something is in the way, he stays at
    /// his points for a while, until this step.
    nearest: (f64, u64),
    keeps_until: u64,
    /// Where his foe was when he took his place, and how often he has shot at him from there.
    foe_was: Option<DVec3>,
    shot_there: u32,
    /// What is in the magazine. `None`: it is full.
    rounds: Option<u32>,
    pub does: Does,
    /// The step in which that is over.
    pub ends: u64,
    /// Somebody is too near, and he does not get away.
    is_pinned: bool,
    /// He is under way for the map, and nobody stops him.
    pub passes: bool,
    /// He loads while he runs, and is ready in this step.
    loaded_at: Option<u64>,
    /// The step of the next shot, and how many shots are left in this burst.
    pub next: u64,
    pub left: u32,
    /// It is his turn to shoot, and he has had so many bursts in it.
    pub has_turn: bool,
    bursts: u32,
    /// He has not shot at this foe yet.
    is_surprised: bool,
    pub is_hurt: bool,
    /// Where he goes, and from which step on he can look for another place, and for one to hide.
    pub place: DVec3,
    pub moves: u64,
    pub hides: u64,
    /// The same for a place where he does not shut the player in, and until when he waits there.
    pub makes_way: u64,
    pub waits: u64,
    /// What the map wants of him (`goals`).
    pub manner: Manner,
    pub attack: Option<Attack>,
    pub order: Option<allies::Order>,
    /// He never misses.
    pub is_exact: bool,
    pub rope: Option<Rope>,
    /// Where his rope hangs while he slides.
    pub hook: Option<DVec3>,
    /// He does not leave his place for a fight.
    pub stays: bool,
    pub noted: Box<Noted>,
    /// What a citizen does for the player, and from which step on he heals and gives rounds again.
    pub helps: Option<Help>,
    pub helped: [u64; 2],
    /// Nothing hurts Alyx before this step.
    pub spared: u64,
    /// He goes no farther than here, for there a turret would see him.
    pub halts: Option<DVec3>,
    /// Where a friend hides now, and what has hurt him within the last second: when, and how much.
    pub shelter: Option<super::shelter::Shelter>,
    pub seeks_shelter: u64,
    pub shots: Vec<(u64, f64)>,
}
keep!(struct Officer {
    drill, holds, is_drawn, has_manhack, group, is_bound, group_ends, is_unsettled, nearest, keeps_until,
    foe_was, shot_there, rounds, does, ends, next, left, has_turn, bursts, is_surprised, is_hurt, place,
    moves, hides, makes_way, waits, manner, attack, order, is_exact, rope, hook, stays,
    loaded_at, is_pinned, passes, noted, helps, helped, spared, halts, shelter,
    seeks_shelter, shots,
});

impl Officer {
    pub fn new(entity: &Entity) -> Self {
        let weapon = entity.name("additionalequipment");
        let gun = gun_of(&fighter(entity), &weapon);
        let holds = match gun {
            Some(gun) => Holds::Gun(gun),
            None if weapon == "weapon_stunstick" => Holds::Stick,
            None => Holds::Nothing,
        };
        Self {
            noted: Box::default(),
            helps: None,
            helped: [0; 2],
            spared: 0,
            halts: None,
            shelter: None,
            seeks_shelter: 0,
            shots: Vec::new(),
            drill: Drill::new(entity).map(Box::new),
            holds,
            // He has a movement to draw a pistol, and none for others.
            is_drawn: entity.is_on("weapondrawn") || weapon != "weapon_pistol",
            has_manhack: entity.whole("manhacks") > 0,
            group: entity.name("hintgroup"),
            is_bound: entity.is_on("hintlimiting"),
            group_ends: false,
            is_unsettled: false,
            nearest: (f64::INFINITY, 0),
            keeps_until: 0,
            foe_was: None,
            shot_there: 0,
            rounds: None,
            is_pinned: false,
            passes: false,
            loaded_at: None,
            does: Does::Ready,
            ends: 0,
            next: 0,
            left: 0,
            has_turn: false,
            bursts: 0,
            is_surprised: true,
            is_hurt: false,
            place: DVec3::ZERO,
            moves: 0,
            hides: 0,
            makes_way: 0,
            waits: 0,
            manner: USUAL,
            attack: None,
            order: None,
            is_exact: false,
            rope: hangs_on_rope(entity).then_some(Rope::Hangs),
            hook: None,
            stays: false,
        }
    }

    /// He loads, and does not stand for it.
    pub fn is_loading(&self) -> bool {
        self.loaded_at.is_some()
    }

    /// In how many seconds he has loaded: he does it, or still has to and needs so long.
    pub(super) fn loads_for(&self, now: u64, needs: Option<f64>) -> f64 {
        match self.loaded_at {
            Some(at) => crate::seconds(at.saturating_sub(now)),
            None => needs.unwrap_or(0.0),
        }
    }

    pub fn is_drawn(&self) -> bool {
        self.is_drawn
    }

    fn chosen_place(&self) -> Option<DVec3> {
        let has_chosen = matches!(
            self.does,
            Does::Hides | Does::Sits | Does::Moves | Does::Backs
        );
        let hides = self.shelter.map(|own| own.place);
        hides.or(has_chosen.then_some(self.place))
    }

    pub fn give_turn_away(&mut self) {
        self.has_turn = false;
    }

    pub fn is_hurt(&mut self) {
        self.is_hurt = true;
        // A soldier lets another one shoot then.
        self.has_turn &= !self.is_soldier();
    }

    /// He has other points from now on. Without a name he is free.
    pub fn take_group(&mut self, group: &str, is_bound: bool) {
        group.clone_into(&mut self.group);
        self.is_bound = is_bound;
        self.group_ends = false;
        self.unsettle();
    }

    pub fn unsettle(&mut self) {
        self.is_unsettled = true;
        if self.manner.reacts == Some(Reaction::AtOnce)
            && matches!(self.does, Does::Shoots | Does::Hides | Does::Sits)
        {
            self.does = Does::Ready;
            self.left = 0;
        }
    }

    /// He flinches, and nothing comes of what he did with his hands.
    pub fn stop(&mut self) {
        if !matches!(
            self.does,
            Does::Hides | Does::Moves | Does::Backs | Does::Flees | Does::Leaps
        ) {
            self.does = Does::Ready;
            self.left = 0;
        }
    }

    /// There is nobody any more because of whom he would go somewhere.
    pub fn calm_down(&mut self) {
        if matches!(self.does, Does::Moves | Does::Backs | Does::Flees) {
            self.does = Does::Ready;
        }
    }
}

/// A place that the map has for those who fight.
pub struct Hint {
    place: DVec3,
    group: String,
    /// One can hide there, crouched.
    is_cover: bool,
}

/// Kinds of points behind something that is 64 or 40 units high (3.4).
const COVERS: [i64; 2] = [100, 101];

pub fn hints(entities: &[Entity]) -> Vec<Hint> {
    let hints = entities.iter().filter_map(|entity| {
        let hint = Hint {
            place: headwater_world::placement::exact(entity).translation,
            group: entity.name("group"),
            is_cover: COVERS.contains(&entity.whole("hinttype")),
        };
        let is_it = matches!(
            &entity.name("classname")[..],
            "info_node_hint" | "info_node" | "info_hint"
        );
        let is_any = is_it && (hint.is_cover || !hint.group.is_empty());
        (is_any && hint.place.is_finite()).then_some(hint)
    });
    hints.collect()
}

impl Game {
    /// One step of a policeman.
    pub(super) fn patrol(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        player: &mut Player,
    ) {
        self.do_duty(id, enemy, officer, player);
        if enemy.corpse.is_none() {
            self.point_gun(id, enemy, officer, player);
        }
    }

    /// Turns his gun a little farther towards the chest of his foe, or back to where he looks
    /// (`docs/formats/animation.md`, 4.11).
    pub(super) fn point_gun(&mut self, id: Id, enemy: &Enemy, officer: &Officer, player: &Player) {
        let is_ready = matches!(officer.holds, Holds::Gun(_)) && officer.is_drawn;
        let foe = enemy.senses.foe.filter(|foe| foe.is_seen && is_ready);
        // The last bullet can have taken it away.
        let is_there = |id: Id| id == PLAYER || self.objects.contains_key(&id);
        let foe = foe.filter(|foe| is_there(foe.id));
        let wanted = foe.map(|foe| {
            let shoulders = self.eyes_of(id, enemy) - DVec3::Z * SHOULDERS;
            let [min, max] = self.box_around(foe.id, player);
            let chest = min.lerp(max, 0.5).with_z(min.z + (max.z - min.z) * CHEST);
            let way = chest - shoulders;
            let down = -way.z.atan2(way.truncate().length()).to_degrees();
            // For more than that he turns himself.
            let left = self.bearing(id, chest);
            [if left.abs() > AIMS_ASIDE { 0.0 } else { left }, down]
        });
        self.aim_gun(id, wanted);
    }

    /// `None` lets him lower it.
    pub(super) fn aim_gun(&mut self, id: Id, wanted: Option<[f64; 2]>) {
        let speed = if wanted.is_some() {
            AIM_TURNS
        } else {
            AIM_LEAVES
        };
        let most = speed * TICK.as_secs_f64();
        let wanted = wanted.unwrap_or_default();
        let is_new = wanted != [0.0; 2];
        if let Some(person) = self.person_of(id, is_new) {
            let now = person.weapon[1];
            let next = [0, 1].map(|axis| now[axis] + (wanted[axis] - now[axis]).clamp(-most, most));
            person.weapon = [now, next];
        }
    }

    fn do_duty(&mut self, id: Id, enemy: &mut Enemy, officer: &mut Officer, player: &mut Player) {
        let run = match officer.holds {
            Holds::Gun(gun) if officer.is_drawn => gun.run,
            _ => "run_all",
        };
        let angry = match officer.holds {
            Holds::Gun(gun) if officer.is_drawn => gun.aim.movements[0],
            _ => "",
        };
        if officer.does == Does::Leaps {
            self.leap_on(id, enemy, officer, player);
            return;
        }
        // Alyx does not fight while the map leads her (`docs/behaviour/enemies.md`, 16.3).
        if takes_at_most(enemy).is_some() && self.is_scripted(id) {
            officer.does = Does::Ready;
            enemy.senses.foe = None;
            enemy.calm = "";
            self.crouch(id, enemy, false);
            self.recover(enemy);
            self.accompany(id, enemy, officer, player);
            return;
        }
        if self.man_gun(id, enemy, officer, run, player) {
            return;
        }
        let is_calm = enemy.senses.foe.is_none();
        if officer.does == Does::Flees
            || matches!(officer.does, Does::Moves | Does::Backs) && is_calm
        {
            let is_safe = officer.does == Does::Flees
                && self.danger_near(id, enemy, officer).is_none()
                && self
                    .boat_comes(self.objects[&id].place.translation)
                    .is_none();
            if is_safe || self.gets_there(id, enemy, officer, run, player).is_some() {
                self.halt(id);
                officer.does = Does::Ready;
            }
            return;
        }
        if (self.now + u64::from(id)).is_multiple_of(steps(LOOKS_EVERY))
            && (self.flee(id, enemy, officer) || self.shun_turrets(id, enemy, officer))
        {
            return;
        }
        let has_stick = matches!(officer.holds, Holds::Stick);
        if has_stick && self.is_beating(id) {
            return;
        }
        if officer.loaded_at.take_if(|at| self.now >= *at).is_some() {
            officer.rounds = None;
        }
        if is_grigori(enemy) {
            // What he has begun standing he ends on his way.
            if officer.does == Does::Loads && self.is_wanted(id, officer) {
                self.load_on_the_way(id, officer);
                officer.does = Does::Ready;
            }
            let has_time = self.has_to_go(id, officer) || is_calm && officer.does == Does::Ready;
            if has_time && self.is_empty(officer) && !officer.is_loading() {
                self.load_on_the_way(id, officer);
            }
            // Also on his way to a point.
            let can_run = matches!(officer.does, Does::Ready | Does::Loads);
            officer.passes = self.has_to_go(id, officer) && self.can_pass(id, enemy, officer);
            if can_run && !officer.passes && self.retreat(id, enemy, officer) {
                return;
            }
            // Nor does he walk on into them if he cannot get away.
            officer.is_pinned =
                can_run && !officer.passes && self.is_threatened(id, enemy, officer, SPARE_TIME[1]);
        }
        let is_led = officer.does == Does::Ready
            && !officer.is_pinned
            && self.attack(id, enemy, officer, run, player);
        if is_led || has_stick {
            // Whoever has a stick fights in `beating`.
            return;
        }
        if self.is_ally(enemy) {
            officer.stays = true;
            let foe = enemy.senses.foe.filter(|foe| foe.is_seen);
            let own = self.objects[&id].place.translation;
            let is_pressed = foe.is_some_and(|foe| foe.place.distance(own) < DEFENDS_WITHIN);
            // Whoever is far away does not hold Grigori up.
            let is_free = if is_grigori(enemy) {
                !is_pressed && !officer.is_pinned || officer.passes
            } else {
                self.recover(enemy);
                let is_behind = officer.follows_player() && self.is_left_behind(id);
                foe.is_none() || self.is_called_away(id) || is_behind
            };
            if self.shelter(id, enemy, officer, run, player) {
                return;
            }
            // At where somebody has hidden he fires on.
            if officer.does == Does::Ready
                && foe.is_none()
                && let Some(to) = self.target(enemy, player)
                && self.drill(id, enemy, officer, (to, run), player)
            {
                return;
            }
            if officer.does == Does::Ready && is_free {
                enemy.calm = "";
                if self.help_player(id, enemy, officer, player) {
                    return;
                }
                self.accompany(id, enemy, officer, player);
                let walks = self.own_goal(id).is_some();
                if walks
                    && !is_grigori(enemy)
                    && let Some(to) = self.target(enemy, player)
                {
                    self.shoot_on_the_way(id, enemy, officer, to, player);
                }
                if foe.is_none() || walks {
                    return;
                }
            }
            // In an attack he stays at his point.
            let can_run = !is_grigori(enemy) && officer.attack.is_none();
            if can_run && officer.does == Does::Ready && self.retreat(id, enemy, officer) {
                return;
            }
            if officer.does == Does::Ready && officer.is_loading() {
                self.keep_showing(enemy, angry);
                return;
            }
        }
        let Some(to) = self.target(enemy, player) else {
            if officer.does != Does::Loads {
                officer.does = Does::Ready;
                self.crouch(id, enemy, false);
            }
            officer.has_turn = false;
            officer.is_surprised = true;
            officer.is_hurt = false;
            // He lowers his gun when he has nobody to look for any more.
            enemy.calm = if enemy.senses.lead.is_some() {
                angry
            } else {
                ""
            };
            if officer.does == Does::Loads {
                self.load_gun(id, enemy, officer);
                return;
            }
            if !self.group_of(officer).is_empty()
                && let Some(lead) = &mut enemy.senses.lead
            {
                // He does not leave his points for a noise.
                let is_old = self.now >= lead.goes + steps(SEARCHES);
                lead.goes = lead.goes.max(self.now + 1);
                if is_old {
                    enemy.senses.lead = None;
                }
            }
            self.approach(id, enemy, run, player);
            return;
        };
        enemy.calm = angry;
        match officer.does {
            Does::Ready => {
                // Only at some points of the map he stays low.
                if !officer.stays {
                    self.crouch(id, enemy, false);
                }
                self.decide(id, enemy, officer, (to, run), player);
            }
            Does::Draws => {
                self.face(id, to, player);
                if self.happens(id, enemy, &[DRAWN], DRAWS_AT) {
                    officer.is_drawn = true;
                    self.empty_hands(id, false);
                }
                if self.now >= officer.ends {
                    officer.does = Does::Ready;
                }
            }
            Does::Shoots => {
                self.face(id, to, player);
                self.shoot_on(id, enemy, officer, player);
            }
            Does::Loads => {
                self.face(id, to, player);
                self.load_gun(id, enemy, officer);
            }
            Does::Deploys => {
                self.face(id, to, player);
                if self.happens(id, enemy, &[LETS_GO], DEPLOYS_AT) {
                    // Whoever is interrupted before that tries it again.
                    officer.has_manhack = false;
                    self.let_manhack_go(id, enemy);
                }
                if self.now >= officer.ends {
                    // Also if the movement is over before it could go.
                    officer.has_manhack = false;
                    officer.does = Does::Ready;
                }
            }
            Does::Hides => match self.gets_there(id, enemy, officer, run, player) {
                None => {}
                Some(true) if self.is_covered(enemy, officer.place, player) => {
                    self.crouch(id, enemy, true);
                    // With a full magazine for as long as between two bursts.
                    officer.ends = self.now + steps(self.between(officer.manner.pauses));
                    officer.does = Does::Sits;
                }
                Some(_) => officer.does = Does::Ready,
            },
            Does::Drills => self.drill_on(id, enemy, officer, (to, run), player),
            // See above.
            Does::Mans => {}
            Does::Sits => {
                if self.leaves_grenade(id, enemy, officer, player) {
                    return;
                }
                self.face(id, to, player);
                let is_look = self.now.is_multiple_of(steps(LOOKS_EVERY));
                let is_found = is_look && !self.is_covered(enemy, officer.place, player);
                let is_empty = self.rounds_left(officer) == 0;
                if is_empty && !is_found {
                    self.begin_to_load(id, enemy, officer);
                } else if is_found || self.now >= officer.ends {
                    self.crouch(id, enemy, false);
                    officer.does = Does::Ready;
                    officer.next = self.now;
                } else if let Holds::Gun(gun) = officer.holds {
                    self.keep_showing(enemy, gun.aim.hides);
                }
            }
            Does::Backs => {
                if let Some(is_there) = self.gets_there(id, enemy, officer, run, player) {
                    officer.does = Does::Ready;
                    if !is_there {
                        // He does not get away. Then he had better shoot.
                        officer.hides = self.now + steps(STANDS_FOR);
                    }
                } else if enemy.senses.foe.is_some_and(|foe| foe.is_seen) {
                    self.shoot_on_the_way(id, enemy, officer, to, player);
                    officer.does = Does::Backs;
                }
            }
            Does::Moves | Does::Flees | Does::Leaps => {
                if self.gets_there(id, enemy, officer, run, player).is_some() {
                    officer.does = Does::Ready;
                }
            }
        }
    }

    /// Begins something that takes both hands.
    pub(super) fn set_about(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        (does, own, usual): (Does, &'static str, f64),
    ) {
        self.halt(id);
        self.show_anew(enemy, own);
        officer.does = does;
        officer.ends = self.now + self.length_of(id, own, usual);
    }

    /// He has nothing under way and somebody to fight, who is or was at a place.
    fn decide(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        (to, run): (DVec3, &'static str),
        player: &mut Player,
    ) {
        let gun = match officer.holds {
            Holds::Gun(gun) => gun,
            Holds::Stick | Holds::Nothing => {
                self.halt(id);
                self.face(id, to, player);
                return;
            }
        };
        if !officer.is_drawn {
            self.set_about(id, enemy, officer, (Does::Draws, "drawpistol", DRAW_TIME));
            return;
        }
        if self.settle_anew(id, enemy, officer, player) {
            return;
        }
        if self.drill(id, enemy, officer, (to, run), player) {
            return;
        }
        let is_hurt = std::mem::take(&mut officer.is_hurt) && !officer.stays;
        if is_hurt
            && self.random() < officer.manner.hides_when_hurt
            && self.take_cover(id, enemy, officer, player, |_| true)
        {
            self.say_soon(id, &enemy.squad, "cover_heavy_damage");
            return;
        }
        if self.rounds_left(officer) == 0 {
            if self.load_in_shelter(id, enemy, officer, player) {
                return;
            }
            let hides = officer.manner.hides_to_load && !officer.stays;
            if hides && self.take_cover(id, enemy, officer, player, |_| true) {
                self.say_soon(id, &enemy.squad, "cover_no_ammo");
            } else {
                self.begin_to_load(id, enemy, officer);
            }
            return;
        }
        // Something is before the gun of somebody who has left his point (3.5): he runs on until he can shoot, however
        // near that is.
        let runs_on = officer.attack.is_some_and(|attack| attack.hunts)
            && self.line_of_fire(id, enemy, player).is_none();
        if !runs_on && self.make_way(id, enemy, officer, player) {
            return;
        }
        let distance = to.distance(self.objects[&id].place.translation);
        let foe = enemy.senses.foe.expect("he has somebody to fight");
        if !foe.is_seen || distance > gun.range || runs_on {
            officer.has_turn &= foe.is_seen;
            let waits = officer.stays || self.now < officer.waits;
            let is_held = self.is_held(officer, to, distance)
                || self.now < officer.keeps_until && !self.group_of(officer).is_empty();
            let goes = if waits {
                false
            } else if is_held {
                self.advance_in_group(id, enemy, officer, (to, run), player)
            } else {
                self.approach(id, enemy, run, player);
                let (nearest, since) = officer.nearest;
                if distance < nearest - THERE {
                    officer.nearest = (distance, self.now);
                } else if self.now >= since + steps(STOPPED_FOR) {
                    officer.nearest = (f64::INFINITY, self.now);
                    officer.keeps_until = self.now + steps(KEEPS_POINTS_FOR);
                }
                self.own_goal(id).is_some()
            };
            if goes {
                if foe.is_seen {
                    self.shoot_on_the_way(id, enemy, officer, to, player);
                }
                return;
            }
            // Whoever stays shoots at everybody whom he sees, but pellets do not fly farther.
            if !foe.is_seen || gun.pellets > 1 {
                if waits || is_held {
                    let aims = gun.aim.movements[usize::from(enemy.is_low)];
                    self.halt(id);
                    self.keep_showing(enemy, if waits { aims } else { enemy.calm });
                    self.face(id, to, player);
                }
                return;
            }
        }
        if officer.has_manhack && enemy.flags & KEEPS_MANHACK == 0 && distance > DEPLOYS_FROM {
            self.set_about(id, enemy, officer, (Does::Deploys, "deploy", DEPLOY_TIME));
            return;
        }
        self.halt(id);
        self.keep_showing(enemy, gun.aim.movements[usize::from(enemy.is_low)]);
        self.face(id, to, player);
        if self.fire_burst(id, enemy, officer, to, player) {
            self.change_place(id, enemy, officer, player);
        }
    }

    /// Begins a burst or goes on with one, if it is his turn. Returns whether another place would be
    /// better for that.
    pub(super) fn fire_burst(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        to: DVec3,
        player: &Player,
    ) -> bool {
        let Holds::Gun(gun) = officer.holds else {
            return false;
        };
        if officer.left > 0 {
            self.shoot_on(id, enemy, officer, player);
            return false;
        }
        if !officer.has_turn && self.shooters_near(id, enemy) >= SHOOT_AT_ONCE {
            return true;
        }
        if self.now < officer.next {
            // Whoever waits for a turn gets it meanwhile.
            return false;
        }
        if !std::mem::replace(&mut officer.has_turn, true) {
            officer.bursts = 0;
            // The movement of his shot begins with that.
            let aims = if is_grigori(enemy) { 0.0 } else { TAKES_AIM };
            officer.next = officer.next.max(self.now + steps(aims));
        }
        if self.now < officer.next || self.bearing(id, to).abs() > AIM_ANGLE {
            return false;
        }
        if self.line_of_fire(id, enemy, player).is_none() {
            // A wall or a friend is before the gun. Somebody else can have the turn.
            officer.has_turn = false;
            officer.next = self.now + steps(LOOKS_EVERY);
            return true;
        }
        let [least, most] = gun.bursts[officer.manner.burst];
        let more = f64::from(most - least + 1) * self.random();
        officer.left = least + more as u32;
        officer.shot_there += 1;
        officer.does = Does::Shoots;
        self.shoot_on(id, enemy, officer, player);
        false
    }

    // The gun.

    pub(super) fn is_empty(&self, officer: &Officer) -> bool {
        matches!(officer.holds, Holds::Gun(_)) && self.rounds_left(officer) == 0
    }

    pub(super) fn rounds_left(&self, officer: &Officer) -> u32 {
        officer.rounds.unwrap_or_else(|| self.magazine(officer))
    }

    fn magazine(&self, officer: &Officer) -> u32 {
        let Holds::Gun(gun) = officer.holds else {
            return 0;
        };
        let own = self.arms.weapon(gun.aim.weapon);
        let own = own.and_then(|weapon| weapon.script.clip);
        own.unwrap_or(gun.clip).max(1)
    }

    fn begin_to_load(&mut self, id: Id, enemy: &mut Enemy, officer: &mut Officer) {
        let Holds::Gun(gun) = officer.holds else {
            return;
        };
        let own = gun.loads[usize::from(enemy.is_low)];
        self.set_about(id, enemy, officer, (Does::Loads, own, LOAD_TIME));
        officer.has_turn = false;
    }

    /// Whoever runs while he should load, or was loading, does it on the way.
    pub(super) fn load_on_the_way(&mut self, id: Id, officer: &mut Officer) {
        let Holds::Gun(gun) = officer.holds else {
            return;
        };
        let ends = if officer.does == Does::Loads {
            officer.ends
        } else if self.is_empty(officer) && !officer.is_loading() {
            self.now + self.length_of(id, gun.loads[0], LOAD_TIME)
        } else {
            return;
        };
        self.gesture(id, "gesture_reload_smg1");
        (officer.rounds, officer.loaded_at) = (Some(0), Some(ends));
    }

    fn load_gun(&mut self, id: Id, enemy: &mut Enemy, officer: &mut Officer) {
        if self.happens(id, enemy, &LOADED, LOADS_AT) {
            officer.rounds = None;
        }
        if self.now < officer.ends {
            return;
        }
        // Whoever hides goes on with that.
        if enemy.is_low && !officer.stays {
            let [pistol, other] = SITS;
            let has_pistol =
                matches!(officer.holds, Holds::Gun(gun) if gun.aim.weapon == "weapon_pistol");
            let sits = if has_pistol { pistol } else { other };
            officer.ends = self.now + steps((sits - LOAD_TIME).max(0.0));
            officer.does = Does::Sits;
        } else {
            officer.does = Does::Ready;
        }
    }

    /// Where the bullets leave his gun.
    pub(super) fn muzzle_of(&self, id: Id, enemy: &Enemy) -> DVec3 {
        let object = &self.objects[&id];
        let build = self.timing.people.get(&object.entity);
        let muzzles = build.and_then(|build| build.muzzles);
        let muzzles = muzzles.unwrap_or(MUZZLES.map(DVec3::from));
        let own = muzzles[usize::from(enemy.is_low)];
        object.place.transform_point3(own)
    }

    /// From the end of his gun to the chest of his foe, or else to the eyes. `None` if something or a
    /// friend is in between.
    pub(super) fn line_of_fire(
        &self,
        id: Id,
        enemy: &Enemy,
        player: &Player,
    ) -> Option<[DVec3; 2]> {
        let foe = enemy.senses.foe?;
        let muzzle = self.muzzle_of(id, enemy);
        // The gun may not be on the other side of a wall.
        if !self.is_clear(self.eyes_of(id, enemy), muzzle) {
            return None;
        }
        let [min, max] = self.box_around(foe.id, player);
        let chest = min.midpoint(max);
        let eyes = if foe.id == PLAYER {
            player.eyes()
        } else {
            chest.with_z(max.z - EYES_BELOW_TOP)
        };
        let goal = [chest, eyes]
            .into_iter()
            .find(|goal| self.can_shoot_at(muzzle, *goal))?;
        let is_friend = |other: &&Id| {
            let is_other = **other != id && **other != foe.id && self.objects[other].is_solid;
            let object = &self.objects[other];
            // Most are far away from the line, and their pieces are never asked.
            is_other
                && object.mover.is_some_and(|mover| {
                    crosses(self.world.bounds(mover), muzzle, goal - muzzle).is_some()
                })
                && !self.hates(id, enemy, **other)
        };
        let is_free = !self.people.iter().any(|other| is_friend(&other));
        let spares_player = foe.id != PLAYER && !self.hates(id, enemy, PLAYER);
        let is_player_near = spares_player && passes_player(player, muzzle, goal);
        (is_free && !is_player_near).then_some([muzzle, goal])
    }

    /// Whether he sees that place, and his bullets get there, at least after the first one has broken a pane.
    fn can_shoot_at(&self, muzzle: DVec3, goal: DVec3) -> bool {
        self.is_visible(muzzle, goal) && self.is_clear_for_bullets(muzzle, goal)
    }

    /// Goes on with a burst.
    fn shoot_on(&mut self, id: Id, enemy: &mut Enemy, officer: &mut Officer, player: &Player) {
        if self.now < officer.next {
            return;
        }
        let Holds::Gun(gun) = officer.holds else {
            return;
        };
        if let Some(whole) = gun.whole {
            self.shoot_whole(id, enemy, officer, (gun, whole), player);
            return;
        }
        let rounds = self.rounds_left(officer);
        let line = self.line_of_fire(id, enemy, player);
        // Whoever runs around him quickly is not before the gun any more.
        let line = line.filter(|[_, goal]| self.bearing(id, *goal).abs() <= AIM_ANGLE);
        // His own rocket shall not hurt him.
        let least = if gun.shoots_rockets() {
            ROCKET_REACH
        } else {
            0.0
        };
        let line = line.filter(|[muzzle, goal]| muzzle.distance(*goal) > least);
        if let Some([muzzle, goal]) = line.filter(|_| rounds > 0 && officer.left > 0) {
            let more = if officer.is_surprised {
                SPREADS_AT_FIRST - SPREAD
            } else {
                0.0
            };
            self.fire_gun(id, enemy, officer, ([muzzle, goal], more), player);
            if officer.left > 0 && rounds > 1 {
                return;
            }
        }
        officer.next = self.now + steps(self.between(officer.manner.pauses));
        officer.left = 0;
        officer.does = Does::Ready;
        officer.is_surprised = false;
        officer.bursts += 1;
        // Soldiers look at the time.
        let is_over = officer.bursts >= BURSTS_IN_TURN && !officer.is_soldier();
        if is_over && !enemy.squad.is_empty() {
            officer.has_turn = false;
        }
    }

    /// One shot of a burst from the first place towards the second one, `more` degrees wider than usual.
    pub(super) fn fire_gun(
        &mut self,
        id: Id,
        enemy: &Enemy,
        officer: &mut Officer,
        ([muzzle, goal], more): ([DVec3; 2], f64),
        player: &Player,
    ) {
        let Holds::Gun(gun) = officer.holds else {
            return;
        };
        officer.rounds = Some(self.rounds_left(officer).saturating_sub(1));
        officer.left = officer.left.saturating_sub(1);
        officer.next = self.now + steps(gun.every);
        self.gesture(id, gun.shot);
        self.utter(id, gun.sound);
        let now = crate::seconds(self.now);
        if let Some(object) = self.objects.get_mut(&id) {
            object.told.shot = Some(now);
        }
        if gun.shoots_rockets() {
            let ahead = (goal - muzzle).normalize_or(DVec3::X);
            self.without(id, |game| game.launch_rocket(id, muzzle, ahead, player));
            return;
        }
        let amount = number(&self.arms.skill, gun.harm);
        for _ in 0..gun.pellets {
            let way = self.scatter(goal - muzzle, gun.spread + more);
            self.fly_bullet(id, enemy, [muzzle, way], amount, player);
        }
    }

    /// A shot that takes the whole body.
    fn shoot_whole(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        (gun, (movement, event)): (&Gun, (&'static str, &'static str)),
        player: &Player,
    ) {
        if enemy.shows != movement {
            self.halt(id);
            self.show_anew(enemy, movement);
            officer.ends = self.now + self.length_of(id, movement, RIFLE_TIME);
            // Also if this is left of a shot at somebody who has died.
            officer.does = Does::Shoots;
            return;
        }
        if self.happens(id, enemy, &[event], RIFLE_AT) {
            let rounds = self.rounds_left(officer);
            officer.rounds = Some(rounds.saturating_sub(1));
            self.utter(id, gun.sound);
            let now = crate::seconds(self.now);
            if let Some(object) = self.objects.get_mut(&id) {
                object.told.shot = Some(now);
            }
            if let Some([muzzle, goal]) = self.line_of_fire(id, enemy, player) {
                let foe = enemy.senses.foe.expect("the line leads to it");
                let [_, max] = self.box_around(foe.id, player);
                let head = goal.with_z(max.z - EYES_BELOW_TOP);
                let is_near = officer.is_exact || head.distance(muzzle) < AIMS_AT_HEAD;
                let is_head = is_near && self.can_shoot_at(muzzle, head);
                let goal = if is_head { head } else { goal };
                let spread = if officer.is_exact { 0.0 } else { RIFLE_SPREAD };
                let way = self.scatter(goal - muzzle, spread);
                let amount = number(&self.arms.skill, gun.harm);
                self.fly_bullet(id, enemy, [muzzle, way], amount, player);
            }
        }
        if self.now >= officer.ends {
            officer.next = self.now;
            officer.left = 0;
            officer.does = Does::Ready;
            officer.is_surprised = false;
            self.keep_showing(enemy, enemy.calm);
        }
    }

    /// The first one that a bullet meets is hit. It does nothing to friends and to people of whom the
    /// map tells stories.
    pub(super) fn fly_bullet(
        &mut self,
        id: Id,
        enemy: &Enemy,
        [from, way]: [DVec3; 2],
        amount: f64,
        player: &Player,
    ) {
        let strike = self.without(id, |game| game.trace(BULLET, from, way));
        let far = strike.map_or(f64::INFINITY, |strike| strike.place.distance(from));
        let own = box_of_body(player.body(), player.feet());
        let met = crosses(own, from, way).filter(|share| share * way.length() < far);
        if met.is_some() && !player.is_flying() && !self.is_dead() {
            if self.hates(id, enemy, PLAYER) {
                let blow = Blow {
                    amount,
                    kind: harm::BULLET,
                    from: Some(from),
                    at: None,
                    by: id,
                };
                self.hurt(PLAYER, blow);
            }
            return;
        }
        let blow = Blow {
            amount,
            kind: harm::BULLET,
            from: Some(from),
            at: None,
            by: id,
        };
        if self.hit_target(id, enemy, [from, way], far, blow) {
            return;
        }
        let Some(strike) = strike else {
            return;
        };
        let spares = strike.thing.is_some_and(|(other, _)| {
            self.people.contains(&other) && !self.hates(id, enemy, other)
        });
        if spares {
            self.tell(PLAYER, crate::Event::Struck(strike));
        } else {
            let (amount, kind) = if self.is_ally(enemy) {
                self.on_part(&strike, amount, harm::BULLET)
            } else {
                (amount, harm::BULLET)
            };
            self.strike(strike, amount, kind, from, id);
        }
    }

    // Places.

    /// How many others of his squad have their turn to shoot.
    pub(super) fn shooters_near(&self, id: Id, enemy: &Enemy) -> usize {
        // Friends of the player have no turns.
        if enemy.squad.is_empty() || self.is_ally(enemy) {
            return 0;
        }
        let others = self.people.iter().filter(|other| **other != id);
        let shoots = others.filter(|other| match &self.objects[other].kind {
            Kind::Enemy(own) if own.squad == enemy.squad => {
                matches!(&own.mind, Mind::Police(officer) if officer.has_turn)
            }
            _ => false,
        });
        shoots.count()
    }

    /// Whether somebody else stands there or goes there.
    pub(super) fn is_taken(&self, id: Id, place: DVec3) -> bool {
        let others = self.people.iter().filter(|other| **other != id);
        let mut places = others.flat_map(|other| {
            let object = &self.objects[other];
            // Where he wants to go counts before he sets out.
            let chosen = match &object.kind {
                Kind::Enemy(own) => match &own.mind {
                    Mind::Police(officer) => officer.chosen_place(),
                    _ => None,
                },
                _ => None,
            };
            let here = object.place.translation;
            [Some(here), self.own_goal(*other), chosen]
                .into_iter()
                .flatten()
        });
        places.any(|other| other.distance(place) < HUMAN_ROOM)
    }

    /// Where the eyes of his foe are, or were when he saw them last.
    pub(super) fn eyes_of_foe(&self, enemy: &Enemy, player: &Player) -> Option<DVec3> {
        let foe = enemy.senses.foe?;
        Some(if foe.id == PLAYER && foe.is_seen {
            player.eyes()
        } else {
            foe.place + DVec3::Z * HEAD_HEIGHT
        })
    }

    /// Whether his foe does not see who sits there.
    fn is_covered(&self, enemy: &Enemy, place: DVec3, player: &Player) -> bool {
        let eyes = self.eyes_of_foe(enemy, player);
        eyes.is_none_or(|eyes| !self.is_visible(eyes, place + DVec3::Z * LOW_EYES))
    }

    /// Goes to the nearest thing to hide behind, if there is one.
    pub(super) fn take_cover(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        player: &Player,
        is_good: impl Fn(DVec3) -> bool,
    ) -> bool {
        if self.now < officer.hides {
            return false;
        }
        officer.hides = self.now + steps(HIDES_AGAIN);
        let own = self.objects[&id].place.translation;
        let hints = self.hints.clone();
        let group = self.group_of(officer);
        let covers = hints.iter().filter(|hint| hint.is_cover);
        let covers = covers.filter(|hint| {
            let is_own = group.is_empty() || group == hint.group;
            is_own && hint.place.distance(own) < COVER_WITHIN && is_good(hint.place)
        });
        let mut covers: Vec<_> = covers
            .filter_map(|hint| self.floor_at(hint.place))
            .collect();
        covers.sort_by(|a, b| a.distance(own).total_cmp(&b.distance(own)));
        let cover = covers
            .into_iter()
            .find(|place| !self.is_taken(id, *place) && self.is_covered(enemy, *place, player));
        if let Some(cover) = cover {
            self.set_out(id, enemy, officer, cover, Does::Hides);
        }
        cover.is_some()
    }

    pub(super) fn set_out(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        place: DVec3,
        does: Does,
    ) {
        self.halt(id);
        // He looks for the way at once.
        enemy.seeks = self.now;
        officer.has_turn = false;
        officer.shot_there = 0;
        officer.place = place;
        officer.does = does;
        officer.ends = self.now + steps(MOVES_FOR);
    }

    /// Goes on to his place. `None`: he is on the way; otherwise whether he has got there.
    pub(super) fn gets_there(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &Officer,
        run: &'static str,
        player: &Player,
    ) -> Option<bool> {
        let left = officer.place - self.objects[&id].place.translation;
        let is_there = left.truncate().length() < THERE;
        let is_on_its_way = self.own_goal(id).is_some();
        if !is_on_its_way && (is_there || self.now < enemy.seeks) || self.now >= officer.ends {
            self.halt(id);
            return Some(is_there);
        }
        self.go(id, enemy, officer.place, run, player);
        if let Some(foe) = enemy.senses.foe.filter(|foe| foe.is_seen) {
            self.look_aside(id, foe.place);
        }
        None
    }

    /// Looks for another place near by from where he could shoot.
    fn change_place(&mut self, id: Id, enemy: &mut Enemy, officer: &mut Officer, player: &Player) {
        if self.now < officer.moves {
            return;
        }
        if is_grigori(enemy) {
            self.clear_shot(id, enemy, officer, player);
            return;
        }
        if officer.stays {
            return;
        }
        officer.moves = self.now + steps(self.between(MOVES_EVERY));
        let (Some(foe), Some(eyes)) = (enemy.senses.foe, self.eyes_of_foe(enemy, player)) else {
            return;
        };
        let own = self.objects[&id].place.translation;
        let group = self.group_of(officer);
        let mut places: Vec<DVec3> = if group.is_empty() {
            let nodes = self.timing.graph.iter().flat_map(|graph| &graph.nodes);
            let nodes = nodes.flatten();
            nodes.map(|node| DVec3::from(node.map(f64::from))).collect()
        } else {
            self.places_of_group(group)
        };
        places.retain(|place| {
            let far = place.distance(own);
            (HUMAN_ROOM..MOVES_WITHIN).contains(&far) && place.distance(foe.place) > KEEPS_AWAY
        });
        for _ in 0..MOVES_TRIED.min(places.len()) {
            let one = (self.random() * places.len() as f64) as usize;
            let place = places.swap_remove(one);
            let Some(place) = self.floor_at(place) else {
                continue;
            };
            let sees = self.is_clear(place + DVec3::Z * enemy.breed.eyes, eyes);
            if sees && !self.is_taken(id, place) {
                self.set_out(id, enemy, officer, place, Does::Moves);
                return;
            }
        }
    }

    /// Runs away from a grenade that he sees, if one is near, and out of the way of a boat.
    fn flee(&mut self, id: Id, enemy: &mut Enemy, officer: &mut Officer) -> bool {
        let own = self.objects[&id].place.translation;
        let (away, danger) = if let Some(aside) = self.boat_comes(own) {
            (aside, "danger_vehicle")
        } else if let Some(danger) = self.danger_near(id, enemy, officer) {
            let away = (own - danger).with_z(0.0).try_normalize();
            let eyes = self.eyes_of(id, enemy);
            let is_grenade = self.grenade_near(eyes, FLEES_FROM).is_some();
            (
                away.unwrap_or(DVec3::X),
                if is_grenade { "gren" } else { "danger" },
            )
        } else {
            return false;
        };
        let up = DVec3::Z * enemy.breed.body.height / 2.0;
        let turns = [0.0, 45.0, -45.0, 90.0, -90.0_f64];
        let mut ways = turns.into_iter().filter_map(|turn| {
            let way = DQuat::from_rotation_z(turn.to_radians()) * away * FLEES_TO;
            let place = self.floor_at(own + way)?;
            self.is_clear(own + up, place + up).then_some(place)
        });
        let Some(place) = ways.next() else {
            return false;
        };
        drop(ways);
        self.crouch(id, enemy, false);
        self.set_out(id, enemy, officer, place, Does::Flees);
        self.radio(id, &enemy.squad, danger);
        true
    }

    /// The name of his points, empty if the map has none of them: nobody freezes for that.
    pub(super) fn group_of<'a>(&self, officer: &'a Officer) -> &'a str {
        let is_there = self.hints.iter().any(|hint| hint.group == officer.group);
        if is_there { &officer.group } else { "" }
    }

    /// Whether his points do not let him go to a place. A foe who has come near is no reason to stay.
    pub(super) fn is_held(&self, officer: &Officer, to: DVec3, foe_is: f64) -> bool {
        let group = self.group_of(officer);
        let mut places = self.places_of_group(group).into_iter();
        officer.is_bound
            && !group.is_empty()
            && foe_is > FREES_WITHIN
            && !places.any(|place| place.distance(to) < POINTS_REACH)
    }

    /// In a standoff he looks for another place when the fight has changed, as the map wants it (3.7),
    /// and gets nearer from cover to cover. Returns whether he is on his way.
    fn settle_anew(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        player: &Player,
    ) -> bool {
        let Some(foe) = enemy.senses.foe else {
            return false;
        };
        let was = *officer.foe_was.get_or_insert(foe.place);
        if foe.place.distance(was) > FIGHT_CHANGES {
            officer.foe_was = Some(foe.place);
            officer.is_unsettled = true;
        }
        let Some(reacts) = officer.manner.reacts.filter(|_| !officer.stays) else {
            return false;
        };
        let may = match reacts {
            Reaction::AtOnce | Reaction::AtEase => true,
            Reaction::WhenHiding => officer.is_hurt || self.rounds_left(officer) == 0,
        };
        if may && std::mem::take(&mut officer.is_unsettled) {
            officer.moves = self.now;
            self.change_place(id, enemy, officer, player);
        }
        if officer.does == Does::Ready
            && officer.shot_there >= BURSTS_THERE
            && !officer.manner.stays_in_cover
        {
            officer.shot_there = 0;
            let far = foe.place.distance(self.objects[&id].place.translation);
            let [least, most] = NEARER;
            self.take_cover(id, enemy, officer, player, |place| {
                (least..=most).contains(&(far - place.distance(foe.place)))
            });
        }
        officer.does != Does::Ready
    }

    fn places_of_group(&self, group: &str) -> Vec<DVec3> {
        let own = self.hints.iter().filter(|hint| hint.group == group);
        own.map(|hint| hint.place).collect()
    }

    /// Whoever has his own points goes to that of them which is nearest to his foe.
    fn advance_in_group(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &Officer,
        (to, run): (DVec3, &'static str),
        player: &mut Player,
    ) -> bool {
        let places = self.places_of_group(&officer.group).into_iter();
        let nearest = places.min_by(|a, b| a.distance(to).total_cmp(&b.distance(to)));
        let place = nearest.and_then(|place| self.floor_at(place));
        let own = self.objects[&id].place.translation;
        let place = place.filter(|place| place.distance(own) > THERE);
        place.is_some_and(|place| self.go(id, enemy, place, run, player))
    }

    /// Lets him go down behind something, or stand up again. Bullets that would meet his head then
    /// pass over him.
    pub(super) fn crouch(&mut self, id: Id, enemy: &mut Enemy, is_low: bool) {
        if std::mem::replace(&mut enemy.is_low, is_low) == is_low {
            return;
        }
        let entity = self.objects[&id].entity;
        let build = self.timing.people.get(&entity);
        let Some(hidden) = build.and_then(|build| build.hidden.clone()) else {
            return;
        };
        let standing = self.shapes.get(&entity).map(|shape| shape.pieces.clone());
        let bodies = if is_low { Some(hidden) } else { standing };
        if let Some(bodies) = bodies {
            self.reshape(id, bodies);
        }
    }

    // The manhack.

    /// His manhack leaves his hand and knows whom to fight.
    fn let_manhack_go(&mut self, id: Id, enemy: &Enemy) {
        self.dress(id, Some(WITHOUT_MANHACK));
        let place = self.objects[&id].place;
        let hand = place * DAffine3::from_translation(MANHACK_HAND.into());
        if !self.is_clear(self.eyes_of(id, enemy), hand.translation) {
            return;
        }
        let Some(manhack) = self.make("npc_manhack", hand) else {
            return;
        };
        let now = self.now;
        self.with_kind(manhack, |_, kind| {
            if let (Kind::Enemy(own), Some(foe)) = (kind, enemy.senses.foe) {
                own.squad.clone_from(&enemy.squad);
                own.senses.hear_of(foe.id, foe.place, now);
            }
        });
    }

    // Seen and heard.

    /// Whether his gun is still somewhere under his coat.
    pub(super) fn empty_hands(&mut self, id: Id, are_empty: bool) {
        if let Some(object) = self.objects.get_mut(&id) {
            object.is_holstered = are_empty;
        }
    }

    pub(super) fn sound_steps(&mut self, id: Id, own: [[&str; 2]; 2]) {
        let runs = |(pace, _): (&Pace, _)| pace.speed > LOUD_STEP;
        let own = own[usize::from(self.steps_of(id).is_some_and(runs))];
        self.sound_events(id, &[0, 1].map(|foot| (STEP_EVENTS[foot], own[foot])));
    }
}

/// Whether a bullet would go past the player too near.
pub(super) fn passes_player(player: &Player, from: DVec3, goal: DVec3) -> bool {
    let near = box_of_body(player.body(), player.feet());
    // Whoever attacks the player is shot all the same, only not through the player.
    let is_attacked = goal.distance(near[0].midpoint(near[1])) < SAVES_WITHIN;
    let room = if is_attacked { 0.0 } else { SPARES_WITHIN };
    crosses([near[0] - room, near[1] + room], from, goal - from).is_some()
}
