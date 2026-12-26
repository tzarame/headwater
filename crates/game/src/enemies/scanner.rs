//! The scanner: it flies along the paths of the map, looks at people and takes pictures. It harms nobody
//! until it is badly hurt. `docs/behaviour/enemies.md`, section 8, and `helicopter.md`, 8.2.
//!
//! What these leave open is decided here:
//! - On a path it only looks at whom a signal names. Then it comes back to its path.
//! - Without a path it goes to the nearest one in sight whom it may look at, and home again.
//! - The key `target` is the first corner of a path, as if somebody had sent it there.
//! - Whoever leads it to somebody and not along a path has done so as soon as it is near.
//! - The picture tells the policemen around where the player is.
//! - It dives at whoever has hurt it.

use glam::{DAffine3, DQuat, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::{Player, TICK};
use headwater_world::enemies::has_shields;
use headwater_world::keep;
use headwater_world::searchlights;

use super::flight::Wings;
use super::numbers::*;
use super::senses::Side;
use super::{Enemy, Mind, Way, box_of_body, do_touch};
use crate::Game;
use crate::damage::{Blow, harm};
use crate::object::{Id, Keys, Kind, PLAYER, number};
use crate::people::yaw_of;
use crate::signals::steps;
use crate::sounds::Event;

/// Each for those without a shield and for those with one.
const TAKES_PICTURE: [&str; 2] = ["NPC_CScanner.TakePhoto", "NPC_SScanner.TakePhoto"];
const DIVES: [&str; 2] = ["NPC_CScanner.DiveBomb", "NPC_SScanner.DiveBomb"];
const FLIES: [[&str; 1]; 2] = [["NPC_CScanner.FlyLoop"], ["NPC_SScanner.FlyLoop"]];
pub const DEPLOYS: &str = "NPC_SScanner.DeployMine";
pub const SOUNDS: [&str; 7] = [
    TAKES_PICTURE[0],
    DIVES[0],
    FLIES[0][0],
    TAKES_PICTURE[1],
    DIVES[1],
    FLIES[1][0],
    DEPLOYS,
];

pub struct Eye {
    wings: Wings,
    /// Where it stays as long as nothing happens.
    home: DVec3,
    speed: f64,
    /// How far it stays from whom it looks at, the least and the most.
    distance: [f64; 2],
    looks_at: Option<Subjects>,
    /// Name of the first corner of its path, until it knows it.
    path: String,
    /// Where it goes, and whether it goes on from there.
    route: Option<(Id, bool)>,
    /// It stays with this one.
    follows: Option<Id>,
    /// Whom a signal wants it to look at, whether for a picture, and until when it tries.
    told: Option<(Id, bool, u64)>,
    /// At whom it looks by itself, and the step in which it looks around again.
    subject: Option<Id>,
    searches: u64,
    state: State,
    /// From this step on it takes the next picture.
    takes: u64,
}
keep!(struct Eye {
    wings, home, speed, distance, looks_at, path, route, follows, told, subject, searches, state, takes,
});

/// At whom it looks without being told.
#[derive(Clone, Copy, PartialEq)]
enum Subjects {
    All,
    Player,
    Others,
}
keep!(
    enum Subjects {
        All,
        Player,
        Others,
    }
);

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Flies,
    /// Its eye opens until this step, and closes again.
    Opens(u64),
    Closes(u64),
    /// Its siren is heard before it dives at this one.
    Warns(Id, u64),
    Dives(Id, DVec3),
}
keep!(
    enum State {
        Flies,
        Opens(step),
        Closes(step),
        Warns(id, step),
        Dives(id, place),
    }
);

impl Eye {
    pub fn new(entity: &Entity, place: DAffine3) -> Self {
        let subjects =
            match ["OnlyInspectPlayers", "NeverInspectPlayers"].map(|key| entity.is_on(key)) {
                [true, _] => Subjects::Player,
                [_, true] => Subjects::Others,
                _ => Subjects::All,
            };
        Self {
            wings: Wings::default(),
            home: place.translation,
            speed: SCANNER_SPEED,
            distance: SCANNER_DISTANCE,
            looks_at: entity.is_on("ShouldInspect").then_some(subjects),
            path: entity.name("target"),
            route: None,
            follows: None,
            told: None,
            subject: None,
            searches: 0,
            state: State::Flies,
            takes: 0,
        }
    }

    /// Where it stays to look at something: as far away as it is if that is right, and a little above.
    fn near(&self, middle: DVec3, looks: DVec3) -> DVec3 {
        let [least, most] = self.distance;
        let away = (middle - looks).with_z(0.0);
        let far = away.length();
        let far = if (least..=most).contains(&far) {
            far
        } else {
            (least + most) / 2.0
        };
        let away = away.try_normalize().unwrap_or(DVec3::X);
        looks + away * far + DVec3::Z * SCANNER_ABOVE.min(most / 2.0)
    }

    fn is_diving(&self) -> bool {
        matches!(self.state, State::Warns(..) | State::Dives(..))
    }
}

impl Game {
    pub(super) fn tell_scanner(
        &mut self,
        eye: &mut Eye,
        input: &str,
        parameter: &str,
        activator: Id,
    ) -> bool {
        let name = parameter.trim().to_ascii_lowercase();
        let named = || match &name[..] {
            "!activator" => Some(activator),
            name => self.find(name).first().copied(),
        };
        let above_zero = || number(parameter).filter(|number| *number > 0.0);
        match input {
            "inspecttargetphoto" | "inspecttargetspotlight" => {
                let until = self.now + steps(SCANNER_TRIES);
                let is_photo = input == "inspecttargetphoto";
                eye.told = named().map(|who| (who, is_photo, until));
                eye.takes = eye.takes.min(self.now);
            }
            "setfollowtarget" => eye.follows = named(),
            "clearfollowtarget" => eye.follows = None,
            "inputsetflightspeed" => eye.speed = above_zero().unwrap_or(SCANNER_SPEED),
            "setdistanceoverride" => {
                let most = above_zero().unwrap_or(SCANNER_DISTANCE[1]);
                eye.distance = [SCANNER_DISTANCE[0].min(most / 2.0), most];
            }
            _ => return false,
        }
        true
    }

    /// `aiscripted_schedule` sends a scanner to a goal, along a path from there or to stay with it, and a strider
    /// there. `false` for all others.
    pub(crate) fn send_flying(&mut self, id: Id, goal: Id, is_path: bool, stays: bool) -> bool {
        self.with_kind(id, |game, kind| {
            let Kind::Enemy(enemy) = kind else {
                return false;
            };
            if let Mind::Strider(strider) = &mut enemy.mind {
                game.send_strider(id, strider, goal);
                return true;
            }
            let Mind::Scanner(eye) = &mut enemy.mind else {
                return false;
            };
            eye.path.clear();
            eye.route = (!stays).then_some((goal, is_path));
            eye.follows = stays.then_some(goal);
            true
        })
    }

    pub(super) fn scan(&mut self, id: Id, enemy: &mut Enemy, eye: &mut Eye, player: &Player) {
        let kind = usize::from(has_shields(&self.map.name));
        self.hum(id, enemy, &FLIES[kind]);
        let place = self.objects[&id].place;
        let middle = place.translation;
        if eye.is_diving() {
            self.dive(id, enemy, eye, player);
            return;
        }
        let path = std::mem::take(&mut eye.path);
        if !path.is_empty() {
            eye.route = self.find(&path).first().map(|first| (*first, true));
        }
        let is_gone = |id: &Id| !self.objects.contains_key(id);
        eye.route.take_if(|(goal, _)| is_gone(goal));
        eye.follows.take_if(|who| is_gone(who));
        eye.subject.take_if(|who| is_gone(who));
        let now = self.now;
        eye.told
            .take_if(|(who, _, until)| is_gone(who) || *until < now);
        if self.now >= eye.searches {
            eye.searches = self.now + steps(SEEKS_EVERY);
            eye.subject = self.subject_of(eye, middle, player);
        }

        let told = eye.told.map(|(who, ..)| who);
        let subject = told.or(eye.subject.filter(|_| eye.route.is_none()));
        let looks = subject.map(|who| self.place_to_see(who, player));
        let mut slows = true;
        let goal = if let Some(looks) = looks {
            eye.near(middle, looks)
        } else if let Some((corner, _)) = eye.route {
            let goal = self.place_to_see(corner, player);
            self.pass(id, eye, middle, goal);
            // Not at the corners of a path.
            slows = false;
            goal
        } else if let Some(who) = eye.follows {
            eye.home = eye.near(middle, self.place_to_see(who, player));
            eye.home
        } else {
            eye.home
        };
        // Nodes in the air if the map has them, or else high above those on the ground.
        let above = self.timing.air.is_none().then_some(HEAD_HEIGHT);
        let next = self.next_corner(enemy.breed.body, &mut eye.wings, middle, goal, above);
        let mut wanted = if slows {
            ((next - middle) * 2.0).clamp_length_max(eye.speed)
        } else {
            (next - middle).normalize_or_zero() * eye.speed
        };
        let bobs = self.time(1.0) * 3.0 + f64::from(id);
        wanted += DVec3::Z * FLIGHT_BOBS * bobs.cos() * 3.0;
        self.steer(id, &mut eye.wings, wanted);

        let mut yaw = yaw_of(&place);
        let ahead = middle + eye.wings.velocity;
        let is_moving = eye.wings.velocity.truncate().length() > 20.0;
        if let Some(to) = looks.or(is_moving.then_some(ahead)) {
            let most = FLIGHT_TURNS * TICK.as_secs_f64();
            yaw += self.bearing(id, to).clamp(-most, most);
        }
        let flies = (0.0, Some(eye.wings.velocity));
        match self.drift(id, enemy, flies, yaw, player) {
            Way::Free => {}
            // It slides along the wall.
            Way::Blocked => {
                let left = enemy.flyer.as_ref().map(Player::velocity);
                eye.wings.velocity = left.unwrap_or_default();
            }
            Way::Player => eye.wings.velocity = DVec3::ZERO,
        }
        self.light_up(id, looks);
        self.take_picture(id, enemy, eye, subject, player);
    }

    /// Its lamp shines at whom it looks, or ahead and down.
    fn light_up(&mut self, id: Id, looks: Option<DVec3>) {
        let object = &self.objects[&id];
        let (entity, place) = (object.entity, object.place);
        let lamp = match self.searchlights.get(&id) {
            Some(known) => *known,
            None => {
                let entities = self.entities.clone();
                let mut all = entities.iter().enumerate();
                let own = all.find(|(_, own)| searchlights::is_for(own, entity));
                let lamp = own.map(|(number, own)| self.create(number, own, place));
                self.searchlights.insert(id, lamp);
                lamp
            }
        };
        let Some(lamp) = lamp else {
            return;
        };
        let [yaw, down] = match looks.map(|to| to - place.translation) {
            Some(way) => [way.y.atan2(way.x), -way.z.atan2(way.truncate().length())],
            None => [yaw_of(&place), SCANNER_SHINES].map(f64::to_radians),
        };
        let turn = DQuat::from_rotation_z(yaw) * DQuat::from_rotation_y(down);
        self.put(
            lamp,
            DAffine3::from_rotation_translation(turn, place.translation),
        );
    }

    /// Without its scanner no lamp shines.
    pub(crate) fn put_out_searchlights(&mut self) {
        let all = std::mem::take(&mut self.searchlights);
        for (id, lamp) in all {
            if self.is_living_enemy(id) {
                self.searchlights.insert(id, lamp);
            } else if let Some(lamp) = lamp {
                self.remove(lamp, false);
            }
        }
    }

    /// The face of somebody, or where something is.
    fn place_to_see(&self, who: Id, player: &Player) -> DVec3 {
        if who == PLAYER {
            player.eyes()
        } else if self.people.contains(&who) {
            let [min, max] = self.box_around(who, player);
            min.midpoint(max).with_z(max.z - SCANNER_FACES)
        } else {
            self.objects[&who].place.translation
        }
    }

    /// It has come to a corner of its path, or to the end of what it was sent to.
    fn pass(&mut self, id: Id, eye: &mut Eye, middle: DVec3, goal: DVec3) {
        let Some((corner, is_path)) = eye.route else {
            return;
        };
        let is_alive = corner == PLAYER || self.people.contains(&corner);
        let reach = if is_alive {
            eye.distance[1]
        } else {
            SCANNER_PASSES
        };
        if middle.distance(goal) > reach {
            return;
        }
        eye.home = middle;
        eye.route = None;
        if is_path {
            self.fire(corner, "OnPass", "", id);
            let next = self.entities[self.objects[&corner].entity].name("target");
            let next = self.find(&next).first().copied();
            eye.route = next.map(|next| (next, true));
        } else if is_alive {
            eye.subject = Some(corner);
        }
    }

    /// The nearest one in sight at whom it may look.
    fn subject_of(&self, eye: &Eye, middle: DVec3, player: &Player) -> Option<Id> {
        let subjects = eye.looks_at?;
        let others = self.people.iter().copied();
        let others = others.filter(|who| {
            let is_shown = self.objects[who].is_visible;
            subjects != Subjects::Player && is_shown && !self.is_enemy(*who)
        });
        let own = (subjects != Subjects::Others && !self.is_dead()).then_some(PLAYER);
        let near = own.into_iter().chain(others).filter_map(|who| {
            let place = self.place_to_see(who, player);
            let far = middle.distance(place);
            (far < SCANNER_SEES).then_some((far, who, place))
        });
        let mut near: Vec<_> = near.collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Most of those who are hidden stand behind the same wall.
        let mut nearest = near.into_iter().take(MOST_LOOKS);
        let seen = nearest.find(|(.., place)| self.is_visible(middle, *place));
        seen.map(|(_, who, _)| who)
    }

    fn take_picture(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        eye: &mut Eye,
        subject: Option<Id>,
        player: &Player,
    ) {
        match eye.state {
            State::Opens(end) if self.now >= end => {
                self.show_anew(enemy, "retract");
                let end = self.now + self.length_of(id, "retract", SCANNER_CLOSES);
                eye.state = State::Closes(end);
                let opens = self.length_of(id, "flare", SCANNER_OPENS);
                eye.takes = self.now + steps(SCANNER_PAUSE) - opens;
                self.utter(id, TAKES_PICTURE[usize::from(has_shields(&self.map.name))]);
                eye.told = None;
                if subject == Some(PLAYER) {
                    self.fire(id, "OnPhotographPlayer", "", PLAYER);
                    self.betray_player(player);
                }
                let middle = self.objects[&id].place.translation;
                let is_near = middle.distance(player.eyes()) < SCANNER_BLINDS;
                if is_near && self.is_visible(middle, player.eyes()) {
                    self.tell(PLAYER, Event::Dazzled);
                }
            }
            State::Closes(end) if self.now >= end => {
                self.show_anew(enemy, "");
                eye.state = State::Flies;
            }
            State::Flies if self.now >= eye.takes => {
                let is_photo = eye.told.is_none_or(|(_, is_photo, _)| is_photo);
                let Some(who) = subject.filter(|_| is_photo) else {
                    return;
                };
                let middle = self.objects[&id].place.translation;
                let place = self.place_to_see(who, player);
                let reach = eye.distance[1] + SCANNER_PASSES;
                if middle.distance(place) < reach
                    && self.bearing(id, place).abs() < SCANNER_AIMS
                    && self.is_visible(middle, place)
                {
                    self.show_anew(enemy, "flare");
                    let end = self.now + self.length_of(id, "flare", SCANNER_OPENS);
                    eye.state = State::Opens(end);
                }
            }
            _ => {}
        }
    }

    /// The policemen around who look for the player know now where to go.
    fn betray_player(&mut self, player: &Player) {
        let place = player.feet();
        for other in self.people.clone() {
            let far = self.objects[&other].place.translation.distance(place);
            self.with_kind(other, |game, kind| {
                if let Kind::Enemy(own) = kind
                    && own.breed.side == Side::Police
                    && far < SCANNER_TELLS
                    && game.hates(other, own, PLAYER)
                {
                    own.senses.hear_of(PLAYER, place, game.now);
                }
            });
        }
    }

    /// It is badly hurt.
    pub(super) fn begin_dive(&mut self, id: Id, eye: &mut Eye, prey: Id) {
        let is_there = prey == PLAYER && !self.is_dead() || self.people.contains(&prey);
        if is_there && !eye.is_diving() {
            self.utter(id, DIVES[usize::from(has_shields(&self.map.name))]);
            eye.state = State::Warns(prey, self.now + steps(SCANNER_WARNS));
        }
    }

    fn dive(&mut self, id: Id, enemy: &mut Enemy, eye: &mut Eye, player: &Player) {
        let place = self.objects[&id].place;
        let middle = place.translation;
        let prey = match eye.state {
            State::Warns(prey, end) if self.objects.contains_key(&prey) => {
                let to = self.place_to_see(prey, player);
                let way = (to - middle).normalize_or_zero();
                if self.now >= end {
                    eye.state = State::Dives(prey, way);
                }
                eye.wings.velocity *= 0.95;
                let yaw = yaw_of(&place) + self.bearing(id, to);
                let flies = (0.0, Some(eye.wings.velocity));
                self.drift(id, enemy, flies, yaw, player);
                return;
            }
            State::Dives(prey, way) => {
                eye.wings.velocity = way * DIVE_SPEED;
                prey
            }
            _ => {
                eye.state = State::Flies;
                return;
            }
        };
        let flies = (0.0, Some(eye.wings.velocity));
        let is_stopped = self.drift(id, enemy, flies, yaw_of(&place), player) != Way::Free;
        let is_there = prey == PLAYER || self.people.contains(&prey);
        let reach = DIVE_SPEED * TICK.as_secs_f64();
        let feet = enemy.breed.feet(self.objects[&id].place.translation);
        let own = box_of_body(enemy.breed.body, feet);
        let has_hit = is_there && do_touch(own, self.box_around(prey, player), reach);
        if has_hit {
            let blow = Blow {
                amount: match crate::kit::number(&self.arms.skill, "sk_scanner_dmg_dive") {
                    amount if amount > 0.0 => amount,
                    _ => DIVE_HARM,
                },
                kind: harm::CRUSH,
                from: Some(middle),
                at: None,
                by: id,
            };
            self.hurt(prey, blow);
        }
        if has_hit || is_stopped {
            // It does not get over that.
            let blow = Blow {
                amount: f64::MAX,
                kind: harm::CRUSH,
                from: None,
                at: None,
                by: id,
            };
            self.wound(id, enemy, blow);
        }
    }
}
