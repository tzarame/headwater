//! A vortigaunt charges the suit: `docs/behaviour/acting.md`, 7.10.

mod common;
#[path = "common/stage.rs"]
mod stage;

use common::{Boxes, IDLE, Play, assert_near, look, walk};
use headwater_game::Event;
use headwater_world::charging::{CHARGES, ENDS, STARTS};
use headwater_world::items::add_patterns;
use headwater_world::timing::Pace;
use stage::{Pairs, Stage, auto, citizen, script};

const DONE: &str = "log.done()";

/// A vortigaunt who looks away from the player, 100 units ahead, and is told to charge after a
/// second. The movements take 2, 1 and 1 seconds.
fn play(walls: Boxes, armor: f64, more: &[Pairs]) -> Play {
    play_with("0", walls, armor, more)
}

/// The same with this for `ArmorRechargeEnabled`.
fn play_with(allowed: &'static str, walls: Boxes, armor: f64, more: &[Pairs]) -> Play {
    let mut own = citizen("vort", "100 0 0");
    own[0].1 = "npc_vortigaunt";
    own.push(("OnFinishedChargingTarget", "log,Done,,0,-1"));
    own.push(("ArmorRechargeEnabled", allowed));
    let signals = auto(&["vort,ChargeTarget,!player,1,-1"]);
    let entities = [&[signals, own][..], more].concat();
    let stage = Stage {
        feet: [0.0; 3],
        walls,
        can_act: true,
        ..Stage::default()
    };
    let mut map = stage.map(&entities);
    add_patterns(&mut map);
    let mut play = Play::with_map(map, [0.0; 3], common::people, true);
    play.game.timing = stage.timing(&entities);
    let pace = |seconds, loops, events: &[(f64, &str)]| Pace {
        seconds,
        loops,
        fades: [0.1; 2],
        events: events.iter().map(|(t, e)| (*t, (*e).to_owned())).collect(),
        ..Pace::default()
    };
    let start = [
        (0.25, "ae_vortigaunt_heal_startglow"),
        (0.5, "ae_vortigaunt_heal_startsound"),
    ];
    let own = play.game.timing.movements.get_mut(&2).unwrap();
    own.insert(STARTS.to_owned(), pace(2.0, false, &start));
    let beams = [(0.1, "ae_vortigaunt_heal_startbeams")];
    own.insert(CHARGES.to_owned(), pace(1.0, true, &beams));
    own.insert(ENDS.to_owned(), pace(1.0, false, &[]));
    play.game.kit.has_suit = true;
    play.game.kit.armor = armor;
    play
}

fn shown(play: &Play) -> Vec<String> {
    let stance = play.seen(2)[0].stance.clone().unwrap();
    let layers = stance.layers.iter().filter(|show| show.share > 0.5);
    layers.map(|show| show.name.to_owned()).collect()
}

/// How many beams and glows are seen. They are the last things of the map, by turns.
fn lights(play: &Play) -> [usize; 2] {
    let last = play.game.things().map(|(_, entity)| entity).max().unwrap();
    let count = |all: [usize; 2]| all.iter().map(|entity| play.seen(*entity).len()).sum();
    [count([last - 2, last]), count([last - 3, last - 1])]
}

#[test]
fn an_empty_suit_gets_thirty_units() {
    let mut play = play(Vec::new(), 0.0, &[]);
    let mut heard = Vec::new();
    let mut listen = |play: &mut Play, seconds: f64| {
        for _ in 0..(seconds * 100.0) as usize {
            play.wait(0.01);
            heard.extend(
                play.game
                    .events()
                    .iter()
                    .filter_map(|(_, event)| match event {
                        Event::Hums(name) => Some(format!("+{name}")),
                        Event::Plays(name) => Some(name.clone()),
                        Event::Quiet(name) => Some(format!("-{name}")),
                        _ => None,
                    }),
            );
        }
    };
    // It turns to the player first.
    listen(&mut play, 1.5);
    let turned = play.yaw(2).abs();
    assert!((1.0..179.0).contains(&turned), "{turned}");
    assert_eq!(lights(&play), [0, 0]);
    listen(&mut play, 2.0);
    assert_near(play.yaw(2).abs(), 180.0, 0.01);
    assert_eq!(
        (shown(&play), lights(&play)),
        (vec![STARTS.to_owned()], [0, 2])
    );
    assert_eq!(play.game.kit.armor, 0.0);
    listen(&mut play, 2.0);
    assert_eq!(
        (shown(&play), lights(&play)),
        (vec![CHARGES.to_owned()], [2, 2])
    );
    let armor = play.game.kit.armor;
    assert!(
        (5.0..29.0).contains(&armor) && play.count(DONE) == 0,
        "{armor}"
    );
    listen(&mut play, 3.0);
    // The turn takes a second.
    let done = play.heard(DONE);
    assert!(done.len() == 1 && (6.9..7.1).contains(&done[0]), "{done:?}");
    assert_eq!((play.game.kit.armor, lights(&play)), (30.0, [0, 0]));
    listen(&mut play, 20.0);
    assert_eq!((play.game.kit.armor, play.count(DONE)), (30.0, 1));
    assert_eq!(shown(&play), Vec::<String>::new());
    let own = heard.iter().filter(|name| name.contains("Vortigaunt"));
    let own: Vec<_> = own
        .map(|name| name.replace("NPC_Vortigaunt.", ""))
        .collect();
    let all = [
        "+StartHealLoop",
        "SuitOn",
        "+SuitCharge",
        "-StartHealLoop",
        "-SuitCharge",
    ];
    assert_eq!(own, all);
}

#[test]
fn a_full_suit_is_an_end_too() {
    let mut nearly = play(Vec::new(), 90.0, &[]);
    nearly.wait(8.0);
    assert_eq!((nearly.game.kit.armor, nearly.count(DONE)), (100.0, 1));
    let mut full = play(Vec::new(), 100.0, &[]);
    full.wait(8.0);
    assert_eq!((full.game.kit.armor, full.count(DONE)), (100.0, 1));
    assert!(full.heard(DONE)[0] < nearly.heard(DONE)[0] - 0.8);
    let mut bare = play(Vec::new(), 0.0, &[]);
    bare.game.kit.has_suit = false;
    bare.wait(8.0);
    assert_eq!((bare.game.kit.armor, bare.heard(DONE)), (0.0, vec![1.0]));
}

/// A map waits for the end, whatever the player does.
#[test]
fn nobody_can_hold_it_up() {
    // Too far away.
    let mut far = play(Vec::new(), 0.0, &[]);
    far.run(walk(180.0), 1.0);
    far.wait(25.0);
    assert!(far.player.feet().x < -100.0);
    assert_eq!((far.game.kit.armor, far.heard(DONE)), (0.0, vec![21.0]));
    // Behind a wall.
    let wall = vec![[[50.0, -300.0, 0.0], [60.0, 300.0, 200.0]]];
    let mut hidden = play(wall, 0.0, &[]);
    hidden.wait(25.0);
    assert_eq!(
        (hidden.game.kit.armor, hidden.heard(DONE)),
        (0.0, vec![21.0])
    );
    // Away for a while.
    let mut back = play(Vec::new(), 0.0, &[]);
    back.run(walk(180.0), 1.0).wait(7.0);
    assert_eq!((back.game.kit.armor, back.count(DONE)), (0.0, 0));
    back.run(walk(0.0), 1.0).wait(5.0);
    assert_eq!((back.game.kit.armor, back.count(DONE)), (30.0, 1));
    // Somebody else leads the vortigaunt away.
    // Not far enough for the charge to end by itself.
    let act = script("act", "vort", "60 80 0", &[]);
    let begin = auto(&["act,BeginSequence,,4,-1"]);
    let mut led = play(Vec::new(), 0.0, &[act, begin]);
    led.wait(25.0);
    assert_eq!((led.count("log.end()"), lights(&led)), (1, [0, 0]));
    assert_eq!(led.heard(DONE), [21.0]);
    assert!(led.game.kit.armor < 5.0, "{}", led.game.kit.armor);
    // A second signal ends the first one.
    let again = auto(&["vort,ChargeTarget,!player,3,-1"]);
    let mut twice = play(Vec::new(), 0.0, &[again]);
    twice.wait(25.0);
    assert_eq!((twice.count(DONE), twice.game.kit.armor), (2, 30.0));
}

/// `ArmorRechargeEnabled` is off until the map says something else.
#[test]
fn one_can_ask_for_it() {
    let press = |play: &mut Play| {
        play.step(IDLE, true);
        play.wait(8.0);
        (play.game.kit.armor, play.count(DONE))
    };
    let mut play = play(
        Vec::new(),
        100.0,
        &[auto(&["vort,EnableArmorRecharge,,15,-1"])],
    );
    // What the map asks for comes first.
    play.wait(6.0);
    play.run(walk(0.0), 0.4);
    assert_eq!(play.count(DONE), 1);
    play.game.kit.armor = 0.0;
    assert_eq!(press(&mut play), (0.0, 1));
    play.wait(1.0);
    assert_eq!(press(&mut play), (30.0, 2));

    // Not while the map leads them (7.11).
    let led = auto(&["vort,StartScripting,,0,-1", "vort,StopScripting,,16,-1"]);
    let mut play = play_with("1", Vec::new(), 100.0, &[led]);
    play.wait(6.0).run(walk(0.0), 0.4);
    play.game.kit.armor = 0.0;
    assert_eq!(press(&mut play), (0.0, 1));
    play.wait(2.0);
    // To ask again meanwhile changes nothing.
    play.step(IDLE, true);
    play.wait(1.0);
    assert_eq!(press(&mut play), (30.0, 2));
}

/// The way out of `d1_canals_01`: two scripts have one name, one for somebody and one for the door,
/// and what stops the player goes away a while after they begin.
#[test]
fn two_scripts_with_one_name_open_the_way() {
    let mut door = citizen("door", "300 0 0");
    door[0].1 = "npc_furniture";
    let begin = "clip,Disable,,3,-1";
    let mut own = citizen("vort", "100 0 0");
    own[0].1 = "npc_vortigaunt";
    own.push(("OnFinishedChargingTarget", "open,BeginSequence,,0.5,-1"));
    let clip = [
        ("classname", "func_brush"),
        ("model", "*1"),
        ("targetname", "clip"),
    ];
    let entities = [
        auto(&["vort,ChargeTarget,!player,0,-1"]),
        own,
        citizen("ann", "300 200 0"),
        door,
        script("open", "ann", "250 200 0", &[("OnBeginSequence", begin)]),
        script(
            "open",
            "door",
            "0 0 0",
            &[("m_fMoveTo", "0"), ("m_iszPlay", "sit")],
        ),
        clip.to_vec(),
    ];
    let mut play = Stage {
        feet: [0.0; 3],
        models: vec![vec![[[-60.0, -300.0, 0.0], [-50.0, 300.0, 200.0]]]],
        can_act: true,
        ..Stage::default()
    }
    .play(&entities);
    // Without a suit it is over at once.
    play.wait(3.5);
    // The one for the door waits until the other one is in place.
    let begun = play.heard("log.begin()");
    assert!(begun.len() == 2 && begun[0] == begun[1], "{begun:?}");
    play.run(walk(180.0), 0.5);
    assert!(play.player.feet().x > -50.0);
    play.wait(3.0).run(look(0.0, 180.0, 1.0), 1.0);
    assert!(play.player.feet().x < -60.0);
}
