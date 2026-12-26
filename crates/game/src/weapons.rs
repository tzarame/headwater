//! What the hands do with a weapon: draw it, strike, shoot, take new rounds, change to another one.
//! `docs/behaviour/weapons.md`, section 4.4, and `docs/behaviour/hud.md`, section 4.

use glam::{DAffine3, DVec3, FloatExt};
use headwater_movement::{Body, Hit, PLACEHOLDERS, Player};
use headwater_world::arms::{Arsenal, Weapon};
use headwater_world::decisions::{
    AR2_SPREAD, BALL_CHARGES, BALL_FIRES, BULLET_RANGE, CHOICE_TIME, CLICK_TIME, CLUB_HIT_TIME,
    CLUB_MISS_TIME, CLUB_REACH, CLUB_STOOPS, CLUB_WIDTH, CROSSBOW_LOADS, DRAW_TIME, LEAVES_AT,
    LEAVES_HAND, LOBBED, LOOKS_DOWN, PISTOL_FASTEST, PISTOL_HELD, PISTOL_SPREAD, PULLED_BACK,
    RELOAD_TIME, REVOLVER_CALM, REVOLVER_EVERY, REVOLVER_SPREAD, ROLLED, ROW_ENDS, SHELL_PAUSE,
    SHELL_SPEED, SMG_EVERY, SMG_ROW, SMG_SPREAD, THROW_TIME, THROWN,
};
use headwater_world::figures::InHands;
use headwater_world::keep;
use headwater_world::panes::CLASS;

use crate::bolts::turned;
use crate::damage::{Blow, harm};
use crate::enemies::Noise;
use crate::gravity_gun;
use crate::grenades::{BALL, Charge, Missile};
use crate::hands::ahead;
use crate::kit::number;
use crate::object::{Id, Kind, PLAYER};
use crate::signals::steps;
use crate::{Event, Game};

mod bait;
mod crossbow;
pub(crate) mod rpg;
mod shotgun;

const CROWBAR: &str = "weapon_crowbar";
const GRENADE: &str = "weapon_frag";

/// How a gun shoots (4.4).
struct Gun {
    class: &'static str,
    /// The name of the harm of a bullet.
    harm: &'static str,
    /// Seconds from one shot to the next one, for quick fingers and for a key that is held.
    every: [f64; 2],
    /// Shots that come quicker than the first one are a row: each throws the barrel back a little more. After
    /// the second one it has ended.
    row: [f64; 2],
    /// Degrees for the first shot, for each more in a row, and the most.
    spread: [f64; 3],
    other: Other,
}

/// What the other key shoots.
#[derive(Clone, Copy, PartialEq)]
enum Other {
    Nothing,
    /// A grenade that explodes at the first touch.
    Shell,
    /// The ball of the AR2 (4.9).
    Ball,
}

const GUNS: [Gun; 4] = [
    Gun {
        class: "weapon_pistol",
        harm: "sk_plr_dmg_pistol",
        every: [PISTOL_FASTEST, PISTOL_HELD],
        row: [PISTOL_HELD; 2],
        spread: PISTOL_SPREAD,
        other: Other::Nothing,
    },
    Gun {
        class: "weapon_357",
        harm: "sk_plr_dmg_357",
        every: [REVOLVER_EVERY; 2],
        row: [REVOLVER_EVERY + REVOLVER_CALM; 2],
        spread: REVOLVER_SPREAD,
        other: Other::Nothing,
    },
    Gun {
        class: "weapon_smg1",
        harm: "sk_plr_dmg_smg1",
        every: [SMG_EVERY; 2],
        row: [SMG_ROW, ROW_ENDS],
        spread: SMG_SPREAD,
        other: Other::Shell,
    },
    Gun {
        class: "weapon_ar2",
        harm: "sk_plr_dmg_ar2",
        every: [SMG_EVERY; 2],
        row: [SMG_ROW, ROW_ENDS],
        spread: AR2_SPREAD,
        other: Other::Ball,
    },
];

/// A bullet, as thin as the collision world allows.
pub(crate) const BULLET: Body = Body {
    width: 0.1,
    height: 0.1,
};
/// Long ways are looked at in pieces of this length: whatever is in the box around one is asked.
pub(crate) const PIECE: f64 = 256.0;

/// Events of movements: a sound, and the rounds are in the magazine.
pub(crate) const PLAYS: &str = "ae_cl_playsound";
const FILLS: &str = "3015";
/// The bolt of a crossbow becomes hot.
const GLOWS: &str = "3016";

/// Sounds of choosing.
const OPENS: &str = "Player.WeaponSelectionOpen";
const MOVES: &str = "Player.WeaponSelectionMoveSlot";
const CHOSEN: &str = "Player.WeaponSelected";
const DENIED: &str = "Player.DenyWeaponSelection";
const CLOSES: &str = "Player.WeaponSelectionClose";
const PICKS_UP: &str = "HL2Player.PickupWeapon";
/// All that the player can sound like with weapons, apart from what their scripts name.
pub const SOUNDS: [&str; 7] = [
    OPENS,
    MOVES,
    CHOSEN,
    DENIED,
    CLOSES,
    PICKS_UP,
    bait::SPLASHES,
];

/// What the player wants of the hands in the next step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wants {
    /// The key for it is held, or was pressed since the last step.
    pub attack: bool,
    /// The same for the other key: what else the weapon can do.
    pub attack2: bool,
    pub reload: bool,
    /// Column of the list of weapons, counted from 0.
    pub slot: Option<u32>,
    /// So many weapons further in the list, backwards below 0.
    pub scroll: i32,
    /// The gravity gun, or what was in the hands before it.
    pub swap: bool,
    /// The flashlight on or off.
    pub light: bool,
    /// The key for the squad was pressed.
    pub command: bool,
    /// The key for the glasses of the suit is held.
    pub zooms: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum State {
    #[default]
    Ready,
    Draws,
    Strikes,
    /// Nothing is in the magazine.
    Clicks,
    Reloads,
    PutsAway,
    /// Until the ball of the AR2 leaves. Nothing holds that up.
    Charges,
    /// A grenade is held ready to be thrown until the key is let go.
    PullsBack,
    Throws,
    /// The shotgun after a shot, and before, between and after the rounds that it gets.
    Pumps,
    Opens,
    TakesRound,
    Closes,
}
keep!(
    enum State {
        Ready,
        Draws,
        Strikes,
        Clicks,
        Reloads,
        PutsAway,
        Charges,
        PullsBack,
        Throws,
        Pumps,
        Opens,
        TakesRound,
        Closes,
    }
);

/// A grenade on its way out of the hand.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Throw {
    Far,
    Near,
    Rolls,
}
keep!(
    enum Throw {
        Far,
        Near,
        Rolls,
    }
);

/// The list of weapons while the player chooses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choice {
    /// Number in `Arsenal::weapons`.
    pub weapon: usize,
    /// The step in which it closes by itself.
    ends: u64,
}
keep!(struct Choice { weapon, ends });

#[derive(Default)]
pub struct Hands {
    weapon: Option<usize>,
    /// What comes after this one.
    next: Option<usize>,
    /// What was in the hands before the gravity gun.
    former: Option<usize>,
    state: State,
    /// The step in which the state ends.
    ends: u64,
    /// Number of the movement and since which step it is shown.
    movement: Option<(usize, u64)>,
    was_attacking: bool,
    /// The attack key has done something else and does nothing until it is let go.
    is_spent: bool,
    /// The step of the last shot, and how many came quickly before it.
    last_shot: Option<u64>,
    row: u32,
    /// The step from which on the barrel below can shoot again, or the grenade be thrown.
    other: u64,
    /// The grenade was pulled back low.
    is_low: bool,
    /// When a grenade leaves the hand, and how.
    leaves: Option<(u64, Throw)>,
    choice: Option<Choice>,
    /// The other key was held in the step before.
    was_attacking2: bool,
    /// The player looks through the sight of the crossbow, and how far, from 0 to 1, one step earlier and
    /// now.
    is_zoomed: bool,
    zoom: [f64; 2],
    /// The last rocket of the launcher, until the next one is in. `None` in it: there was no room for it.
    rocket: Option<Option<Id>>,
    /// The shotgun has to be pumped before it shoots again.
    must_pump: bool,
    /// So many barrels of it shoot when the round is in.
    asked: u32,
}
keep!(struct Hands { weapon, next, state, ends, movement, was_attacking, is_spent, last_shot, row, other, is_low, leaves, choice, former, was_attacking2, must_pump, asked, is_zoomed, zoom, rocket });

impl Hands {
    /// Whether these weapons and movements are there: a save can say anything, and files can be gone.
    pub(crate) fn fit(&self, arms: &Arsenal) -> bool {
        let chosen = self.choice.map(|choice| choice.weapon);
        let all = [self.weapon, self.next, self.former, chosen];
        let own = self.weapon.and_then(|number| arms.weapons.get(number));
        all.into_iter()
            .flatten()
            .all(|number| number < arms.weapons.len())
            && (self.movement.zip(own)).is_none_or(|((n, _), own)| n < own.movements.len())
    }

    /// Whether nobody has to be afraid of them for a moment.
    pub(crate) fn is_loading(&self) -> bool {
        matches!(
            self.state,
            State::Reloads | State::Opens | State::TakesRound
        )
    }
}

/// What a bullet or a blow has met.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strike {
    pub place: DVec3,
    /// Away from the surface.
    pub normal: DVec3,
    /// How the bullet or the blow came.
    pub way: DVec3,
    /// The thing that was hit and its entity, `None` for the world.
    pub thing: Option<(Id, usize)>,
    /// Where it was.
    pub at: DAffine3,
    /// Number of the piece among those of the thing or of the world.
    pub piece: usize,
    pub is_bullet: bool,
    /// A group of marks (`scripts/decals_subrect.txt`, in lower case) in place of that of the surface.
    pub leaves: Option<&'static str>,
}

impl Strike {
    /// Where it was, looking back to where it came from: there the blood flies.
    pub fn back(&self) -> DAffine3 {
        DAffine3 {
            matrix3: turned(-self.way),
            translation: self.place,
        }
    }
}

impl Game {
    /// What the hands show now, `share` of the way from the step before to the last one.
    pub fn in_hands(&self, share: f64) -> Option<InHands> {
        // Something else is before the eyes, or both hands are on a gun that stands.
        let is_free =
            !self.has_sight() && !self.is_zooming() && self.mans.is_none() && self.gaze.is_none();
        // The game cannot draw them right either while it mixes two pictures.
        let is_free = is_free && self.second_view(share).is_none();
        let (movement, since) = self.hands.movement.filter(|_| is_free)?;
        Some(InHands {
            weapon: self.hands.weapon?,
            movement,
            seconds: self.time(share) - crate::seconds(since),
            claws: self.claws.open[0].lerp(self.claws.open[1], share) as f32,
            pulls: self.beam_end(share),
        })
    }

    /// The list of weapons, while the player chooses from it.
    pub fn choice(&self) -> Option<Choice> {
        self.hands.choice
    }

    /// The weapon in the hands, and the rounds in its magazine if it has one.
    pub fn weapon(&self) -> Option<(&Weapon, Option<u32>)> {
        let weapon = &self.arms.weapons[self.hands.weapon?];
        let clip = weapon.script.clip.map(|_| self.rounds(weapon));
        Some((weapon, clip))
    }

    /// Numbers of the weapons that the player has, in the order of the list.
    pub fn own_weapons(&self) -> Vec<usize> {
        let all = self.arms.weapons.iter().enumerate();
        let own = all.filter(|(_, weapon)| self.kit.weapons.contains_key(&weapon.class));
        let mut own: Vec<_> = own.map(|(number, _)| number).collect();
        own.sort_by_key(|number| self.arms.weapons[*number].script.slot);
        own
    }

    fn rounds(&self, weapon: &Weapon) -> u32 {
        self.kit
            .weapons
            .get(&weapon.class)
            .copied()
            .unwrap_or_default()
    }

    /// Returns how many rounds of a weapon that lies there were of use, or 1 for the weapon itself (3.1).
    pub(crate) fn take_weapon(&mut self, class: &str) -> u32 {
        let arms = self.arms.clone();
        let Some(number) = arms.weapons.iter().position(|weapon| weapon.class == class) else {
            return 0;
        };
        let script = &arms.weapons[number].script;
        let kind = script.ammo[0].as_deref();
        if self.kit.weapons.contains_key(class) {
            return kind.map_or(0, |kind| self.kit.add_ammo(&arms, kind, script.gift));
        }
        let rounds = script.gift.min(script.clip.unwrap_or_default());
        self.kit.weapons.insert(class.to_owned(), rounds);
        if let Some(kind) = kind.filter(|_| script.gift > rounds) {
            // What does not fit into the magazine.
            self.kit.add_ammo(&arms, kind, script.gift - rounds);
        }
        self.say(PICKS_UP);
        let own = self.hands.next.or(self.hands.weapon);
        let is_better = own.is_none_or(|own| script.weight > arms.weapons[own].script.weight);
        if is_better && script.is_wanted && !self.hands.was_attacking {
            self.change_to(number);
        }
        1
    }

    fn say(&mut self, sound: &str) {
        self.tell(PLAYER, Event::Plays(sound.to_owned()));
    }

    /// A sound that the script of the weapon names.
    pub(crate) fn sound(&mut self, weapon: usize, what: &str) {
        let name = self.arms.weapons[weapon].script.sounds.get(what).cloned();
        if let Some(name) = name {
            self.say(&name);
        }
    }

    /// Shows one of the movements with this activity. Returns how long it takes, `usual` seconds if
    /// there is none.
    fn move_hands(&mut self, activity: &str, usual: f64) -> f64 {
        let arms = self.arms.clone();
        let Some(weapon) = self.hands.weapon.map(|number| &arms.weapons[number]) else {
            return usual;
        };
        let is_empty = weapon.script.clip.is_some() && self.rounds(weapon) == 0;
        let all = weapon.movements.iter().enumerate();
        let fits: Vec<_> = all.filter(|(_, own)| own.activity == activity).collect();
        // Some have another one for an open bolt, with the same activity.
        let same = |own: &&(usize, _)| {
            let (_, own): (_, &headwater_world::arms::Movement) = **own;
            own.name.ends_with("empty") == is_empty
        };
        let best: Vec<_> = fits.iter().filter(same).copied().collect();
        let fits = if best.is_empty() { fits } else { best };
        if fits.is_empty() {
            return usual;
        }
        let (number, movement) = fits[(self.random() * fits.len() as f64) as usize];
        self.hands.movement = Some((number, self.now));
        movement.seconds
    }

    fn enter(&mut self, state: State, seconds: f64) {
        self.hands.state = state;
        self.hands.ends = self.now + steps(seconds);
    }

    /// Puts the weapon in the hands away and draws another one.
    fn change_to(&mut self, weapon: usize) {
        if self.hands.next.or(self.hands.weapon) == Some(weapon) {
            return;
        }
        let arms = self.arms.clone();
        if arms.weapons[weapon].class == gravity_gun::CLASS {
            self.hands.former = self.hands.next.or(self.hands.weapon);
        }
        self.rest_gun();
        self.hands.next = Some(weapon);
        // Rounds move only at the end of a reload, and grenades when they leave the hand, so nothing is
        // lost.
        self.hands.leaves = None;
        if !matches!(self.hands.state, State::PutsAway | State::Charges) {
            self.put_away();
        }
    }

    fn put_away(&mut self) {
        let time = if self.hands.weapon.is_some() {
            self.move_hands("act_vm_holster", 0.0)
        } else {
            0.0
        };
        self.enter(State::PutsAway, time);
    }

    /// To the gravity gun, and back from it to what was there before or else to the best one.
    fn swap(&mut self) {
        let arms = self.arms.clone();
        let own = self.own_weapons();
        let is_gun = |number: &usize| arms.weapons[*number].class == gravity_gun::CLASS;
        let Some(gun) = own.iter().copied().find(is_gun) else {
            return;
        };
        if self.hands.next.or(self.hands.weapon) != Some(gun) {
            self.change_to(gun);
            return;
        }
        let former = self.hands.former.filter(|former| own.contains(former));
        let others = own.into_iter().filter(|own| *own != gun);
        let best = others.max_by_key(|number| arms.weapons[*number].script.weight);
        if let Some(weapon) = former.or(best) {
            self.change_to(weapon);
        }
    }

    /// Whether the hands are free for something new.
    pub(crate) fn are_hands_ready(&self) -> bool {
        self.hands.state == State::Ready
    }

    /// Shows a movement and does nothing else for so many seconds.
    pub(crate) fn pause_hands(&mut self, activity: &str, seconds: f64) {
        self.move_hands(activity, seconds);
        self.enter(State::Strikes, seconds);
    }

    /// The player needs both hands for something else. As soon as [`Self::use_hands`] comes again, it
    /// takes out what was in them.
    pub(crate) fn drop_all(&mut self) {
        self.open_hands();
        self.rest_gun();
        self.hands = Hands {
            former: self.hands.former,
            ..Hands::default()
        };
    }

    /// Takes the weapon out that the player had in the hands on the way here.
    pub(crate) fn take_out(&mut self) {
        let arms = self.arms.clone();
        let class = self.kit.in_hands.clone();
        let is_it = |weapon: &Weapon| Some(&weapon.class) == class.as_ref();
        if let Some(number) = arms.weapons.iter().position(is_it) {
            self.change_to(number);
        }
    }

    /// One step of the hands.
    pub(crate) fn use_hands(&mut self, player: &Player, look: [f32; 2]) {
        let mut wants = std::mem::take(&mut self.wants);
        if self.is_zooming() {
            (wants.attack, wants.attack2) = (false, false);
        }
        if self.hands.weapon.is_none() && self.hands.next.is_none() {
            self.take_out();
        }
        self.choose(&wants);
        if wants.swap {
            self.swap();
        }
        if !wants.attack {
            self.hands.is_spent = false;
        } else if self.hands.choice.is_some() {
            // This confirms the choice and does not shoot.
            let choice = self.hands.choice.take().expect("it was just there");
            self.hands.is_spent = true;
            self.say(CHOSEN);
            self.change_to(choice.weapon);
        } else if self.is_holding() && !self.holds_by_gun() {
            // This throws, and it does not strike with full hands.
            self.hands.is_spent = true;
            self.throw();
        }
        let attacks = wants.attack && !self.hands.is_spent;
        let attacks2 = wants.attack2 && self.hands.choice.is_none();
        let is_pressed = attacks && !self.hands.was_attacking;
        self.hands.was_attacking = attacks;
        let was_attacking2 = std::mem::replace(&mut self.hands.was_attacking2, attacks2);
        let is_pressed2 = attacks2 && !was_attacking2;

        if self.hands.state == State::Charges && self.now >= self.hands.ends {
            self.let_ball_out(player, look);
        } else if self.hands.state != State::Ready && self.now >= self.hands.ends {
            self.go_on();
        }
        let holds = self
            .hands
            .weapon
            .map(|number| &self.arms.weapons[number].class[..]);
        self.move_sight(holds == Some(crossbow::CLASS));
        let Some(number) = self.hands.weapon else {
            return;
        };
        let arms = self.arms.clone();
        let weapon = &arms.weapons[number];
        let gun = GUNS.iter().find(|gun| gun.class == weapon.class);
        if weapon.class == CROWBAR {
            if attacks && self.hands.state == State::Ready {
                self.swing(number, player, look);
            }
        } else if weapon.class == gravity_gun::CLASS {
            self.work_gravity_gun(number, player, look, [is_pressed, attacks2]);
        } else if weapon.class == GRENADE {
            self.work_grenade(player, look, [attacks, attacks2]);
        } else if weapon.class == bait::CLASS {
            self.work_bait(player, look, [attacks, is_pressed2]);
        } else if weapon.class == shotgun::CLASS {
            let keys = [[attacks, attacks2], [is_pressed, is_pressed2]];
            self.work_shotgun(number, player, look, keys, wants.reload);
        } else if weapon.class == crossbow::CLASS {
            self.work_crossbow(number, player, look, (attacks, is_pressed), is_pressed2);
        } else if weapon.class == rpg::CLASS {
            self.work_rpg(number, player, look, (attacks, is_pressed));
        } else if let Some(gun) = gun {
            match gun.other {
                Other::Shell if attacks2 => self.shoot_shell(number, player, look),
                Other::Ball if attacks2 => self.charge_ball(number),
                _ => {}
            }
            self.work_gun(
                number,
                gun,
                player,
                look,
                (attacks, is_pressed),
                wants.reload,
            );
        }
        let Some(number) = self.hands.weapon else {
            return;
        };
        let weapon = &arms.weapons[number];
        let is_empty = weapon.script.clip.is_some() && self.rounds(weapon) == 0;
        let has_own = |activity: &str| weapon.movements.iter().any(|m| m.activity == activity);
        let rests = if self.holds_by_gun() {
            gravity_gun::HOLDS
        } else if is_empty && has_own("act_vm_idle_empty") {
            "act_vm_idle_empty"
        } else {
            "act_vm_idle"
        };
        // What has ended without anything new goes over into standing still.
        let is_over = self.hands.movement.is_none_or(|(movement, since)| {
            let movement = &weapon.movements[movement];
            if movement.loops {
                movement.activity != rests
            } else {
                self.now >= since + steps(movement.seconds)
            }
        });
        if is_over && self.hands.state == State::Ready {
            self.move_hands(rests, 0.0);
        }
        self.follow_movement(weapon);
    }

    /// What the movement of the hands tells to happen in this step (4.3).
    fn follow_movement(&mut self, weapon: &Weapon) {
        let Some((movement, since)) = self.hands.movement else {
            return;
        };
        for (second, name, text) in &weapon.movements[movement].events {
            if since + steps(*second) != self.now {
                continue;
            }
            match &name[..] {
                PLAYS => self.say(text),
                // The end of the movement comes later than the rounds.
                FILLS if self.hands.state == State::Reloads => self.load(u32::MAX),
                GLOWS if weapon.class == crossbow::CLASS => {
                    if let Some(number) = self.hands.weapon {
                        self.sound(number, "special1");
                    }
                }
                _ => {}
            }
        }
    }

    /// A state has come to its end.
    fn go_on(&mut self) {
        // Ready for the next one, unless something follows by itself.
        let ended = std::mem::take(&mut self.hands.state);
        let shotgun = self
            .hands
            .weapon
            .filter(|number| self.arms.weapons[*number].class == shotgun::CLASS);
        if shotgun.is_some_and(|number| self.goes_on_with_shotgun(number, ended)) {
            return;
        }
        match ended {
            State::PutsAway => {
                self.hands.weapon = self.hands.next.take();
                self.hands.movement = None;
                self.hands.row = 0;
                self.hands.must_pump = false;
                self.hands.asked = 0;
                let number = self.hands.weapon;
                let class = number.map(|number| self.arms.weapons[number].class.clone());
                self.kit.in_hands = class;
                let time = self.move_hands("act_vm_draw", DRAW_TIME);
                self.enter(State::Draws, time);
            }
            State::Reloads => self.load(u32::MAX),
            State::Clicks => self.reload(),
            State::Throws => self.next_grenade(),
            _ => {}
        }
    }

    fn swing(&mut self, number: usize, player: &Player, look: [f32; 2]) {
        self.sound(number, "single_shot");
        self.make_noise(Noise::Blow, player.feet());
        let ahead = ahead(look);
        // Who strikes at the floor bends down.
        let way = ahead * (CLUB_REACH + CLUB_STOOPS * ahead.z.min(0.0).powi(2));
        let club = Body {
            width: CLUB_WIDTH,
            height: CLUB_WIDTH,
        };
        let eyes = player.eyes();
        let meets = |body: Body| {
            let hits = self
                .world
                .all_on_way(body, eyes - DVec3::Z * body.height / 2.0, way);
            // Not a low ceiling, which the box touches before it moves. Grates stop a blow, unlike a bullet.
            let stops = |hit: &&Hit| {
                let entity = self.owner(hit.mover);
                hit.share > 0.0 && !self.fences.contains(&(entity, hit.piece))
            };
            let hit = hits.iter().find(stops)?;
            Some(Strike {
                way,
                ..self.struck(hit, eyes + way * hit.share, body)
            })
        };
        let Some(strike) = meets(BULLET).or_else(|| meets(club)) else {
            let time = self.move_hands("act_vm_misscenter", CLUB_MISS_TIME);
            self.enter(State::Strikes, time);
            return;
        };
        let is_alive = strike
            .thing
            .is_some_and(|(id, _)| self.people.contains(&id));
        let what = if is_alive {
            "melee_hit"
        } else {
            "melee_hit_world"
        };
        self.sound(number, what);
        let amount = number_of(self, "sk_plr_dmg_crowbar");
        let strike = Strike {
            is_bullet: false,
            ..strike
        };
        let is_end = self.strike(strike, amount, harm::CLUB, player.eyes(), PLAYER);
        let activity = if is_end {
            "act_vm_hitkill"
        } else {
            "act_vm_hitcenter"
        };
        self.move_hands(activity, CLUB_HIT_TIME);
        // The movement of the end is longer than the blow.
        self.enter(State::Strikes, CLUB_HIT_TIME);
    }

    /// `(held, pressed)` tells about the attack key.
    fn work_gun(
        &mut self,
        number: usize,
        gun: &Gun,
        player: &Player,
        look: [f32; 2],
        (is_held, is_pressed): (bool, bool),
        wants_reload: bool,
    ) {
        let arms = self.arms.clone();
        let weapon = &arms.weapons[number];
        let rounds = self.rounds(weapon);
        let can_shoot = match self.hands.state {
            State::Ready | State::Strikes => true,
            // Whoever has a round left does not have to wait.
            State::Reloads => is_pressed && rounds > 0,
            _ => false,
        };
        let since = |shot: u64| (self.now - shot) as f64;
        let passed = self.hands.last_shot.map_or(f64::INFINITY, since);
        let pause = gun.every[usize::from(!is_pressed)];
        if is_held && can_shoot && passed >= steps(pause) as f64 {
            if rounds == 0 {
                self.sound(number, "empty");
                let time = self.move_hands("act_vm_dryfire", CLICK_TIME);
                self.enter(State::Clicks, time);
                return;
            }
            self.hands.row = match passed {
                passed if passed < steps(gun.row[0]) as f64 => self.hands.row + 1,
                passed if passed >= steps(gun.row[1]) as f64 => 0,
                _ => self.hands.row,
            };
            self.hands.last_shot = Some(self.now);
            self.kit.weapons.insert(weapon.class.clone(), rounds - 1);
            self.sound(number, "single_shot");
            self.make_noise(Noise::Shot, player.feet());
            // Each of them throws the barrel back a little more.
            let activity = match self.hands.row {
                // It is back long before the next one of these.
                _ if gun.every[0] >= PISTOL_HELD => "act_vm_primaryattack",
                0 => "act_vm_primaryattack",
                1 => "act_vm_recoil1",
                2 => "act_vm_recoil2",
                _ => "act_vm_recoil3",
            };
            let time = self.move_hands(activity, PISTOL_HELD);
            self.enter(State::Strikes, time);
            let [first, more, most] = gun.spread;
            let spread = (first + more * f64::from(self.hands.row)).min(most);
            let amount = number_of(self, gun.harm);
            self.shoot(player.eyes(), look, spread, amount);
        } else if wants_reload && matches!(self.hands.state, State::Ready | State::Strikes) {
            self.reload();
        }
    }

    /// The barrel below the first one shoots a grenade that explodes at the first touch.
    fn shoot_shell(&mut self, number: usize, player: &Player, look: [f32; 2]) {
        let arms = self.arms.clone();
        let can_shoot = matches!(self.hands.state, State::Ready | State::Strikes);
        let Some(kind) = &arms.weapons[number].script.ammo[1] else {
            return;
        };
        if !can_shoot || self.now < self.hands.other {
            return;
        }
        self.hands.other = self.now + steps(SHELL_PAUSE);
        if self.kit.ammo(kind) == 0 {
            self.sound(number, "empty");
            return;
        }
        *self.kit.ammo.entry(kind.clone()).or_default() -= 1;
        self.sound(number, "double_shot");
        self.make_noise(Noise::Shot, player.feet());
        let time = self.move_hands("act_vm_secondaryattack", SHELL_PAUSE);
        self.enter(State::Strikes, time);
        let charge = self.charge_of("sk_plr_dmg_smg1_grenade", "sk_smg1_grenade_radius");
        self.launch(player, look, SHELL_SPEED, charge, Missile::Shell);
    }

    /// The ball of the AR2 leaves half a second after the key.
    fn charge_ball(&mut self, number: usize) {
        let arms = self.arms.clone();
        let can_shoot = matches!(self.hands.state, State::Ready | State::Strikes);
        let Some(kind) = &arms.weapons[number].script.ammo[1] else {
            return;
        };
        if !can_shoot || self.now < self.hands.other {
            return;
        }
        if self.kit.ammo(kind) == 0 {
            self.hands.other = self.now + steps(SHELL_PAUSE);
            self.sound(number, "empty");
            return;
        }
        self.sound(number, "special1");
        self.move_hands("act_vm_fidget", BALL_CHARGES);
        self.enter(State::Charges, BALL_CHARGES);
    }

    fn let_ball_out(&mut self, player: &Player, look: [f32; 2]) {
        let arms = self.arms.clone();
        let Some(number) = self.hands.weapon else {
            return;
        };
        if let Some(kind) = &arms.weapons[number].script.ammo[1] {
            let own = self.kit.ammo.entry(kind.clone()).or_default();
            *own = own.saturating_sub(1);
        }
        self.sound(number, "double_shot");
        self.make_noise(Noise::Shot, player.feet());
        let ahead = ahead(look);
        self.launch_ball(player, ahead);
        let time = self.move_hands("act_vm_secondaryattack", BALL_FIRES);
        self.enter(State::Strikes, time);
        self.hands.other = self.hands.ends;
        if self.hands.next.is_some() {
            // Somebody wanted another weapon meanwhile.
            self.put_away();
        }
    }

    fn charge_of(&self, amount: &str, radius: &str) -> Charge {
        Charge {
            amount: number_of(self, amount),
            radius: number_of(self, radius),
            by: PLAYER,
            without: 0,
            kind: harm::BLAST,
        }
    }

    /// Sends a grenade away from the eyes, but not from inside of a wall.
    fn launch(
        &mut self,
        player: &Player,
        look: [f32; 2],
        [ahead, up]: [f64; 2],
        charge: Charge,
        missile: Missile,
    ) {
        let way = crate::hands::ahead(look);
        let half = DVec3::Z * BALL.height / 2.0;
        let out = way * LEAVES_HAND;
        let hit = self.world.sweep(BALL, player.eyes() - half, out);
        let from = player.eyes() + out * hit.map_or(1.0, |hit| hit.share);
        let own = if missile == Missile::Shell {
            DVec3::ZERO
        } else {
            player.velocity()
        };
        let velocity = way * ahead + DVec3::Z * up + own;
        self.throw_grenade((from, velocity), charge, missile);
    }

    /// Pulls a grenade back while one of the keys is held, and throws it when that is let go (4.5).
    fn work_grenade(&mut self, player: &Player, look: [f32; 2], [first, second]: [bool; 2]) {
        match self.hands.state {
            State::Ready if (first || second) && self.kit.ammo("grenade") > 0 => {
                self.hands.is_low = !first;
                let activity = if first {
                    "act_vm_pullback_high"
                } else {
                    "act_vm_pullback_low"
                };
                self.move_hands(activity, PULLED_BACK);
                self.hands.state = State::PullsBack;
                self.hands.ends = u64::MAX;
                self.hands.other = self.now + steps(self.second_of("3900", PULLED_BACK));
            }
            State::PullsBack => {
                let is_held = if self.hands.is_low { second } else { first };
                if is_held || self.now < self.hands.other {
                    return;
                }
                let is_crouched = player.body().height < PLACEHOLDERS.standing_height;
                let (how, activity, event) = if !self.hands.is_low {
                    (Throw::Far, "act_vm_throw", "3005")
                } else if is_crouched && f64::from(look[0]) > LOOKS_DOWN {
                    (Throw::Rolls, "act_vm_secondaryattack", "3013")
                } else {
                    (Throw::Near, "act_vm_haulback", "3016")
                };
                let time = self.move_hands(activity, THROW_TIME);
                self.enter(State::Throws, time);
                let leaves = self.now + steps(self.second_of(event, LEAVES_AT));
                self.hands.leaves = Some((leaves, how));
            }
            _ => {}
        }
        let Some((_, how)) = self.hands.leaves.take_if(|(step, _)| *step <= self.now) else {
            return;
        };
        if let Some(left) = self.kit.ammo.get_mut("grenade") {
            *left = left.saturating_sub(1);
        }
        let charge = self.charge_of("sk_plr_dmg_fraggrenade", "sk_fraggrenade_radius");
        match how {
            Throw::Far => self.launch(player, look, THROWN, charge, Missile::Grenade),
            Throw::Near => self.launch(player, look, LOBBED, charge, Missile::Grenade),
            Throw::Rolls => {
                let yaw = f64::from(look[1]).to_radians();
                let ahead = DVec3::new(yaw.cos(), yaw.sin(), 0.0);
                let feet = player.feet() + DVec3::Z;
                let hit = self.world.sweep(BALL, feet, ahead * LEAVES_HAND);
                let out = ahead * LEAVES_HAND * hit.map_or(1.0, |hit| hit.share);
                let from = feet + out + DVec3::Z * BALL.height / 2.0;
                let velocity = ahead * ROLLED + player.velocity().with_z(0.0);
                self.throw_grenade((from, velocity), charge, Missile::Grenade);
            }
        }
    }

    /// The second of the movement of the hands at which this happens.
    fn second_of(&self, event: &str, usual: f64) -> f64 {
        let shown = self.hands.weapon.zip(self.hands.movement);
        let events = shown.map(|(weapon, (movement, _))| {
            let weapon = &self.arms.weapons[weapon];
            &weapon.movements[movement].events
        });
        let mut events = events.into_iter().flatten();
        let own = events.find(|(_, name, _)| name == event);
        own.map_or(usual, |(second, ..)| *second)
    }

    /// Takes the next grenade, or another weapon if that was the last one.
    fn next_grenade(&mut self) {
        if self.kit.ammo("grenade") > 0 {
            let time = self.move_hands("act_vm_draw", DRAW_TIME);
            self.enter(State::Draws, time);
            return;
        }
        self.kit.weapons.remove(GRENADE);
        self.hands.weapon = None;
        self.hands.movement = None;
        self.kit.in_hands = None;
        self.take_best();
    }

    /// The one of the other weapons that counts most.
    fn take_best(&mut self) {
        let weight = |number: &usize| self.arms.weapons[*number].script.weight;
        let others = self.own_weapons().into_iter();
        let others = others.filter(|number| Some(*number) != self.hands.weapon);
        if let Some(best) = others.max_by_key(weight) {
            self.change_to(best);
        }
    }

    /// Begins to take new rounds, if there are any and there is room for them.
    fn reload(&mut self) {
        let arms = self.arms.clone();
        let Some(number) = self.hands.weapon else {
            return;
        };
        let weapon = &arms.weapons[number];
        let room = weapon.script.clip.unwrap_or_default() > self.rounds(weapon);
        let kind = weapon.script.ammo[0].as_deref();
        if !room || kind.is_none_or(|kind| self.kit.ammo(kind) == 0) {
            return;
        }
        if weapon.class == shotgun::CLASS {
            self.open_shotgun(self.rounds(weapon) == 0);
            return;
        }
        self.sound(number, "reload");
        let usual = match &weapon.class[..] {
            crossbow::CLASS => CROSSBOW_LOADS,
            _ => RELOAD_TIME,
        };
        let time = self.move_hands("act_vm_reload", usual);
        self.enter(State::Reloads, time);
    }

    /// New rounds go into the magazine, no more than so many.
    fn load(&mut self, most: u32) {
        let arms = self.arms.clone();
        let Some(weapon) = self.hands.weapon.map(|number| &arms.weapons[number]) else {
            return;
        };
        let (Some(clip), Some(kind)) = (weapon.script.clip, &weapon.script.ammo[0]) else {
            return;
        };
        let rounds = self.rounds(weapon);
        let own = self.kit.ammo.entry(kind.clone()).or_default();
        let moved = clip.saturating_sub(rounds).min(*own).min(most);
        *own -= moved;
        self.kit
            .weapons
            .insert(weapon.class.clone(), rounds + moved);
    }

    fn shoot(&mut self, eyes: DVec3, look: [f32; 2], spread: f64, amount: f64) {
        let ahead = ahead(look);
        let way = self.scatter(ahead, spread);
        let way = self.aimed(eyes, way);
        let strike = self.trace(BULLET, eyes, way);
        self.shoot_missiles(eyes, strike.map_or(eyes + way, |own| own.place));
        if let Some(strike) = strike {
            self.strike(strike, amount, harm::BULLET, eyes, PLAYER);
        }
    }

    /// The way of a bullet that is aimed `ahead` and leaves it by so many degrees at most: evenly over
    /// the whole disc around the aim.
    pub(crate) fn scatter(&mut self, ahead: DVec3, spread: f64) -> DVec3 {
        let aside = self.random().sqrt() * spread.to_radians().tan();
        let turn = self.random() * std::f64::consts::TAU;
        let ahead = ahead.normalize();
        let (left, up) = ahead.any_orthonormal_pair();
        let way = ahead + (left * turn.cos() + up * turn.sin()) * aside;
        way.normalize() * BULLET_RANGE
    }

    /// Lets something feel a blow, and everybody see and hear it. Returns whether that was its end.
    pub(crate) fn strike(
        &mut self,
        strike: Strike,
        amount: f64,
        kind: u32,
        from: DVec3,
        by: Id,
    ) -> bool {
        if strike.is_bullet {
            self.wet_bullet(from, strike.place);
        }
        self.tell(PLAYER, Event::Struck(strike));
        let Some((id, _)) = strike.thing else {
            return false;
        };
        if kind == harm::CLUB {
            // Hands and crowbar open it alike.
            self.with_kind(id, |game, kind| {
                if let Kind::Chest(chest) = kind {
                    game.open_chest(id, chest);
                }
            });
        }
        let (amount, kind) = self.on_part(&strike, amount, kind);
        let blow = Blow {
            amount,
            kind,
            from: Some(from),
            at: Some(strike.place),
            by,
        };
        self.hurt(id, blow)
    }

    /// The first thing on a straight way that stops a blow.
    pub(crate) fn trace(&self, body: Body, from: DVec3, way: DVec3) -> Option<Strike> {
        self.trace_past(body, from, way, |_| false)
    }

    pub(crate) fn trace_past(
        &self,
        body: Body,
        from: DVec3,
        way: DVec3,
        skips: impl Fn(Option<usize>) -> bool,
    ) -> Option<Strike> {
        let length = way.length();
        let pieces = (length / PIECE).ceil().max(1.0);
        let step = way / pieces;
        let start = from - DVec3::Z * body.height / 2.0;
        let mut place = from;
        for number in 0..pieces as usize {
            let feet = start + step * number as f64;
            let hits = self.world.all_on_way(body, feet, step);
            let stops = |hit: &&Hit| {
                let entity = self.owner(hit.mover);
                !self.sieves.contains(&(entity, hit.piece)) && !skips(entity)
            };
            if let Some(hit) = hits.iter().find(stops) {
                place += step * hit.share;
                return Some(Strike {
                    way: step,
                    ..self.struck(hit, place, body)
                });
            }
            place += step;
        }
        None
    }

    fn owner(&self, mover: Option<usize>) -> Option<usize> {
        self.entity_of(mover?)
    }

    fn struck(&self, hit: &Hit, middle: DVec3, body: Body) -> Strike {
        let thing = hit.mover.and_then(|mover| self.of_mover(mover));
        let thing = thing.map(|id| (id, &self.objects[&id]));
        Strike {
            // The side of the box that met it.
            place: middle - hit.normal * body.width / 2.0,
            normal: hit.normal,
            way: -hit.normal,
            thing: thing.map(|(id, object)| (id, object.entity)),
            at: thing.map_or(DAffine3::IDENTITY, |(_, object)| {
                object.place * object.from_map
            }),
            // A pane with holes has other pieces than the map, all of the same glass.
            piece: match thing {
                Some((_, object)) if object.class == CLASS => 0,
                _ => hit.piece,
            },
            is_bullet: body == BULLET,
            leaves: None,
        }
    }

    /// Keys and wheel go through the list of weapons.
    fn choose(&mut self, wants: &Wants) {
        if self
            .hands
            .choice
            .is_some_and(|choice| choice.ends <= self.now)
        {
            self.hands.choice = None;
            self.say(CLOSES);
        }
        if wants.slot.is_none() && wants.scroll == 0 {
            return;
        }
        let own = self.own_weapons();
        let slot = |number: &usize| self.arms.weapons[*number].script.slot[0];
        let open = self.hands.choice.map(|choice| choice.weapon);
        let now = open.or(self.hands.next).or(self.hands.weapon);
        let place = own.iter().position(|number| Some(*number) == now);
        let found = if let Some(wanted) = wants.slot {
            let column: Vec<_> = own.iter().filter(|n| slot(n) == wanted).copied().collect();
            if column.is_empty() {
                self.say(DENIED);
                return;
            }
            // A second time leads down the column.
            let place = open.and_then(|open| column.iter().position(|n| *n == open));
            column[place.map_or(0, |place| (place + 1) % column.len())]
        } else if !own.is_empty() {
            let count = own.len() as i64;
            let place = place.map_or(0, |place| place as i64 + i64::from(wants.scroll));
            own[place.rem_euclid(count) as usize]
        } else {
            return;
        };
        self.say(if open.is_some() { MOVES } else { OPENS });
        self.hands.choice = Some(Choice {
            weapon: found,
            ends: self.now + steps(CHOICE_TIME),
        });
    }
}

fn number_of(game: &Game, name: &str) -> f64 {
    number(&game.arms.skill, name)
}
