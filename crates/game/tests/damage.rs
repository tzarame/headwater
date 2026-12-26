//! Maps whose entities make no sense: nothing may panic, take forever or fill the memory.

mod common;

use std::collections::HashMap;

use glam::{DVec2, DVec3};
use headwater_formats::graph::Graph;
use headwater_formats::model::Fuel;
use headwater_formats::scenes::{Action, Event};
use headwater_world::arms::Arsenal;
use headwater_world::models::Models;
use headwater_world::objects::{PACKAGE, WALK};
use headwater_world::solid::Solids;
use headwater_world::timing::{Body, Build, Leg, Pace, Scene};
use headwater_world::toughness::Toughness;
use headwater_world::vehicles::{AIRBOAT, Vehicle};

use common::{Play, look, people};
use headwater_formats::bsp::Map;
use headwater_movement::Controls;

const CLASSES: [&str; 73] = [
    "phys_motor",
    "env_fire",
    "env_fire",
    "env_explosion",
    "env_explosion",
    "func_water_analog",
    "func_water_analog",
    "trigger_push",
    "ai_script_conditions",
    "ai_relationship",
    "npc_barnacle",
    "npc_cscanner",
    "npc_headcrab",
    "npc_maker",
    "npc_manhack",
    "npc_metropolice",
    "npc_template_maker",
    "npc_template_maker",
    "npc_zombie",
    "npc_zombie_torso",
    "prop_physics",
    "env_entity_maker",
    "env_global",
    "filter_activator_class",
    "filter_activator_name",
    "filter_multi",
    "func_breakable",
    "func_brush",
    "func_button",
    "func_clip_vphysics",
    "func_door",
    "func_door_rotating",
    "func_ladderendpoint",
    "func_movelinear",
    "func_physbox",
    "func_rotating",
    "func_tracktrain",
    "func_useableladder",
    "light",
    "logic_auto",
    "logic_branch",
    "logic_case",
    "logic_choreographed_scene",
    "logic_compare",
    "logic_relay",
    "logic_timer",
    "math_colorblend",
    "math_counter",
    "math_remap",
    "npc_citizen",
    "momentary_rot_button",
    "path_track",
    "phys_ballsocket",
    "phys_constraint",
    "phys_hinge",
    "phys_lengthconstraint",
    "phys_ragdollconstraint",
    "phys_slideconstraint",
    "phys_spring",
    "point_teleport",
    "point_template",
    "scripted_sequence",
    "trigger_hurt",
    "trigger_look",
    "trigger_multiple",
    "trigger_once",
    "trigger_push",
    "trigger_teleport",
    "ai_goal_actbusy_queue",
    "ai_goal_police",
    "aiscripted_schedule",
    "ai_goal_actbusy",
    "info_node_hint",
];

/// Every second map has little else than things that fall and what they meet.
const LOOSE: [&str; 30] = [
    AIRBOAT,
    AIRBOAT,
    AIRBOAT,
    "func_vehicleclip",
    "phys_motor",
    "phys_motor",
    "func_water_analog",
    "env_fire",
    "env_explosion",
    "func_physbox",
    "func_physbox",
    "func_physbox",
    "func_physbox",
    "func_physbox",
    "func_clip_vphysics",
    "func_door",
    "func_door_rotating",
    "func_tracktrain",
    "item_battery",
    "item_item_crate",
    "npc_citizen",
    "path_track",
    "phys_constraint",
    "phys_hinge",
    "phys_lengthconstraint",
    "phys_ragdollconstraint",
    "phys_slideconstraint",
    "phys_spring",
    "scripted_sequence",
    "weapon_pistol",
];
const MASSES: [f64; 8] = [30.0, 1.0, 1e-30, 1e30, 0.0, -1.0, f64::NAN, f64::INFINITY];

const NAMES: [&str; 8] = ["a", "b", "c", "a*", "!player", "!self", "a b", "!player c"];
const NAME_KEYS: [&str; 34] = [
    "TemplateName",
    "TemplateName",
    "subject",
    "squadname",
    "relationship",
    "DestinationGroup",
    "targetname",
    "target",
    "parentname",
    "filtername",
    "filter01",
    "Filter02",
    "Template01",
    "Template02",
    "EntityTemplate",
    "altpath",
    "landmark",
    "globalstate",
    "globalname",
    "filterclass",
    "attach1",
    "attach2",
    "m_iszEntity",
    "m_iszPlay",
    "m_iszIdle",
    "m_iszPostIdle",
    "m_iszCustomMove",
    "m_iszNextScript",
    "node01",
    "node02",
    "node_exit",
    "goalent",
    "actor",
    "hintactivity",
];

const NUMBERS: [&str; 16] = [
    "0",
    "1",
    "-1",
    "2",
    "5",
    "100",
    "0.001",
    "-90",
    "1e30",
    "-1e30",
    "3e38",
    "nan",
    "inf",
    "",
    "x",
    "99999999999999999999",
];
const NUMBER_KEYS: [&str; 85] = [
    "EnableGun",
    "VehicleLocked",
    "spinup",
    "firesize",
    "fireattack",
    "ignitionpoint",
    "damagescale",
    "iMagnitude",
    "iRadiusOverride",
    "PlayerActorFOV",
    "PlayerActorLOS",
    "PlayerActorProximity",
    "ActorTargetProximity",
    "PlayerTargetFOV",
    "RequiredTime",
    "MaxTimeout",
    "ActorSeePlayer",
    "RestDist",
    "SpawnFrequency",
    "MaxNPCCount",
    "MaxLiveChildren",
    "Radius",
    "sleepstate",
    "wakeradius",
    "wakesquad",
    "disposition",
    "StartActive",
    "startburrowed",
    "speed",
    "wait",
    "lip",
    "distance",
    "movedistance",
    "startspeed",
    "maxspeed",
    "wheels",
    "height",
    "returnspeed",
    "health",
    "min",
    "max",
    "startvalue",
    "RefireTime",
    "LowerRandomBound",
    "UpperRandomBound",
    "UseRandomTime",
    "InitialValue",
    "LookTime",
    "FieldOfView",
    "StartDisabled",
    "Solidity",
    "orientationtype",
    "velocitytype",
    "forceclosed",
    "spawnpos",
    "massscale",
    "inertiascale",
    "notsolid",
    "forcetoenablemotion",
    "damagetoenablemotion",
    "propdata",
    "hingefriction",
    "slidefriction",
    "forcelimit",
    "torquelimit",
    "addlength",
    "length",
    "constant",
    "damping",
    "xmin",
    "xmax",
    "yfriction",
    "zmax",
    "m_fMoveTo",
    "m_flRadius",
    "schedule",
    "policeradius",
    "busysearchrange",
    "rank",
    "in1",
    "in2",
    "out1",
    "out2",
    "inmin",
    "inmax",
];

const PLACES: [&str; 8] = [
    "0 0 0",
    "0 0 64",
    "10 -20 30",
    "300 0 0",
    "0 300 90",
    "1e6 -1e6 1e6",
    "3e38 0 -3e38",
    "1 2",
];
const PLACE_KEYS: [&str; 12] = [
    "axis",
    "pushdir",
    "origin",
    "angles",
    "movedir",
    "point0",
    "point1",
    "ajarangles",
    "hingeaxis",
    "slideaxis",
    "attachpoint",
    "springaxis",
];

const OUTPUTS: [&str; 49] = [
    "PlayerOn",
    "PlayerOff",
    "OnIgnite",
    "OnIgnited",
    "OnExtinguished",
    "OnConditionsSatisfied",
    "OnConditionsTimeout",
    "OnNPCStartedLeavingQueue",
    "OnQueueMoved",
    "OnDeath",
    "OnFoundPlayer",
    "OnSpawnNPC",
    "OnAllSpawnedDead",
    "OnWake",
    "OnTrigger",
    "OnMapSpawn",
    "OnTimer",
    "OnOpen",
    "OnFullyOpen",
    "OnFullyClosed",
    "OnBlockedClosing",
    "OnPressed",
    "OnIn",
    "OnPass",
    "OnUser1",
    "OutValue",
    "OnHitMax",
    "OnCase01",
    "OnBreak",
    "OnStartTouch",
    "Position",
    "OnEntitySpawned",
    "OnMotionEnabled",
    "OnAwakened",
    "OnHealthChanged",
    "OnPhysGunPickup",
    "OnStart",
    "OnTrigger1",
    "OnCompletion",
    "OnBeginSequence",
    "OnEndSequence",
    "OnAnimationDone",
    "OnScriptEvent01",
    "OnNPCLeftQueue",
    "OnFirstWarning",
    "OnStunnedPlayer",
    "OnNPCStartedBusy",
    "OnNPCFinishedBusy",
    "OutColor",
];
const INPUTS: [&str; 76] = [
    "EnableGun",
    "Lock",
    "Unlock",
    "ExitVehicle",
    "Ignite",
    "Ignite",
    "IgniteLifetime",
    "StartFire",
    "Extinguish",
    "Explode",
    "GiveWeapon",
    "Spawn",
    "SpawnNPCInRadius",
    "SetHealth",
    "Wake",
    "SetRelationship",
    "ApplyRelationship",
    "RevertRelationship",
    "DropTongue",
    "Unpack",
    "SetMaxLiveChildren",
    "Trigger",
    "Open",
    "Close",
    "Toggle",
    "Enable",
    "Disable",
    "Kill",
    "KillHierarchy",
    "SetParent",
    "ClearParent",
    "FireUser1",
    "ForceSpawn",
    "Teleport",
    "StartForward",
    "StartBackward",
    "Reverse",
    "SetSpeed",
    "SetSpeedReal",
    "Resume",
    "Start",
    "StopAtStartPos",
    "SetPosition",
    "Add",
    "Multiply",
    "SetValue",
    "InValue",
    "PickRandom",
    "Press",
    "Break",
    "CancelPending",
    "EnableAlternatePath",
    "SetRotationDistance",
    "EnableMotion",
    "DisableMotion",
    "Wake",
    "Sleep",
    "SetHealth",
    "TurnOn",
    "TurnOff",
    "Pause",
    "Cancel",
    "BeginSequence",
    "CancelSequence",
    "SetAnimation",
    "MoveToPosition",
    "SetParentAttachment",
    "ForceNPCToActBusy",
    "MoveQueueUp",
    "PlayerStartedBlocking",
    "SetPoliceGoal",
    "StartSchedule",
    "Activate",
    "Deactivate",
    "ForceThisNPCToActBusy",
    "ForceThisNPCToLeave",
];

/// Movements of enemies, and what happens in them.
const MOVEMENTS: [&str; 6] = [
    "walk",
    "attacka",
    "attack_player",
    "jumpattack_broadcast",
    "fly",
    "idle01",
];
const BLOWS: [&str; 3] = [
    "ae_zombie_attack_both",
    "ae_barnacle_bite",
    "ae_headcrab_jumpattack",
];

/// So many maps with 40 things each. 8000 of them found nothing either.
const MAPS: usize = 40;

/// Equal numbers for equal seeds.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % limit
    }

    fn pick(&mut self, list: &[&'static str]) -> &'static str {
        list[self.below(list.len())]
    }
}

fn entity(random: &mut Random, classes: &[&'static str]) -> Vec<(&'static str, String)> {
    let mut pairs = vec![("classname", random.pick(classes).to_owned())];
    // Most things need these to do anything at all.
    pairs.push(("targetname", random.pick(&NAMES[..3]).to_owned()));
    pairs.push(("spawnflags", (random.below(1 << 18)).to_string()));
    // Few numbers mean anything here.
    pairs.push((
        "hinttype",
        random.pick(&["12", "12", "903", "1"]).to_owned(),
    ));
    let weapon = random.pick(&["weapon_stunstick", "0"]);
    pairs.push(("additionalequipment", weapon.to_owned()));
    if random.below(4) > 0 {
        pairs.push(("model", format!("*{}", 1 + random.below(3))));
    }
    for _ in 0..random.below(9) {
        pairs.push(match random.below(3) {
            0 => (random.pick(&NAME_KEYS), random.pick(&NAMES).to_owned()),
            1 => (random.pick(&NUMBER_KEYS), random.pick(&NUMBERS).to_owned()),
            _ => (random.pick(&PLACE_KEYS), random.pick(&PLACES).to_owned()),
        });
    }
    for _ in 0..random.below(5) {
        let parameter = match random.below(2) {
            0 => random.pick(&NAMES),
            _ => random.pick(&NUMBERS),
        };
        let delay = random.pick(&["0", "0", "0.01", "0.3", "1e30"]);
        let times = random.pick(&["-1", "-1", "1", "0"]);
        let (target, input) = (random.pick(&NAMES), random.pick(&INPUTS));
        let value = format!("{target},{input},{parameter},{delay},{times}");
        pairs.push((random.pick(&OUTPUTS), value));
    }
    pairs
}

/// Whatever a damaged file can give.
fn scene(random: &mut Random) -> Scene {
    let time = |random: &mut Random| [0.0, 0.01, 0.3, 1.0, 3600.0][random.below(5)];
    let events = (0..random.below(20)).map(|_| {
        let name = random.pick(&NAMES).to_owned();
        let start = time(random);
        let action = match random.below(12) {
            0 => Action::Signal(1),
            1 => Action::End,
            2 => Action::Pause([None, Some(time(random))][random.below(2)]),
            3 => Action::Loop {
                to: time(random),
                times: [None, Some(0), Some(3)][random.below(3)],
            },
            4 | 5 => Action::Walk {
                to: name,
                how: random.pick(&NAMES).to_owned(),
                distance: [0.0, 40.0, 1e30][random.below(3)],
            },
            6 => Action::Face(name),
            7 => Action::Look(name),
            8 => Action::Sequence(name),
            9 => Action::Gesture {
                name,
                tags: vec![[0.5, 0.2], [0.5, 1.0]],
            },
            10 => Action::Speak {
                sound: name.clone(),
                volume: String::new(),
                caption: name,
            },
            _ => Action::Other(99),
        };
        Event {
            actor: Some(random.below(4)).filter(|actor| *actor < 3),
            start,
            end: [None, Some(start + time(random))][random.below(2)],
            ramp: [vec![], vec![[0.1, 1.0]], vec![[0.0, 0.5], [5.0, 0.0]]][random.below(3)].clone(),
            holds: random.below(3) > 0,
            action,
        }
    });
    let mut events: Vec<_> = events.collect();
    events.sort_by(|a, b| a.start.total_cmp(&b.start));
    Scene {
        length: time(random),
        actors: (0..3).map(|_| random.pick(&NAMES).to_owned()).collect(),
        events,
        damage: None,
    }
}

fn pace(random: &mut Random) -> Pace {
    Pace {
        seconds: [0.0, 0.001, 0.2, 1e30][random.below(4)],
        loops: random.below(2) == 0,
        speed: [0.0, 1e-9, 50.0, 1e30][random.below(4)],
        sideways: vec![
            DVec2::X * [0.0, 50.0, 1e30][random.below(3)];
            [0, 1, 2, 9][random.below(4)]
        ],
        first_step: random.below(2) as f64 / 3.0,
        fades: [[0.0, 0.2, 60.0][random.below(3)]; 2],
        path: (0..random.below(3))
            .map(|n| Leg {
                until: [0.0, 0.5, 1.0][n],
                speeds: [[0.0, 1.0][random.below(2)], 0.0],
                place: DVec3::X * [0.0, 30.0, 1e6][random.below(3)],
                turn: [0.0, 90.0, 1e6][random.below(3)],
            })
            .collect(),
        signals: (0..random.below(4))
            .map(|_| {
                (
                    [0.0, 0.3, 1.0, 1e9][random.below(4)],
                    random.below(10) as u8,
                )
            })
            .collect(),
        hits: vec![random.below(3) as f64 / 2.0; random.below(3)],
        gets: [None, Some(0.5)][random.below(2)],
        sounds: vec![(random.below(3) as f64 / 2.0, "test.bang".to_owned()); random.below(3)],
        events: vec![(
            [0.0, 0.1, 1e30][random.below(3)],
            BLOWS[random.below(3)].to_owned(),
        )],
        bodies: [None, Some(Vec::new().into())][random.below(2)].clone(),
    }
}

/// Its numbers are checked when they are read, but the ways in and out can take any time.
fn vehicle(random: &mut Random) -> Vehicle {
    let mut vehicle = Vehicle {
        mass: [50.0, 500.0, 5000.0][random.below(3)],
        top_speed: [[17.6, 598.0, 3520.0][random.below(3)]; 2],
        steering: [[0.1, 8.0, 100.0][random.below(3)]; 3],
        ..Vehicle::default()
    };
    let ways = [&mut vehicle.enters, &mut vehicle.exits];
    for way in ways.into_iter().flatten() {
        way.seconds = [0.0, 0.1, 60.0][random.below(3)];
        way.eyes.truncate(1 + random.below(2));
    }
    vehicle
}

#[test]
fn entities_that_make_no_sense_do_no_harm() {
    let models = [
        vec![[[-20.0, -20.0, 0.0], [20.0, 20.0, 40.0]]],
        vec![[[-100.0, -100.0, 0.0], [100.0, 100.0, 90.0]]],
        vec![[[-4.0, -40.0, 0.0], [4.0, 40.0, 100.0]]],
    ];
    let mut random = Random(0x2545_f491_4f6c_dd1d);
    let mut told = 0;
    let mut fallen = 0;
    let mut burnt = 0;
    let mut ridden = 0;
    for number in 0..MAPS {
        let classes = [&CLASSES[..], &LOOSE][number % 2];
        let entities: Vec<_> = (0..40).map(|_| entity(&mut random, classes)).collect();
        let text: Vec<Vec<(&str, &str)>> = entities
            .iter()
            .map(|pairs| {
                pairs
                    .iter()
                    .map(|(key, value)| (*key, value.as_str()))
                    .collect()
            })
            .collect();
        let text: Vec<&[(&str, &str)]> = text.iter().map(Vec::as_slice).collect();
        let mut boxes = vec![vec![common::floor()]];
        boxes.extend(models.iter().cloned());
        let mut file = headwater_test_game::map_of_boxes(&boxes, &common::text(&text));
        let mass = |n: usize, random: &mut Random| (n as i32, MASSES[random.below(8)], "wood");
        file.weigh(&[1, 2, 3].map(|n| mass(n, &mut random)));
        let mut map = Map::read(&file.encode()).unwrap();
        // Half of them are flooded, more or less, and the file tells nonsense about the surface.
        let surface = [60.0, 1e30, -1e30, f32::NAN, f32::INFINITY][random.below(5)];
        let mut water = [0; 12];
        water[..4].copy_from_slice(&f32::to_le_bytes(surface));
        map.leaf_water.push(water);
        for leaf in map.leaves.iter_mut().filter(|_| number % 4 > 1) {
            leaf.contents |= [0x20, 0x20, 0][random.below(3)];
            leaf.water = [None, Some(0), Some(7)][random.below(3)];
        }
        let mut solids = Solids::new(&map, &Models::default());
        solids.entities.extend(people(&map));
        for (entity, _) in map.entities.iter().enumerate() {
            if map.entities[entity].class() == AIRBOAT.as_bytes() {
                solids.vehicles.insert(entity, vehicle(&mut random).into());
            }
        }
        let mut play = Play::of_solids(map, solids, [0.0, -150.0, 0.0]);
        play.game.is_traced = false;
        let mut toughness = HashMap::new();
        for entity in 0..40 {
            let mut number = || [0.0, 1.0, 120.0, 1e30][random.below(4)];
            let [health, damage, radius] = [(); 3].map(|()| number());
            let own = Toughness {
                health,
                bursts: [damage, radius],
                fuel: Fuel {
                    burns: random.below(2) == 0,
                    resists_blasts: random.below(2) == 0,
                    ignites_at_half: random.below(2) == 0,
                },
                ..Toughness::default()
            };
            toughness.insert(entity, own);
            let scene = scene(&mut random).into();
            play.game.timing.scenes.insert(entity, scene);
            if random.below(3) > 0 {
                play.game.timing.people.insert(entity, Build::default());
            }
            if random.below(3) > 0 {
                let mut body = Body::default();
                body.holds = ["a", "b", PACKAGE].map(str::to_owned).to_vec();
                play.game.timing.bodies.insert(entity, body);
            }
            let names = NAMES.iter().chain(&MOVEMENTS);
            let paces = names.map(|name| ((*name).to_owned(), pace(&mut random)));
            let paces: Vec<_> = paces.collect();
            let paces = paces
                .into_iter()
                .chain([(WALK.to_owned(), pace(&mut random))]);
            play.game.timing.movements.insert(entity, paces.collect());
        }
        let arms = Arsenal {
            toughness,
            ..Arsenal::default()
        };
        play.game.arms = arms.into();
        let nodes = (0..random.below(6)).map(|_| {
            let mut number = || [0.0, -300.0, 700.0, 1e6][random.below(4)];
            Some([number(), number(), 1.0])
        });
        let nodes: Vec<_> = nodes.collect();
        let links = (0..nodes.len()).map(|n| [n, (n * 3 + 1) % nodes.len()]);
        play.game.timing.graph = Some(Graph {
            links: links.collect(),
            nodes,
        });
        for step in 0..200 {
            let yaw = (step / 40 * 100) as f32;
            // `step` checks that the player is not inside of anything.
            let up = [0.0, 1.0, -1.0][step / 30 % 3];
            let controls = Controls {
                up,
                ..look(0.0, yaw, 1.0)
            };
            play.step(controls, step % 20 < 10);
            assert!(play.player.feet().is_finite());
            assert!(play.game.placed(0.5).all(|thing| {
                let stance = thing.stance.iter();
                let shares = stance.flat_map(|stance| {
                    let layers = stance
                        .layers
                        .iter()
                        .flat_map(|show| [show.time, show.share]);
                    layers
                        .chain(stance.looks.iter().map(|look| look.1))
                        .collect::<Vec<_>>()
                });
                !thing.origin.is_nan() && shares.into_iter().all(|v| (0.0..=1.0).contains(&v))
            }));
            let flames = play.game.flames(0.5);
            let burning = flames.inspect(|own| assert!(own.place.is_finite()));
            burnt += burning.count();
            ridden += usize::from(play.game.ridden().is_some());
            if step % 50 == 20 {
                play.game.wants.attack = true;
            }
        }
        let [things, signals] = play.game.counts();
        assert!(things <= 16_384 && signals <= 65_536);
        told += play.notes_with("").len();
        fallen += play.game.loose_things()[0];
    }
    // They did do something.
    let all = [told, fallen, burnt, ridden];
    assert!(all.iter().all(|count| *count > MAPS), "{all:?}");
}
