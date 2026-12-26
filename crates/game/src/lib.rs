//! What the things of a map do: they send signals to each other, notice the player, open, ride.
//! Rules: `docs/behaviour/map-logic.md` and `map-physics.md`; what they leave open is in `decisions`.
//!
//! Goes on in the steps of the player and depends on nothing else: not on a window, not on pictures,
//! not on the clock. The same steps always give the same events in the same order.

mod air;
mod asks;
mod back;
mod balls;
mod beams;
mod beating;
mod boat;
mod bodies;
mod bolts;
mod buggy;
mod busy;
mod cannon;
mod charging;
mod conditions;
mod crane;
mod credits;
mod crowd;
mod damage;
mod dangers;
mod decisions;
mod difficulty;
mod dog;
mod doors;
mod doorways;
mod dust;
mod enemies;
mod entrance;
mod exits;
mod extracting;
mod fire;
mod furniture;
mod gaze;
mod gravity_gun;
mod grenades;
mod hands;
mod hanging;
mod hits;
mod hoist;
mod intro;
mod items;
mod joints;
mod jolts;
mod kit;
mod limp;
mod logic;
mod mortar;
mod nests;
mod object;
mod panes;
mod passing;
mod people;
mod rockets;
mod save;
mod scenes;
mod screens;
mod scripts;
mod shakes;
mod shines;
mod shooter;
mod signals;
mod sounds;
mod sprint;
mod stand_ins;
mod suit;
mod talking;
mod tanks;
mod things;
mod tossing;
mod trains;
mod traps;
mod triggers;
mod veil;
mod water;
mod ways;
mod weapons;
mod wrecks;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::rc::Rc;

pub use boat::{ENGINE_STARTS_IN, Engine};
use bodies::JointHandle;
pub use bodies::{Clatter, Touch};
pub use buggy::Motor;
pub use crane::Winch;
pub use damage::{Blow, harm};
pub use decisions::SOFTEST_HIT;
pub use difficulty::Difficulty;
pub use dust::Dust;
use glam::{DAffine3, DVec3, Vec3};
pub use grenades::EXPLODES;
use headwater_formats::bsp::{Entity, Map};
use headwater_movement::{Body, Collision, Controls, Pieces, Player, TICK, Who};
use headwater_world::arms::Arsenal;
use headwater_world::charging::{ALLOW, CHARGE, CHARGER, EXTRACT};
use headwater_world::decisions::FULL_HEALTH;
use headwater_world::effects;
use headwater_world::enemies::{APC, CAMERA, CANISTER, HOPPER, LAUNCHER, ROLLER};
pub use headwater_world::figures::Placed;
use headwater_world::matter::{self, Matter};
use headwater_world::objects::{self, FALL, RISE};
use headwater_world::placement;
use headwater_world::solid::Solids;
use headwater_world::timing::{self, Timing};
use headwater_world::vehicles::{self, Vehicles};
pub use kit::Kit;
pub use object::Id;
pub use sounds::{Event, Whereabouts};
pub use suit::{Lamp, Zoom};
pub use water::Splash;
pub use weapons::{Choice, Strike, Wants};

pub use asks::{Ask, Hindrance};
use bodies::Bodies;
pub use credits::Roll;
use decisions::{MOST_DELIVERIES, MOST_OBJECTS};
use dog::{DOG, Dog};
pub use doors::Ajar;
pub use enemies::{CanisterStatus, SquadStatus};
pub use entrance::Entrance;
pub use exits::{Exit, Luggage, add_company};
use hands::Held;
use headwater_world::decisions::{BLAST_TIME, SPARK_TIME, WAKE_TIME};
pub use object::PLAYER;
use object::{Keys, Kind, LADDER_EXIT, Object};
use signals::{Connection, Queue, Signal, steps};

/// Classes that are only decoration or data: they take signals and do nothing (1.1).
const QUIET: [&str; 11] = [
    "ai_speechfilter",
    "env_cubemap",
    // How bright the picture is as a whole: the light here is that for screens without HDR.
    "env_tonemap_controller",
    "info_",
    "infodecal",
    "keyframe_rope",
    "move_rope",
    "func_areaportal",
    "logic_achievement",
    "logic_navigation",
    "point_enable_motion_fixup",
];

/// The map writes to the console of the player with it.
const CONSOLE: &str = "point_clientcommand";
/// Bodies that the map itself puts there.
const LIES: &str = "prop_ragdoll";

/// Classes that do what the map asks of them, as far as the description knows it. Others can still
/// take some signals.
const KNOWN: &[&str] = &[
    "ai_goal_actbusy",
    "ai_goal_actbusy_queue",
    "ai_goal_police",
    "ai_relationship",
    "ai_script_conditions",
    "aiscripted_schedule",
    "ambient_generic",
    "env_credits",
    "env_entity_maker",
    "env_explosion",
    "env_fade",
    "env_fire",
    "env_firesensor",
    "env_firesource",
    "env_microphone",
    "env_physexplosion",
    "env_dustpuff",
    "env_shake",
    "env_shooter",
    headwater_world::pieces::ROTOR_SHOOTER,
    "env_global",
    "env_hudhint",
    "env_message",
    "env_soundscape",
    "env_speaker",
    "env_starfield",
    "env_zoom",
    "filter_activator_class",
    "filter_activator_name",
    damage::OF_KIND,
    "filter_multi",
    "func_breakable",
    "func_breakable_surf",
    "func_brush",
    "func_button",
    "func_clip_vphysics",
    "func_door",
    "func_door_rotating",
    "func_ladderendpoint",
    "func_monitor",
    "func_movelinear",
    "func_physbox",
    "func_rot_button",
    "func_rotating",
    tanks::CLASSES[0],
    tanks::CLASSES[1],
    mortar::CLASS,
    enemies::FINDER,
    "func_tracktrain",
    trains::ROUND,
    enemies::FALLS_TO,
    "func_useableladder",
    vehicles::WALL,
    "func_water_analog",
    "func_wall",
    "info_teleport_destination",
    "light",
    "light_dynamic",
    "light_spot",
    "logic_auto",
    "logic_autosave",
    "logic_branch",
    "logic_case",
    "logic_choreographed_scene",
    "logic_compare",
    "logic_relay",
    "logic_timer",
    "math_colorblend",
    "math_counter",
    "math_remap",
    "momentary_rot_button",
    "npc_heli_avoidbox",
    "npc_heli_avoidsphere",
    "npc_heli_nobomb",
    "npc_helicoptersensor",
    "path_corner",
    "path_track",
    "phys_ballsocket",
    "phys_constraint",
    matter::CONVERTER,
    "phys_hinge",
    traps::UPRIGHT,
    "phys_motor",
    "phys_lengthconstraint",
    "phys_ragdollconstraint",
    "phys_ragdollmagnet",
    "phys_slideconstraint",
    "phys_spring",
    "phys_thruster",
    nests::NEST,
    "player_loadsaved",
    "point_angularvelocitysensor",
    "point_camera",
    CONSOLE,
    "point_teleport",
    "point_template",
    "point_viewcontrol",
    "prop_door_rotating",
    "prop_dynamic",
    "prop_dynamic_override",
    "prop_physics",
    "prop_physics_override",
    "prop_ragdoll",
    vehicles::AIRBOAT,
    vehicles::JEEP,
    vehicles::CRANE,
    vehicles::MAGNET,
    crane::DRIVER,
    "script_intro",
    "scripted_sequence",
    "trigger_autosave",
    "trigger_changelevel",
    "trigger_hurt",
    "trigger_look",
    "trigger_multiple",
    "trigger_once",
    "trigger_wind",
    "trigger_playermovement",
    "trigger_push",
    "trigger_teleport",
];

/// Whether things of a class do something here.
pub fn is_known(class: &[u8]) -> bool {
    let is_known = |known: &&str| class.eq_ignore_ascii_case(known.as_bytes());
    let item = String::from_utf8_lossy(class).to_ascii_lowercase();
    let is_enemy = enemies::is_known(&item);
    KNOWN.iter().any(is_known) || air::is_known(class) || items::is_known(&item) || is_enemy
}

/// The body of an entity in its own space.
#[derive(Clone)]
struct Shape {
    pieces: Pieces,
    /// Whether it can stop the player.
    is_solid: bool,
    /// Whether it is put on the floor below when it comes into the map.
    stands: bool,
}

pub struct Game {
    /// What stops the player now.
    pub world: Collision,
    /// What went wrong, for the user and the log.
    pub warnings: Vec<String>,
    /// What only helps to find errors, for the log.
    pub notes: Vec<String>,
    /// Whether every signal gets a note.
    pub is_traced: bool,
    /// To be filled before the first step. What it does not know takes no time.
    pub timing: Timing,
    /// The same. A game without weapons has nothing in it.
    pub arms: Rc<Arsenal>,
    /// What the hands shall do in the next step.
    pub wants: Wants,
    /// What the player has.
    pub kit: Kit,
    /// Where the player leaves the map. Until someone takes this out, no signals are delivered.
    pub exit: Option<Exit>,

    map: Rc<Map>,
    /// See [`save::seal`].
    seal: u32,
    /// The texts of the map with what is added to them.
    entities: Rc<Vec<Entity>>,
    /// Of all entities that have a model: brushes of the map or a file.
    shapes: HashMap<usize, Shape>,
    /// See [`Solids`].
    clips: BTreeMap<usize, usize>,
    holds: BTreeMap<usize, [bool; 2]>,
    matter: BTreeMap<usize, Matter>,
    /// What sticks to the magnet of a crane, by number of the entity.
    magnetic: HashSet<usize>,
    vehicles: Vehicles,

    objects: BTreeMap<Id, Object>,
    /// Whose each number in [`Self::world`] is, see [`Object::mover`].
    owners: BTreeMap<usize, Id>,
    next: Id,
    names: BTreeSet<(String, Id)>,
    /// Those that do something by themselves.
    acting: BTreeSet<Id>,
    /// Everybody whom a trigger for people can notice.
    people: BTreeSet<Id>,
    /// `npc_bullseye`: points at which somebody may shoot.
    targets: BTreeSet<Id>,
    /// Those that changed their place in the last step.
    moved: Vec<Id>,
    /// Whose movement ends in which step, for `OnAnimationDone`.
    ending: BTreeMap<Id, u64>,
    /// People who are led by a script, and by which.
    leaders: BTreeMap<Id, Id>,
    /// Everybody who does something, or has done so.
    persons: BTreeMap<Id, people::Person>,
    /// How many ways people were sent.
    errands: u64,
    /// Who has started the scene that plays now, for the names in it.
    activator: Id,
    /// Where the player looks from and stands, as people see it. The eyes one step earlier too.
    player_eyes: DVec3,
    player_eyes_before: DVec3,
    player_feet: DVec3,
    /// Reasons that were written down already.
    noted: BTreeSet<String>,
    /// Those whom a script brought to their place in this step without a walk, and from where.
    brought: BTreeMap<Id, DVec3>,
    /// Those that become solid when the player is not inside of them any more.
    appearing: BTreeSet<Id>,
    /// People whom the player walks against, and for how many steps.
    pushed: BTreeMap<Id, u64>,
    has_new_ladders: bool,

    /// Everything that loose things meet, and these themselves.
    bodies: Bodies,
    things: BTreeSet<Id>,
    /// Walls only for these.
    barriers: BTreeSet<Id>,
    /// Those that hold something.
    joints: BTreeSet<Id>,
    /// By the number of a crane the rope of its magnet, and by that of the magnet what holds the load.
    hooks: BTreeMap<Id, JointHandle>,
    /// Those who have fallen.
    limps: BTreeMap<Id, limp::Limp>,
    /// The lamps of scanners, `None` for those that have none.
    searchlights: BTreeMap<Id, Option<Id>>,
    /// Ropes of policemen that nobody holds any more.
    ropes: Vec<enemies::Loose>,
    /// Things that somebody has thrown, let go or swatted.
    thrown: BTreeMap<Id, hits::Throw>,
    dogs: BTreeMap<Id, Dog>,
    boats: BTreeMap<Id, boat::Boat>,
    /// Guns on a stand, and the one behind which the player stands.
    tanks: BTreeMap<Id, tanks::Tank>,
    mans: Option<Id>,
    /// Where the laser of the launcher in the hands of the player meets something.
    laser: Option<DVec3>,
    /// What helicopters have dropped, and what triggers notice of them.
    bombs: BTreeMap<Id, enemies::Bomb>,
    rollers: BTreeMap<Id, enemies::Roller>,
    hoppers: BTreeMap<Id, enemies::Hopper>,
    apcs: BTreeMap<Id, enemies::Apc>,
    /// Between which points of the map, by their order, a strider gets through. Only what stands for good counts, so an
    /// answer holds as long as the map is open.
    passages: RefCell<BTreeMap<[usize; 2], bool>>,
    turrets: BTreeMap<Id, enemies::Turret>,
    finders: BTreeMap<Id, enemies::Finder>,
    mortars: BTreeMap<Id, mortar::Mortar>,
    canisters: BTreeMap<Id, enemies::Canister>,
    launchers: BTreeMap<Id, enemies::Launcher>,
    nests: BTreeMap<Id, nests::Nest>,
    cameras: BTreeMap<Id, enemies::Camera>,
    /// Those that feel who goes through them, and who is there.
    beams: BTreeMap<Id, BTreeSet<Id>>,
    squad: enemies::Squad,
    sensors: BTreeSet<Id>,
    /// The boat in which the player is.
    ride: Option<boat::Ride>,
    /// Things that the gravity gun has thrown and that do not meet the player until this step.
    passing: BTreeMap<Id, u64>,
    /// Pieces of what is broken, and the step in which each is gone.
    debris: BTreeMap<Id, u64>,
    /// Pieces that burn, and since which step.
    fiery: BTreeMap<Id, u64>,
    /// The blow that harms something right now.
    struck: Option<Blow>,
    /// How far the explosion reaches that harms things now.
    blast_reach: Option<f64>,
    /// A thing and somebody whom it has hit, and until when it does not hit them again.
    hits: BTreeMap<[Id; 2], u64>,
    /// What the car of the player pushes, and the enemies whom it pressed half a second ago.
    pressed: BTreeSet<[Id; 2]>,
    /// Where the player was one step earlier, and the speed since then, whatever carries the player.
    player_moves: [DVec3; 2],
    magnets: BTreeSet<Id>,
    /// Things that were moving in the last step.
    awake: BTreeSet<Id>,
    /// Since which step each of them is near which place.
    lingers: BTreeMap<Id, (u64, DAffine3)>,
    /// Lowest and highest corner of the map: things that get out of it are lost.
    limits: [DVec3; 2],
    /// Convex pieces of all bodies made so far.
    pieces: usize,
    is_crowded: bool,
    is_busy: bool,
    /// The thing below the feet, and where these are.
    stands: Option<(Id, DVec3)>,
    /// The speed with which the player presses against things in this step.
    leaning: DVec3,
    held: Option<Held>,
    wants_throw: bool,

    /// Steps since the start.
    now: u64,
    queue: Queue,
    /// Of the signal that is being delivered.
    chain: Option<Rc<Cell<usize>>>,
    is_overloaded: bool,
    unknown: BTreeSet<(String, String)>,
    globals: BTreeMap<String, bool>,
    /// What people have said, by the names of the groups, and the numbers of the rules that are over.
    told: BTreeMap<String, talking::Told>,
    rules_over: BTreeSet<(usize, usize)>,
    /// `globalname` of things that were removed.
    gone: BTreeSet<String>,
    pub random: u64,
    /// As the user has chosen, see [`Difficulty`].
    pub difficulty: Difficulty,
    /// How many times templates gave new names.
    copies: u32,
    jump: Option<Jump>,
    /// Of the last step, for the sounds and the screen.
    events: Vec<(Id, Event)>,
    /// Things that hit something or slide over it, for the sounds.
    pub clatter: Vec<Clatter>,
    hands: weapons::Hands,
    claws: gravity_gun::Claws,
    /// Things that the player can take.
    items: BTreeSet<Id>,
    /// Those that a supply has given (`docs/behaviour/weapons.md`, 3.4). Some may be gone.
    supplied: BTreeSet<Id>,
    /// See [`Solids::sieves`].
    sieves: HashSet<(Option<usize>, usize)>,
    /// See [`Solids::fences`].
    fences: HashSet<(Option<usize>, usize)>,
    /// See [`Solids::panes`].
    panes: HashSet<(Option<usize>, usize)>,
    /// See [`Solids::sand`].
    sand: HashSet<usize>,
    breath: dangers::Breath,
    sprint: sprint::Sprint,
    /// Who and what burns, with whoever has done it, and the `env_fire` of the map.
    burning: BTreeMap<Id, (Id, fire::Flames)>,
    fires: BTreeSet<Id>,
    bursts: Vec<fire::Burst>,
    /// Water that moves.
    pools: BTreeSet<Id>,
    /// Where triggers push whoever swims in them.
    current: DVec3,
    /// The part of it that took the player along on land in the last step.
    pushed_along: DVec3,
    /// Claws have pushed the view.
    jolts: Vec<jolts::Jolt>,
    quakes: Vec<shakes::Quake>,
    /// How far the eyes were from their place one step earlier, and are now.
    shaken: [DVec3; 2],
    /// One step earlier and now: how far the glasses of the suit are before the eyes, from 0 to 1.
    zoom: [f64; 2],
    /// The same for what the map wants.
    focus: gaze::Focus,
    /// `None`: the player sees with the own eyes.
    gaze: Option<gaze::Gaze>,
    /// A new game has begun, and the player has not seen anything with the own eyes yet.
    opens: bool,
    veil: Option<veil::Veil>,
    /// What tells it, what is shown, and since when.
    credits: Option<(Id, credits::Roll, u64)>,
    /// The map wants the main menu.
    pub is_over: bool,
    /// A trigger keeps the player crouched.
    keeps_low: bool,
    /// The eyes are below water.
    is_below: bool,
    /// The map wants a save, until somebody takes this out.
    pub asks: Option<Ask>,
    /// See [`Self::deny`].
    is_denied: bool,
    /// The map says that the game is lost.
    defeat: Option<asks::Defeat>,
    /// The step in which the player has died.
    died: Option<u64>,
    /// What enemies feel for each other and for the player, where the map says it.
    relations: Vec<enemies::Relation>,
    /// The last noises of the player, by [`enemies::Noise`]: step, place and how far they are heard.
    noises: [Option<(u64, DVec3, f64)>; 6],
    /// The oldest one comes first.
    corpses: VecDeque<(Id, bool)>,
    /// The player hangs on a barnacle, or falls from there.
    falls_softly: bool,
    /// Until this step no fall harms the player (`IgnoreFallDamage`).
    falls_free: u64,
    /// The last step in which an enemy has looked for a way: only one of them does so at once.
    searched: u64,
    /// Whose blows count is up to the filter with this name (`docs/behaviour/weapons.md`, 6.9).
    damage_filters: BTreeMap<Id, String>,
    /// Walls that are none for those of a class, with that class.
    exclusions: Vec<(Id, String)>,
    /// What soldiers and policemen have said.
    radios: enemies::Radios,
    /// Points of the map for those who fight.
    hints: Rc<Vec<enemies::Hint>>,
    /// Where something has exploded lately, and in which step.
    blasts: Vec<(DVec3, u64)>,
    /// The same for sparks, with the direction away from the wall.
    sparks: Vec<(DVec3, DVec3, u64)>,
    /// Rings on the water behind a boat, and since when they are there.
    wakes: Vec<(DVec3, u64)>,
    /// The same for bullets that can be seen: both ends of their ways.
    traces: Vec<([DVec3; 2], u64)>,
    /// Pitch and yaw in this step.
    look: [f32; 2],
    /// Whether the use key was held in the last step.
    was_using: bool,
}

/// The player did not walk to where the player is now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Jump {
    /// Pitch and yaw, if the player looks somewhere else too.
    pub look: Option<[f32; 2]>,
}

impl Game {
    /// Puts everything where it is at the start. `is_new` tells the map that a game begins here.
    pub fn new(map: Rc<Map>, solids: Solids, is_new: bool) -> Self {
        Self::build(map, solids, is_new.then_some("OnNewGame"), None)
    }

    /// `news` is what the map hears besides `OnMapSpawn`, `globals` the states from the map before.
    fn build(
        map: Rc<Map>,
        solids: Solids,
        news: Option<&str>,
        globals: Option<&BTreeMap<String, bool>>,
    ) -> Self {
        let mut game = Self::empty(map, solids);
        game.opens = news == Some("OnNewGame");
        game.globals = globals.cloned().unwrap_or_default();
        let entities = game.entities.clone();
        let player = Object {
            class: "player".to_owned(),
            ..Object::new(0, DAffine3::IDENTITY, Kind::Player)
        };
        game.objects.insert(PLAYER, player);

        // What templates and makers create is not there before that.
        let mut absent = BTreeSet::new();
        let entities = &entities[..];
        let patterns = entities.iter().enumerate();
        let patterns = patterns.filter(|(_, entity)| headwater_world::items::is_pattern(entity));
        absent.extend(patterns.map(|(number, _)| number));
        absent.extend(logic::templates(entities));
        let samples = entities.iter().enumerate();
        let samples = samples.filter(|(_, entity)| headwater_world::enemies::is_sample(entity));
        absent.extend(samples.map(|(number, _)| number));
        // The first one is the world.
        let numbers = (1..entities.len()).filter(|number| !absent.contains(number));
        let made: Vec<_> = numbers
            .map(|number| {
                game.create(
                    number,
                    &entities[number],
                    placement::exact(&entities[number]),
                )
            })
            .collect();
        game.settle(&made);
        if globals.is_none() {
            game.close_ways_back(&made);
        }
        // Nobody is there yet who could be inside.
        for id in std::mem::take(&mut game.appearing) {
            game.make_solid(id);
        }
        game.put_down(&made);
        for id in &made {
            // What comes along rests already, or goes on in its flight afterwards.
            let object = &game.objects[id];
            if entities[object.entity].get(exits::ARRIVES).is_some()
                && let Some(body) = object.body
            {
                game.bodies.sleep(body);
            }
        }
        game.let_settle();
        game.report(entities);
        game.start_map(&made, news);
        game
    }

    /// The map without anything that can move, and without the player.
    fn empty(map: Rc<Map>, solids: Solids) -> Self {
        let shapes = solids.entities.into_iter();
        let shapes = shapes.map(|shape| {
            let own = Shape {
                pieces: shape.pieces.into(),
                is_solid: shape.is_solid,
                stands: shape.stands,
            };
            (shape.entity, own)
        });
        let clips = solids.clips.get(&0).copied().unwrap_or_default();
        let count = solids.pieces.len().saturating_sub(clips);
        let entities = Rc::new(map.entities.clone());
        let mut game = Self {
            bodies: Bodies::new(&solids.pieces[..count]),
            barriers: BTreeSet::new(),
            joints: BTreeSet::new(),
            hooks: BTreeMap::new(),
            limps: BTreeMap::new(),
            searchlights: BTreeMap::new(),
            ropes: Vec::new(),
            thrown: BTreeMap::new(),
            dogs: BTreeMap::new(),
            boats: BTreeMap::new(),
            tanks: BTreeMap::new(),
            mans: None,
            laser: None,
            bombs: BTreeMap::new(),
            rollers: BTreeMap::new(),
            hoppers: BTreeMap::new(),
            apcs: BTreeMap::new(),
            turrets: BTreeMap::new(),
            finders: BTreeMap::new(),
            mortars: BTreeMap::new(),
            canisters: BTreeMap::new(),
            launchers: BTreeMap::new(),
            nests: BTreeMap::new(),
            cameras: BTreeMap::new(),
            beams: BTreeMap::new(),
            squad: enemies::Squad::default(),
            sensors: BTreeSet::new(),
            ride: None,
            passing: BTreeMap::new(),
            debris: BTreeMap::new(),
            fiery: BTreeMap::new(),
            struck: None,
            blast_reach: None,
            hits: BTreeMap::new(),
            pressed: BTreeSet::new(),
            player_moves: [DVec3::ZERO; 2],
            magnets: BTreeSet::new(),
            awake: BTreeSet::new(),
            lingers: BTreeMap::new(),
            limits: limits(&map),
            pieces: 0,
            is_crowded: false,
            is_busy: false,
            stands: None,
            leaning: DVec3::ZERO,
            held: None,
            wants_throw: false,
            clips: solids.clips,
            holds: solids.holds,
            matter: solids.matter,
            magnetic: solids.magnetic,
            vehicles: solids.vehicles,
            world: Collision::new(solids.pieces),
            warnings: Vec::new(),
            notes: Vec::new(),
            is_traced: false,
            timing: Timing::default(),
            exit: None,
            seal: save::seal(&map, map.entities.len()),
            map,
            entities: entities.clone(),
            shapes: shapes.collect(),
            objects: BTreeMap::new(),
            owners: BTreeMap::new(),
            next: PLAYER + 1,
            names: BTreeSet::new(),
            acting: BTreeSet::new(),
            people: BTreeSet::new(),
            targets: BTreeSet::new(),
            moved: Vec::new(),
            ending: BTreeMap::new(),
            leaders: BTreeMap::new(),
            persons: BTreeMap::new(),
            errands: 0,
            passages: RefCell::default(),
            activator: PLAYER,
            player_eyes: DVec3::ZERO,
            player_eyes_before: DVec3::ZERO,
            player_feet: DVec3::ZERO,
            noted: BTreeSet::new(),
            brought: BTreeMap::new(),
            appearing: BTreeSet::new(),
            pushed: BTreeMap::new(),
            has_new_ladders: true,
            now: 0,
            queue: Queue::default(),
            chain: None,
            is_overloaded: false,
            unknown: BTreeSet::new(),
            globals: BTreeMap::new(),
            told: BTreeMap::new(),
            rules_over: BTreeSet::new(),
            gone: BTreeSet::new(),
            random: 0x9e37_79b9_7f4a_7c15,
            difficulty: Difficulty::default(),
            copies: 0,
            jump: None,
            events: Vec::new(),
            clatter: Vec::new(),
            hands: weapons::Hands::default(),
            claws: gravity_gun::Claws::default(),
            items: BTreeSet::new(),
            supplied: BTreeSet::new(),
            things: BTreeSet::new(),
            sieves: solids.sieves,
            fences: solids.fences,
            panes: solids.panes,
            sand: solids.sand,
            breath: dangers::Breath::default(),
            sprint: sprint::Sprint::default(),
            burning: BTreeMap::new(),
            fires: BTreeSet::new(),
            bursts: Vec::new(),
            pools: BTreeSet::new(),
            current: DVec3::ZERO,
            pushed_along: DVec3::ZERO,
            jolts: Vec::new(),
            quakes: Vec::new(),
            shaken: [DVec3::ZERO; 2],
            zoom: [0.0; 2],
            focus: gaze::Focus::default(),
            gaze: None,
            opens: false,
            veil: None,
            credits: None,
            is_over: false,
            keeps_low: false,
            is_below: false,
            died: None,
            asks: None,
            is_denied: false,
            defeat: None,
            relations: Vec::new(),
            noises: [None; 6],
            corpses: VecDeque::new(),
            falls_softly: false,
            falls_free: 0,
            searched: 0,
            damage_filters: BTreeMap::new(),
            exclusions: Vec::new(),
            radios: Default::default(),
            blasts: Vec::new(),
            sparks: Vec::new(),
            wakes: Vec::new(),
            traces: Vec::new(),
            hints: enemies::hints(&entities).into(),
            look: [0.0; 2],
            arms: Rc::default(),
            wants: Wants::default(),
            kit: Kit::default(),
            was_using: false,
        };
        game.world.set_player_walls(count);
        game
    }

    /// Notes what this map asks for in vain.
    fn report(&mut self, entities: &[Entity]) {
        let all = || entities.iter().flat_map(|entity| &entity.pairs);
        let connections = all().filter_map(|(key, value)| {
            Connection::read(
                &String::from_utf8_lossy(key),
                &String::from_utf8_lossy(value),
            )
        });
        let names: BTreeSet<_> = entities.iter().map(|e| e.name("targetname")).collect();
        let classes: BTreeSet<_> = entities.iter().map(|e| e.name("classname")).collect();
        let lost = connections.filter(|connection| {
            let target = connection.target.as_str();
            let is_there = match target.strip_suffix('*') {
                Some(start) => names.iter().any(|name| name.starts_with(start)),
                None => names.contains(target) || classes.contains(target),
            };
            !is_there && !target.starts_with('!')
        });
        let lost = lost.count();
        if lost > 0 {
            self.notes
                .push(format!("signals to things that are not in the map: {lost}"));
        }
        let mut idle: BTreeMap<&str, usize> = BTreeMap::new();
        for object in self.objects.values() {
            if !is_known(object.class.as_bytes()) && !is_quiet(&object.class) && object.entity > 0 {
                *idle.entry(&object.class).or_default() += 1;
            }
        }
        if !idle.is_empty() {
            let idle: Vec<_> = idle
                .iter()
                .map(|(class, n)| format!("{class} {n}"))
                .collect();
            self.notes
                .push(format!("things that do nothing yet: {}", idle.join(", ")));
        }
    }

    /// Hands over what the files tell about models and their movements. Bodies that the map puts there lie
    /// down now, before anybody sees them.
    pub fn learn(&mut self, timing: Timing) {
        self.timing = timing;
        let lies = |(id, object): (&Id, &Object)| (object.class == LIES).then_some(*id);
        let there: Vec<_> = self.objects.iter().filter_map(lies).collect();
        for id in there {
            self.lay_down(id);
        }
        self.clear_furniture();
        if !self.limps.is_empty() {
            self.let_settle();
        }
    }

    /// One step. `is_using` tells whether the player holds the use key.
    pub fn tick(
        &mut self,
        player: &mut Player,
        controls: &Controls,
        is_using: bool,
    ) -> Option<Jump> {
        self.now += 1;
        let controls = &self.steady(controls);
        self.brought.clear();
        self.events.clear();
        self.clatter.clear();
        let now = self.now;
        self.blasts
            .retain(|(_, step)| now < step + steps(BLAST_TIME) + 1);
        self.sparks
            .retain(|(.., step)| now < step + steps(SPARK_TIME) + 1);
        self.wakes
            .retain(|(_, step)| now < step + steps(WAKE_TIME) + 1);
        self.clear_traces();
        self.look = controls.look;
        self.tell_denied();
        if self.now == 1 {
            self.help_out();
        }
        self.leave_gaze(controls);
        let is_idle = self.is_helpless() || self.is_frozen();
        if is_idle {
            self.wants = Wants::default();
        }
        // Whoever is dead only looks around.
        let limp = Controls {
            look: controls.look,
            ..Controls::default()
        };
        let mut controls = if is_idle { limp } else { *controls };
        controls.crouch |= self.keeps_low;
        self.use_suit();
        controls.is_fast &= !self.is_zooming();
        controls.is_fast = self.lets_run(player, &controls);
        let controls = &controls;
        let is_using = is_using && !is_idle;
        for id in std::mem::take(&mut self.moved) {
            if let Some(object) = self.objects.get_mut(&id) {
                object.before = object.place;
            }
        }
        for id in std::mem::take(&mut self.appearing) {
            let mover = self.objects.get(&id).and_then(|object| object.mover);
            let is_inside = mover.is_some_and(|mover| {
                let place = self
                    .world
                    .meet(mover, player.body(), player.feet(), DVec3::ZERO);
                place.is_some() && !player.is_apart()
            });
            if is_inside {
                self.appearing.insert(id);
            } else {
                self.make_solid(id);
            }
        }

        let from = player.feet();
        for id in self.acting.clone() {
            self.with_kind(id, |game, kind| game.act(id, kind, player));
        }
        self.live(player, controls.look);
        self.beat(player, controls.look);
        self.work_bombs(player);
        self.work_rollers(player);
        self.work_hoppers(player);
        self.work_apcs(player);
        self.work_turrets(player);
        self.work_finders(player);
        self.work_mortars(player);
        self.work_canisters(player);
        self.work_launchers();
        self.work_nests();
        self.work_cameras(player);
        self.feel_beams(player);
        self.work_squad(player);
        self.drop_ropes();
        self.put_out_searchlights();
        self.charge_suits(player);
        self.extract_bait(player);
        self.play_with_dogs(player);
        self.burn(player);
        let ended = self.ending.extract_if(.., |_, step| *step <= self.now);
        for (id, _) in ended.collect::<Vec<_>>() {
            self.take_last_pose(id);
            self.fire(id, "OnAnimationDone", "", id);
        }
        let from = if self.jump.is_some() {
            player.feet()
        } else {
            from
        };
        self.renew_ladders();
        self.raise_ramp(player);
        self.raise_plank(player);
        self.cut_with_blades(player);
        self.simulate(player, controls);
        self.crush_pinned(player);
        self.ride_on(player, controls.look);
        self.let_pass(player, controls);
        self.wet(player);
        let (was_on_floor, fall) = (player.is_on_floor(), -player.velocity().z);
        if !self.holds_player() && !player.is_seated() {
            player.tick(controls, &self.world);
            self.push_along(player);
        }
        self.hear_steps(player);
        self.listen_below(player);
        if !was_on_floor && player.is_on_floor() {
            self.land(player, fall.max(0.0));
        }
        self.follow(player, controls);
        self.notice(player, from, controls.look);
        self.use_things(player, controls.look, is_using);
        if self.is_helpless() {
            self.wants = Wants::default();
        }
        if !self.is_dead() {
            self.breathe(player);
            self.cure();
            self.clear_debris();
            self.pick_up(player);
            if self.ride.is_none() && self.mans.is_none() {
                self.use_hands(player, self.aim(controls.look));
            }
            self.shine(player, self.aim(controls.look));
        }
        if self.ride.is_some() {
            self.use_cannon(player, self.aim(controls.look));
        }
        self.listen_at_traps();
        self.deliver(player);
        self.shake_eyes(player);
        self.follow_gaze(player);
        self.follow_credits();
        self.jump.take()
    }

    /// Takes the part of a thing that depends on its kind out while something happens to it.
    fn with_kind<T: Default>(&mut self, id: Id, act: impl FnOnce(&mut Self, &mut Kind) -> T) -> T {
        let Some(object) = self.objects.get_mut(&id) else {
            return T::default();
        };
        let mut kind = std::mem::take(&mut object.kind);
        let result = act(self, &mut kind);
        if let Some(object) = self.objects.get_mut(&id) {
            object.kind = kind;
        }
        result
    }

    /// What a thing does by itself in every step.
    fn act(&mut self, id: Id, kind: &mut Kind, player: &mut Player) {
        match kind {
            Kind::Timer(timer) => self.run_timer(id, timer),
            Kind::Reminder(reminder) => self.remind(id, reminder),
            Kind::Door(door) => self.move_door(id, door, player),
            Kind::Wheel(wheel) => self.turn_wheel(id, wheel, player),
            Kind::Rotor(rotor) => self.spin(id, rotor, player),
            Kind::Tank => self.work_tank(id, player),
            Kind::Train(train) => self.drive(id, train, player),
            Kind::Joint(joint) => self.drive_hoist(joint, player),
            Kind::Scene(scene) => self.play(id, scene),
            Kind::Script(script) => self.perform(id, script, player),
            Kind::Queue(queue) => self.follow_queue(id, queue, player),
            Kind::Post(post) => self.keep_post(id, post, player),
            Kind::Order(order) => self.follow_order(id, order),
            Kind::Conditions(own) => self.watch_conditions(id, own, player),
            Kind::Busy(goal) => self.keep_busy(id, goal, player),
            Kind::Charger(charger) => self.watch_charger(id, charger),
            Kind::Chest(chest) => self.watch_chest(id, chest),
            Kind::Resupply(own) => self.wait_for_need(id, own, player),
            Kind::Enemy(enemy) => self.think(id, enemy, player),
            Kind::Grenade(grenade) => self.fly_grenade(id, grenade, player),
            Kind::Ball(ball) => self.fly_ball(id, ball),
            Kind::Bolt(bolt) => self.fly_bolt(id, bolt),
            Kind::Rocket(rocket) => self.fly_rocket(id, rocket, player),
            Kind::Fire(fire) => self.tend(id, fire, player),
            Kind::Trap(trap) => self.run_trap(id, trap, player),
            Kind::Mission(goal) => self.run_goal(id, goal),
            Kind::Spawner(spawner) => self.run_maker(id, spawner, player),
            Kind::Sand(sand) => self.run_sand(id, sand, player),
            Kind::Shooter(shooter) => self.work_shooter(id, shooter),
            _ => {}
        }
    }

    /// Seconds from the start to a moment `share` of the way from the step before to the last one.
    pub fn time(&self, share: f64) -> f64 {
        (self.now as f64 - 1.0 + share).max(0.0) * TICK.as_secs_f64()
    }

    /// Everything that is seen at the moment of [`Game::time`].
    pub fn placed(&self, share: f64) -> impl Iterator<Item = Placed<'_>> {
        let now = self.time(share);
        let objects = self.objects.iter().filter(|(_, object)| object.is_visible);
        let objects = objects.filter(|(_, object)| {
            self.shapes.contains_key(&object.entity) || matches!(object.kind, Kind::Air)
        });
        objects.map(move |(&id, object)| {
            let place = object.place_at(share);
            let (_, turn, origin) = place.to_scale_rotation_translation();
            Placed {
                id,
                entity: object.entity,
                turn,
                origin,
                motion: place * object.from_map,
                skin: object.skin,
                // A corpse does not breathe.
                since: object
                    .held_at
                    .map_or_else(|| seconds(object.born), |held| now - held),
                movement: told(&object.movement)
                    .map(|(name, since)| (name, object.held_at.map_or(since, |held| now - held))),
                idle_movement: told(&object.idle_movement),
                stance: self.stance(id, share),
                holds: (self.held_by(id).filter(|_| !object.is_holstered))
                    .map(|held| &self.objects[&held].class[..]),
                hangs: (object.parent.as_ref())
                    .zip(object.point.as_deref())
                    .map(|((parent, _), point)| (*parent, point)),
                limp: self.limps.get(&id).map(|limp| limp.seen(share)),
                dials: match &object.kind {
                    Kind::Enemy(enemy) => enemy.dials(share),
                    _ => self.dials_of_thing(id, share),
                },
                told: object.told,
            }
        })
    }

    /// The dials of whatever is no enemy itself.
    fn dials_of_thing(&self, id: Id, share: f64) -> Vec<(&'static str, f64)> {
        if let Some(boat) = self.boats.get(&id) {
            boat.dials(share)
        } else if let Some(apc) = self.apcs.get(&id) {
            apc.dials(share)
        } else if let Some(turret) = self.turrets.get(&id) {
            turret.dials(share)
        } else if let Some(camera) = self.cameras.get(&id) {
            camera.dials(share)
        } else if let Some(hopper) = self.hoppers.get(&id) {
            hopper.dials(share)
        } else {
            self.dials_of_gun(id, share)
        }
    }

    /// Where something has exploded lately, and when, in seconds after the start.
    pub fn blasts(&self) -> impl Iterator<Item = (Vec3, f64)> {
        let blasts = self.blasts.iter();
        blasts.map(|(place, step)| (place.as_vec3(), seconds(*step)))
    }

    /// Rings on the water behind a boat, and since when they are there.
    pub fn wakes(&self) -> impl Iterator<Item = (Vec3, f64)> {
        let wakes = self.wakes.iter();
        wakes.map(|(place, step)| (place.as_vec3(), seconds(*step)))
    }

    /// The same for sparks, with the direction away from the wall.
    pub fn sparks(&self) -> impl Iterator<Item = (Vec3, Vec3, f64)> {
        let sparks = self.sparks.iter();
        sparks.map(|(place, away, step)| (place.as_vec3(), away.as_vec3(), seconds(*step)))
    }

    /// How far a thing has got from where the text of the map puts it, at the moment of
    /// [`Game::time`]. `None` if it is gone or not seen.
    pub fn way_of(&self, id: Id, share: f64) -> Option<DAffine3> {
        let object = self.objects.get(&id).filter(|object| object.is_visible)?;
        Some(object.place_at(share) * object.from_map)
    }

    // Signals.

    /// Sends the signals of an output. `value` is what the output itself tells, if the map does not
    /// name another one.
    pub(crate) fn fire(&mut self, id: Id, output: &str, value: &str, activator: Id) {
        let Some(object) = self.objects.get_mut(&id) else {
            return;
        };
        let mut is_lost = false;
        let entity = object.entity;
        for connection in &mut object.connections {
            if !connection.output.eq_ignore_ascii_case(output) || connection.left == Some(0) {
                continue;
            }
            if let Some(left) = &mut connection.left {
                *left -= 1;
            }
            let is_delayed = connection.delay > 0;
            let parameter = match connection.parameter.as_str() {
                "" => value,
                own => own,
            };
            let signal = Signal {
                target: connection.target.clone(),
                input: connection.input.clone(),
                parameter: parameter.to_owned(),
                activator,
                sender: id,
                sender_entity: entity,
                is_delayed,
                chain: self
                    .chain
                    .clone()
                    .filter(|_| !is_delayed)
                    .unwrap_or_default(),
            };
            let time = self.now.saturating_add(connection.delay);
            if self.queue.push(time, signal) {
                object.pending += u32::from(is_delayed);
            } else {
                is_lost = true;
            }
        }
        // One of the map stays, used up: others ask which outputs it has.
        let is_over = |own: &Connection| own.is_added && own.left == Some(0);
        object.connections.retain(|own| !is_over(own));
        if is_lost {
            self.warn_of_overload(entity);
        }
    }

    /// Sends a signal from outside, for examples that try something out. It arrives in the next step.
    pub fn signal(&mut self, target: &str, input: &str) {
        self.signal_by(target, input, PLAYER);
    }

    /// The same with a parameter.
    pub fn signal_with(&mut self, target: &str, input: &str, parameter: &str) {
        self.queue_signal(target, input, parameter, PLAYER);
    }

    /// Sends a signal without a connection of the map.
    pub(crate) fn signal_by(&mut self, target: &str, input: &str, activator: Id) {
        self.queue_signal(target, input, "", activator);
    }

    fn queue_signal(&mut self, target: &str, input: &str, parameter: &str, activator: Id) {
        let signal = Signal {
            target: target.to_ascii_lowercase(),
            input: input.to_ascii_lowercase(),
            parameter: parameter.to_owned(),
            activator,
            sender: PLAYER,
            sender_entity: 0,
            is_delayed: false,
            chain: Rc::default(),
        };
        self.queue.push(self.now, signal);
    }

    /// Hands out every signal whose time has come, those included that are sent meanwhile.
    fn deliver(&mut self, player: &mut Player) {
        let mut left = MOST_DELIVERIES;
        while self.exit.is_none()
            && let Some(signal) = self.queue.pop(self.now)
        {
            if signal.is_delayed
                && let Some(sender) = self.objects.get_mut(&signal.sender)
            {
                sender.pending -= 1;
            }
            let receivers = self.find_for(&signal.target, signal.sender, signal.activator);
            let count = receivers.len().max(1);
            signal.chain.set(signal.chain.get() + count);
            if self.is_traced {
                let line = self.describe(&signal, receivers.len());
                self.notes.push(line);
            }
            if signal.chain.get() > MOST_DELIVERIES {
                // It would never end.
                self.warn_of_overload(signal.sender_entity);
                continue;
            }
            self.chain = Some(signal.chain.clone());
            for id in receivers {
                // What one of them does can take away the next one, like the gun of a dead soldier.
                if self.objects.contains_key(&id) {
                    self.receive(id, &signal, player);
                }
            }
            self.chain = None;
            left = left.saturating_sub(count);
            if left == 0 {
                self.warn_of_overload(signal.sender_entity);
                break;
            }
        }
    }

    fn warn_of_overload(&mut self, entity: usize) {
        if !std::mem::replace(&mut self.is_overloaded, true) {
            let name = self.label(entity);
            self.warnings.push(format!(
                "too many signals at once, those that never end are stopped; one is from {name}"
            ));
        }
    }

    /// Class, name and number of an entity. It may be removed already.
    fn label(&self, entity: usize) -> String {
        let text = &self.entities[entity];
        let name = text.text("targetname");
        format!("{} {name} #{entity}", text.name("classname"))
    }

    fn describe(&self, signal: &Signal, receivers: usize) -> String {
        let time = self.now as f64 * TICK.as_secs_f64();
        let sender = self.label(signal.sender_entity);
        let Signal {
            target,
            input,
            parameter,
            ..
        } = signal;
        format!("{time:.2} s: {sender} -> {target}.{input}({parameter}), receivers: {receivers}")
    }

    fn receive(&mut self, id: Id, signal: &Signal, player: &mut Player) {
        let Signal {
            input,
            parameter,
            activator,
            ..
        } = signal;
        let is_known = match input.as_str() {
            // What hangs on it goes too (3.14).
            "kill" | "killhierarchy" => {
                self.remove(id, true);
                true
            }
            "setparent" | "setparentattachment" | "clearparent" => {
                self.hang_by_signal(id, input, parameter, *activator);
                true
            }
            "addoutput" => {
                let object = self.objects.get_mut(&id).expect("it was just found");
                if let Some(own) = Connection::from_signal(parameter) {
                    object.connections.push(own);
                } else {
                    let class = &object.class;
                    let note =
                        format!("AddOutput to {class} does not tell a connection: {parameter:?}");
                    if self.noted.insert(note.clone()) {
                        self.notes.push(note);
                    }
                }
                true
            }
            "giveweapon" if self.people.contains(&id) => {
                self.give(id, &parameter.trim().to_ascii_lowercase());
                true
            }
            "fireuser1" | "fireuser2" | "fireuser3" | "fireuser4" => {
                self.fire(id, &format!("OnUser{}", &input[8..]), "", *activator);
                true
            }
            "skin" | "setanimation" | "setdefaultanimation" if self.is_figure(id) => {
                self.show(id, input, parameter);
                true
            }
            // shortcut: whatever shows a movement goes on with it and keeps its parts. On all maps that is
            // only the scanner of `d1_eli_01`.
            "setbodygroup" if self.is_figure(id) => {
                let name = objects::group_name(parameter);
                let moves = |own: &Option<(String, u64)>| {
                    own.as_ref().is_some_and(|own| !objects::is_group(&own.0))
                };
                let object = self.objects.get_mut(&id).filter(|_| name.is_some());
                let object =
                    object.filter(|own| !moves(&own.movement) && !moves(&own.idle_movement));
                if let Some(object) = object {
                    object.movement = name.map(|name| (name, self.now));
                }
                true
            }
            "sethealth" if id == PLAYER => {
                if let Some(health) = object::number(parameter) {
                    self.kit.health = health.clamp(1.0, FULL_HEALTH);
                }
                true
            }
            "ignorefalldamage" if id == PLAYER => {
                let seconds = object::number(parameter).unwrap_or_default().max(0.0);
                self.falls_free = self.now + steps(seconds);
                true
            }
            "enableflashlight" | "disableflashlight" if id == PLAYER => {
                self.allow_lamp(input == "enableflashlight");
                true
            }
            "setdamagefilter" => {
                let name = parameter.trim().to_ascii_lowercase();
                self.damage_filters.insert(id, name);
                true
            }
            "command" if self.objects[&id].class == CONSOLE => {
                self.obey(parameter);
                true
            }
            "converttarget" if self.objects[&id].class == matter::CONVERTER => {
                self.convert(id);
                true
            }
            CHARGE if self.objects[&id].class == CHARGER => {
                self.charge(id, &parameter.trim().to_ascii_lowercase(), *activator)
            }
            EXTRACT if self.objects[&id].class == CHARGER => {
                self.extract(id, &parameter.trim().to_ascii_lowercase())
            }
            "startscripting" | "stopscripting" | "exitscripting" if self.people.contains(&id) => {
                self.persons.entry(id).or_default().is_scripted = input == "startscripting";
                true
            }
            "addcontext" | "removecontext" | "clearcontext" if self.people.contains(&id) => {
                self.tell_context(id, input, parameter);
                true
            }
            ALLOW if self.people.contains(&id) => {
                self.persons.entry(id).or_default().charges_by_key = true;
                true
            }
            _ if self.objects[&id].class == DOG && self.tell_dog(id, input, parameter) => true,
            _ if self.tell_boat(id, input, parameter, player) => true,
            "forcepickup" | "forcedrop" if self.objects[&id].class == crane::DRIVER => {
                self.tell_crane_driver(id, input, parameter)
            }
            // Nobody can be a friend or an enemy of whoever is not seen.
            "setrelationship" if self.objects[&id].class == crane::DRIVER => true,
            "ignite" | "ignitelifetime"
                if self.people.contains(&id) || self.things.contains(&id) =>
            {
                let lasts = object::number(parameter).filter(|_| input == "ignitelifetime");
                self.ignite(id, *activator, lasts);
                true
            }
            "setpolicegoal" if self.people.contains(&id) => {
                self.post(id, &parameter.trim().to_ascii_lowercase());
                true
            }
            "color" | "alpha" | "setscale" if self.is_drawn(id) => self.paint(id, input, parameter),
            _ => self.with_kind(id, |game, kind| {
                game.react(id, kind, input, parameter, *activator, player)
            }),
        };
        let class = self.objects.get(&id).map(|object| object.class.clone());
        if let Some(class) = class.filter(|class| !is_known && !is_quiet(class))
            && self.unknown.insert((class.clone(), input.clone()))
        {
            self.notes
                .push(format!("signal that does nothing yet: {input} to {class}"));
        }
    }

    /// Returns `false` for an input that this kind of thing does not know.
    fn react(
        &mut self,
        id: Id,
        kind: &mut Kind,
        input: &str,
        parameter: &str,
        activator: Id,
        player: &mut Player,
    ) -> bool {
        match kind {
            Kind::Door(door) => self.tell_door(id, door, input, parameter, activator),
            Kind::Rotor(rotor) => rotor.tell(input, parameter),
            Kind::Tank => self.tell_tank(id, input, parameter, activator),
            Kind::Train(train) => train.tell(input, parameter),
            Kind::Stop(stop) => stop.tell(input),
            Kind::Trigger(trigger) => self.tell_trigger(id, trigger, input, activator),
            Kind::Exit(way) => self.tell_exit(way, input),
            Kind::Autosave(own) => self.tell_autosave(own, input, parameter),
            Kind::Defeat(own) if input == "reload" => {
                self.lose_game(*own);
                true
            }
            Kind::Shaker(shake) => self.tell_shaker(id, shake, input, parameter),
            Kind::Puff if input == "spawndust" => {
                self.puff(id);
                true
            }
            Kind::Text(name) if input == "showmessage" => {
                self.show_text(id, name);
                true
            }
            Kind::Text(name) if input == "showhudhint" => {
                self.tell(id, Event::Hinted(name.clone()));
                true
            }
            Kind::Scene(scene) => self.tell_scene(id, scene, input, activator),
            Kind::Script(script) => self.tell_script(id, script, input, activator),
            Kind::Queue(queue) => self.tell_queue(id, queue, input, parameter, activator),
            Kind::Reminder(reminder) => self.tell_reminder(reminder, input),
            Kind::Busy(goal) => self.tell_busy(id, goal, input, parameter, activator),
            Kind::Order(order) => self.tell_order(id, order, input),
            Kind::Mission(goal) => self.tell_goal(id, goal, input, parameter),
            Kind::Manager(own) => self.tell_manager(id, own, input, parameter),
            Kind::Bodies(most) if input == "setmaxragdollcount" => {
                *most = object::number(parameter).unwrap_or(*most);
                self.thin_out_corpses(*most);
                true
            }
            Kind::Conditions(own) => self.tell_conditions(id, own, input),
            Kind::Fire(fire) => self.tell_fire(id, fire, input),
            Kind::Trap(trap) => self.tell_trap(id, trap, input),
            Kind::Mine(mine) if input == "explode" => {
                self.set_off(id, mine);
                true
            }
            Kind::Blast {
                target,
                magnitude,
                radius,
            } if input == "explode" => {
                self.blast(id, target, *magnitude, *radius);
                true
            }
            Kind::Resupply(own) if input == "becomemaster" => {
                self.call_master(own);
                true
            }
            Kind::Template(template) if input == "forcespawn" => {
                self.spawn(id, template, None, activator);
                true
            }
            Kind::Maker(name) if input == "forcespawn" => {
                let place = self.seen_at(id);
                for template in self.find(name) {
                    self.with_kind(template, |game, kind| {
                        if let Kind::Template(made) = kind {
                            game.spawn(template, made, Some(place), activator);
                        }
                    });
                }
                self.fire(id, "OnEntitySpawned", "", activator);
                true
            }
            Kind::Teleporter(name) if input == "teleport" => {
                let start = self.objects[&id].start;
                for id in self.find_for(name, id, activator) {
                    if id == PLAYER {
                        let feet = start.translation;
                        player.teleport(feet, DVec3::ZERO, &self.world);
                        self.jump = Some(Jump {
                            look: Some(look_of(start)),
                        });
                    } else {
                        self.put(id, start);
                    }
                }
                true
            }
            Kind::Brush(solidity) => {
                let is_shown = self.objects[&id].is_visible;
                let is_shown = match input {
                    "enable" => true,
                    "disable" => false,
                    "toggle" => !is_shown,
                    _ => return false,
                };
                self.switch_on(id, *solidity, is_shown);
                true
            }
            Kind::Monitor(target) => self.tell_monitor(id, target, input, parameter),
            Kind::Camera(camera) => self.tell_camera(camera, input),
            Kind::Viewpoint => self.tell_gaze(id, input, player),
            Kind::Glass => self.tell_zoom(id, input),
            Kind::Shine(is_on) => shines::tell(is_on, input),
            Kind::Stars(is_on, density) => shines::tell_stars(is_on, density, input, parameter),
            Kind::Credits => self.tell_credits(id, input),
            Kind::Intro(intro) => intro.tell(input, parameter, self.now),
            Kind::Shooter(shooter) if input == "shoot" => {
                self.shoot_pieces(id, shooter);
                true
            }
            Kind::Fader if input == "fade" => {
                let entity = &self.entities[self.objects[&id].entity];
                self.veil = Some(veil::Veil::new(entity, self.now));
                true
            }
            // The tank before the way out of `d2_prison_01`.
            Kind::Prop if input == "break" => {
                self.break_thing(id, activator);
                true
            }
            Kind::Prop => {
                let is_shown = match input {
                    "enable" | "turnon" => true,
                    "disable" | "turnoff" => false,
                    _ => return false,
                };
                // Hidden, it is in nobody's way either.
                self.switch_on(id, 0, is_shown);
                true
            }
            Kind::Thing(_) if self.tell_roller(id, input) => true,
            Kind::Thing(_) if self.tell_hopper(id, input) => true,
            Kind::Thing(_) if self.tell_turret(id, input, parameter) => true,
            Kind::Other => {
                self.tell_apc(id, input)
                    || self.tell_nest(id, input)
                    || self.tell_turret(id, input, parameter)
                    || self.tell_camera_of_combine(id, input, parameter)
                    || self.tell_finder(id, input, parameter)
                    || self.tell_canister(id, input)
                    || self.tell_launcher(id, input, parameter, activator)
                    || self.tell_mortar(id, input, parameter, activator)
            }
            Kind::Thing(thing) => self.tell_thing(id, thing, input, parameter, activator),
            Kind::Joint(joint) => self.tell_joint(id, joint, input, parameter),
            Kind::Magnet(magnet) => magnet.tell(input),
            Kind::Barrier(_) => {
                let body = self.objects[&id].body;
                let mut is_on = body.is_some_and(|body| self.bodies.is_solid(body));
                if !logic::switch(&mut is_on, input) {
                    return false;
                }
                body.into_iter()
                    .for_each(|body| self.bodies.set_solid(body, is_on));
                true
            }
            Kind::Speaker(inputs) if inputs.contains(&input) => {
                let (input, parameter) = (input.to_owned(), parameter.to_owned());
                self.tell(id, Event::Told { input, parameter });
                true
            }
            Kind::Wheel(wheel) => self.tell_wheel(id, wheel, input, parameter, player),
            Kind::Breakable(thing) => self.tell_breakable(id, thing, input, parameter, activator),
            Kind::Ladder { is_on, .. } => {
                match input {
                    "enable" => *is_on = true,
                    "disable" => *is_on = false,
                    _ => return false,
                }
                self.has_new_ladders = true;
                true
            }
            Kind::Hint(is_on) => {
                match input {
                    "enablehint" | "enable" => *is_on = true,
                    "disablehint" | "disable" => *is_on = false,
                    _ => return false,
                }
                true
            }
            Kind::Air => self.tell_air(id, input),
            Kind::Fog(fog) => air::tell_fog(fog, input, parameter),
            Kind::Enemy(enemy) => self.tell_enemy(id, enemy, input, parameter, activator),
            Kind::Spawner(spawner) => spawner.tell(input, parameter, self.now),
            Kind::Sand(sand) => self.tell_sand(id, sand, input),
            Kind::Relation(own, _) => {
                match input {
                    "applyrelationship" => self.apply_relation(id, own),
                    "revertrelationship" => self.revert_relation(id),
                    _ => return false,
                }
                true
            }
            _ => self.tell_logic(id, kind, input, parameter, activator),
        }
    }

    /// Whether it is ever seen.
    fn is_drawn(&self, id: Id) -> bool {
        self.objects.get(&id).is_some_and(|object| {
            self.shapes.contains_key(&object.entity) || matches!(object.kind, Kind::Air)
        })
    }

    /// Whether it shows a model from a file.
    fn is_figure(&self, id: Id) -> bool {
        let entity = self.objects.get(&id).map(|object| object.entity);
        entity.is_some_and(|entity| {
            self.shapes.contains_key(&entity) && self.entities[entity].model.is_none()
        })
    }

    /// Signals about the look of a model. What they do is only known from their names.
    fn show(&mut self, id: Id, input: &str, parameter: &str) {
        let name = parameter.trim().to_ascii_lowercase();
        if input == "setanimation" {
            // A movement that starts again and again is never done, one that is not there at once.
            let pace = self.pace(id, &name);
            let seconds = pace.map_or(0.0, |pace| pace.seconds);
            let loops = pace.is_some_and(|pace| pace.loops);
            self.ending.remove(&id);
            if !loops {
                self.ending
                    .insert(id, self.now.saturating_add(steps(seconds).max(1)));
            }
        }
        if input == "setanimation" && self.can_act(id) {
            self.act_like(id, &name);
            return;
        }
        let Some(object) = self.objects.get_mut(&id) else {
            return;
        };
        let movement = Some((name, self.now));
        match input {
            "skin" => object.skin = parameter.trim().parse().ok().or(object.skin),
            "setanimation" => object.movement = movement,
            _ => object.idle_movement = movement,
        }
    }

    /// Gives a thing the bodies that it has at the end of its movement.
    fn take_last_pose(&mut self, id: Id) {
        let object = &self.objects[&id];
        let movement = object.movement.as_ref();
        let pace = movement.and_then(|(name, _)| self.pace(id, name));
        let bodies = pace.and_then(|pace| pace.bodies.clone());
        // The simulation alone moves loose things.
        if let Some(bodies) = bodies.filter(|_| !self.things.contains(&id)) {
            self.reshape(id, bodies);
        }
    }

    /// Gives a thing other bodies.
    pub(crate) fn reshape(&mut self, id: Id, bodies: Pieces) {
        let object = &self.objects[&id];
        let (place, is_solid) = (object.place, object.is_solid);
        // Not around the player: the new body has to wait if somebody is there.
        self.set_solid(id, false);
        if let Some(mover) = self.objects[&id].mover {
            self.world.remove(mover);
            self.owners.remove(&mover);
        }
        let body = self.objects[&id].body;
        if let Some(body) = body {
            let corners = self.corners_of(id);
            self.bodies.reshape(body, &bodies, corners);
        }
        let mover = (!bodies.is_empty()).then(|| self.world.add(bodies, place, false));
        self.owners.extend(mover.map(|mover| (mover, id)));
        if let Some(object) = self.objects.get_mut(&id) {
            object.mover = mover;
        }
        self.set_solid(id, is_solid);
    }

    pub(crate) fn break_thing(&mut self, id: Id, activator: Id) {
        self.fire(id, "OnBreak", "", activator);
        let pieces = self.pieces_of(id);
        if let Some(there) = self.whereabouts(id) {
            let [min, max] = there.bounds;
            let (entity, place) = (there.entity, min.midpoint(max));
            self.tell(id, Event::Broke { entity, place });
            self.burst(id, activator, place);
            if self.objects[&id].class == "item_item_crate" {
                self.set_solid(id, false);
                self.open_crate(id);
            }
        }
        self.remove(id, false);
        self.strew(pieces);
    }

    fn switch_on(&mut self, id: Id, solidity: u32, is_shown: bool) {
        if let Some(object) = self.objects.get_mut(&id) {
            object.is_visible = is_shown;
        }
        self.set_solid(id, solidity == 2 || solidity == 0 && is_shown);
    }

    /// `find` for names that mean something else in each signal.
    fn find_for(&self, target: &str, own: Id, activator: Id) -> Vec<Id> {
        let one = |id: Id| Vec::from_iter(self.objects.contains_key(&id).then_some(id));
        match target {
            "!self" => one(own),
            "!activator" => one(activator),
            _ => self.find(target),
        }
    }

    /// Things with a name in lower case: `name`, `start of a name*`, `!player`, or a class if nothing
    /// has that name. In the order in which they were made.
    pub fn find(&self, target: &str) -> Vec<Id> {
        let from = |name: &str| self.names.range((name.to_owned(), 0)..);
        if target == "!player" {
            return vec![PLAYER];
        }
        let mut found: Vec<_> = match target.strip_suffix('*') {
            Some(start) => {
                let named = from(start).take_while(|(name, _)| name.starts_with(start));
                named.map(|(_, id)| *id).collect()
            }
            None => {
                let named = from(target).take_while(|(name, _)| name == target);
                named.map(|(_, id)| *id).collect()
            }
        };
        if found.is_empty() && !target.is_empty() {
            let objects = self.objects.iter().skip(1);
            let of_class = objects.filter(|(_, object)| object.class == target);
            found.extend(of_class.map(|(id, _)| *id));
        }
        found.sort_unstable();
        found
    }

    /// The thing with this number in the collision world.
    pub(crate) fn of_mover(&self, mover: usize) -> Option<Id> {
        let id = *self.owners.get(&mover)?;
        debug_assert_eq!(self.objects[&id].mover, Some(mover));
        Some(id)
    }

    // Making and removing things.

    /// Makes a thing from its text. Afterwards it has to be settled.
    fn create(&mut self, number: usize, entity: &Entity, place: DAffine3) -> Id {
        let id = self.next;
        self.next += 1;
        let class = entity.name("classname");
        let shape = self.shapes.get(&number).cloned();
        let pieces = shape.as_ref().map(|shape| &shape.pieces);
        let kind = self.kind_of(number, &class, entity, place, pieces);
        let connections = entity.pairs.iter().filter_map(|(key, value)| {
            Connection::read(
                &String::from_utf8_lossy(key),
                &String::from_utf8_lossy(value),
            )
        });
        // They came later than those of the map.
        let added = entity
            .pairs
            .iter()
            .filter(|(key, _)| **key == *exits::ADDED.as_bytes());
        let added =
            added.filter_map(|(_, value)| Connection::from_signal(&String::from_utf8_lossy(value)));
        let mut object = Object {
            name: entity.name("targetname"),
            connections: connections.chain(added).collect(),
            born: self.now,
            from_map: placement::exact(&self.entities[number]).inverse(),
            ..Object::new(number, place, kind)
        };
        let is_figure = shape.is_some() && entity.model.is_none();
        if let Some(Shape {
            pieces, is_solid, ..
        }) = shape
        {
            object.has_solid_body = is_solid;
            object.mover = (!pieces.is_empty()).then(|| self.world.add(pieces, place, false));
            if let Some(mover) = object.mover {
                self.world
                    .set_holds(mover, self.holds.get(&number).copied());
            }
        }
        object.is_visible = match object.kind {
            Kind::Air => effects::starts_on(entity),
            _ => !is_figure || !objects::is_switched_off(entity),
        };
        let weapon = entity.name("additionalequipment");
        let mut is_armed = false;
        if class == APC {
            self.apcs.insert(id, enemies::Apc::new());
        }
        if class == beams::BEAM && beams::feels_anybody(entity) {
            self.beams.insert(id, BTreeSet::new());
        }
        if class == nests::NEST {
            self.nests.insert(id, nests::Nest::new(entity));
        }
        if class == ROLLER {
            self.rollers.insert(id, enemies::Roller::new(entity));
        } else if class == HOPPER {
            self.hoppers.insert(id, enemies::Hopper::new(entity));
        } else if class == CANISTER {
            self.canisters.insert(id, enemies::Canister::new());
        } else if class == LAUNCHER {
            self.launchers.insert(id, enemies::Launcher::new(entity));
        } else if class == mortar::CLASS {
            self.mortars.insert(id, mortar::Mortar::new(entity));
        } else if class == enemies::FINDER {
            let finder = enemies::Finder::new(entity, place);
            self.finders.extend(finder.map(|own| (id, own)));
        } else if class == CAMERA {
            self.cameras.insert(id, enemies::Camera::new(entity));
        } else if let Some(turret) = enemies::Turret::new(&class, entity, place) {
            self.turrets.insert(id, turret);
            self.befriend_turret(id);
        } else if is_figure && objects::is_person(class.as_bytes()) {
            self.people.insert(id);
            is_armed = !["", "0"].contains(&&*weapon);
            if beating::has_baton(&class, entity) {
                self.persons.entry(id).or_default().baton = Some(Default::default());
            }
        }
        if matches!(
            object.kind,
            Kind::Timer(_)
                | Kind::Reminder(_)
                | Kind::Door(_)
                | Kind::Wheel(_)
                | Kind::Rotor(_)
                | Kind::Tank
                | Kind::Train(_)
                | Kind::Trigger(_)
                | Kind::Exit(_)
                | Kind::Charger(_)
                | Kind::Chest(_)
                | Kind::Resupply(_)
                | Kind::Enemy(_)
                | Kind::Spawner(_)
                | Kind::Sand(enemies::Sand::Thumper(_) | enemies::Sand::Trigger { .. })
                | Kind::Fire(_)
                | Kind::Trap(_)
                | Kind::Mission(_)
                | Kind::Shooter(_)
        ) || matches!(&object.kind, Kind::Script(script) if script.is_early())
            || matches!(&object.kind, Kind::Busy(goal) if goal.is_active)
        {
            self.acting.insert(id);
        }
        if headwater_world::items::is_item(&class) {
            self.items.insert(id);
        }
        if class == enemies::TARGET {
            self.targets.insert(id);
        }
        if matches!(object.kind, Kind::Tank) {
            self.tanks.insert(id, tanks::Tank::new(entity, place));
        }
        if vehicles::has_seat(entity) {
            self.boats.insert(id, boat::Boat::new(entity));
            object.connections.extend(self.asks_for_the_dock());
        }
        if class == "func_water_analog" {
            self.pools.insert(id);
        }
        if matches!(object.kind, Kind::Fire(_)) {
            self.fires.insert(id);
        }
        let filter = entity.name("damagefilter");
        if !filter.is_empty() {
            self.damage_filters.insert(id, filter);
        }
        let excluded = entity.name("excludednpc");
        if matches!(object.kind, Kind::Brush(_)) && !excluded.is_empty() {
            self.exclusions.push((id, excluded));
        }
        self.has_new_ladders |= object.is_of_ladder();
        if !object.name.is_empty() {
            self.names.insert((object.name.clone(), id));
        }
        if matches!(object.kind, Kind::Magnet(_)) {
            self.magnets.insert(id);
        }
        object.class = class;
        self.owners.extend(object.mover.map(|mover| (mover, id)));
        self.objects.insert(id, object);
        self.add_body(id);
        self.tell(id, Event::Made);
        match self.objects[&id].kind {
            Kind::Brush(solidity) => self.switch_on(id, solidity, !entity.is_on("StartDisabled")),
            Kind::Monitor(_) => self.switch_on(id, 0, !entity.is_on("StartDisabled")),
            _ => self.set_solid(id, self.stops_somebody(id)),
        }
        if is_armed {
            self.put_into_hand(id, &weapon);
        }
        if self.objects[&id].class == LIES {
            self.lay_down(id);
        }
        id
    }

    fn kind_of(
        &mut self,
        number: usize,
        class: &str,
        entity: &Entity,
        place: DAffine3,
        shape: Option<&Pieces>,
    ) -> Kind {
        let size = entity.model.map_or(DVec3::ZERO, |model| {
            let model = &self.map.models[model];
            let [min, max] = [model.mins, model.maxs].map(|c| DVec3::from(c.map(f64::from)));
            max - min
        });
        if matter::is_loose(class.as_bytes()) {
            // Without a model there is nothing that could be made of something.
            let matter = self.matter.get(&number).copied();
            return matter.map_or(Kind::Other, |matter| {
                Kind::Thing(things::Thing::new(class, entity, matter))
            });
        }
        match class {
            "func_door" => Kind::Door(doors::Door::sliding(entity, place, size)),
            "func_button" => Kind::Door(doors::Door::button(entity, place, size)),
            "func_movelinear" | "func_water_analog" => {
                Kind::Door(doors::Door::linear(entity, place))
            }
            "func_rot_button" => Kind::Door(doors::Door::turning_button(entity)),
            "func_door_rotating" => Kind::Door(doors::Door::swinging(entity, shape)),
            "prop_door_rotating" => Kind::Door(doors::Door::of_model(entity, shape)),
            "momentary_rot_button" => Kind::Wheel(doors::Wheel::new(entity)),
            "func_rotating" => Kind::Rotor(trains::Rotor::new(entity)),
            "func_tracktrain" => Kind::Train(trains::Train::new(entity)),
            trains::ROUND => Kind::Train(trains::Train::round(entity)),
            // Elsewhere they lead only people and those who fly.
            "path_corner" if self.entities.iter().any(trains::is_round) => {
                Kind::Stop(trains::Stop::new(entity))
            }
            "path_track" => Kind::Stop(trains::Stop::new(entity)),
            _ if tanks::CLASSES.contains(&class) => Kind::Tank,
            enemies::FALLS_TO => Kind::Hint(!entity.is_on("StartDisabled")),
            "func_brush" => Kind::Brush(entity.whole("Solidity") as u32),
            "func_monitor" => Kind::Monitor(entity.name("target")),
            "point_viewcontrol" => Kind::Viewpoint,
            "env_zoom" => Kind::Glass,
            "env_fade" => Kind::Fader,
            "env_starfield" => Kind::Stars(false, 1.0),
            "env_shooter" | headwater_world::pieces::ROTOR_SHOOTER => {
                Kind::Shooter(shooter::Shooter::default())
            }
            "env_credits" => Kind::Credits,
            // It shines from the start.
            "light_dynamic" => Kind::Shine(true),
            "script_intro" => Kind::Intro(Box::new(intro::Intro::new())),
            "point_camera" => Kind::Camera(screens::Camera::new(entity)),
            "func_breakable" | "func_breakable_surf" => Kind::Breakable(damage::Breakable {
                only_signals: entity.flags() & 1 != 0,
                ..damage::Breakable::default()
            }),
            "func_clip_vphysics" => Kind::Barrier(entity.name("filtername")),
            vehicles::WALL => Kind::Barrier(String::new()),
            "func_useableladder" => {
                let end = |key| {
                    entity
                        .numbers::<3>(key)
                        .map(|p| DVec3::from(p.map(f64::from)))
                };
                match (end("point0"), end("point1")) {
                    (Some(a), Some(b)) => Kind::Ladder {
                        ends: [a, b].map(|end| place.inverse().transform_point3(end)),
                        is_on: !entity.is_on("StartDisabled"),
                    },
                    _ => Kind::Other,
                }
            }
            "prop_dynamic" | "prop_dynamic_override" => Kind::Prop,
            "func_ladderendpoint" => Kind::LadderEnd(entity.name("target")),
            "point_template" => Kind::Template(logic::Template::new(entity, &self.entities)),
            "env_entity_maker" => Kind::Maker(entity.name("EntityTemplate")),
            "point_teleport" => Kind::Teleporter(entity.name("target")),
            "logic_autosave" => Kind::Autosave(asks::Autosave::new(entity)),
            "player_loadsaved" => Kind::Defeat(asks::Defeat::new(entity)),
            "env_speaker" => Kind::Reminder(talking::Reminder::new(entity)),
            "env_message" | "env_hudhint" => Kind::Text(entity.name("message")),
            "env_shake" => Kind::Shaker(shakes::Shake::new(entity)),
            "env_dustpuff" => Kind::Puff,
            timing::SCENE => Kind::Scene(scenes::Scene::default()),
            "scripted_sequence" => Kind::Script(scripts::Script::new(entity)),
            "ai_goal_actbusy_queue" => Kind::Queue(crowd::Queue::new(entity)),
            "ai_goal_police" => Kind::Post(crowd::Post::new(entity)),
            "ai_goal_actbusy" => Kind::Busy(busy::Goal::new(entity)),
            // Whom one without a name pushes nobody has described.
            "env_fire" => Kind::Fire(Box::new(fire::Fire::new(entity))),
            "env_explosion" => Kind::Mine(fire::Mine::new(entity)),
            "env_firesource"
            | "env_firesensor"
            | "env_microphone"
            | "point_angularvelocitysensor"
            | "phys_thruster"
            | traps::UPRIGHT
            | traps::SPARK
            | traps::SYSTEM => {
                let trap = traps::Trap::new(class, entity);
                trap.map_or(Kind::Other, |trap| Kind::Trap(Box::new(trap)))
            }
            "env_physexplosion" => {
                let number = |key: &str| entity.number(key).unwrap_or_default().max(0.0);
                Kind::Blast {
                    target: entity.name("targetentityname"),
                    magnitude: number("magnitude"),
                    radius: number("radius"),
                }
            }
            "ai_script_conditions" => {
                Kind::Conditions(Box::new(conditions::Conditions::new(entity)))
            }
            "aiscripted_schedule" => crowd::Order::new(entity).map_or(Kind::Other, Kind::Order),
            "trigger_changelevel" => Kind::Exit(exits::Way::new(entity)),
            "phys_ragdollmagnet" => Kind::Magnet(limp::Magnet::new(entity, place)),
            _ if class.starts_with("phys_") => joints::Joint::new(class, entity)
                .map_or(Kind::Other, |joint| Kind::Joint(Box::new(joint))),
            _ if class.starts_with("trigger_") => {
                triggers::Trigger::new(class, entity).map_or(Kind::Other, Kind::Trigger)
            }
            _ => sounds::speaker(class)
                .or_else(|| air::kind_of(class, entity))
                .or_else(|| items::kind_of(class, entity))
                .or_else(|| enemies::kind_of(class, entity, place))
                .unwrap_or_else(|| self.logic_of(class, entity)),
        }
    }

    /// Hangs new things on their parents and puts them into their first places.
    fn settle(&mut self, made: &[Id]) {
        let entities = self.entities.clone();
        for &id in made {
            // Copies with new names were hung up before.
            let parent = entities[self.objects[&id].entity].name("parentname");
            if !parent.is_empty() && self.objects[&id].parent.is_none() {
                let parent = parent.split(',').next().unwrap_or_default();
                if let Some(parent) = self.find(parent).first() {
                    self.attach(id, *parent);
                }
            }
        }
        for &id in made {
            let is_off = objects::is_switched_off(&entities[self.objects[&id].entity]);
            self.with_kind(id, |game, kind| match kind {
                Kind::Door(door) => {
                    let place = game.objects[&id].place * door.motion.by(door.at);
                    game.put(id, place);
                }
                Kind::Train(train) => game.put_on_path(id, train),
                Kind::Relation(own, true) => game.apply_relation(id, own),
                Kind::Enemy(enemy) => game.enroll(id, enemy),
                Kind::Conditions(own) if !is_off => game.begin_to_wait(id, own),
                Kind::Monitor(target) if !target.is_empty() && game.camera(target).is_none() => {
                    game.miss_camera(target);
                }
                _ => {}
            });
        }
        self.sort_out(made);
        self.tie(made);
    }

    /// Puts new people on the floor below them: maps hold them above it. Those without a floor stay
    /// where they are, and so do those who are inside of something, for example in a chair.
    fn put_down(&mut self, made: &[Id]) {
        let is_there = |id: &&Id| {
            let object = &self.objects[id];
            let hangs = enemies::hangs_on_rope(&self.entities[object.entity]);
            object.is_visible && self.stands(**id) && !hangs
        };
        let made: Vec<_> = made.iter().filter(is_there).copied().collect();
        // Nobody stands on somebody else.
        self.without_people(|game| {
            for id in made {
                let mut place = game.objects[&id].place;
                if let Some(floor) = game.floor_at(place.translation) {
                    place.translation = floor;
                    game.put(id, place);
                }
            }
        });
    }

    /// Whether it belongs on the floor.
    fn stands(&self, id: Id) -> bool {
        let shape = self.shapes.get(&self.objects[&id].entity);
        shape.is_some_and(|shape| shape.stands)
    }

    /// The floor near a place where the map holds somebody. `None` if there is none or if the place
    /// is inside of something.
    fn floor_at(&self, place: DVec3) -> Option<DVec3> {
        // Narrower than people: they may stand close to a wall.
        const FEET: Body = Body {
            width: 8.0,
            height: 8.0,
        };
        let from = place + DVec3::Z * f64::from(RISE);
        let way = DVec3::NEG_Z * f64::from(RISE + FALL);
        let hit = self.world.sweep(FEET, from, way)?;
        self.world
            .is_free(FEET, from)
            .then(|| from + way * hit.share)
    }

    /// Does something as if nobody were in the way.
    pub fn without_people<T>(&mut self, act: impl FnOnce(&mut Self) -> T) -> T {
        let people = self.people.iter().filter(|id| !self.is_furniture(**id));
        let people = people.filter_map(|id| self.objects[id].mover);
        let people: Vec<_> = people.filter(|n| self.world.is_solid(*n)).collect();
        people.iter().for_each(|n| self.world.set_solid(*n, false));
        let result = act(self);
        people.iter().for_each(|n| self.world.set_solid(*n, true));
        result
    }

    /// Creates what a template holds. `there` takes the place of the template itself.
    fn spawn(
        &mut self,
        id: Id,
        template: &logic::Template,
        there: Option<DAffine3>,
        activator: Id,
    ) {
        if self.objects.len() + template.entities.len() > MOST_OBJECTS {
            self.warn_of_overload(self.objects[&id].entity);
            return;
        }
        let entities = self.entities.clone();
        // There is only one boat, wherever it has come from, and what the template ties to its own one
        // would hold that.
        let is_boat = |number: &usize| vehicles::is_driven(&entities[*number]);
        let has_boat = self.boats.values().any(|boat| boat.crane.is_none());
        if has_boat && template.entities.iter().any(is_boat) {
            return;
        }
        let shift = there.map_or(DAffine3::IDENTITY, |there| {
            there * self.objects[&id].place.inverse()
        });
        let copies = template.copies(&entities, self.copies + 1);
        self.copies += u32::from(copies.is_some());
        let mut made = Vec::new();
        for (place, &number) in template.entities.iter().enumerate() {
            let copy = copies.as_ref().map(|copies| &copies[place]);
            let entity = copy.unwrap_or(&entities[number]);
            let id = self.create(number, entity, shift * placement::exact(entity));
            made.push((id, entity.name("parentname")));
        }
        for (id, parent) in &made {
            if let Some(parent) = self.find(parent).first().filter(|_| !parent.is_empty()) {
                self.attach(*id, *parent);
            }
        }
        let made: Vec<_> = made.into_iter().map(|(id, _)| id).collect();
        self.settle(&made);
        self.put_down(&made);
        self.fire(id, "OnEntitySpawned", "", activator);
    }

    pub(crate) fn remove(&mut self, id: Id, with_children: bool) {
        if id == PLAYER {
            return;
        }
        let mut doomed = vec![id];
        while let Some(id) = doomed.pop() {
            self.end_gaze(id);
            self.detach(id);
            let children = self.objects.get(&id).map(|object| object.children.clone());
            for child in children.into_iter().flatten() {
                let is_part =
                    matches!(self.objects[&child].kind, Kind::InHand) || self.is_container(child);
                if with_children || is_part {
                    doomed.push(child);
                } else {
                    // Without what held it, it falls.
                    self.take_off(child);
                }
            }
            let Some(object) = self.objects.remove(&id) else {
                continue;
            };
            self.has_new_ladders |= object.is_of_ladder();
            if let Some(mover) = object.mover {
                self.world.remove(mover);
                self.owners.remove(&mover);
            }
            if let Some(body) = object.body {
                self.bodies.remove(body);
                let shape = self.shapes.get(&object.entity);
                let count = shape.map_or(0, |shape| shape.pieces.len());
                self.pieces = self.pieces.saturating_sub(count);
            }
            let shared = self.entities[object.entity].name("globalname");
            self.gone.extend((!shared.is_empty()).then_some(shared));
            self.names.remove(&(object.name, id));
            self.acting.remove(&id);
            self.people.remove(&id);
            self.targets.remove(&id);
            self.things.remove(&id);
            self.barriers.remove(&id);
            self.joints.remove(&id);
            self.magnets.remove(&id);
            self.take_limp_away(id);
            self.items.remove(&id);
            self.debris.remove(&id);
            self.fiery.remove(&id);
            self.pools.remove(&id);
            self.boats.remove(&id);
            self.hooks.remove(&id);
            self.tanks.remove(&id);
            self.burning.remove(&id);
            self.fires.remove(&id);
            self.appearing.remove(&id);
            if let Kind::Joint(mut joint) = object.kind {
                self.unjoin(id, &mut joint);
            }
            self.ending.remove(&id);
            self.leaders.remove(&id);
            self.persons.remove(&id);
            self.release(id);
            self.forget_relations_of(id);
            self.radios.fall_silent(id);
        }
    }

    // Places.

    /// Hangs a thing on another one, where it is seen now. Returns `false` if that cannot be.
    pub(crate) fn attach(&mut self, child: Id, parent: Id) -> bool {
        let mut above = Some(parent);
        while let Some(id) = above {
            if id == child {
                return false;
            }
            above = self
                .objects
                .get(&id)
                .and_then(|o| o.parent)
                .map(|(id, _)| id);
        }
        // The player goes where the player wants.
        if [child, parent].contains(&PLAYER) || !self.objects.contains_key(&parent) {
            return false;
        }
        self.take_off(child);
        let there = self.objects[&parent].place;
        if let Some(object) = self.objects.get_mut(&child) {
            object.parent = Some((parent, there.inverse() * object.place));
            let parent = self.objects.get_mut(&parent);
            parent.expect("it was found above").children.push(child);
        }
        // It goes where the parent goes, and nowhere else.
        self.hang_up(child, true);
        true
    }

    fn detach(&mut self, child: Id) {
        let parent = self.objects.get_mut(&child).and_then(|child| {
            child.point = None;
            child.parent.take()
        });
        if let Some(parent) = parent.and_then(|(id, _)| self.objects.get_mut(&id)) {
            parent.children.retain(|id| *id != child);
            self.hang_up(child, false);
        }
    }

    /// A thing and everything that hangs on it, with their places if it stood at `place`.
    fn family(&self, id: Id, place: DAffine3) -> Vec<(Id, DAffine3)> {
        let mut all = vec![(id, place)];
        let mut next = 0;
        while let Some(&(id, place)) = all.get(next) {
            next += 1;
            for child in &self.objects[&id].children {
                let own = self.objects[child]
                    .parent
                    .map_or(DAffine3::IDENTITY, |p| p.1);
                all.push((*child, place * own));
            }
        }
        all
    }

    fn movers(&self, family: &[(Id, DAffine3)]) -> Vec<(usize, DAffine3)> {
        let mover = |(id, place): &(Id, DAffine3)| Some((self.objects[id].mover?, *place));
        family.iter().filter_map(mover).collect()
    }

    fn take_places(&mut self, family: &[(Id, DAffine3)]) {
        let (first, place) = family[0];
        let parent = self.objects[&first].parent;
        let parent = parent.map(|(id, _)| (id, self.objects[&id].place.inverse() * place));
        for (id, place) in family {
            let object = self.objects.get_mut(id).expect("the family was just found");
            object.place = *place;
            if let Some(body) = object.body.filter(|body| !self.bodies.is_loose(*body)) {
                self.bodies.move_to(body, *place);
            }
            self.has_new_ladders |= object.is_of_ladder();
            self.moved.push(*id);
        }
        self.objects.get_mut(&first).expect("as above").parent = parent;
    }

    /// Puts a thing somewhere at once, whoever is there.
    pub(crate) fn put(&mut self, id: Id, place: DAffine3) {
        let family = self.family(id, place);
        for (mover, place) in self.movers(&family) {
            self.world.put(mover, place);
        }
        self.take_places(&family);
        for (id, place) in family {
            let object = self.objects.get_mut(&id).expect("as above");
            object.before = place;
            if let Some(body) = object.body {
                self.bodies.put(body, place);
            }
        }
    }

    /// Moves a thing together with everything that hangs on it and with the player, if the player
    /// stands there. Returns `false` if the player is in the way: then nothing has moved.
    pub(crate) fn push(
        &mut self,
        id: Id,
        place: DAffine3,
        player: &mut Player,
        unstoppable: bool,
    ) -> bool {
        let mut family = self.family(id, place);
        let riders = self.add_riders(&mut family);
        let movers = self.movers(&family);
        // The player does not get through what others get through.
        let is_moved = self.with_walls_for(Who::Player, |game| {
            player.make_way(&mut game.world, &movers, unstoppable)
        });
        if is_moved {
            self.take_places(&family);
            self.carry(&riders);
        }
        is_moved
    }

    /// Whether its body stops somebody as it looks now.
    pub(crate) fn stops_somebody(&self, id: Id) -> bool {
        let object = &self.objects[&id];
        // A body that has fallen is in nobody's way.
        let is_limp = self.limps.contains_key(&id);
        object.is_visible
            && !is_limp
            && !is_passable(&object.class, self.entities[object.entity].flags())
    }

    pub(crate) fn set_solid(&mut self, id: Id, is_solid: bool) {
        let Some(object) = self.objects.get_mut(&id) else {
            return;
        };
        // What hangs on a point of somebody is in nobody's way.
        object.is_solid = is_solid && object.has_solid_body && object.point.is_none();
        // Loose things meet others whether they stop the player or not.
        if let Some(body) = object.body
            && !self.things.contains(&id)
            && !matches!(object.kind, Kind::Barrier(_))
        {
            let is_solid = object.is_solid;
            let is_carried = self.hangs_on_a_thing(id);
            self.bodies.set_solid(body, is_solid && !is_carried);
        }
        let Some(object) = self.objects.get_mut(&id) else {
            return;
        };
        if let Some(mover) = object.mover {
            if object.is_solid {
                self.appearing.insert(id);
            } else {
                self.appearing.remove(&id);
                self.world.set_solid(mover, false);
            }
        }
    }

    fn make_solid(&mut self, id: Id) {
        if let Some(object) = self.objects.get(&id)
            && let Some(mover) = object.mover
        {
            self.world.set_solid(mover, object.is_solid);
            if let (Kind::Thing(thing), Some(body)) = (&object.kind, object.body) {
                self.bodies.set_groups(body, &thing.loose(), true);
            }
        }
    }

    fn renew_ladders(&mut self) {
        if !std::mem::take(&mut self.has_new_ladders) {
            return;
        }
        let ladder = |(id, object): (&Id, &Object)| match &object.kind {
            Kind::Ladder { ends, is_on: true } => {
                Some(ends.map(|end| object.place.transform_point3(end)))
            }
            Kind::LadderEnd(other) => {
                let is_end = |other: &Id| matches!(self.objects[other].kind, Kind::LadderEnd(_));
                let other = self.find(other).into_iter().find(is_end)?;
                // Both name each other, but there is one ladder.
                let names_back = matches!(&self.objects[&other].kind,
                    Kind::LadderEnd(name) if self.find(name).contains(id));
                (*id < other || !names_back)
                    .then(|| [object.place, self.objects[&other].place].map(|p| p.translation))
            }
            _ => None,
        };
        self.world.ladders = self.objects.iter().filter_map(ladder).collect();
        let objects = self.objects.values();
        let exits = objects.filter(|object| object.class == LADDER_EXIT);
        self.world.ladder_exits = exits.map(|object| object.place.translation).collect();
    }

    /// From 0 to 1. Always the same numbers in a map, so that it can be repeated.
    pub(crate) fn random(&mut self) -> f64 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        (self.random >> 11) as f64 / (1_u64 << 53) as f64
    }

    /// A number between these two.
    pub(crate) fn between(&mut self, [least, most]: [f64; 2]) -> f64 {
        least + (most - least) * self.random()
    }

    /// How many loose things there are, and how many of them move.
    pub fn loose_things(&self) -> [usize; 2] {
        [self.things.len(), self.awake.len()]
    }

    /// What moves now: what it is, where it is and how fast it goes. To find errors.
    pub fn moving_things(&self) -> impl Iterator<Item = (String, DVec3, f64)> {
        self.awake.iter().filter_map(|id| {
            let object = self.objects.get(id)?;
            let speed = self.bodies.velocity(object.body?).length();
            Some((self.label(object.entity), object.place.translation, speed))
        })
    }

    /// Things in the map, signals on their way.
    pub fn counts(&self) -> [usize; 2] {
        [self.objects.len(), self.queue.len()]
    }
}

/// The time of a step, after the start.
fn seconds(step: u64) -> f64 {
    step as f64 * TICK.as_secs_f64()
}

/// The name of a movement and since when it is wanted.
fn told(movement: &Option<(String, u64)>) -> Option<(&str, f64)> {
    let (name, step) = movement.as_ref()?;
    Some((name, seconds(*step)))
}

fn is_quiet(class: &str) -> bool {
    QUIET.iter().any(|start| class.starts_with(start))
}

/// Bits of `spawnflags` that let the player through (3.4, 3.8).
fn is_passable(class: &str, flags: u32) -> bool {
    let bits = match class {
        "func_door" | "func_door_rotating" => 4 | 8,
        "func_tracktrain" => 8,
        "func_rotating" => 64,
        "prop_physics" | "prop_physics_override" | "prop_ragdoll" => 4,
        "func_physbox" => 16_384,
        // The first one only stops things (`map-physics.md`, 1.2).
        "func_clip_vphysics" | "func_water_analog" => return true,
        _ if headwater_world::items::is_item(class) => return true,
        _ => 0,
    };
    flags & bits != 0
}

/// Lowest and highest corner of the map: what the text says, or else the size of the world. Maps put
/// things above that too, so where they start belongs to it.
fn limits(map: &Map) -> [DVec3; 2] {
    /// Room for a thing around its origin.
    const AROUND: f64 = 256.0;
    let point = |point: [f32; 3]| DVec3::from(point.map(f64::from));
    let world = map.entities.first();
    let said = |key: &str| world.and_then(|world| world.numbers::<3>(key)).map(point);
    let own = map.models.first().map(|model| [model.mins, model.maxs]);
    let [min, max] = own.unwrap_or_default().map(point);
    let min = said("world_mins").unwrap_or(min);
    let max = said("world_maxs").unwrap_or(max);
    let loose = map.entities.iter().filter(|e| matter::is_loose(e.class()));
    let places = loose.map(|entity| placement::exact(entity).translation);
    places.fold([min.min(max), min.max(max)], |[min, max], place| {
        [min.min(place - AROUND), max.max(place + AROUND)]
    })
}

/// Pitch and yaw of someone who looks along the x axis of a place.
fn look_of(place: DAffine3) -> [f32; 2] {
    let ahead = place.transform_vector3(DVec3::X);
    let pitch = -ahead.z.atan2(ahead.truncate().length());
    [pitch, ahead.y.atan2(ahead.x)].map(|angle| angle.to_degrees() as f32)
}
