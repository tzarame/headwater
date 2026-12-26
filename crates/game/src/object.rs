//! One thing of the map: what all have in common, and what it is made from.

use glam::DAffine3;
use headwater_formats::bsp::Entity;
use headwater_movement::between;
use headwater_world::air::Fog;
use headwater_world::figures::Told;
use headwater_world::keep;

use crate::asks::{Autosave, Defeat};
use crate::balls::Ball;
use crate::bodies::Handle;
use crate::bolts::Bolt;
use crate::busy::Goal;
use crate::conditions::Conditions;
use crate::crowd::{Order, Post, Queue};
use crate::damage::Breakable;
use crate::doors::{Door, Wheel};
use crate::enemies::{Enemy, Manager, Mission, Relation, Sand, Spawner};
use crate::exits::Way;
use crate::fire::{Fire, Mine};
use crate::grenades::Grenade;
use crate::intro::Intro;
use crate::items::{Charger, Chest, Resupply};
use crate::joints::Joint;
use crate::limp::Magnet;
use crate::logic::{Blend, Case, Compare, Counter, Filter, Lamp, Relay, Template, Timer};
use crate::rockets::Rocket;
use crate::scenes::Scene;
use crate::screens::Camera;
use crate::scripts::Script;
use crate::shakes::Shake;
use crate::shooter::Shooter;
use crate::signals::Connection;
use crate::talking::Reminder;
use crate::things::Thing;
use crate::trains::{Rotor, Stop, Train};
use crate::traps::Trap;
use crate::triggers::Trigger;

/// Things keep their number for as long as they are there, and no other thing gets it later.
pub type Id = u32;

/// The player is the first thing of every map.
pub const PLAYER: Id = 0;
/// For blows that nobody has dealt.
pub const NOBODY: Id = Id::MAX;

pub struct Object {
    /// Number of its text in the map. Copies made from templates share it.
    pub entity: usize,
    /// In lower case, as the name.
    pub class: String,
    pub name: String,
    pub connections: Vec<Connection>,
    /// Delayed signals that it has sent and that did not arrive yet.
    pub pending: u32,
    pub place: DAffine3,
    /// One step earlier.
    pub before: DAffine3,
    /// Where the map put it.
    pub start: DAffine3,
    /// From the place that the text of the map names back to where its model is made.
    pub from_map: DAffine3,
    /// The thing it hangs on, and its place there.
    pub parent: Option<(Id, DAffine3)>,
    /// The point of its model where the thing is seen.
    pub point: Option<String>,
    pub children: Vec<Id>,
    /// Its number in the collision world, if it has a body or a volume.
    pub mover: Option<usize>,
    /// What loose things meet of it.
    pub body: Option<Handle>,
    pub is_visible: bool,
    /// The step in which it came into the map.
    pub born: u64,
    /// What it shows instead of what the map says, and since which step.
    pub skin: Option<i32>,
    pub movement: Option<(String, u64)>,
    pub idle_movement: Option<(String, u64)>,
    /// It stands still at this second of its movement.
    pub held_at: Option<f64>,
    pub told: Told,
    /// Somebody has not drawn yet what is in the hand otherwise.
    pub is_holstered: bool,
    /// Whether its body can stop the player at all: some brushes are only for others.
    pub has_solid_body: bool,
    /// Whether it should stop the player. It does so as soon as the player is not inside.
    pub is_solid: bool,
    pub kind: Kind,
}
// Where it was at the start is written next to it, if that is another place.
keep!(struct Object {
    entity, class, name, connections, pending, place, parent, point, children, is_visible, born, skin,
    movement, idle_movement, held_at, told, is_holstered, has_solid_body, is_solid, kind,
} new {
    before: place, start: place, from_map: DAffine3::IDENTITY, mover: None, body: None,
});

/// Where the player gets off a ladder: only its place counts.
pub const LADDER_EXIT: &str = "info_ladder_dismount";

impl Object {
    /// Whether it is a ladder, an end of one, or a way off.
    pub fn is_of_ladder(&self) -> bool {
        matches!(self.kind, Kind::Ladder { .. } | Kind::LadderEnd(_)) || self.class == LADDER_EXIT
    }

    pub fn new(entity: usize, place: DAffine3, kind: Kind) -> Self {
        Self {
            entity,
            class: String::new(),
            name: String::new(),
            connections: Vec::new(),
            pending: 0,
            place,
            before: place,
            start: place,
            from_map: place.inverse(),
            parent: None,
            point: None,
            children: Vec::new(),
            mover: None,
            body: None,
            is_visible: true,
            born: 0,
            skin: None,
            movement: None,
            idle_movement: None,
            held_at: None,
            told: Told::default(),
            is_holstered: false,
            has_solid_body: false,
            is_solid: false,
            kind,
        }
    }

    /// Where it is, `share` of the way from the step before to the last one.
    pub fn place_at(&self, share: f64) -> DAffine3 {
        if self.before == self.place {
            self.place
        } else {
            between(self.before, self.place, share)
        }
    }
}

/// What only things of one kind have.
#[derive(Default)]
pub enum Kind {
    #[default]
    Other,
    Player,
    /// Sends `OnMapSpawn` and others. Removes itself after that with bit 1.
    Auto,
    Relay(Relay),
    Counter(Counter),
    Blend(Blend),
    Timer(Timer),
    Reminder(Reminder),
    Case(Case),
    Compare(Compare),
    Branch(bool),
    /// A place that signals switch on and off: where a gunship falls, or an `info_node_hint`. Nobody takes one that
    /// is off (`docs/behaviour/enemies.md`, 13.2).
    Hint(bool),
    /// The name of the state that it switches.
    Global(String),
    Filter(Filter),
    Lamp(Lamp),
    Template(Template),
    /// Creates copies of the template with this name where it stands.
    Maker(String),
    /// Puts the thing with this name back to where itself was at the start.
    Teleporter(String),
    /// `Solidity`: 0 like it looks, 1 never, 2 always.
    Brush(u32),
    /// A prop that signals switch on and off.
    Prop,
    /// The name of the camera whose picture it shows.
    Monitor(String),
    Camera(Camera),
    /// A camera that takes the view of the player.
    Viewpoint,
    /// Changes how much the player sees at once.
    Glass,
    Intro(Box<Intro>),
    /// Paints over the picture.
    Fader,
    /// A lamp, and whether it is on.
    Shine(bool),
    /// Shows who made the game.
    Credits,
    /// Stars fly past the eyes: whether they do, and how dense.
    Stars(bool, f32),
    /// Throws pieces.
    Shooter(Shooter),
    Breakable(Breakable),
    /// Somebody else has it in the hand.
    InHand,
    Fire(Box<Fire>),
    Trap(Box<Trap>),
    Mine(Mine),
    /// `env_physexplosion`: pushes the loose things with this name, or all, away from itself, so hard and so far.
    Blast {
        target: String,
        magnitude: f64,
        radius: f64,
    },
    Conditions(Box<Conditions>),
    /// Loose: it falls and can be pushed. Props, and what the player can take.
    Thing(Thing),
    Joint(Box<Joint>),
    Magnet(Magnet),
    /// Stops only loose things, and of them only those that pass this filter, if it names one.
    Barrier(String),
    Charger(Charger),
    Chest(Chest),
    Resupply(Resupply),
    Grenade(Grenade),
    Ball(Ball),
    Bolt(Bolt),
    Rocket(Rocket),
    Mission(Mission),
    /// Fills up the squad of the player.
    Manager(Manager),
    /// `game_ragdoll_manager`: how many of the bodies may lie that the map does not want for long, or less than 0.
    Bodies(f64),
    Trigger(Trigger),
    Exit(Way),
    Door(Door),
    Wheel(Wheel),
    Rotor(Rotor),
    /// A gun on a stand, see [`crate::tanks::Tank`].
    Tank,
    Train(Train),
    Stop(Stop),
    Scene(Scene),
    Script(Script),
    Queue(Queue),
    Post(Post),
    Order(Order),
    Busy(Goal),
    /// Both ends in its own space.
    Ladder {
        ends: [glam::DVec3; 2],
        is_on: bool,
    },
    /// One end. The other is the thing with the name in `target`.
    LadderEnd(String),
    /// Only sounds, with the signals that it understands.
    Speaker(&'static [&'static str]),
    /// A light in the air, a rope, the end of one or a sticker. Only whether it is seen matters.
    Air,
    Fog(Fog),
    Enemy(Box<Enemy>),
    /// Creates enemies.
    Spawner(Spawner),
    /// Tells of the sand where antlions live, or keeps them away.
    Sand(Sand),
    /// The map asks for saves by it.
    Autosave(Autosave),
    /// The map says by it that the game is lost.
    Defeat(Defeat),
    /// The name of a text that a signal shows.
    Text(String),
    Shaker(Shake),
    /// `env_dustpuff`
    Puff,
    /// Whether it counts from the start.
    Relation(Relation, bool),
}
keep!(enum Kind {
    Other,
    Player,
    Auto,
    Relay(relay),
    Counter(counter),
    Blend(blend),
    Timer(timer),
    Reminder(reminder),
    Case(case),
    Compare(compare),
    Branch(is_on),
    Hint(is_on),
    Global(state),
    Filter(filter),
    Lamp(lamp),
    Template(template),
    Maker(template),
    Teleporter(target),
    Brush(solidity),
    Prop,
    Monitor(target),
    Camera(camera),
    Viewpoint,
    Glass,
    Intro(intro),
    Fader,
    Shine(is_on),
    Credits,
    Stars(is_on, density),
    Shooter(shooter),
    Breakable(thing),
    InHand,
    Fire(fire),
    Trap(trap),
    Mine(mine),
    Blast { target, magnitude, radius },
    Barrier(filter),
    Charger(charger),
    Chest(chest),
    Resupply(own),
    Trigger(trigger),
    Exit(way),
    Door(door),
    Wheel(wheel),
    Rotor(rotor),
    Tank,
    Train(train),
    Stop(stop),
    Ladder { ends, is_on },
    LadderEnd(other),
    Speaker(inputs),
    Air,
    Fog(fog),
    Thing(thing),
    Joint(joint),
    Magnet(magnet),
    Grenade(grenade),
    Ball(ball),
    Bolt(bolt),
    Rocket(rocket),
    Conditions(conditions),
    Scene(scene),
    Script(script),
    Queue(queue),
    Post(post),
    Order(order),
    Busy(goal),
    Mission(mission),
    Manager(manager),
    Bodies(most),
    Enemy(enemy),
    Spawner(spawner),
    Sand(sand),
    Autosave(autosave),
    Defeat(defeat),
    Text(name),
    Shaker(shake),
    Puff,
    Relation(relation, is_on),
});

/// Reads the keys of an entity.
pub trait Keys {
    fn text(&self, key: &str) -> String;
    fn number(&self, key: &str) -> Option<f64>;
    fn whole(&self, key: &str) -> i64;

    fn flags(&self) -> u32 {
        self.whole("spawnflags") as u32
    }

    fn is_on(&self, key: &str) -> bool {
        self.whole(key) != 0
    }

    /// A name of a thing.
    fn name(&self, key: &str) -> String {
        self.text(key).to_ascii_lowercase()
    }
}

impl Keys for Entity {
    fn text(&self, key: &str) -> String {
        String::from_utf8_lossy(self.get(key).unwrap_or_default()).into_owned()
    }

    fn number(&self, key: &str) -> Option<f64> {
        self.numbers::<1>(key).map(|[number]| f64::from(number))
    }

    /// 0 for anything else.
    fn whole(&self, key: &str) -> i64 {
        self.text(key).trim().parse().unwrap_or_default()
    }
}

/// A number in the parameter of a signal.
pub fn number(parameter: &str) -> Option<f64> {
    let number: f64 = parameter.trim().parse().ok()?;
    number.is_finite().then_some(number)
}
