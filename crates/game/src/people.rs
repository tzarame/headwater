//! What people do with their bodies while scenes and scripts lead them: they walk, turn, look and
//! show movements. `docs/behaviour/acting.md`, sections 2 and 3. How their bones follow is up to
//! `headwater_world::acting`.

use std::rc::Rc;

use glam::{DAffine3, DQuat, DVec3};
use headwater_formats::scenes::Action;
use headwater_movement::{Body, Player, TICK};
use headwater_world::acting::{Show, Stance, Walk, Words};
use headwater_world::faces::blink;
use headwater_world::keep;
use headwater_world::objects::PACKAGE;
use headwater_world::timing::{Pace, Scene};

use crate::beating::Baton;
use crate::charging::Charging;
use crate::decisions::{
    FASTEST_TURN, LETS_GO, LONGEST_WALK, LOOKS_FOR_ANOTHER_WAY, NOTICES_TO_THE_SIDE,
    NOTICES_WITHIN, PATIENCE_WITH_PEOPLE, SET_OUT, STEP_OF_PEOPLE, STEPS_BACK, STUCK,
    STUCK_FOR_EVER, TAKES_NOTICE, TURN_ON_WAY, TURN_TIME, WALK_SPEED, WALKER,
};
use crate::extracting::Extracting;
use crate::object::{Id, Kind, PLAYER};
use crate::passing::Aside;
use crate::signals::steps;
use crate::talking::Contexts;
use crate::triggers::holds;
use crate::ways::FEET;
use crate::{Event, Game};

/// Whoever is nearer than this to a place, in units, is there.
const NEAR: f64 = 1.0;
/// Whoever is not higher above a thing or deeper in it, in units, stands on it.
const RIDES_WITHIN: f64 = 2.0;
/// In a scene: whoever plays it.
pub const SELF: &str = "!self";
/// So far away is a point ahead of somebody, in units.
const AHEAD: f64 = 100.0;
/// Half of the picture of a player, in degrees: what is farther to the side is not seen.
const VIEW: f64 = 60.0;

/// Somebody who does more than to stand around.
#[derive(Default)]
pub struct Person {
    errand: Option<Errand>,
    gait: Option<Gait>,
    cues: Vec<Cue>,
    poses: Vec<Pose>,
    /// How much this person looks at the player without being told, one step earlier and now.
    notice: [f64; 2],
    /// The step in which the last words are over. 0 without any.
    pub speaks_until: u64,
    /// The sound of the last words, the step in which they began, and their seconds.
    pub words: Option<(String, u64, f64)>,
    /// The scene to which they belong.
    pub(crate) speaks_in: Option<Id>,
    /// The last scene in which this person plays. Others have nothing to say any more.
    pub scene: Option<Id>,
    /// How many times this one has looked for a way in vain, and whether something has stopped it on
    /// the last one.
    pub(crate) vain: usize,
    was_held: bool,
    /// Where somebody looks who walks in this step, in place of along the way.
    aims: Option<DVec3>,
    /// Where the weapon points to against the body, in degrees to the left and down, one step earlier
    /// and now.
    pub weapon: [[f64; 2]; 2],
    /// What this person guards.
    pub post: Option<Id>,
    /// Where this person is busy, or will be.
    pub place: Option<Id>,
    pub baton: Option<Baton>,
    pub charging: Option<Charging>,
    pub extracting: Option<Extracting>,
    /// The map allowed it later than at its start.
    pub charges_by_key: bool,
    /// The map leads this person, who chooses nothing alone (7.11).
    /// shortcut: a policeman still chooses whom to attack, until a map is found where that shows.
    pub is_scripted: bool,
    /// There has been a scene with this person.
    pub plays: bool,
    /// Has made way for the player.
    pub(crate) aside: Option<Aside>,
    /// What the map has said about this person, if that is something else than at first.
    pub(crate) contexts: Option<Contexts>,
    /// The steps up to which this person has nothing more to answer, and does not excuse themselves again.
    pub(crate) answers_until: u64,
    pub(crate) excused_until: u64,
    /// A policeman whom the player has just used: his next warning comes at once.
    pub(crate) is_annoyed: bool,
}
keep!(struct Person {
    errand, gait, cues, poses, notice, speaks_until, words, speaks_in, scene, vain, was_held, aims, weapon, post,
    place, baton, charging, extracting, charges_by_key, is_scripted, plays, aside,
    contexts, answers_until, excused_until, is_annoyed,
});

impl Person {
    /// Whether they get bait out of a body, and it does not lie there yet.
    pub fn is_extracting(&self) -> bool {
        self.extracting.as_ref().is_some_and(Extracting::is_at_it)
    }
}

/// So far apart are the places of a way that one looks at from afar, in units.
const STRIDE_AHEAD: f64 = 25.0;

/// On the way to a place.
struct Errand {
    number: u64,
    /// The scene or the script that wants it. An enemy that goes where it wants names itself: it walks
    /// through nobody, and is never put anywhere.
    by: Id,
    movement: String,
    goal: DVec3,
    /// Places of the feet. Empty if one cannot walk there: then the person is there in the step
    /// `arrival`.
    way: Vec<DVec3>,
    /// For each of them how far it is from the start, along the horizon.
    lengths: Vec<f64>,
    arrival: u64,
    gone: f64,
    /// Steps without getting on.
    held: u64,
    /// Somebody whom one has waited for in vain.
    ignores: Option<Id>,
}
keep!(struct Errand { number, by, movement, goal, way, lengths, arrival, gone, held, ignores });

/// The legs. The numbers are those of one step earlier and of now.
struct Gait {
    movement: String,
    circles: [f64; 2],
    share: [f64; 2],
    side: [f64; 2],
}
keep!(struct Gait { movement, circles, share, side });

/// A movement that a script or a signal wants, in place of standing.
struct Pose {
    name: String,
    since: u64,
    /// It starts again whenever it is over.
    repeats: bool,
    /// The step in which it begins to go, and whether another one covers it meanwhile.
    ends: Option<(u64, bool)>,
}
keep!(struct Pose { name, since, repeats, ends });

/// Something that a scene wants of a body for some time.
pub struct Cue {
    scene: Id,
    /// Number of the scene in the map, and what it plays.
    entity: usize,
    play: Rc<Scene>,
    event: usize,
    /// Whom or what to look at or to turn to.
    goal: Option<Id>,
    /// Where that is, one step earlier and now, like all pairs here.
    place: [DVec3; 2],
    /// Seconds in the scene since the start of the event.
    times: [f64; 2],
    /// Steps since then, also while the scene stands still.
    ran: u64,
    /// The step in which the scene let go.
    released: Option<u64>,
    turn: Option<Turn>,
}
keep!(struct Cue {
    scene, entity, event, goal, place, times, ran, released, turn,
} new { play: Rc::default() });

/// Of the whole body, in degrees.
struct Turn {
    from: f64,
    /// To the goal, without a jump from one side to the other.
    way: f64,
    /// The largest share so far: nobody turns back when the curve goes down.
    share: f64,
}
keep!(struct Turn { from, way, share });

impl Cue {
    fn action(&self) -> &Action {
        &self.play.events[self.event].action
    }

    fn length(&self) -> f64 {
        let event = &self.play.events[self.event];
        event.end.map_or(0.0, |end| end - event.start)
    }

    /// How much it counts by its curve at a moment between the last two steps, without what is lost
    /// since it was released.
    fn share(&self, moment: f64) -> f64 {
        self.play.events[self.event].share(lerp(self.times, moment))
    }

    fn is_moving(&self) -> bool {
        matches!(self.action(), Action::Sequence(_) | Action::Gesture { .. })
    }
}

fn lerp([before, now]: [f64; 2], moment: f64) -> f64 {
    before + (now - before) * moment
}

fn smooth(share: f64) -> f64 {
    let share = share.clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

/// From 0 to 1 within so many seconds.
fn part(seconds: f64, of: f64) -> f64 {
    if of > 0.0 { smooth(seconds / of) } else { 1.0 }
}

/// The shortest way between two directions, in degrees from -180 to 180.
pub fn shortest(degrees: f64) -> f64 {
    (degrees + 180.0).rem_euclid(360.0) - 180.0
}

pub fn yaw_of(place: &DAffine3) -> f64 {
    let ahead = place.transform_vector3(DVec3::X);
    ahead.y.atan2(ahead.x).to_degrees()
}

pub fn standing(yaw: f64, feet: DVec3) -> DAffine3 {
    DAffine3::from_rotation_translation(DQuat::from_rotation_z(yaw.to_radians()), feet)
}

impl Person {
    /// Whether the way has a length for each place: a save can say anything.
    pub fn is_whole(&self) -> bool {
        self.errand.as_ref().is_none_or(|own| {
            own.way.is_empty() || own.way.len() > 1 && own.way.len() == own.lengths.len()
        })
    }
}

impl Errand {
    fn length(&self) -> f64 {
        self.lengths.last().copied().unwrap_or(0.0)
    }

    /// The feet so far from the start, and the direction there.
    fn at(&self, gone: f64) -> (DVec3, DVec3) {
        let next = self.lengths.partition_point(|length| *length <= gone);
        let next = next.clamp(1, self.way.len() - 1);
        let [a, b] = [self.way[next - 1], self.way[next]];
        let [from, to] = [self.lengths[next - 1], self.lengths[next]];
        let share = if to > from {
            (gone - from) / (to - from)
        } else {
            1.0
        };
        let ahead = (b - a).with_z(0.0).normalize_or_zero();
        (a.lerp(b, share.clamp(0.0, 1.0)), ahead)
    }
}

/// Whether a body can do this while another scene leads it.
pub(crate) fn is_light(action: &Action) -> bool {
    matches!(
        action,
        Action::Speak { .. } | Action::Gesture { .. } | Action::Grimace(_) | Action::Blink
    )
}

/// How far each of these places is from the first one, along the horizon.
fn lengths(way: &[DVec3]) -> Vec<f64> {
    let mut lengths = vec![0.0];
    for pair in way.windows(2) {
        let length = (pair[1] - pair[0]).truncate().length();
        lengths.push(lengths[lengths.len() - 1] + length);
    }
    lengths
}

impl Game {
    /// Sends somebody to a place, as `by` wants it. Returns the number of the errand, which is over
    /// when [`Self::is_under_way`] says so. `near`: one stops this far from it.
    pub(crate) fn send(&mut self, who: Id, by: Id, to: DVec3, movement: &str, near: f64) -> u64 {
        self.errands += 1;
        let number = self.errands;
        let movement = self.gait_for(who, movement);
        let from = self.objects[&who].place.translation;
        let aside = (from - to).with_z(0.0).normalize_or_zero() * near;
        let mut person = self.persons.remove(&who).unwrap_or_default();
        person.errand = None;
        let far = (to - from).truncate().length() - near;
        if far > NEAR || (to - from).z.abs() > STEP_OF_PEOPLE {
            let pace = self.pace(who, movement);
            let speed = pace.map(|pace| pace.speed).filter(|speed| *speed >= 1.0);
            let seconds = far.max(0.0) / speed.unwrap_or(WALK_SPEED);
            let is_free = self.objects[&who].parent.is_none();
            let mut way = Vec::new();
            if speed.is_some() && is_free && self.stands(who) && seconds <= LONGEST_WALK {
                let was_held = std::mem::take(&mut person.was_held);
                let enemy = (by == who).then_some((who, person.vain, was_held));
                way = self.past_player_walls(who, |game| {
                    // Whoever has run into somebody needs a little room to get around.
                    let back = game.step_back(who, from).filter(|_| was_held && by == who);
                    let way = game.way_to(back.unwrap_or(from), to, enemy);
                    let way = way.into_iter().flat_map(|(way, _)| way);
                    let mut way: Vec<_> = way.collect();
                    if back.is_some() && !way.is_empty() {
                        way.insert(0, from);
                    }
                    way
                });
                person.vain = if way.is_empty() { person.vain + 1 } else { 0 };
                if way.is_empty() && by != who {
                    self.note_once(who, "finds no way");
                }
            }
            let lengths = lengths(&way);
            let mut errand = Errand {
                number,
                by,
                movement: movement.to_owned(),
                goal: to + aside,
                way,
                lengths,
                arrival: self.now + steps(seconds.min(LONGEST_WALK)),
                gone: 0.0,
                held: 0,
                ignores: None,
            };
            if near > 0.0 && !errand.way.is_empty() {
                let end = (errand.length() - near).max(0.0);
                let count = errand.lengths.partition_point(|length| *length < end);
                let (feet, _) = errand.at(end);
                errand.way.truncate(count);
                errand.lengths.truncate(count);
                errand.way.push(feet);
                errand.lengths.push(end);
            }
            if errand.way.len() < 2 {
                errand.way.clear();
            } else if !self.can_act(who) {
                self.act_like(who, movement);
            }
            // Without a way an enemy stays where it is.
            person.errand = Some(errand).filter(|errand| by != who || !errand.way.is_empty());
        }
        // Nobody walks sitting.
        let is_going = person.errand.is_some();
        self.persons.insert(who, person);
        if is_going && self.can_act(who) {
            self.strike_pose(who, None);
        }
        number
    }

    /// A step away from whoever is nearest, or back from the thing in the way if nobody is very near.
    fn step_back(&mut self, who: Id, from: DVec3) -> Option<DVec3> {
        let others = self.people.iter().filter(|other| **other != who);
        let ways = others.map(|other| from - self.objects[other].place.translation);
        let near = ways.filter(|way| way.length() < 2.0 * STEPS_BACK);
        let nearest = near.min_by(|a, b| a.length().total_cmp(&b.length()));
        let behind = || self.objects[&who].place.transform_vector3(DVec3::NEG_X);
        let back = from + nearest.unwrap_or_else(behind).with_z(0.0).try_normalize()? * STEPS_BACK;
        let back = self.without_people(|game| game.floor_at(back))?;
        self.has_room(who, back).then_some(back)
    }

    /// Whether the model of somebody can show several things at once. Others show one after the
    /// other.
    pub(crate) fn can_act(&self, who: Id) -> bool {
        self.timing.people.contains_key(&self.objects[&who].entity)
    }

    /// Whether somebody is on their way, whoever wants it.
    pub(crate) fn is_going(&self, who: Id) -> bool {
        self.persons
            .get(&who)
            .is_some_and(|person| person.errand.is_some())
    }

    /// Whether somebody is still on this errand, and nobody has given them another one.
    pub(crate) fn is_under_way(&self, who: Id, number: u64) -> bool {
        let errand = self
            .persons
            .get(&who)
            .and_then(|person| person.errand.as_ref());
        errand.is_some_and(|errand| errand.number == number)
    }

    /// Where an enemy goes of its own will.
    pub(crate) fn own_goal(&self, who: Id) -> Option<DVec3> {
        let errand = self.persons.get(&who)?.errand.as_ref()?;
        (errand.by == who).then_some(errand.goal)
    }

    /// Places of the feet on the next part of the way of an enemy.
    pub(crate) fn way_ahead(&self, who: Id, far: f64) -> Vec<DVec3> {
        let errand = self.persons.get(&who).and_then(|own| own.errand.as_ref());
        let errand = errand.filter(|errand| errand.by == who && errand.way.len() > 1);
        let places = errand.map(|errand| {
            let strides = (0..=(far / STRIDE_AHEAD) as usize).map(|n| n as f64 * STRIDE_AHEAD);
            strides.map(|ahead| errand.at(errand.gone + ahead).0)
        });
        places.into_iter().flatten().collect()
    }

    /// Where somebody goes, whoever wants it.
    pub(crate) fn heads_for(&self, who: Id) -> Option<DVec3> {
        Some(self.persons.get(&who)?.errand.as_ref()?.goal)
    }

    /// Whether somebody speaks, gets on with a walk or follows a script, so that one only has to wait.
    pub(crate) fn is_at_work(&self, who: Id) -> bool {
        let person = self.persons.get(&who);
        let errand = person.and_then(|person| person.errand.as_ref());
        person.is_some_and(|person| person.speaks_until > self.now)
            || errand.map_or(self.leaders.contains_key(&who), |errand| errand.held == 0)
    }

    /// Puts somebody into a box where they are needed: to the place where they go, if it is there, or
    /// near its middle. A way that leads farther begins there.
    pub(crate) fn fetch(&mut self, who: Id, volume: [DVec3; 2], player: &Player) {
        let errand = self.persons.get_mut(&who).and_then(|own| own.errand.take());
        let goal = errand.as_ref().map(|errand| errand.goal);
        let [min, max] = volume;
        let middle = min.midpoint(max).with_z(min.z + 1.0);
        let feet = goal.filter(|goal| holds(volume, *goal)).unwrap_or_else(|| {
            let width = player.body().width;
            let sides = [0.0, 1.0, -1.0, 2.0, -2.0, 3.0, -3.0];
            let around = sides
                .iter()
                .flat_map(|x| sides.map(|y| DVec3::new(*x, y, 0.0)));
            let mut around: Vec<_> = around.map(|way| middle + way * width).collect();
            around.sort_by(|a, b| a.distance(middle).total_cmp(&b.distance(middle)));
            let mut free = around.into_iter().filter_map(|place| {
                let floor = self.without_people(|game| game.floor_at(place))?;
                let is_apart = (floor - player.feet()).truncate().length() > 1.5 * width;
                (holds(volume, place) && is_apart && self.has_room(who, floor)).then_some(floor)
            });
            free.next().unwrap_or(middle)
        });
        self.bring(who, standing(yaw_of(&self.objects[&who].place), feet));
        if let Some(errand) = errand.filter(|errand| errand.goal != feet) {
            self.send(who, errand.by, errand.goal, &errand.movement, 0.0);
        }
    }

    /// How fast somebody walks now.
    pub(crate) fn walks(&self, who: Id) -> DVec3 {
        let person = self.persons.get(&who);
        let walk = person.and_then(|person| person.errand.as_ref().zip(person.gait.as_ref()));
        let Some((errand, gait)) = walk.filter(|(errand, _)| errand.way.len() > 1) else {
            return DVec3::ZERO;
        };
        let speed = self.pace(who, &errand.movement);
        let speed = speed.map_or(WALK_SPEED, |pace| pace.speed_to(gait.side[1]));
        errand.at(errand.gone).1 * speed * gait.share[1]
    }

    /// Whether somebody plays in a scene, is led by a script or hangs on something.
    pub(crate) fn is_led(&self, who: Id) -> bool {
        let person = self.persons.get(&who);
        self.leaders.contains_key(&who)
            || person.is_some_and(|person| person.scene.is_some())
            || self.objects[&who].parent.is_some()
    }

    /// Whether somebody only stands there, or has gone aside for the player.
    pub(crate) fn has_time(&self, who: Id) -> bool {
        let is_free = |own: &Person| {
            let is_quiet = own.speaks_until <= self.now;
            is_quiet && own.poses.is_empty() && (own.errand.is_none() || own.aside.is_some())
        };
        self.persons.get(&who).is_none_or(is_free) && !self.is_led(who) && !self.is_scripted(who)
    }

    /// Whether the player has used this policeman since the last time that anybody has asked.
    pub(crate) fn was_annoyed(&mut self, who: Id) -> bool {
        let person = self.persons.get_mut(&who);
        person.is_some_and(|person| std::mem::take(&mut person.is_annoyed))
    }

    /// Whether the map has told somebody to do nothing by themselves.
    pub(crate) fn is_scripted(&self, who: Id) -> bool {
        let person = self.persons.get(&who);
        person.is_some_and(|person| person.is_scripted)
    }

    /// From now on a scene wants something of somebody.
    pub(crate) fn cue(&mut self, who: Id, scene: Id, play: &Rc<Scene>, event: usize, time: f64) {
        let goal = match &play.events[event].action {
            Action::Look(name) | Action::Face(name) => {
                let goal = self.goal_of(name, who, scene);
                // Nobody turns to themselves, but one can look straight ahead.
                let is_face = matches!(play.events[event].action, Action::Face(_));
                let Some(goal) = goal.filter(|goal| *goal != who || !is_face) else {
                    return;
                };
                Some(goal)
            }
            _ => None,
        };
        let turn = matches!(play.events[event].action, Action::Face(_)).then(|| Turn {
            from: yaw_of(&self.objects[&who].place),
            way: 0.0,
            share: 0.0,
        });
        let place = goal.map_or(DVec3::ZERO, |goal| self.seen_by(who, goal));
        let cue = Cue {
            scene,
            entity: self.objects[&scene].entity,
            play: play.clone(),
            event,
            goal,
            place: [place; 2],
            times: [time; 2],
            ran: 0,
            released: None,
            turn,
        };
        self.persons.entry(who).or_default().cues.push(cue);
    }

    /// Whoever speaks now, the sound, and for how many seconds it goes on already.
    pub fn speaking(&self) -> impl Iterator<Item = (Id, &str, f64)> {
        self.persons.iter().filter_map(|(id, person)| {
            let (sound, since, length) = person.words.as_ref()?;
            let played = crate::seconds(self.now.saturating_sub(*since));
            (played < *length).then_some((*id, &sound[..], played))
        })
    }

    /// Finds again what the people of a loaded game play.
    pub(crate) fn find_plays(&mut self) -> Result<(), String> {
        for cue in self
            .persons
            .values_mut()
            .flat_map(|person| &mut person.cues)
        {
            let play = self.timing.scenes.get(&cue.entity);
            let play = play.filter(|play| cue.event < play.events.len());
            cue.play = play.ok_or("a scene is missing")?.clone();
        }
        Ok(())
    }

    /// Whether this event of a scene is at work.
    pub(crate) fn is_cued(&self, scene: Id, event: usize) -> bool {
        let mut cues = self.persons.values().flat_map(|person| &person.cues);
        cues.any(|cue| cue.scene == scene && cue.event == event && cue.released.is_none())
    }

    /// A scene went back: what is at work from this event on has yet to come.
    pub(crate) fn take_back(&mut self, scene: Id, next: usize) {
        for person in self.persons.values_mut() {
            let is_ahead = |cue: &Cue| cue.scene == scene && cue.event >= next;
            person
                .cues
                .retain(|cue| cue.released.is_some() || !is_ahead(cue));
        }
    }

    /// Whom or what a name in a scene means. `None` for nobody, which is written down once.
    pub(crate) fn goal_of(&mut self, name: &str, own: Id, scene: Id) -> Option<Id> {
        let found = match name {
            "" | "null" => return None,
            "player" => Some(PLAYER),
            SELF => Some(own),
            _ => self.find_in_scene(name, scene),
        };
        if found.is_none() {
            self.note_once(scene, &format!("names {name}, who is not there"));
        }
        found
    }

    /// Where others look at somebody: the eyes, or the place itself of what has none.
    pub(crate) fn face_of(&self, id: Id) -> DVec3 {
        if id == PLAYER {
            return self.player_eyes;
        }
        let object = &self.objects[&id];
        let build = self.timing.people.get(&object.entity);
        let eyes = build.map_or(DVec3::ZERO, |build| build.eyes);
        object.place.transform_point3(eyes)
    }

    /// Where somebody looks at a goal. It can be themselves: then it is a point ahead.
    fn seen_by(&self, who: Id, goal: Id) -> DVec3 {
        if who != goal {
            return self.face_of(goal);
        }
        let ahead = self.objects[&who].place.transform_vector3(DVec3::X);
        self.face_of(who) + ahead.normalize_or_zero() * AHEAD
    }

    /// Where the words of somebody come from.
    pub fn mouth_of(&self, id: Id) -> Option<DVec3> {
        let object = self.objects.get(&id)?;
        let build = self.timing.people.get(&object.entity)?;
        Some(object.place.transform_point3(build.mouth))
    }

    /// A scene or a script has nothing to say to somebody any more: `None` for everybody whom it led.
    pub(crate) fn let_go(&mut self, by: Id, who: Option<Id>) {
        let now = self.now;
        let mut silenced = Vec::new();
        for (id, person) in &mut self.persons {
            if who.is_some_and(|who| who != *id) {
                continue;
            }
            for cue in person.cues.iter_mut().filter(|cue| cue.scene == by) {
                cue.released.get_or_insert(now);
            }
            person.errand.take_if(|errand| errand.by == by);
            person.scene.take_if(|scene| *scene == by);
            if person.speaks_in.take_if(|scene| *scene == by).is_some() {
                person.words = None;
                // How long words really are only the sound knows.
                if std::mem::take(&mut person.speaks_until) > 0 {
                    silenced.push(*id);
                }
            }
        }
        for id in silenced {
            self.tell(id, Event::Hushes);
        }
    }

    /// A scene that begins takes the body of somebody: the ways, turns, looks and sequences of others end.
    /// Their words, gestures and faces go on. On `d1_trainstation_01` the map lets the woman at the fence
    /// look at the player 0.1 seconds after her answer has begun, and her words come later than that.
    pub(crate) fn take_body(&mut self, who: Id, scene: Id) {
        let now = self.now;
        let person = self.persons.entry(who).or_default();
        if let Some(before) = person.scene.replace(scene) {
            person.errand.take_if(|errand| errand.by == before);
        }
        let others = person.cues.iter_mut().filter(|cue| cue.scene != scene);
        for cue in others.filter(|cue| !is_light(cue.action())) {
            cue.released.get_or_insert(now);
        }
    }

    /// Scenes that have begun to turn somebody to something give that up: whoever wants to turn them now
    /// came later.
    pub(crate) fn stop_facing(&mut self, who: Id) {
        let now = self.now;
        let cues = self.persons.get_mut(&who).map(|person| &mut person.cues);
        for cue in cues.into_iter().flatten().filter(|cue| cue.turn.is_some()) {
            cue.released.get_or_insert(now);
        }
    }

    /// The same for the movements of scenes. Nobody is carried by two at once: in `d3_c17_07` a scene and
    /// a script both let Alyx be taken away.
    pub(crate) fn stop_sequences(&mut self, who: Id) {
        let now = self.now;
        let cues = self.persons.get_mut(&who).map(|person| &mut person.cues);
        for cue in cues.into_iter().flatten() {
            if let Action::Sequence(_) = cue.action() {
                cue.released.get_or_insert(now);
            }
        }
    }

    /// Whether a script or a signal lets somebody show just this, and it is not over yet.
    pub(crate) fn is_showing(&self, who: Id, movement: &str) -> bool {
        let pose = self.persons.get(&who).and_then(|own| own.poses.last());
        let pose =
            pose.filter(|pose| pose.name == movement && pose.ends.is_none() && !pose.repeats);
        let pace = self.pace(who, movement);
        pose.zip(pace)
            .is_some_and(|(pose, pace)| self.now < pose.since + steps(pace.seconds))
    }

    /// Shows a movement, or how the person stands if there is no such movement.
    pub(crate) fn act_like(&mut self, person: Id, movement: &str) {
        self.pose_like(person, movement, false);
    }

    /// The same for a movement that can start again and again.
    /// shortcut: only for people who can act, others show each once. Scripts with bit 256 hardly
    /// ever name others.
    pub(crate) fn pose_like(&mut self, person: Id, movement: &str, repeats: bool) {
        let pace = self.pace(person, movement);
        let is_known = pace.is_some();
        let repeats = repeats || pace.is_some_and(|pace| pace.loops);
        if !self.objects.contains_key(&person) {
            return;
        }
        if self.can_act(person) {
            self.strike_pose(person, is_known.then_some((movement, repeats)));
        } else if let Some(object) = self.objects.get_mut(&person) {
            object.movement = is_known.then(|| (movement.to_owned(), self.now));
            if self.is_furniture(person) {
                self.move_body(person, movement);
            }
        }
    }

    /// Shows a short movement over whatever somebody does. Those who cannot show several things at
    /// once go on without it.
    pub(crate) fn gesture(&mut self, who: Id, name: &str) {
        let Some(seconds) = self.pace(who, name).map(|pace| pace.seconds) else {
            return;
        };
        if self.can_act(who) {
            let pose = Pose {
                name: name.to_owned(),
                since: self.now,
                repeats: false,
                ends: Some((self.now + steps(seconds), false)),
            };
            self.persons.entry(who).or_default().poses.push(pose);
        }
    }

    pub(crate) fn pace(&self, id: Id, movement: &str) -> Option<&Pace> {
        let entity = self.objects.get(&id)?.entity;
        self.timing.movements.get(&entity)?.get(movement)
    }

    /// Where something wants somebody: on the floor there, if they stand at all.
    pub(crate) fn place_for(&mut self, person: Id, there: Id) -> DAffine3 {
        let mut place = self.objects[&there].place;
        if self.stands(person) {
            let floor = self.without_people(|game| game.floor_at(place.translation));
            place.translation = floor.unwrap_or(place.translation);
        }
        place
    }

    /// Puts somebody somewhere at once. Triggers notice them on the straight way there.
    pub(crate) fn bring(&mut self, who: Id, place: DAffine3) {
        let Some(object) = self.objects.get(&who) else {
            return;
        };
        let (from, is_solid): (DVec3, bool) = (object.place.translation, object.is_solid);
        // The player can be there. Then the body has to wait.
        self.set_solid(who, false);
        self.put(who, place);
        self.set_solid(who, is_solid);
        self.brought.insert(who, from);
    }

    /// Shows a movement in place of standing, or stands again without a name.
    fn strike_pose(&mut self, who: Id, name: Option<(&str, bool)>) {
        let now = self.now;
        let poses = &mut self.persons.entry(who).or_default().poses;
        for pose in poses.iter_mut() {
            pose.ends.get_or_insert((now, name.is_some()));
        }
        poses.extend(name.map(|(name, repeats)| Pose {
            name: name.to_owned(),
            since: now,
            repeats,
            ends: None,
        }));
    }

    /// Turns somebody a little farther. Returns whether there is something left, and nobody in the
    /// way.
    pub(crate) fn turn_farther(&mut self, who: Id, yaw: f64, player: &mut Player) -> bool {
        let own = self.objects[&who].place;
        let left = shortest(yaw - yaw_of(&own));
        if left.abs() < 1e-9 {
            return false;
        }
        let most = TURN_ON_WAY * TICK.as_secs_f64();
        let next = yaw_of(&own) + left.clamp(-most, most);
        self.push(who, standing(next, own.translation), player, false) && left.abs() > most
    }

    /// Whoever walks looks at a place in this step, and not along the way.
    pub(crate) fn look_aside(&mut self, who: Id, place: DVec3) {
        if let Some(person) = self.persons.get_mut(&who) {
            person.aims = Some(place);
        }
    }

    fn turn_to_aim(&self, id: Id, person: &mut Person) -> Option<f64> {
        let goal = person.aims.take().filter(|_| person.errand.is_some())?;
        let place = &self.objects[&id].place;
        let way = (goal - place.translation).truncate();
        if way.length() < NEAR {
            return None;
        }
        let own = yaw_of(place);
        let most = TURN_ON_WAY * TICK.as_secs_f64();
        let left = shortest(way.to_angle().to_degrees() - own);
        Some(own + left.clamp(-most, most))
    }

    /// What somebody does. If nobody has asked for it yet, it begins with this only if `is_new`.
    pub(crate) fn person_of(&mut self, who: Id, is_new: bool) -> Option<&mut Person> {
        if is_new {
            return Some(self.persons.entry(who).or_default());
        }
        self.persons.get_mut(&who)
    }

    /// Somebody stops walking, whoever wanted it.
    pub(crate) fn halt(&mut self, who: Id) {
        if let Some(person) = self.persons.get_mut(&who) {
            person.errand = None;
        }
    }

    /// Adds the people who stand on something that goes to new places. Tells how each of them is
    /// moved.
    pub(crate) fn add_riders(&self, family: &mut Vec<(Id, DAffine3)>) -> Vec<(Id, DAffine3)> {
        let mut riders = Vec::new();
        // Nobody rides on people.
        if self.people.contains(&family[0].0) {
            return riders;
        }
        let own = family.clone();
        let movers = own.iter().filter_map(|(id, place)| {
            let object = &self.objects[id];
            let mover = object.mover.filter(|_| object.is_solid)?;
            let change = *place * object.place.inverse();
            (change != DAffine3::IDENTITY).then_some((mover, change))
        });
        let movers: Vec<_> = movers.collect();
        // Most people are far away from all of it.
        let bounds = movers.iter().map(|(mover, _)| self.world.bounds(*mover));
        let bounds = bounds.reduce(|[a, b], [min, max]| [a.min(min), b.max(max)]);
        let Some([min, max]) = bounds else {
            return riders;
        };
        let max = max + DVec3::splat(RIDES_WITHIN);
        for id in &self.people {
            let object = &self.objects[id];
            let feet = object.place.translation;
            let is_near = feet.cmpge(min).all() && feet.cmple(max).all();
            if !is_near || object.parent.is_some() || !self.stands(*id) {
                continue;
            }
            let (above, below) = (DVec3::Z * RIDES_WITHIN, DVec3::NEG_Z * 2.0 * RIDES_WITHIN);
            let feet = feet + above;
            // Whoever is inside of something does not stand on it.
            let holds = |mover: usize| self.world.meet(mover, FEET, feet, below) > Some(0.0);
            let Some((_, change)) = movers.iter().find(|(mover, _)| holds(*mover)) else {
                continue;
            };
            // Nobody lies down when a train goes uphill.
            let there = *change * object.place;
            family.extend(self.family(*id, standing(yaw_of(&there), there.translation)));
            riders.push((*id, *change));
        }
        riders
    }

    /// The ways of people who ride go with them.
    pub(crate) fn carry(&mut self, riders: &[(Id, DAffine3)]) {
        for (id, change) in riders {
            let errand = self.persons.get_mut(id).and_then(|p| p.errand.as_mut());
            if let Some(errand) = errand {
                let places = errand.way.iter_mut().chain([&mut errand.goal]);
                places.for_each(|place| *place = change.transform_point3(*place));
            }
        }
    }

    /// One step of everybody who does something, or could notice the player.
    pub(crate) fn live(&mut self, player: &mut Player, look: [f32; 2]) {
        self.player_eyes_before = std::mem::replace(&mut self.player_eyes, player.eyes());
        self.player_feet = player.feet();
        for id in self.people.clone() {
            let is_moving = self.objects[&id].movement.is_some();
            let mut person = match self.persons.remove(&id) {
                Some(person) => person,
                None if is_moving || self.can_act(id) => Person::default(),
                None => continue,
            };
            self.follow_scenes(id, &mut person);
            let facing = self.past_player_walls(id, |game| {
                game.follow_movements(id, &person, player);
                let facing = game.turn(id, &mut person);
                let facing = facing.or_else(|| game.turn_to_aim(id, &mut person));
                game.walk(id, &mut person, facing, player, look);
                facing
            });
            if facing.is_some_and(|yaw| (yaw - yaw_of(&self.objects[&id].place)).abs() > 1e-9) {
                let feet = self.objects[&id].place.translation;
                self.push(
                    id,
                    standing(facing.unwrap_or_default(), feet),
                    player,
                    false,
                );
            }
            self.notice_player(id, &mut person);
            self.end_poses(id, &mut person);
            self.persons.insert(id, person);
        }
    }

    /// Takes over the clocks of the scenes and drops what is over.
    fn follow_scenes(&mut self, who: Id, person: &mut Person) {
        let now = self.now;
        person.cues.retain_mut(|cue| {
            if let Some(released) = cue.released {
                cue.times[0] = cue.times[1];
                cue.place[0] = cue.place[1];
                return now <= released + steps(LETS_GO);
            }
            let scene = self.objects.get(&cue.scene).map(|scene| &scene.kind);
            let Some(Kind::Scene(scene)) = scene else {
                cue.released = Some(now);
                return true;
            };
            cue.ran += 1;
            let time = scene.time() - cue.play.events[cue.event].start;
            cue.times = [cue.times[1], time];
            let there = cue.goal.filter(|goal| self.objects.contains_key(goal));
            let there = there.map_or(cue.place[1], |goal| self.seen_by(who, goal));
            cue.place = [cue.place[1], there];
            if time > cue.length() {
                // Many looks and gestures end without a curve that goes down.
                cue.times = [cue.length(); 2];
                cue.released = Some(now);
            }
            true
        });
    }

    /// Some movements carry whoever shows them somewhere else (3.3), and some make a sound.
    fn follow_movements(&mut self, id: Id, person: &Person, player: &mut Player) {
        let moves = self.moves_of(id, person);
        let mut way = DAffine3::IDENTITY;
        let mut sounds = Vec::new();
        let mut events = Vec::new();
        let mut gets = false;
        for (pace, [before, now]) in moves {
            if !pace.path.is_empty() {
                way *= pace.between(before, now);
            }
            for (time, sound) in &pace.sounds {
                if Pace::is_due(*time, [before, now]) {
                    sounds.push(sound.clone());
                }
            }
            let happens = |(time, _): &&(f64, String)| Pace::is_due(*time, [before, now]);
            let happen = pace.events.iter().filter(happens);
            events.extend(happen.map(|(_, event)| event.clone()));
            gets |= pace
                .gets
                .is_some_and(|time| Pace::is_due(time, [before, now]));
        }
        if gets {
            self.give(id, PACKAGE);
        }
        for sound in sounds {
            self.tell(id, Event::Sounds { sound });
        }
        for event in events {
            self.use_hand(id, &event);
        }
        // A strider only shows how it walks.
        if way != DAffine3::IDENTITY && self.objects[&id].class != crate::enemies::STRIDER {
            let place = self.objects[&id].place * way;
            let shift = place.translation - self.objects[&id].place.translation;
            // An enemy that lunges stops at walls and at the player. Scripts know where they lead.
            let is_free = !self.is_enemy(id)
                || self.is_led(id)
                || self.climbs(id)
                || self.has_room(id, place.translation) && !self.runs_into(id, shift, player);
            if is_free {
                self.push(id, place, player, false);
            }
        }
    }

    /// The movements that somebody shows, with the part of each that passes in this step.
    fn moves_of<'a>(&'a self, id: Id, person: &'a Person) -> Vec<(&'a Pace, [f64; 2])> {
        let pose = person.poses.iter().rev().find(|pose| pose.ends.is_none());
        let pose = pose.map(|pose| (&pose.name, pose.since, pose.repeats));
        // Of those who show one thing after the other.
        let told = self.objects[&id].movement.as_ref();
        let told = told.map(|(name, since)| {
            let loops = self.pace(id, name).is_some_and(|pace| pace.loops);
            (name, *since, loops)
        });
        let pose = pose.or(told);
        let own = |(name, since, repeats): (&String, _, _)| self.circles(id, name, since, repeats);
        let pose = pose.and_then(own);
        let mut moves = Vec::new();
        for cue in person.cues.iter().filter(|cue| cue.released.is_none()) {
            if let Action::Sequence(name) = cue.action()
                && let Some(pace) = self.pace(id, name)
            {
                let times = [0.0, 1.0].map(|moment| sequence_time(cue, pace, moment));
                // A circle that starts again goes on from where it ended.
                let next = f64::from(u8::from(times[1] < times[0]));
                moves.push((pace, [times[0], times[1] + next]));
            }
        }
        // A scene that carries somebody came later than the script, which would have ended it.
        if moves.iter().all(|(pace, _)| pace.path.is_empty()) {
            moves.extend(pose);
        }
        moves
    }

    /// Whether this happens sooner or later in a movement that somebody shows.
    pub(crate) fn shows(&self, id: Id, event: &str) -> bool {
        let person = self.persons.get(&id);
        let moves = person.map(|person| self.moves_of(id, person));
        let mut moves = moves.into_iter().flatten();
        moves.any(|(pace, _)| pace.events.iter().any(|(_, name)| name == event))
    }

    /// Whether this happens in this step in a movement that somebody shows.
    pub(crate) fn shows_moment(&self, id: Id, event: &str) -> bool {
        let Some(person) = self.persons.get(&id) else {
            return false;
        };
        self.moves_of(id, person).iter().any(|(pace, times)| {
            let mut events = pace.events.iter();
            events.any(|(time, name)| name == event && Pace::is_due(*time, *times))
        })
    }

    /// How often a movement has gone round one step earlier and now, if it began in the step `since`.
    pub(crate) fn circles(
        &self,
        id: Id,
        name: &str,
        since: u64,
        repeats: bool,
    ) -> Option<(&Pace, [f64; 2])> {
        let pace = self.pace(id, name).filter(|pace| pace.seconds > 0.0)?;
        let time = |step: u64| {
            let circles = step as f64 * TICK.as_secs_f64() / pace.seconds;
            if repeats {
                circles
            } else {
                circles.min(Pace::END)
            }
        };
        let step = (self.now - since).checked_sub(1)?;
        Some((pace, [time(step), time(step + 1)]))
    }

    /// The same for the legs of somebody who walks.
    pub(crate) fn steps_of(&self, id: Id) -> Option<(&Pace, [f64; 2])> {
        let gait = self.persons.get(&id)?.gait.as_ref()?;
        Some((self.pace(id, &gait.movement)?, gait.circles))
    }

    /// Where a scene turns the body to, in degrees.
    fn turn(&self, id: Id, person: &mut Person) -> Option<f64> {
        let place = &self.objects[&id].place;
        let mut facing = None;
        for cue in person.cues.iter_mut().filter(|cue| cue.released.is_none()) {
            let share = cue.share(1.0);
            let has_curve = !cue.play.events[cue.event].ramp.is_empty();
            let time = cue.times[1];
            let Some(turn) = &mut cue.turn else {
                continue;
            };
            let way = (cue.place[1] - place.translation).truncate();
            if way.length() < NEAR {
                continue;
            }
            let wanted = way.y.atan2(way.x).to_degrees() - turn.from;
            turn.way += shortest(wanted - turn.way);
            let share = if has_curve {
                share
            } else {
                part(time, TURN_TIME.max(turn.way.abs() / FASTEST_TURN))
            };
            turn.share = turn.share.max(share);
            facing = Some(turn.from + turn.way * turn.share);
        }
        facing
    }

    fn walk(
        &mut self,
        id: Id,
        person: &mut Person,
        facing: Option<f64>,
        player: &mut Player,
        look: [f32; 2],
    ) {
        let step = TICK.as_secs_f64();
        if let Some(gait) = &mut person.gait {
            gait.circles[0] = gait.circles[1];
            gait.share[0] = gait.share[1];
            gait.side[0] = gait.side[1];
        }
        let mut wanted = 0.0;
        if let Some(mut errand) = person.errand.take() {
            if errand.way.is_empty() {
                if self.now >= errand.arrival {
                    let yaw = yaw_of(&self.objects[&id].place);
                    self.bring(id, standing(yaw, errand.goal));
                } else {
                    person.errand = Some(errand);
                }
            } else {
                if person
                    .gait
                    .as_ref()
                    .is_none_or(|gait| gait.movement != errand.movement)
                {
                    // From one way to walk to another one the legs only change their pace.
                    let old = person.gait.take();
                    let first = self.pace(id, &errand.movement);
                    let first = first.map_or(0.0, |pace| pace.first_step);
                    person.gait = Some(Gait {
                        movement: errand.movement.clone(),
                        circles: old.as_ref().map_or([first; 2], |gait| gait.circles),
                        share: old.as_ref().map_or([0.0; 2], |gait| gait.share),
                        side: old.as_ref().map_or([0.0; 2], |gait| gait.side),
                    });
                }
                let gait = person.gait.as_mut().expect("it was just made");
                wanted = self.stride(id, &mut errand, gait, facing, player);
                let is_there = errand.length() - errand.gone < 1e-3;
                let is_own = errand.by == id;
                if !is_own && errand.held == steps(PATIENCE_WITH_PEOPLE) {
                    self.go_past(id, &mut errand, player);
                    self.go_around(id, &mut errand);
                }
                let has_waited = |seconds: f64| errand.held > steps(seconds);
                let is_hidden = || {
                    let here = self.objects[&id].place.translation;
                    let places = [here, errand.goal];
                    places.iter().all(|place| !self.is_seen(*place, look))
                };
                if is_own && has_waited(LOOKS_FOR_ANOTHER_WAY) {
                    // It has to look for another way. Those with batons stay behind each other:
                    // around each other they would shut the player in.
                    person.was_held = person.baton.is_none();
                } else if !is_own
                    && (has_waited(STUCK_FOR_EVER) || has_waited(STUCK) && is_hidden())
                {
                    self.note_once(id, "does not get on and is put where the way ends");
                    let yaw = yaw_of(&self.objects[&id].place);
                    self.bring(id, standing(yaw, errand.goal));
                } else if !is_there {
                    person.errand = Some(errand);
                }
                if person.errand.is_none() && !self.can_act(id) {
                    self.act_like(id, "");
                }
            }
        }
        if let Some(gait) = &mut person.gait {
            let most = step / SET_OUT;
            let share = gait.share[1];
            gait.share[1] = share + (wanted - share).clamp(-most, most);
            let seconds = self
                .pace(id, &gait.movement)
                .map_or(0.0, |pace| pace.seconds);
            if seconds > 0.0 {
                gait.circles[1] += step / seconds;
            }
            if gait.share == [0.0; 2] && person.errand.is_none() {
                person.gait = None;
            }
        }
    }

    /// If the player stands in the way of somebody, the way leads around the player from now on.
    fn go_past(&mut self, id: Id, errand: &mut Errand, player: &Player) {
        let (_, ahead) = errand.at(errand.gone);
        if !self.runs_into(id, ahead * WALKER.width, player) {
            return;
        }
        let rest = |far: f64| errand.at((errand.gone + far).min(errand.length())).0;
        let Some(past) = self.way_past(id, player.feet(), ahead, rest) else {
            return;
        };
        let gone = errand.gone + (past[2] - past[1]).length();
        let next = errand.lengths.partition_point(|length| *length <= gone);
        errand.way.splice(..next, past);
        errand.lengths = lengths(&errand.way);
        (errand.gone, errand.held) = (0.0, 0);
    }

    /// If a vehicle has come into the way of somebody, there may be another one.
    fn go_around(&mut self, id: Id, errand: &mut Errand) {
        let here = self.objects[&id].place.translation;
        let (_, ahead) = errand.at(errand.gone);
        if self.is_past_vehicles(here, here + ahead * WALKER.width) {
            return;
        }
        if let Some((way, _)) = self.way_to(here, errand.goal, None) {
            errand.lengths = lengths(&way);
            (errand.way, errand.gone) = (way, 0.0);
        }
    }

    /// One step along the way. Returns how much of a walk there should be now, from 0 to 1.
    fn stride(
        &mut self,
        id: Id,
        errand: &mut Errand,
        gait: &mut Gait,
        facing: Option<f64>,
        player: &mut Player,
    ) -> f64 {
        let step = TICK.as_secs_f64();
        let place = self.objects[&id].place;
        let own = yaw_of(&place);
        let pace = self.pace(id, &errand.movement);
        let speed = pace.map_or(WALK_SPEED, |pace| pace.speed_to(gait.side[1]));
        // Within this way one comes to a stop.
        let stopping = speed * SET_OUT / 2.0;
        let left = errand.length() - errand.gone;
        let (_, ahead) = errand.at(errand.gone);
        let end = errand.length();
        self.open_doors(id, speed, |far| errand.at((errand.gone + far).min(end)).0);
        let mut is_held = self.is_blocked(
            id,
            errand,
            place.translation,
            ahead * (stopping + NEAR),
            player,
        );
        if errand.by == id && !is_held {
            // Something can have come there since it has looked for its way.
            let (next, _) = errand.at((errand.gone + stopping + NEAR).min(errand.length()));
            is_held = !self.has_room(id, next);
        }
        // The last bit is made with what is left of the walk.
        let wanted = if is_held {
            0.0
        } else {
            (left / stopping.max(NEAR)).sqrt().clamp(0.1, 1.0)
        };
        let share = gait.share[1] + (wanted - gait.share[1]).clamp(-step / SET_OUT, step / SET_OUT);
        let gone = (errand.gone + speed * share * step).min(errand.length());
        let (feet, ahead) = errand.at(gone);
        let along = ahead.y.atan2(ahead.x).to_degrees();
        let most = TURN_ON_WAY * step;
        let yaw = facing.unwrap_or(own + shortest(along - own).clamp(-most, most));
        gait.side[1] = shortest(along - yaw);
        let is_moved = (gone > errand.gone || yaw != own)
            && !(is_held && self.runs_into(id, feet - place.translation, player))
            && self.pinched_by(id, standing(yaw, feet)).is_none()
            && self.push(id, standing(yaw, feet), player, false);
        let has_got_on = is_moved && gone - errand.gone > 1e-3;
        if is_moved {
            errand.gone = gone;
        }
        errand.held = if has_got_on && !is_held {
            0
        } else {
            errand.held + 1
        };
        wanted
    }

    /// Whether the player, somebody else, a vehicle or a closed door is in the way.
    fn is_blocked(
        &self,
        id: Id,
        errand: &mut Errand,
        feet: DVec3,
        way: DVec3,
        player: &Player,
    ) -> bool {
        if self.runs_into(id, way, player) {
            return true;
        }
        // Narrow: an open door or somebody at the side is nothing to wait for.
        let body = Body {
            width: WALKER.width / 2.0,
            height: WALKER.height - STEP_OF_PEOPLE,
        };
        // Whoever is inside of somebody already goes on, too.
        let is_in_way = |other: &Id| {
            let mover = self.objects[other]
                .mover
                .filter(|mover| *other != id && self.world.is_solid(*mover));
            let feet = feet + DVec3::Z * STEP_OF_PEOPLE;
            let met = mover.and_then(|mover| self.world.meet(mover, body, feet, way));
            met.is_some_and(|share| share > 0.0)
        };
        // An open one may stick out a little.
        let is_closed = |id: &&Id| {
            let kind = self.objects.get(id).map(|object| &object.kind);
            matches!(kind, Some(Kind::Door(door)) if !door.stands_open())
        };
        let closed = self.acting.iter().filter(is_closed);
        if closed.chain(self.vehicles()).any(is_in_way) {
            return true;
        }
        for other in self.people.iter().filter(|other| is_in_way(other)) {
            if errand.ignores == Some(*other) {
                continue;
            }
            if errand.held <= steps(PATIENCE_WITH_PEOPLE) {
                return true;
            }
            errand.ignores = Some(*other);
        }
        false
    }

    /// Whether somebody who goes this way runs into the player. Whoever the player is inside of
    /// already goes on (`passing`).
    fn runs_into(&self, id: Id, way: DVec3, player: &Player) -> bool {
        let object = &self.objects[&id];
        let mover = object
            .mover
            .filter(|_| object.is_solid && !player.is_apart());
        let met = mover.and_then(|n| self.world.meet(n, player.body(), player.feet(), -way));
        met.is_some_and(|share| share > 0.0)
    }

    /// Whether the player could see somebody there.
    pub(crate) fn is_seen(&self, feet: DVec3, look: [f32; 2]) -> bool {
        let ahead = crate::hands::ahead(look);
        let way = feet + DVec3::Z * WALKER.height / 2.0 - self.player_eyes;
        let angle = way
            .normalize_or_zero()
            .dot(ahead)
            .clamp(-1.0, 1.0)
            .acos()
            .to_degrees();
        angle < VIEW && self.world.is_open(self.player_eyes, self.player_eyes + way)
    }

    /// People without anything to do look at a player who is near (3.5).
    fn notice_player(&self, id: Id, person: &mut Person) {
        let object = &self.objects[&id];
        let way = object.place.inverse().transform_point3(self.player_eyes);
        let side = way.y.atan2(way.x).to_degrees().abs();
        let is_idle = person.cues.is_empty()
            && person.poses.is_empty()
            && person.errand.is_none()
            && !self.leaders.contains_key(&id);
        let is_near = way.truncate().length() < NOTICES_WITHIN && side < NOTICES_TO_THE_SIDE;
        let most = TICK.as_secs_f64() / TAKES_NOTICE;
        let wanted = f64::from(u8::from(is_idle && is_near));
        let now = person.notice[1];
        person.notice = [now, now + (wanted - now).clamp(-most, most)];
    }

    fn end_poses(&self, id: Id, person: &mut Person) {
        let now = self.now;
        // Whoever has a movement for idle times goes back to it (`Figures::frame`, the same rule).
        let idles = self.objects[&id].idle_movement.is_some();
        for pose in &mut person.poses {
            let pace = self.pace(id, &pose.name).filter(|_| !pose.repeats);
            let end = pace.map(|pace| pose.since + steps(pace.seconds));
            if idles && pose.ends.is_none() && end.is_some_and(|end| end <= now) {
                pose.ends = Some((now, false));
            }
        }
        person.poses.retain(|pose| {
            let fade = self.pace(id, &pose.name).map_or(0.0, |pace| pace.fades[1]);
            pose.ends
                .is_none_or(|(end, _)| now <= end + steps(fade.max(SET_OUT)))
        });
    }

    /// What somebody shows `moment` of the way from the step before to the last one.
    pub(crate) fn stance(&self, id: Id, moment: f64) -> Option<Stance<'_>> {
        let object = &self.objects[&id];
        self.timing.people.get(&object.entity)?;
        let mut stance = Stance::default();
        let Some(person) = self.persons.get(&id) else {
            return Some(stance);
        };
        if let Some(gait) = &person.gait {
            stance.walk = Some(Walk {
                name: &gait.movement,
                circles: lerp(gait.circles, moment),
                // The same share as that of the way, or the feet would slide.
                share: lerp(gait.share, moment),
                side: gait.side[0] + shortest(gait.side[1] - gait.side[0]) * moment,
            });
        }
        let [before, now] = person.weapon;
        stance.aim = [0, 1].map(|axis| lerp([before[axis], now[axis]], moment));
        let since = |step: u64| (self.now as f64 - 1.0 + moment - step as f64) * TICK.as_secs_f64();
        let time_of = |name: &str, seconds: f64, repeats: bool| {
            let length = self.pace(id, name).map_or(0.0, |pace| pace.seconds);
            if length <= 0.0 {
                0.0
            } else if repeats {
                (seconds / length).rem_euclid(1.0)
            } else {
                (seconds / length).clamp(0.0, 1.0)
            }
        };
        let fades = |name: &str| self.pace(id, name).map_or([0.0; 2], |pace| pace.fades);
        if let Some(name) = self.load_idle(id) {
            let walks = stance.walk.map_or(0.0, |walk| walk.share);
            stance.layers.push(Show {
                name,
                time: time_of(name, since(object.born), true),
                share: 1.0 - walks,
            });
        }
        if let Some((name, step)) = &object.idle_movement {
            let loops = self.pace(id, name).is_some_and(|pace| pace.loops);
            stance.layers.push(Show {
                name,
                time: time_of(name, since(*step), loops),
                share: part(since(*step), fades(name)[0]),
            });
        }
        for pose in &person.poses {
            let name = &pose.name[..];
            let gone = match pose.ends {
                Some((end, false)) => part(since(end), fades(name)[1]),
                // The next one lies over it.
                _ => 0.0,
            };
            stance.layers.push(Show {
                name,
                time: time_of(name, since(pose.since), pose.repeats),
                share: part(since(pose.since), fades(name)[0]) * (1.0 - gone),
            });
        }
        let left = |cue: &Cue| match cue.released {
            Some(step) => 1.0 - part(since(step), LETS_GO),
            None => 1.0,
        };
        for wants_gestures in [false, true] {
            for cue in person.cues.iter().filter(|cue| cue.is_moving()) {
                let share = cue.share(moment) * left(cue);
                let seconds = lerp(cue.times, moment);
                match cue.action() {
                    Action::Sequence(name) if !wants_gestures => {
                        let Some(pace) = self.pace(id, name) else {
                            continue;
                        };
                        let [appears, goes] = pace.fades;
                        let edges = part(seconds, appears) * part(cue.length() - seconds, goes);
                        stance.layers.push(Show {
                            name,
                            time: sequence_time(cue, pace, moment),
                            share: share * edges,
                        });
                    }
                    Action::Gesture { name, tags } if wants_gestures => {
                        stance.layers.push(Show {
                            name,
                            time: stretched(tags, seconds / cue.length()),
                            share,
                        });
                    }
                    _ => {}
                }
            }
        }
        let notice = smooth(lerp(person.notice, moment));
        if notice > 0.0 {
            let eyes = self.player_eyes_before.lerp(self.player_eyes, moment);
            stance.looks.push((eyes, notice));
        }
        for cue in &person.cues {
            if let Action::Look(_) = cue.action() {
                let place = cue.place[0].lerp(cue.place[1], moment);
                // Nor do all of them have one that goes up.
                let appears = part(lerp(cue.times, moment), LETS_GO);
                stance
                    .looks
                    .push((place, cue.share(moment).min(appears) * left(cue)));
            }
            let seconds = lerp(cue.times, moment);
            match cue.action() {
                Action::Grimace(curves) => {
                    let share = cue.share(moment) * left(cue);
                    let controls = curves.iter();
                    let controls = controls.map(|c| (&c.control[..], c.at(seconds) * share));
                    stance.face.extend(controls);
                }
                Action::Blink => stance.face.push(("blink", blink(seconds))),
                _ => {}
            }
        }
        // The recording can go on a little longer than the scene thinks.
        let words = person.words.as_ref();
        stance.words = words.map(|(sound, step, length)| Words {
            sound,
            seconds: since(*step),
            length: *length,
        });
        Some(stance)
    }
}

/// Which part of its length a sequence of a scene has done. It has its own speed: only its start and
/// its end belong to the scene. A circle goes on while the scene waits (2.3).
fn sequence_time(cue: &Cue, pace: &Pace, moment: f64) -> f64 {
    if pace.seconds <= 0.0 {
        return 0.0;
    }
    if pace.loops {
        let ran = (cue.ran as f64 - 1.0 + moment).max(0.0) * TICK.as_secs_f64();
        return (ran / pace.seconds).fract();
    }
    (lerp(cue.times, moment) / pace.seconds).clamp(0.0, 1.0)
}

/// Which part of a gesture belongs to this part of its event: the tags hold both together (3.4).
fn stretched(tags: &[[f64; 2]], time: f64) -> f64 {
    let mut before = [0.0, 0.0];
    for tag in tags.iter().copied().chain([[1.0, 1.0]]) {
        if time < tag[0] {
            let share = (time - before[0]) / (tag[0] - before[0]);
            return (before[1] + (tag[1] - before[1]) * share).clamp(0.0, 1.0);
        }
        before = tag;
    }
    1.0
}
