//! `ai_script_conditions`: waits until the player, somebody and a thing are to each other as the map
//! wants it. `docs/behaviour/acting.md`, 7.8.

use glam::DVec3;
use headwater_formats::bsp::Entity;
use headwater_movement::Player;
use headwater_world::keep;

use crate::Game;
use crate::decisions::{ACTORS_SEE, CONDITIONS_EVERY, PASSES_AFTER, PASSES_WITHIN};
use crate::object::{Id, Keys, Kind, PLAYER};
use crate::signals::steps;

/// What two of them have to be to each other. Nothing is asked of what is `None`.
struct Pair {
    /// Whether nothing is between them.
    is_seen: Option<bool>,
    /// The whole angle around the look, in degrees, and whether one has to be inside.
    angle: Option<(f64, bool)>,
    /// Otherwise the height does not count for the angle.
    is_cone: bool,
    distance: Option<Distance>,
}
keep!(struct Pair { is_seen, angle, is_cone, distance });

/// In units, and whether one has to be nearer.
type Distance = (f64, bool);

pub struct Conditions {
    /// In lower case, as the name of the target.
    actor: String,
    target: String,
    of_actor: Pair,
    of_target: Pair,
    between: Option<Distance>,
    actor_sees_player: Option<bool>,
    actor_sees_target: Option<bool>,
    is_in_script: Option<bool>,
    /// From calm (1) to fighting (3).
    state: [i64; 2],
    /// So long all of it has to last, in seconds.
    lasts: f64,
    timeout: [f64; 2],
    /// A scene stands still until this comes true.
    holds_scene: bool,
    waits: Option<Wait>,
}
keep!(struct Conditions {
    actor, target, of_actor, of_target, between, actor_sees_player, actor_sees_target, is_in_script,
    state, lasts, timeout, holds_scene, waits,
});

/// Steps in which it began to wait, from which on everything is true, and in which it gives up.
struct Wait {
    since: u64,
    fits_since: Option<u64>,
    until: Option<u64>,
}
keep!(struct Wait { since, fits_since, until });

/// No, yes, and anything else for whatever it is.
fn choice(entity: &Entity, key: &str) -> Option<bool> {
    match entity.number(key) {
        Some(0.0) => Some(false),
        Some(1.0) => Some(true),
        _ => None,
    }
}

fn distance(entity: &Entity, key: &str) -> Option<Distance> {
    let number: f64 = entity.number(key)?;
    (number != 0.0).then_some((number.abs(), number > 0.0))
}

impl Pair {
    fn new(entity: &Entity, name: &str) -> Self {
        let key = |what: &str| format!("Player{name}{what}");
        let angle: Option<f64> = entity.number(&key("FOV"));
        Self {
            is_seen: choice(entity, &key("LOS")),
            angle: angle
                .filter(|angle| angle.abs() < 360.0)
                .map(|angle| (angle.abs(), angle >= 0.0)),
            is_cone: entity.is_on(&key("FOVTrueCone")),
            distance: distance(entity, &key("Proximity")),
        }
    }

    fn asks_nothing(&self) -> bool {
        self.is_seen.is_none() && self.angle.is_none() && self.distance.is_none()
    }
}

impl Conditions {
    /// `PlayerBlockingActor` is left out: all maps say 2, which would mean that nothing ever happens.
    pub fn new(entity: &Entity) -> Self {
        let seconds = |key: &str| entity.number(key).unwrap_or(0.0).max(0.0);
        let state = |key: &str, usual: i64| match entity.whole(key) {
            0 => usual,
            state => state,
        };
        let resumes = |(key, value): &(Vec<u8>, Vec<u8>)| {
            let value = value.to_ascii_lowercase();
            let mut fields = value.split(|byte| *byte == b',').skip(1);
            key.eq_ignore_ascii_case(b"OnConditionsSatisfied") && fields.next() == Some(b"resume")
        };
        Self {
            actor: entity.name("Actor"),
            target: entity.name("target"),
            of_actor: Pair::new(entity, "Actor"),
            of_target: Pair::new(entity, "Target"),
            between: distance(entity, "ActorTargetProximity"),
            actor_sees_player: choice(entity, "ActorSeePlayer"),
            actor_sees_target: choice(entity, "ActorSeeTarget"),
            is_in_script: choice(entity, "ScriptStatus"),
            state: [state("MinimumState", 1), state("MaximumState", 3)],
            lasts: seconds("RequiredTime"),
            timeout: ["MinTimeout", "MaxTimeout"].map(seconds),
            holds_scene: entity.pairs.iter().any(resumes),
            waits: None,
        }
    }
}

impl Game {
    pub(crate) fn tell_conditions(&mut self, id: Id, own: &mut Conditions, input: &str) -> bool {
        match input {
            "enable" => self.begin_to_wait(id, own),
            "disable" => {
                own.waits = None;
                self.acting.remove(&id);
            }
            _ => return false,
        }
        true
    }

    pub(crate) fn begin_to_wait(&mut self, id: Id, own: &mut Conditions) {
        let [least, most] = own.timeout;
        let seconds = match least > 0.0 && most > least {
            true => self.between(own.timeout),
            false => most.max(least),
        };
        own.waits = Some(Wait {
            since: self.now,
            fits_since: None,
            until: (seconds > 0.0).then(|| self.now + steps(seconds)),
        });
        self.acting.insert(id);
    }

    pub(crate) fn watch_conditions(&mut self, id: Id, own: &mut Conditions, player: &Player) {
        let Some(mut waits) = own.waits.take() else {
            self.acting.remove(&id);
            return;
        };
        let passed = self.now - waits.since;
        if passed.is_multiple_of(steps(CONDITIONS_EVERY)) {
            let does_fit = self.does_fit(own, player);
            waits.fits_since = does_fit.then(|| waits.fits_since.unwrap_or(self.now));
        }
        // Nobody shall wait for ever in front of a scene that stands still.
        let place = self.objects[&id].place.translation;
        let is_near = place.distance(player.feet()) < PASSES_WITHIN;
        let has_to = own.holds_scene && is_near && passed >= steps(PASSES_AFTER);
        let has_lasted = |since: u64| self.now >= since + steps(own.lasts);
        let output = if has_to || waits.fits_since.is_some_and(has_lasted) {
            "OnConditionsSatisfied"
        } else if waits.until.is_some_and(|until| self.now >= until) {
            "OnConditionsTimeout"
        } else {
            own.waits = Some(waits);
            return;
        };
        self.acting.remove(&id);
        self.fire(id, output, "", id);
    }

    fn does_fit(&self, own: &Conditions, player: &Player) -> bool {
        let first = |name: &str| self.find(name).first().copied();
        // Somebody who is not there yet can still come.
        let (actor, target) = (first(&own.actor), first(&own.target));
        if actor.is_none() && !own.actor.is_empty() {
            return false;
        }
        let is_met = |pair: &Pair, whom: Option<Id>| match whom {
            Some(whom) => self.is_so(pair, whom, player),
            None => pair.asks_nothing() || own.target.is_empty(),
        };
        let fits_actor = actor.is_none_or(|actor| {
            let leader = self.leaders.get(&actor);
            let is_in_script = leader.is_some_and(|leader| {
                let leader = self.objects.get(leader);
                leader.is_some_and(|leader| matches!(leader.kind, Kind::Script(_)))
            });
            // Whether somebody is only alert nobody knows yet.
            let state = if self.has_foe(actor) { 3 } else { 1 };
            let sees = |wanted: Option<bool>, whom: Option<Id>| {
                let sees = |whom: Id| self.actor_sees(actor, whom, player);
                wanted.is_none_or(|wanted| whom.is_some_and(sees) == wanted)
            };
            let feet = self.feet_at(actor, player);
            self.is_so(&own.of_actor, actor, player)
                && own.is_in_script.is_none_or(|wanted| wanted == is_in_script)
                && (own.state[0]..=own.state[1]).contains(&state)
                && sees(own.actor_sees_player, Some(PLAYER))
                && sees(own.actor_sees_target, target)
                && target.is_none_or(|target| {
                    is_far_enough(own.between, feet.distance(self.feet_at(target, player)))
                })
        });
        fits_actor && is_met(&own.of_target, target)
    }

    /// Whether somebody or something is to the player as it shall be.
    fn is_so(&self, pair: &Pair, whom: Id, player: &Player) -> bool {
        let (eyes, there) = (player.eyes(), self.face_or_middle_of(whom));
        let feet = self.feet_at(whom, player);
        let is_inside = |wide: f64| {
            let mut ahead = crate::hands::ahead(self.look);
            let mut way = there - eyes;
            if !pair.is_cone {
                (ahead.z, way.z) = (0.0, 0.0);
            }
            ahead.angle_between(way).to_degrees() <= wide / 2.0
        };
        is_far_enough(pair.distance, player.feet().distance(feet))
            && pair
                .angle
                .is_none_or(|(wide, wanted)| is_inside(wide) == wanted)
            && pair
                .is_seen
                .is_none_or(|wanted| self.is_in_view(eyes, there) == wanted)
    }

    fn actor_sees(&self, actor: Id, whom: Id, player: &Player) -> bool {
        let eyes = self.face_of(actor);
        let there = match whom {
            PLAYER => player.eyes(),
            whom => self.face_or_middle_of(whom),
        };
        let way = there - eyes;
        let ahead = self.objects[&actor].place.transform_vector3(DVec3::X);
        way.length() < ACTORS_SEE && ahead.dot(way) > 0.0 && self.is_in_view(eyes, there)
    }

    fn feet_at(&self, whom: Id, player: &Player) -> DVec3 {
        match whom {
            PLAYER => player.feet(),
            whom => self.objects[&whom].place.translation,
        }
    }

    /// The eyes of somebody, or the middle of a thing.
    fn face_or_middle_of(&self, whom: Id) -> DVec3 {
        if self.people.contains(&whom) {
            return self.face_of(whom);
        }
        self.middle_of(&self.objects[&whom])
    }
}

fn is_far_enough(wanted: Option<Distance>, own: f64) -> bool {
    wanted.is_none_or(|(limit, is_nearer)| (own < limit) == is_nearer)
}
