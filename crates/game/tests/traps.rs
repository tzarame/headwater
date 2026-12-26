//! Blades on motors, gas and what lights it, and what tears a blade off:
//! `docs/behaviour/way-ravenholm.md`, section 4.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::DVec3;
use headwater_game::Event;
use headwater_movement::Controls;

use common::{Boxes, IDLE, Play, assert_near};
use fights::*;

type Keys = &'static [(&'static str, &'static str)];

const CROUCH: Controls = Controls {
    crouch: true,
    ..IDLE
};
const CARRIER: &str = "npc_poisonzombie";

/// A blade 160 long and 45 above the floor on its motor, like those of `d1_town_01`.
fn trap(speed: &'static str, cuts: &'static str, more: &[Pairs]) -> Vec<Pairs> {
    let blade = vec![
        ("classname", "prop_physics"),
        ("model", "*1"),
        ("targetname", "blade"),
        ("origin", "0 0 50"),
        ("Damagetype", cuts),
    ];
    let hinge = vec![
        ("classname", "phys_hinge"),
        ("targetname", "hinge"),
        ("origin", "0 0 50"),
        ("hingeaxis", "0 0 60"),
        ("attach1", "blade"),
        ("spawnflags", "1"),
    ];
    let motor = vec![
        ("classname", "phys_motor"),
        ("targetname", "motor"),
        ("origin", "0 0 50"),
        ("axis", "0 0 60"),
        ("attach1", "blade"),
        ("speed", speed),
        ("spinup", "1"),
        ("spawnflags", "3"),
    ];
    [&[blade, hinge, motor], more].concat()
}

fn play_trap(feet: [f64; 3], entities: &[Pairs]) -> Play {
    let blade: Boxes = vec![[[-80.0, -6.0, -5.0], [80.0, 6.0, 5.0]]];
    weighed(feet, Vec::new(), &[(blade, 200.0)], entities)
}

/// A hundred for whoever stands there, not more often than every 0.3 seconds. Whoever creeps passes below
/// it, and slower than 300 degrees a second or without the key it only pushes.
#[test]
fn a_blade_cuts_those_who_stand() {
    let harm = |speed, cuts, controls| {
        let mut play = play_trap([400.0, 0.0, 0.0], &trap(speed, cuts, &[]));
        play.run(controls, 2.0);
        play.game.kit.has_suit = false;
        play.game.kit.health = 1000.0;
        play.player
            .teleport(DVec3::new(50.0, 0.0, 0.1), DVec3::ZERO, &play.game.world);
        blows(&watch(&mut play, controls, 1.0))
    };
    let blows = harm("1200", "1", IDLE);
    assert!(
        !blows.is_empty() && blows.iter().all(|own| own.1 == 100.0),
        "{blows:?}"
    );
    let pauses = blows.windows(2).map(|pair| pair[1].0 - pair[0].0);
    assert!(pauses.fold(1.0, f64::min) > 0.295);
    assert_eq!(harm("1200", "1", CROUCH), []);
    assert_eq!(harm("250", "1", IDLE), []);
    assert_eq!(harm("1200", "0", IDLE), []);
}

/// It does not stop at whoever stands in its way, not even at one who survives the first blow.
#[test]
fn a_blade_goes_on_through_zombies() {
    let zombie = |class, name| {
        let keys = [
            ("targetname", name),
            ("angles", "0 180 0"),
            ("OnDeath", "log,Dead,,0,-1"),
        ];
        thing(class, "0 60 0", &keys)
    };
    for (class, blows) in [("npc_zombie", 1), (CARRIER, 2)] {
        // They do not see the player behind them.
        let own = zombie(class, "it");
        let mut play = play_trap([600.0, 60.0, 0.0], &trap("1200", "1", &[own]));
        let mut harmed = 0;
        let mut health = None;
        let mut slowest = f64::INFINITY;
        for _ in 0..400 {
            let before = play.yaw(1);
            play.wait(0.01);
            if harmed > 0 {
                slowest = slowest.min((play.yaw(1) - before).rem_euclid(360.0));
            }
            let id = play.game.find("it").first().copied();
            let now = id.and_then(|id| play.game.health_left(id));
            harmed += usize::from(now != health && health.is_some());
            health = now;
        }
        assert_eq!((play.count("log.dead()"), harmed), (1, blows), "{class}");
        // 12 degrees in each step, as if nobody was there.
        assert_near(slowest, 12.0, 0.5);
    }
}

/// It tells what has been so for a fifth of a second, once.
#[test]
fn a_sensor_tells_how_fast_a_thing_turns() {
    let sensor = vec![
        ("classname", "point_angularvelocitysensor"),
        ("target", "blade"),
        ("threshold", "1000"),
        ("fireinterval", "0.2"),
        ("OnGreaterThanOrEqualTo", "log,Fast,,0,-1"),
        ("OnGreaterThan", "log,Faster,,0,-1"),
        ("OnLessThan", "log,Slow,,0,-1"),
    ];
    let mut play = play_trap([400.0, 0.0, 0.0], &trap("1200", "1", &[sensor]));
    play.wait(3.0);
    // It turns before anybody sees the map.
    let told =
        |play: &Play| ["log.fast()", "log.faster()", "log.slow()"].map(|own| play.count(own));
    assert_near(play.heard("log.fast()")[0], 0.2, 0.02);
    assert_eq!(told(&play), [1, 1, 0]);
    play.game.signal("blade", "DisableMotion");
    let begun = play.game.time(1.0);
    play.wait(1.0);
    assert_near(play.heard("log.slow()")[0] - begun, 0.2, 0.03);
    assert_eq!(told(&play), [1, 1, 1]);
}

/// `propeller_02` of `d1_town_03`: the hinge breaks, and half a second of 1300 throws it up.
#[test]
fn a_thruster_tears_a_blade_off() {
    let thruster = |flags| {
        vec![
            ("classname", "phys_thruster"),
            ("targetname", "thruster"),
            ("attach1", "blade"),
            ("origin", "0 0 50"),
            ("angles", "-90 0 0"),
            ("force", "1300"),
            ("forcetime", ".5"),
            ("spawnflags", flags),
        ]
    };
    let height = |flags, input: Option<&str>, seconds| {
        let mut play = play_trap([400.0, 0.0, 0.0], &trap("0", "1", &[thruster(flags)]));
        play.wait(0.5);
        for (name, input) in [("motor", "Kill"), ("hinge", "Break")] {
            play.game.signal(name, input);
        }
        input
            .iter()
            .for_each(|input| play.game.signal("thruster", input));
        play.wait(seconds);
        play.shift(1).z
    };
    // 1300 less a gravity of 700 for half a second, and nothing of the joint slows it any more.
    assert_near(height("18", Some("Activate"), 0.5), 75.0, 8.0);
    // After that it flies on, 62 higher.
    assert_near(height("18", Some("Activate"), 1.0), 137.0, 10.0);
    assert!(height("18", None, 0.5) < -20.0);
    // Without bit 16 it counts for 200 kilograms, and without bit 2 it does not push at all.
    assert!(height("2", Some("Activate"), 0.5) < -20.0);
    assert!(height("16", Some("Activate"), 0.5) < -20.0);
}

/// `rail_1_minecar_1` of `d1_town_04` starts below the feet of those who wait before it: whoever is on the
/// rail comes along, also once the cart is as fast as it gets, and between the cart and a wall it waits.
#[test]
fn a_cart_on_its_rail_takes_along_whoever_is_in_its_way() {
    let cart = vec![
        ("classname", "prop_physics"),
        ("model", "*1"),
        ("targetname", "cart"),
        ("origin", "0 0 24"),
    ];
    let slide = vec![
        ("classname", "phys_slideconstraint"),
        ("origin", "0 0 24"),
        ("slideaxis", "900 0 24"),
        ("attach1", "cart"),
        ("spawnflags", "3"),
    ];
    let thruster = vec![
        ("classname", "phys_thruster"),
        ("targetname", "thruster"),
        ("attach1", "cart"),
        ("origin", "0 0 24"),
        ("force", "1000"),
        ("spawnflags", "18"),
    ];
    let after = |feet: [f64; 3], walls: Boxes| {
        let shape: Boxes = vec![[[-40.0, -30.0, -20.0], [40.0, 30.0, 20.0]]];
        let entities = [cart.clone(), slide.clone(), thruster.clone()];
        let mut play = weighed(feet, walls, &[(shape, 400.0)], &entities);
        play.game.signal("thruster", "Activate");
        play.wait(3.0);
        (play.shift(1).x, play.player.feet().x)
    };
    let (alone, _) = after([0.0, 500.0, 0.0], Vec::new());
    assert!(alone > 200.0, "{alone}");
    let before = [70.0, 0.0, 0.0];
    let (way, feet) = after(before, Vec::new());
    assert_near(way, alone, 5.0);
    let half = headwater_movement::PLACEHOLDERS.width / 2.0;
    assert_near(feet, way + 40.0 + half, 0.1);
    let (way, feet) = after(before, vec![[[200.0, -99.0, 0.0], [216.0, 99.0, 99.0]]]);
    assert_near(feet, 200.0 - half, 0.1);
    assert_near(way, feet - half - 40.0, 1.0);
}

/// `rail_1_minecar_1` of `d1_town_04`: along its rail it goes no faster than 250, and free of it faster.
#[test]
fn a_thruster_pulls_a_cart_along_its_rail() {
    let way = |rail: bool| {
        let cart = vec![
            ("classname", "prop_physics"),
            ("model", "*1"),
            ("targetname", "cart"),
            ("origin", "0 0 50"),
        ];
        let thruster = vec![
            ("classname", "phys_thruster"),
            ("targetname", "thruster"),
            ("attach1", "cart"),
            ("origin", "0 0 50"),
            ("force", "1000"),
            ("spawnflags", "18"),
        ];
        let slide = vec![
            ("classname", "phys_slideconstraint"),
            ("origin", "0 0 50"),
            ("slideaxis", "1900 0 50"),
            ("attach1", "cart"),
            ("spawnflags", "3"),
        ];
        let mut entities = vec![cart, thruster];
        entities.extend(rail.then_some(slide));
        let cart: Boxes = vec![[[-40.0, -30.0, -20.0], [40.0, 30.0, 20.0]]];
        let mut play = weighed([0.0, 900.0, 0.0], Vec::new(), &[(cart, 400.0)], &entities);
        play.game.signal("thruster", "Activate");
        play.wait(2.0);
        play.shift(1).x
    };
    // A quarter of a second to get so fast.
    assert_near(way(true), 250.0 * 1.875, 25.0);
    assert!(way(false) > 700.0, "{}", way(false));
}

/// Fires like those of the hall of `d1_town_01`, the source beside the first one, and a sensor.
fn gas(more: &[Pairs]) -> Vec<Pairs> {
    let fire = |origin| {
        thing(
            "env_fire",
            origin,
            &[
                ("targetname", "fires"),
                ("spawnflags", "3"),
                ("ignitionpoint", "10"),
                ("firesize", "80"),
                ("fireattack", ".05"),
                ("damagescale", "1"),
                ("OnIgnited", "log,Lit,,0,-1"),
            ],
        )
    };
    let source = thing(
        "env_firesource",
        "20 0 1",
        &[
            ("targetname", "source"),
            ("fireradius", "45"),
            ("firedamage", "100"),
        ],
    );
    let sensor: Keys = &[
        ("targetname", "sensor"),
        ("fireradius", "39"),
        ("heatlevel", "1"),
        ("OnHeatLevelStart", "log,Hot,,0,-1"),
        ("OnHeatLevelEnd", "log,Cold,,0,-1"),
    ];
    let own = [
        fire("0 0 1"),
        fire("70 0 1"),
        source,
        thing("env_firesensor", "0 30 1", sensor),
    ];
    [&own, more].concat()
}

/// The source makes the first fire hot enough in a tenth of a second, and that one the next.
#[test]
fn gas_burns_once_something_lights_it() {
    let mut play = play([500.0, 0.0, 0.0], Vec::new(), &[], &gas(&[]));
    play.wait(2.0);
    assert_eq!((play.count("log.lit()"), play.count("log.hot()")), (0, 0));
    let begun = play.game.time(1.0);
    play.game.signal("source", "Enable");
    play.wait(3.0);
    let lit = play.heard("log.lit()");
    assert_near(lit[0] - begun, 0.11, 0.021);
    assert_eq!(lit.len(), 2);
    assert_near(play.heard("log.hot()")[0], lit[0], 0.021);
    // Switched off and on it tells that anew.
    play.game.signal("sensor", "Disable");
    play.wait(0.1);
    play.game.signal("sensor", "Enable");
    play.wait(0.1);
    assert_eq!(play.count("log.hot()"), 2);
    // The wheel turns back: all goes out, and stays out as long as the gas is off.
    play.game.signal("fires", "ExtinguishTemporary");
    play.game.signal("fires", "Disable");
    play.wait(1.0);
    assert_eq!(
        (play.game.flames(1.0).count(), play.count("log.cold()")),
        (0, 1)
    );
    // The source is still hot. That does not count for later.
    play.game.signal("source", "Disable");
    play.wait(0.1);
    play.game.signal("fires", "Enable");
    play.wait(1.0);
    assert_eq!(play.game.flames(1.0).count(), 0);
}

/// Something that burns beside a sensor counts like a fire.
#[test]
fn a_sensor_feels_things_that_burn() {
    let more = [thing("npc_zombie", "0 60 1", &[("targetname", "it")])];
    let mut play = play([500.0, 0.0, 0.0], Vec::new(), &[], &gas(&more));
    play.wait(0.5);
    play.game.signal("it", "Ignite");
    play.wait(0.1);
    assert_eq!(play.count("log.hot()"), 1);
}

/// Bit 8 hears bullets where they hit, 32 explosions, and 1 shots where they are fired, and explosions.
/// Nothing counts that is farther away than its reach, and no blow with a club.
#[test]
fn a_microphone_hears_what_its_bits_say() {
    let wall: Boxes = vec![[[300.0, -500.0, 0.0], [310.0, 500.0, 300.0]]];
    let hears = |origin, more: &[(&'static str, &'static str)], what: &str| {
        let own = [("MaxRange", "100"), ("OnHeardSound", "log,Heard,,0,-1")];
        let mine = [
            ("targetname", "mine"),
            ("iMagnitude", "10"),
            ("spawnflags", "1"),
        ];
        let entities = [
            thing("env_microphone", origin, &[&own[..], more].concat()),
            thing("env_explosion", "0 300 50", &mine),
        ];
        let mut play = play([0.0; 3], wall.clone(), &[], &entities);
        let hand = if what == "blow" {
            "weapon_crowbar"
        } else {
            "weapon_pistol"
        };
        play.game.kit.weapons = [(hand.to_owned(), 18)].into();
        play.game.kit.in_hands = Some(hand.to_owned());
        play.wait(1.2);
        if what == "blast" {
            play.game.signal("mine", "Explode");
        } else {
            play.game.wants.attack = true;
        }
        play.wait(0.5);
        play.count("log.heard()")
    };
    let heard = |origin, flags, what| hears(origin, &[("spawnflags", flags)], what);
    let [wall_hit, shooter, between, mine] = ["280 0 50", "-50 0 50", "150 0 60", "0 260 50"];
    // Those in the gas of `d1_town_01`, and the one beside them that hears no bullets.
    assert_eq!(heard(wall_hit, "40", "shot"), 1);
    assert_eq!(heard(shooter, "40", "shot"), 0);
    assert_eq!(heard(between, "40", "shot"), 0);
    assert_eq!(heard(mine, "40", "blast"), 1);
    assert_eq!(heard("0 180 50", "40", "blast"), 0);
    assert_eq!(heard(wall_hit, "32", "shot"), 0);
    assert_eq!(heard(shooter, "32", "shot"), 0);
    assert_eq!(heard(mine, "32", "blast"), 1);
    // Those of `d1_canals_01a`.
    assert_eq!(heard(shooter, "1", "shot"), 1);
    assert_eq!(heard(wall_hit, "1", "shot"), 0);
    assert_eq!(heard(mine, "1", "blast"), 1);
    assert_eq!(heard(shooter, "1", "blow"), 0);
    // A policeman who shoots at the player counts like the player.
    let cop = |flags: &'static str| {
        let own = [
            ("additionalequipment", "weapon_pistol"),
            ("weapondrawn", "1"),
            ("angles", "0 180 0"),
        ];
        let ear = [
            ("MaxRange", "60"),
            ("spawnflags", flags),
            ("OnHeardSound", "log,Heard,,0,-1"),
        ];
        let entities = [
            thing("npc_metropolice", "250 0 1", &own),
            thing("env_microphone", "250 0 40", &ear),
        ];
        let mut play = play([0.0; 3], wall.clone(), &[], &entities);
        play.wait(3.0);
        play.count("log.heard()")
    };
    assert!(cop("1") > 0);
    assert_eq!(cop("40"), 0);
    // One that is off, and one with a speaker.
    let own = [("spawnflags", "40"), ("StartDisabled", "1")];
    assert_eq!(hears(wall_hit, &own, "shot"), 0);
    let own = [("spawnflags", "40"), ("SpeakerName", "speaker")];
    assert_eq!(hears(wall_hit, &own, "shot"), 0);
}

/// What an `env_spark` with these keys does while signals reach it: when it sparks, and how often one hears it.
fn sparks(
    keys: &[(&'static str, &'static str)],
    signals: &[(f64, &str)],
) -> (Vec<(f64, Event)>, usize) {
    let mut own = vec![
        ("classname", "env_spark"),
        ("targetname", "wire"),
        ("origin", "0 0 50"),
        ("angles", "0 90 0"),
    ];
    own.extend(keys);
    let mut play = weighed([400.0, 0.0, 0.0], Vec::new(), &[], &[own]);
    let (mut seen, mut heard) = (Vec::new(), 0);
    for step in 0..300 {
        let time = f64::from(step) / 100.0;
        for (_, input) in signals.iter().filter(|own| (own.0 - time).abs() < 1e-6) {
            play.game.signal("wire", input);
        }
        play.wait(0.01);
        for (_, event) in play.game.events() {
            match event {
                Event::Sparks { .. } => seen.push((time, event.clone())),
                Event::Plays(name) if name == "DoSpark" => heard += 1,
                _ => {}
            }
        }
    }
    (seen, heard)
}

/// `docs/formats/particles.md`, 5.5.
#[test]
fn a_wire_sparks_when_the_map_wants_it() {
    let keys = [
        ("magnitude", "5"),
        ("traillength", "2"),
        ("spawnflags", "640"),
    ];
    let (once, heard) = sparks(&keys, &[(1.0, "SparkOnce")]);
    let [(time, event)] = &once[..] else {
        panic!("{once:?}");
    };
    assert_near(*time, 1.0, 0.03);
    assert_eq!(heard, 1);
    let Event::Sparks {
        place,
        magnitude,
        length,
        shines,
    } = event
    else {
        unreachable!();
    };
    assert_eq!((*magnitude, *length, *shines), (5.0, 2.0, true));
    assert_near(place.translation.z, 50.0, 0.01);
    // Bit 512: to where its angles point.
    assert!(place.matrix3.z_axis.y > 0.99, "{place}");

    // Without a pause of its own one after the other, but never two sounds at once.
    let signals = [(1.0, "StartSpark"), (2.0, "StopSpark")];
    let (all, heard) = sparks(&[], &signals);
    assert!((12..=35).contains(&all.len()), "{}", all.len());
    assert!(all.iter().all(|(time, _)| (0.99..2.03).contains(time)));
    assert_eq!(heard, 2);
    let up = |(_, event): &(f64, Event)| matches!(event, Event::Sparks { place, shines: false, .. } if place.matrix3.z_axis.z > 0.99);
    assert!(all.iter().all(up));

    // From the start, and silent.
    let (all, heard) = sparks(&[("spawnflags", "320"), ("maxdelay", "0.5")], &[]);
    assert!((6..=24).contains(&all.len()) && all[0].0 < 0.03, "{all:?}");
    assert_eq!(heard, 0);
}

/// `fx_fire_field` of `d1_canals_07`: silent until the map wants it, and its points end where one is missing.
#[test]
fn a_field_of_fire_burns_from_its_signal_on() {
    let point = |name: &'static str, origin: &'static str| {
        vec![
            ("classname", "info_target"),
            ("targetname", name),
            ("origin", origin),
        ]
    };
    let field = vec![
        ("classname", "info_particle_system"),
        ("targetname", "field"),
        ("effect_name", "env_fire_small_coverage"),
        ("origin", "0 0 50"),
        ("cpoint1", "a"),
        ("cpoint2", "b"),
        ("cpoint4", "a"),
    ];
    let entities = [field, point("a", "10 0 8"), point("b", "90 0 8")];
    let mut play = weighed([400.0, 0.0, 0.0], Vec::new(), &[], &entities);
    play.wait(0.1);
    assert_eq!(play.game.flames(1.0).count(), 0);
    play.game.signal("field", "Start");
    play.wait(0.05);
    let sources: Vec<_> = play.game.flames(1.0).collect();
    assert_eq!(sources.len(), 1);
    let places: Vec<_> = sources[0].points.iter().map(|point| point.x).collect();
    assert_eq!(places, [10.0, 90.0]);
    play.game.signal("field", "Stop");
    play.wait(0.05);
    assert_eq!(play.game.flames(1.0).count(), 0);
}
