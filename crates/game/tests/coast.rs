//! The bridge and its control room, way-coast.md, 3.5–7.

mod common;
#[path = "common/fights.rs"]
mod fights;

use common::{IDLE, Play, floor, text, walk};
use fights::{thing, weighed};
use headwater_formats::bsp::Map;
use headwater_test_game::map_of_boxes;

#[test]
fn only_the_hand_and_the_gravity_gun_reach_through_the_field() {
    for by_gun in [false, true] {
        for (flags, wall, reaches) in [("0", false, false), ("2", true, false), ("2", false, true)]
        {
            let field = thing(
                "func_brush",
                "0 0 0",
                &[
                    ("targetname", "field"),
                    ("model", "*1"),
                    ("spawnflags", flags),
                ],
            );
            let plug = thing(
                "func_physbox",
                "100 0 64",
                &[
                    ("model", "*2"),
                    ("spawnflags", "688128"),
                    ("OnPlayerUse", "field,Disable,,0,1"),
                    ("OnPhysGunPickup", "field,Disable,,0,1"),
                ],
            );
            let barrier = vec![[[40.0, -64.0, 0.0], [42.0, 64.0, 128.0]]];
            let cube = vec![[[-5.0; 3], [5.0; 3]]];
            let walls = if wall {
                vec![[[60.0, -64.0, 0.0], [62.0, 64.0, 128.0]]]
            } else {
                vec![]
            };
            let mut play = weighed(
                [0.0; 3],
                walls,
                &[(barrier, 100.0), (cube, 5.0)],
                &[field, plug],
            );
            let gun = "weapon_physcannon";
            play.game.kit.weapons.insert(gun.into(), 0);
            play.game.kit.in_hands = Some(gun.into());
            play.run(walk(0.0), 1.0).wait(0.2);
            assert!((23.0..25.0).contains(&play.player.feet().x));
            play.game.wants.attack2 = by_gun;
            play.step(IDLE, !by_gun);
            play.wait(0.1);
            assert_eq!(
                play.count("field.disable()"),
                usize::from(reaches),
                "gun {by_gun}, flags {flags}, wall {wall}"
            );
            assert_eq!(play.game.is_holding(), reaches && by_gun);
            play.run(walk(0.0), 0.35);
            assert_eq!(play.player.feet().x > 45.0, reaches);
        }
    }
}

#[test]
fn the_button_opens_both_fields_only_on_the_way_back() {
    for pressed in [false, true] {
        let landmark = &[
            ("classname", "info_landmark"),
            ("targetname", "landmark_d2_coast_07-08"),
            ("origin", "0 0 0"),
        ];
        let button = &[
            ("classname", "func_button"),
            ("model", "*1"),
            ("spawnflags", "1025"),
            ("OnPressed", "gate,TurnOn,,0,1"),
        ];
        let global = &[
            ("classname", "env_global"),
            ("targetname", "gate"),
            ("globalstate", "bridge_gate_open"),
        ];
        let exit = &[
            ("classname", "trigger_changelevel"),
            ("model", "*2"),
            ("map", "d2_coast_07"),
            ("landmark", "landmark_d2_coast_07-08"),
        ];
        let key = vec![[[50.0, -10.0, 40.0], [54.0, 10.0, 80.0]]];
        let out = vec![[[-150.0, -100.0, 0.0], [-100.0, 100.0, 100.0]]];
        let mut play = Play::new(
            [0.0; 3],
            vec![],
            &[key, out],
            &[landmark, button, global, exit],
        );
        if pressed {
            play.press(0.0, 0.0);
        }
        play.run(walk(180.0), 1.0);
        let one = &[
            ("classname", "func_brush"),
            ("model", "*1"),
            ("targetname", "bridge_field_02"),
        ];
        let two = &[
            ("classname", "func_brush"),
            ("model", "*2"),
            ("targetname", "bridge_field_02"),
        ];
        let field = |x| vec![[[x, -80.0, 0.0], [x + 2.0, 80.0, 128.0]]];
        let file = map_of_boxes(
            &[vec![floor()], field(50.0), field(200.0)],
            &text(&[landmark, one, two]),
        );
        let mut map = Map::read(&file.encode()).unwrap();
        map.name = "d2_coast_07".into();
        play.go_on(map).unwrap();
        play.run(walk(0.0), 3.0);
        assert_eq!(play.notes_with("З1").len(), usize::from(pressed));
        assert_eq!(play.player.feet().x > 230.0, pressed);
    }
}

#[test]
fn the_collapse_only_kills_whoever_is_under_it() {
    let hurt = &[
        ("classname", "trigger_hurt"),
        ("targetname", "collapse"),
        ("model", "*1"),
        ("damage", "1000"),
        ("spawnflags", "1"),
        ("StartDisabled", "1"),
    ];
    let rockfall = &[
        ("classname", "logic_auto"),
        ("OnMapSpawn", "collapse,Enable,,0.1,1"),
        ("OnMapSpawn", "collapse,Disable,,0.3,1"),
    ];
    let under = vec![[[-186.0, -89.0, 0.0], [0.0, 89.0, 144.0]]];
    for (x, dies) in [(-90.0, true), (25.0, false)] {
        let mut play = Play::new(
            [x, 0.0, 0.0],
            vec![],
            std::slice::from_ref(&under),
            &[hurt, rockfall],
        );
        play.wait(0.5);
        assert_eq!(play.game.is_dead(), dies);
    }
}

/// The batteries of `d2_coast_09`: whatever falls into the sea comes back to where it lay, each time. Here it
/// lies in the air, so it falls again and again.
#[test]
fn a_battery_comes_back_from_the_sea() {
    let battery = [
        ("model", "*1"),
        ("targetname", "battery1"),
        ("OnUser1", "spawner,ForceSpawn,,0,-1"),
        ("OnUser1", "!self,Kill,,0.1,-1"),
    ];
    let spawner = [
        ("targetname", "spawner"),
        ("Template01", "battery1"),
        ("spawnflags", "2"),
    ];
    let filter = [("targetname", "is_battery"), ("filtername", "battery*")];
    let sea = [
        ("model", "*2"),
        ("wait", "1"),
        ("spawnflags", "8"),
        ("filtername", "is_battery"),
        ("OnTrigger", "!activator,FireUser1,,0,-1"),
    ];
    let entities = [
        thing("func_physbox", "0 0 0", &battery),
        thing("point_template", "0 0 0", &spawner),
        thing("filter_activator_name", "0 0 0", &filter),
        thing("trigger_multiple", "0 0 0", &sea),
        vec![
            ("classname", "logic_auto"),
            ("OnMapSpawn", "spawner,ForceSpawn,,0,-1"),
        ],
    ];
    let cube = vec![[[-5.0, -5.0, 200.0], [5.0, 5.0, 210.0]]];
    let water = vec![[[-400.0, -400.0, 0.0], [400.0, 400.0, 40.0]]];
    let models = [(cube, 10.0), (water, 0.0)];
    let mut play = weighed([900.0, 0.0, 0.0], Vec::new(), &models, &entities);
    let mut before = f64::INFINITY;
    let mut returns = 0;
    for _ in 0..600 {
        play.wait(0.01);
        let all = play.game.find("battery1");
        // The new one is there a little before the old one is gone.
        assert!((1..=2).contains(&all.len()), "{all:?}");
        let newest = play.game.whereabouts(all[all.len() - 1]).unwrap();
        let height = newest.bounds[0].z;
        if height > before + 50.0 {
            returns += 1;
            assert!((195.0..=200.1).contains(&height), "{height}");
        }
        before = height;
    }
    assert!((3..12).contains(&returns), "{returns}");
}
