//! People whom the map gives something to do without a scene: they queue, keep a post or walk along a
//! path. `docs/behaviour/acting.md`, 7.3 to 7.5.
//!
//! What it leaves open is decided here:
//! - The others move up as soon as the first one sets out, and the next one waits until they have.
//! - A post warns the player only while its guard is there, and begins anew when the player was
//!   away.
//! - Whoever was led away from a post by a script goes back only with bit 4.

use std::collections::BTreeSet;

use glam::DVec3;
use headwater_formats::bsp::Entity;
use headwater_movement::{PLACEHOLDERS, Player};
use headwater_world::keep;
use headwater_world::objects::{QUEUE_PLACES, RUN, SHOVE, WALK};
use headwater_world::occupations::{self, Occupation};

use crate::beating::Baton;
use crate::decisions::{SETS_OUT, SHOVE_ANGLE, SHOVE_JERK, SHOVE_REACH, SHOVE_WAY, WARNS_EVERY};
use crate::object::{Id, Keys, Kind, PLAYER};
use crate::people::{shortest, yaw_of};
use crate::signals::steps;
use crate::{Event, Game, Jump};

/// What a guard sounds like who shoves the player.
pub const SHOVES: &str = "NPC_MetroPolice.Shove";

/// `ai_goal_actbusy_queue`.
pub struct Queue {
    /// Names of the places, the front first.
    places: Vec<String>,
    exit: String,
    must_reach_front: bool,
    /// By their places.
    waiting: Vec<Waiting>,
    leaving: Vec<(Id, Stage)>,
    /// On their way out of the map.
    gone: Vec<(Id, u64)>,
    /// So many shall go, one after the other.
    calls: usize,
    /// Somebody has left, and the others have not closed the gap yet.
    is_moving: bool,
    /// Numbers of places where the player stands.
    blocked: BTreeSet<usize>,
}
keep!(struct Queue {
    places, exit, must_reach_front, waiting, leaving, gone, calls, is_moving, blocked,
});

struct Waiting {
    person: Id,
    place: usize,
    errand: u64,
    is_there: bool,
}
keep!(struct Waiting { person, place, errand, is_there });

impl Waiting {
    fn is_in_front(&self) -> bool {
        self.place == 0 && self.is_there
    }
}

/// How somebody leaves a queue.
#[derive(Clone, Copy)]
enum Stage {
    /// Does what is done in front at the end, until this step.
    Finishes(u64),
    /// Has not made a step away from there yet, and whether the map knows that it begins.
    SetsOut {
        errand: u64,
        from: DVec3,
        has_started: bool,
    },
    /// On the way to the exit.
    Goes(u64),
}
keep!(enum Stage { Finishes(step), SetsOut { errand, from, has_started }, Goes(step) });

/// `ai_goal_police`.
pub struct Post {
    radius: f64,
    /// Bit 4.
    is_kept: bool,
    guard: Option<Guard>,
}
keep!(struct Post { radius, is_kept, guard });

struct Guard {
    person: Id,
    errand: u64,
    /// How often the player was warned, and the step of the last time.
    warned: Option<(usize, u64)>,
    /// The step in which the guard stops shoving the player.
    shoves_until: Option<u64>,
}
keep!(struct Guard { person, errand, warned, shoves_until });

/// `aiscripted_schedule`.
pub struct Order {
    who: String,
    radius: f64,
    movement: &'static str,
    /// It makes the goal an enemy of whoever is told so.
    is_fight: bool,
    goal: String,
    /// It goes on to what the goal names, again and again.
    is_path: bool,
    /// On their way: the errand, and where it leads.
    walkers: Vec<(Id, u64, Id)>,
}
keep!(struct Order { who, radius, movement, is_fight, goal, is_path, walkers });

impl Queue {
    /// Whether everybody stands at a place that it has: a save can say anything.
    pub fn is_whole(&self) -> bool {
        self.waiting.iter().all(|own| own.place < self.places.len())
    }

    pub fn new(entity: &Entity) -> Self {
        let places = QUEUE_PLACES.map(|key| entity.name(key)).into_iter();
        Self {
            places: places.filter(|name| !name.is_empty()).collect(),
            exit: entity.name("node_exit"),
            must_reach_front: entity.is_on("mustreachfront"),
            waiting: Vec::new(),
            leaving: Vec::new(),
            gone: Vec::new(),
            calls: 0,
            is_moving: false,
            blocked: BTreeSet::new(),
        }
    }
}

impl Post {
    pub fn new(entity: &Entity) -> Self {
        Self {
            radius: entity.number("policeradius").unwrap_or(0.0),
            is_kept: entity.flags() & 4 != 0,
            guard: None,
        }
    }
}

impl Order {
    /// `None` for those that ask for nothing that is known.
    pub fn new(entity: &Entity) -> Option<Self> {
        let schedule = entity.whole("schedule");
        let (movement, is_path) = match schedule {
            1 => (WALK, false),
            2 => (RUN, false),
            4 => (WALK, true),
            5 => (RUN, true),
            // Whoever fights runs to a foe out of sight anyway.
            3 | 6 => (RUN, false),
            _ => return None,
        };
        Some(Self {
            who: entity.name("m_iszEntity"),
            radius: entity.number("m_flRadius").unwrap_or(0.0),
            movement,
            is_fight: matches!(schedule, 3 | 6),
            goal: entity.name("goalent"),
            is_path,
            walkers: Vec::new(),
        })
    }
}

impl Game {
    // The queue.

    pub(crate) fn tell_queue(
        &mut self,
        id: Id,
        queue: &mut Queue,
        input: &str,
        parameter: &str,
        activator: Id,
    ) -> bool {
        let place = || parameter.trim().parse::<usize>().ok()?.checked_sub(1);
        match input {
            // It has nothing to do by itself.
            "activate" => {}
            "forcenpctoactbusy" => {
                let words = parameter.to_ascii_lowercase();
                let mut words = words.split_whitespace();
                let who = words.next().and_then(|who| self.find(who).first().copied());
                let there = words.next();
                let place = queue.places.iter().position(|own| Some(&own[..]) == there);
                if let Some((person, place)) = who.zip(place)
                    && self.is_figure(person)
                {
                    self.leaders.insert(person, id);
                    queue.waiting.retain(|other| other.person != person);
                    queue.waiting.push(Waiting {
                        person,
                        place,
                        errand: self.send_to_place(id, queue, person, place),
                        is_there: false,
                    });
                    queue.waiting.sort_by_key(|waiting| waiting.place);
                }
            }
            "forcethisnpctoleave" if self.people.contains(&activator) => {
                queue.leaving.retain(|(person, _)| *person != activator);
                self.send_away(id, &mut queue.gone, activator);
            }
            // Nobody forgets a call, but one is enough for somebody who has to come to the front.
            "movequeueup" => {
                let front = queue.waiting.first();
                queue.calls = match front.is_some_and(Waiting::is_in_front) {
                    false if queue.must_reach_front => 1,
                    _ => queue.calls + 1,
                };
            }
            "playerstartedblocking" => queue.blocked.extend(place()),
            "playerstoppedblocking" => {
                place().map(|place| queue.blocked.remove(&place));
            }
            _ => return false,
        }
        self.acting.insert(id);
        true
    }

    fn send_to_place(&mut self, id: Id, queue: &Queue, person: Id, place: usize) -> u64 {
        let there = self.find(&queue.places[place]).first().copied();
        let there = self.place_for(person, there.unwrap_or(person));
        self.send(person, id, there.translation, WALK, 0.0)
    }

    /// What somebody does at a place of a queue.
    fn occupation(&self, queue: &Queue, place: usize) -> Occupation {
        let there = self.find(&queue.places[place]).first().copied();
        let how = there.map(|there| {
            let entity = self.objects[&there].entity;
            self.entities[entity].name("hintactivity")
        });
        occupations::find(&self.timing.occupations, &how.unwrap_or_default()).0
    }

    /// The front leaves the queue, after what is done there at the end.
    fn dismiss_front(&mut self, id: Id, queue: &mut Queue) {
        let Waiting {
            person,
            place,
            is_there,
            ..
        } = queue.waiting.remove(0);
        queue.is_moving = true;
        let last = self.occupation(queue, place).leave.filter(|_| is_there);
        let last = last.and_then(|last| Some((self.pace(person, &last)?.seconds, last)));
        let stage = match last {
            Some((seconds, last)) => {
                self.fire(id, "OnNPCStartedLeavingQueue", "", person);
                self.act_like(person, &last);
                Stage::Finishes(self.now + steps(seconds))
            }
            None => self.send_to_exit(id, queue, person, false),
        };
        queue.leaving.push((person, stage));
    }

    fn send_to_exit(&mut self, id: Id, queue: &Queue, person: Id, has_started: bool) -> Stage {
        let exit = self.find(&queue.exit).first().copied();
        let exit = self.place_for(person, exit.unwrap_or(person));
        self.act_like(person, "");
        let from = self.objects[&person].place.translation;
        let errand = self.send(person, id, exit.translation, WALK, 0.0);
        Stage::SetsOut {
            errand,
            from,
            has_started,
        }
    }

    /// One step of somebody who leaves. `None` when they are gone.
    fn go_on_leaving(&mut self, id: Id, queue: &Queue, person: Id, stage: Stage) -> Option<Stage> {
        Some(match stage {
            Stage::Finishes(end) if self.now < end => stage,
            Stage::Finishes(_) => self.send_to_exit(id, queue, person, true),
            Stage::SetsOut {
                errand,
                from,
                has_started,
            } => {
                let gone = self.objects[&person].place.translation.distance(from);
                if gone < SETS_OUT && self.is_under_way(person, errand) {
                    return Some(stage);
                }
                if !has_started {
                    self.fire(id, "OnNPCStartedLeavingQueue", "", person);
                }
                let name = self.objects[&person].name.clone();
                self.fire(id, "OnNPCLeftQueue", &name, person);
                Stage::Goes(errand)
            }
            Stage::Goes(errand) if self.is_under_way(person, errand) => stage,
            Stage::Goes(_) => {
                self.leaders.remove(&person);
                return None;
            }
        })
    }

    pub(crate) fn follow_queue(&mut self, id: Id, queue: &mut Queue, player: &mut Player) {
        self.see_off(id, &mut queue.gone, player);
        let is_led = |game: &Self, person: Id| game.leaders.get(&person) == Some(&id);
        queue.waiting.retain(|waiting| is_led(self, waiting.person));
        queue.leaving.retain(|(person, _)| is_led(self, *person));

        for (person, stage) in std::mem::take(&mut queue.leaving) {
            let stage = self.go_on_leaving(id, queue, person, stage);
            queue.leaving.extend(stage.map(|stage| (person, stage)));
        }
        let front = queue.waiting.first();
        let can_go = front.is_some_and(|f| !queue.must_reach_front || f.is_in_front());
        if queue.calls > 0 && can_go && !queue.is_moving {
            queue.calls -= 1;
            self.dismiss_front(id, queue);
        }
        queue.calls = queue.calls.min(queue.waiting.len());

        // Everybody moves up as far as the others and the player let them.
        let is_finishing = |(_, stage): &(Id, Stage)| matches!(stage, Stage::Finishes(_));
        let mut free = usize::from(queue.leaving.iter().any(is_finishing));
        for n in 0..queue.waiting.len() {
            let Waiting { person, place, .. } = queue.waiting[n];
            let ahead = (free..place).rev();
            let next = ahead.take_while(|place| !queue.blocked.contains(place));
            let next = next.last().unwrap_or(place);
            free = next + 1;
            if next < place {
                let errand = self.send_to_place(id, queue, person, next);
                queue.waiting[n] = Waiting {
                    person,
                    place: next,
                    errand,
                    is_there: false,
                };
            }
            let waiting = &mut queue.waiting[n];
            if waiting.is_there || self.is_under_way(person, waiting.errand) {
                continue;
            }
            let there = self.find(&queue.places[next]).first().copied();
            let yaw = yaw_of(&self.objects[&there.unwrap_or(person)].place);
            if !self.turn_farther(person, yaw, player) {
                waiting.is_there = true;
                let how = self.occupation(queue, next).stay;
                self.pose_like(person, &how.unwrap_or_default(), true);
            }
        }
        let is_leaving = |(_, stage): &(Id, Stage)| !matches!(stage, Stage::Goes(_));
        let is_settled = queue.waiting.iter().all(|waiting| waiting.is_there);
        if queue.is_moving && is_settled && !queue.leaving.iter().any(is_leaving) {
            queue.is_moving = false;
            self.fire(id, "OnQueueMoved", &queue.waiting.len().to_string(), id);
        }
    }

    // The post.

    /// Somebody gets a post, or has none any more without a name.
    pub(crate) fn post(&mut self, person: Id, name: &str) {
        let goal = self.find(name).first().copied();
        self.persons.entry(person).or_default().post = goal;
        let Some(id) = goal else {
            return;
        };
        self.with_kind(id, |game, kind| {
            if let Kind::Post(post) = kind {
                // The last word counts, and a script has none any more.
                game.leaders.remove(&person);
                post.guard = Some(Guard {
                    person,
                    errand: game.send_to_post(id, person),
                    warned: None,
                    shoves_until: None,
                });
                game.acting.insert(id);
            }
        });
    }

    fn send_to_post(&mut self, id: Id, person: Id) -> u64 {
        self.act_like(person, "");
        let there = self.place_for(person, id).translation;
        self.send(person, id, there, WALK, 0.0)
    }

    pub(crate) fn keep_post(&mut self, id: Id, post: &mut Post, player: &mut Player) {
        const WARNINGS: [&str; 3] = ["OnFirstWarning", "OnSecondWarning", "OnLastWarning"];
        let Some(guard) = &mut post.guard else {
            return;
        };
        let person = guard.person;
        let Some(own) = self.persons.get(&person).filter(|p| p.post == Some(id)) else {
            post.guard = None;
            return;
        };
        if own.baton.as_ref().is_some_and(Baton::is_busy) {
            return;
        }
        let is_free = own.scene.is_none() && !self.leaders.contains_key(&person);
        let place = self.objects[&id].place;
        let far = |feet: DVec3| (feet - place.translation).truncate().length();
        let is_there = far(self.objects[&person].place.translation) < post.radius.max(1.0);
        if self.is_under_way(person, guard.errand) {
            return;
        }
        if is_free && !is_there && post.is_kept {
            guard.errand = self.send_to_post(id, person);
            return;
        }
        let is_annoyed = self.was_annoyed(person);
        if far(player.feet()) >= post.radius && !is_annoyed {
            guard.warned = None;
        } else if is_there {
            let pause = steps(WARNS_EVERY);
            let count = match guard.warned {
                None => 0,
                Some((count, last)) if is_annoyed || self.now >= last + pause => count,
                Some(_) => WARNINGS.len(),
            };
            if let Some(warning) = WARNINGS.get(count) {
                guard.warned = Some((count + 1, self.now));
                self.fire(id, warning, "", PLAYER);
                self.speak(person, ["back_up_a", "back_up_b", "back_up_c"][count]);
                if count + 1 == WARNINGS.len() {
                    self.take_out_baton(person);
                }
                if let Some(pace) = self.pace(person, SHOVE).filter(|_| is_free) {
                    guard.shoves_until = Some(self.now + steps(pace.seconds));
                    self.act_like(person, SHOVE);
                }
            }
        }
        if !is_free || !is_there {
            return;
        }
        if guard.shoves_until.take_if(|end| *end <= self.now).is_some() {
            self.act_like(person, "");
        }
        let began = guard.shoves_until.and(guard.warned).map(|(_, step)| step);
        let hit = self
            .pace(person, SHOVE)
            .and_then(|pace| Some(pace.hits.first()? * pace.seconds));
        if began
            .zip(hit)
            .is_some_and(|(began, hit)| self.now == began + steps(hit))
        {
            self.shove_player(person, player);
        }
        if guard.shoves_until.is_none() {
            let eyes = self.face_of(person);
            let way = player.eyes() - eyes;
            let yaw = if self.world.is_open(eyes, player.eyes()) {
                way.y.atan2(way.x).to_degrees()
            } else {
                yaw_of(&place)
            };
            self.turn_farther(person, yaw, player);
        }
    }

    /// Pushes the player away, who feels nothing else of it.
    fn shove_player(&mut self, guard: Id, player: &mut Player) {
        let place = self.objects[&guard].place;
        let way = (player.feet() - place.translation).with_z(0.0);
        let aside = shortest(way.y.atan2(way.x).to_degrees() - yaw_of(&place));
        if way.length() >= SHOVE_REACH || aside.abs() > SHOVE_ANGLE || player.is_apart() {
            return;
        }
        self.tell(guard, Event::Plays(SHOVES.to_owned()));
        // The floor stops the player after that.
        let speed = way.normalize_or_zero() * SHOVE_WAY * PLACEHOLDERS.stopping;
        player.teleport(player.feet(), player.velocity() + speed, &self.world);
        let [pitch, yaw] = self.look;
        let look = Some([(pitch - SHOVE_JERK).max(-89.0), yaw]);
        self.jump = Some(Jump { look });
    }

    // The way along a path.

    pub(crate) fn tell_order(&mut self, id: Id, order: &mut Order, input: &str) -> bool {
        if input != "startschedule" {
            return false;
        }
        let person = self.nearest(id, &order.who, Some(order.radius).filter(|r| *r > 0.0));
        let goal = self.find(&order.goal).first().copied();
        if let Some((person, goal)) = person.zip(goal)
            && self.send_flying(person, goal, order.is_path, order.is_fight)
        {
            return true;
        }
        if order.is_fight {
            if let Some((person, goal)) = person.zip(goal) {
                self.set_on(person, goal, &order.goal);
            }
            return true;
        }
        // Others who fly have no errands.
        if let Some((person, goal)) = person.zip(goal).filter(|(person, _)| self.stands(*person)) {
            self.leaders.insert(person, id);
            self.act_like(person, "");
            self.lead(id, order, person, goal);
            self.acting.insert(id);
        }
        true
    }

    fn lead(&mut self, id: Id, order: &mut Order, person: Id, goal: Id) {
        let there = self.place_for(person, goal).translation;
        let errand = self.send(person, id, there, order.movement, 0.0);
        order.walkers.retain(|(other, ..)| *other != person);
        order.walkers.push((person, errand, goal));
    }

    pub(crate) fn follow_order(&mut self, id: Id, order: &mut Order) {
        for (person, errand, goal) in order.walkers.clone() {
            if self.is_under_way(person, errand) {
                continue;
            }
            order.walkers.retain(|(other, ..)| *other != person);
            // Somebody else leads now, or nobody can.
            if self.leaders.get(&person) != Some(&id) {
                continue;
            }
            let mut next = None;
            if order.is_path && self.objects.contains_key(&goal) {
                self.fire(goal, "OnPass", "", person);
                let name = self.entities[self.objects[&goal].entity].name("target");
                next = self.find(&name).first().copied();
            }
            match next {
                // shortcut: people stop for a moment at each corner, let them go on smoothly when a
                // map has people on longer paths.
                Some(next) => self.lead(id, order, person, next),
                None => {
                    self.leaders.remove(&person);
                }
            }
        }
    }
}
