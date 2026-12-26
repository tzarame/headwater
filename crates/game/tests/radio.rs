//! What soldiers and policemen say to each other. `docs/behaviour/enemies.md`, 3.3 and 14.2, and `docs/formats/sound.md`, 6.6.

mod common;
#[path = "common/fights.rs"]
mod fights;

use std::collections::{BTreeMap, BTreeSet};

use glam::{DVec3, dvec3};
use headwater_game::{Event, Id, harm};

use common::{Boxes, IDLE, Play};
use fights::*;
use headwater_world::radio::Radio;

/// Of its words only `gone` has no recording. `long` takes three seconds, all others a tenth of one.
const SENTENCES: &str = "
COMBINE_ALERT0 vo/ on V_G0_PLAYERS range V_DISTS, bearing V_DIRS gone off {Len 9 closecaption Radio.Alert}
COMBINE_ALERT1 vo/ on V_G0_PLAYERS range V_DISTS, bearing V_DIRS off
COMBINE_ANNOUNCE0 vo/ announce V_G0_PLAYERS
COMBINE_ASSAULT0 vo/ assault V_MYNAMES V_MYNUMS
COMBINE_ASSAULT1 vo/ attack V_MYNAMES V_MYNUMS
COMBINE_ASSAULT2 vo/ forward V_MYNAMES V_MYNUMS
COMBINE_FLANK0 vo/ flank long
COMBINE_GO_ALERT0 vo/ search
COMBINE_LOST_SHORT0 vo/ short
COMBINE_LOST_LONG0 vo/ later
COMBINE_REFIND_ENEMY0 vo/ again
COMBINE_THROW_GRENADE0 vo/ grenade
COMBINE_GREN0 vo/ bouncer
COMBINE_DANGER0 vo/ danger
COMBINE_PLAYERHIT0 vo/ hit
COMBINE_KILL_MONST0 vo/ killed
COMBINE_MONST_ZOMBIES0 vo/ zombies
COMBINE_MAN_DOWN0 vo/ V_WHODIEDS down
COMBINE_LAST_OF_SQUAD0 vo/ last
COMBINE_PLAYER_DEAD0 vo/ over
COMBINE_PAIN0 vo/ pain
COMBINE_DIE0 vo/ die V_IDIEDS V_MYNAMES V_MYNUMS
COMBINE_IDLE0 vo/ idle V_SEQNBRS
COMBINE_QUEST0 vo/ quest long
COMBINE_ANSWER0 vo/ answer
COMBINE_CHECK0 vo/ check long
COMBINE_CLEAR0 vo/ clear
V_G0_PLAYERS0 freeman
V_G0_PLAYERS1 target
V_G0_PLAYERS2 phantom
V_SEQNBRS0 first
V_SEQNBRS1 second
V_MYNAMES0 blade
V_MYNAMES1 razor
V_MYNAMES2 fist
V_MYNAMES3 sword
V_MYNUMS0 zero
V_MYNUMS1 one
V_MYNUMS2 two
";
fn soldier(
    place: &'static str,
    squad: &'static str,
    more: &[(&'static str, &'static str)],
) -> Pairs {
    let own = [
        ("angles", "0 180 0"),
        ("additionalequipment", "weapon_ar2"),
        ("squadname", squad),
    ];
    thing(SOLDIER, place, &[&own[..], more].concat())
}

fn talk(feet: [f64; 3], walls: Boxes, squad: &[Pairs]) -> Play {
    let mut play = play(feet, walls, &[], squad);
    play.game.timing.radio = recordings(SENTENCES);
    play
}

/// Somebody has said something.
#[derive(Clone, Debug)]
struct Phrase {
    time: f64,
    who: Id,
    topic: String,
    words: Vec<String>,
    seconds: f64,
}

fn phrases(log: &Log) -> Vec<Phrase> {
    let phrase = |(time, who, event): &(f64, Id, Event)| {
        let Event::Radios {
            group,
            words,
            seconds,
            ..
        } = event
        else {
            return None;
        };
        let bare = |file: &str| file["vo/".len()..].replace(".wav", "");
        Some(Phrase {
            time: *time,
            who: *who,
            // Without `combine_` or `metropolice_`.
            topic: group.split_once('_')?.1.to_owned(),
            words: words.iter().map(|word| bare(&word.file)).collect(),
            seconds: *seconds,
        })
    };
    log.iter().filter_map(phrase).collect()
}

fn of<'a>(said: &'a [Phrase], topic: &str) -> Vec<&'a Phrase> {
    said.iter().filter(|own| own.topic == topic).collect()
}

/// What a number sounds like.
fn number(value: usize) -> Vec<String> {
    let tens = |rest: usize| match rest {
        0..=20 => vec![rest],
        _ if rest.is_multiple_of(10) => vec![rest],
        _ => vec![rest / 10 * 10, rest % 10],
    };
    let words = match (value / 100 * 100, value % 100) {
        (0, rest) => tens(rest),
        (hundreds, 0) => vec![hundreds],
        (hundreds, rest) => [vec![hundreds], tens(rest)].concat(),
    };
    words.iter().map(|word| format!("n{word}")).collect()
}

/// "`COMBINE_ALERT0`: слова в порядке строки, пауза после имени цели, расстояние называется настоящее".
#[test]
fn whoever_sees_the_player_first_tells_where() {
    // 600 units are 15 metres. The player is to the south-west of them.
    let squad = [
        soldier("300 520 1", "red", &[("angles", "0 240 0")]),
        soldier("360 520 1", "red", &[("angles", "0 240 0")]),
    ];
    let mut play = talk([0.0; 3], Vec::new(), &squad);
    let log = endure(&mut play, 4.0);
    let said = phrases(&log);
    let [alert] = of(&said, "alert")[..] else {
        panic!("{said:?}");
    };
    assert_eq!(said[0].topic, "alert");
    let place = play.game.whereabouts(alert.who).unwrap().bounds[0];
    let is_first = place.x < 320.0;
    // Clockwise from the north.
    let bearing = if is_first { 210 } else { 215 };
    let target = alert.words[1].clone();
    assert!(["freeman", "target", "phantom"].contains(&&target[..]));
    let mut expected = vec!["on".to_owned(), target, "range".to_owned()];
    expected.extend(number(if is_first { 15 } else { 16 }));
    expected.extend(["_comma".to_owned(), "bearing".to_owned()]);
    expected.extend(number(bearing));
    expected.push("off".to_owned());
    assert_eq!(alert.words, expected, "{place}");
    // A tenth of a second each, a little more for a low voice.
    let seconds = expected.len() as f64 * 0.1;
    assert!((seconds..seconds * 1.06).contains(&alert.seconds));
}

/// One of a squad speaks at once, and nothing twice within the time of the table. "Два солдата с разными
/// именами, каждый каждый раз со своим".
#[test]
fn a_squad_does_not_talk_all_at_once() {
    let squad = [
        soldier("400 -60 1", "red", &[]),
        soldier("400 0 1", "red", &[]),
        soldier("400 60 1", "red", &[]),
    ];
    let mut names: BTreeMap<Id, BTreeSet<Vec<String>>> = BTreeMap::new();
    let mut different = 0;
    for start in 0..4 {
        let mut play = talk([f64::from(start) * 10.0, 0.0, 0.0], Vec::new(), &squad);
        let log = endure(&mut play, 50.0);
        let said = phrases(&log);
        for pair in said.windows(2) {
            let [a, b] = pair else { unreachable!() };
            assert!(b.time >= a.time + a.seconds - 0.02, "{a:?} {b:?}");
        }
        let assaults = of(&said, "assault");
        assert!(assaults.len() >= 3, "{said:?}");
        for pair in assaults.windows(2) {
            assert!(pair[1].time >= pair[0].time + 14.98, "{pair:?}");
            assert_ne!(pair[1].words[0], pair[0].words[0], "{pair:?}");
        }
        for own in &assaults {
            let name = own.words[1..].to_vec();
            assert_eq!(name.len(), 2);
            names.entry(own.who).or_default().insert(name);
        }
        assert!(names.values().all(|own| own.len() == 1), "{names:?}");
        let all: BTreeSet<_> = names.values().flatten().collect();
        different = different.max(all.len());
        names.clear();
        // All of them call the player the same.
        let announced = of(&said, "announce");
        assert!(announced.len() >= 2, "{said:?}");
        let target = &of(&said, "alert")[0].words[1];
        assert!(
            announced.iter().all(|own| own.words[1] == *target),
            "{said:?}"
        );
        // Only one squad is there, and it has nobody else to see.
        assert!(of(&said, "alert").len() == 1 && of(&said, "monst").is_empty());
    }
    assert!(different >= 2);
}

/// Hits somebody between two steps. Tells what is said at once, and who falls silent.
fn strike(play: &mut Play, id: Id, amount: f64, kind: u32) -> (Vec<Phrase>, Option<Id>) {
    let old = play.game.events().len();
    hit(play, id, amount, kind);
    let now = play.game.time(1.0);
    let new = play.game.events()[old..].iter();
    let log: Log = new.map(|(who, event)| (now, *who, event.clone())).collect();
    let hushed = log.iter().find(|(.., event)| *event == Event::Hushes);
    (phrases(&log), hushed.map(|(_, who, _)| *who))
}

/// Pain and death are heard at once, whoever speaks, and the others tell who is missing.
#[test]
fn death_breaks_in_and_the_others_tell_of_it() {
    let squad = [
        soldier("0 600 1", "red", &[]),
        soldier("60 600 1", "red", &[]),
        soldier("120 600 1", "red", &[]),
    ];
    // They see each other, but not the player.
    let wall: Boxes = vec![[[-1000.0, 200.0, 0.0], [1000.0, 220.0, 300.0]]];
    let mut play = talk([0.0; 3], wall, &squad);
    let [first, second, third] = play.game.find(SOLDIER)[..] else {
        panic!("not three");
    };
    // Somebody asks something, which takes three seconds.
    let mut log = Vec::new();
    while !log.iter().any(|(_, _, event)| {
        matches!(event, Event::Radios { words, .. } if words.iter().any(|w| w.file == "vo/long.wav"))
    }) {
        log = watch(&mut play, IDLE, 0.5);
        assert!(play.game.time(1.0) < 400.0);
    }
    let speaker = phrases(&log)[0].who;
    let victim = if speaker == first { second } else { first };
    let last = [first, second, third];
    let last = *last
        .iter()
        .find(|id| ![speaker, victim].contains(*id))
        .unwrap();

    let (pain, is_cut) = strike(&mut play, victim, 10.0, harm::BULLET);
    assert_eq!((&pain[0].topic[..], pain[0].who), ("pain", victim));
    assert_eq!(is_cut, Some(speaker));

    let (death, _) = strike(&mut play, victim, 100.0, harm::BULLET);
    assert_eq!((&death[0].topic[..], death[0].who), ("die", victim));
    let said = phrases(&watch(&mut play, IDLE, 3.0));
    let down = of(&said, "man_down");
    assert_eq!(down.len(), 1, "{said:?}");
    assert!([speaker, last].contains(&down[0].who));
    assert!(down[0].time >= death[0].time + death[0].seconds - 0.02);
    // By his name.
    assert_eq!(down[0].words[..2], death[0].words[1..], "{said:?}");
    assert_eq!(down[0].words[2], "down");

    watch(&mut play, IDLE, 6.0);
    strike(&mut play, last, 100.0, harm::BULLET);
    let said = phrases(&watch(&mut play, IDLE, 3.0));
    let lonely = of(&said, "last_of_squad");
    assert_eq!((lonely.len(), lonely[0].who), (1, speaker), "{said:?}");
    assert!(of(&said, "man_down").is_empty());
}

/// "В покое": something every half a minute, and another one gives the answer.
#[test]
fn in_peace_one_asks_and_another_answers() {
    let wall: Boxes = vec![[[-1000.0, 200.0, 0.0], [1000.0, 220.0, 300.0]]];
    let squad = [
        soldier("0 600 1", "red", &[]),
        soldier("60 600 1", "red", &[]),
        soldier("500 600 1", "", &[]),
    ];
    let mut play = talk([0.0; 3], wall, &squad);
    let alone = play.game.find(SOLDIER)[2];
    let said = phrases(&watch(&mut play, IDLE, 400.0));
    let (own, said): (Vec<_>, Vec<_>) = said.into_iter().partition(|own| own.who == alone);
    // He has nobody to ask, and counts together with all others.
    assert!(own.len() >= 10 && of(&own, "idle").len() == own.len());
    let idle: Vec<_> = own.iter().chain(of(&said, "idle")).collect();
    let first = idle.iter().filter(|own| own.words[1] == "first").count();
    assert_eq!(first, idle.len().div_ceil(2), "{idle:?}");
    for (question, answer) in [("quest", "answer"), ("check", "clear")] {
        let questions = of(&said, question);
        assert!(!questions.is_empty(), "{said:?}");
        assert_eq!(questions.len(), of(&said, answer).len());
        for (asked, told) in questions.iter().zip(of(&said, answer)) {
            assert_ne!(asked.who, told.who);
            let over = asked.time + asked.seconds;
            assert!(
                (over - 0.02..over + 0.1).contains(&told.time),
                "{asked:?} {told:?}"
            );
        }
    }
}

/// "Никто не видел врага 5 с; 10 с", then he is there again.
#[test]
fn they_tell_that_they_have_lost_him() {
    let wall: Boxes = vec![[[-60.0, 200.0, 0.0], [1000.0, 220.0, 300.0]]];
    let stays = [("spawnflags", "0")];
    let squad = [
        soldier("700 0 1", "red", &stays),
        soldier("700 60 1", "red", &stays),
    ];
    let mut play = talk([0.0; 3], wall, &squad);
    endure(&mut play, 6.0);
    let hidden = dvec3(400.0, 400.0, 0.0);
    play.player.teleport(hidden, DVec3::ZERO, &play.game.world);
    let since = play.game.time(1.0);
    let mut log = Vec::new();
    // Nobody shall find him.
    while play.game.time(1.0) < since + 14.0 {
        log.extend(endure(&mut play, 0.1));
        play.player.teleport(hidden, DVec3::ZERO, &play.game.world);
    }
    let said = phrases(&log);
    for (topic, seconds) in [("lost_short", 5.0), ("lost_long", 10.0)] {
        let own = of(&said, topic);
        assert_eq!(own.len(), 1, "{topic} {said:?}");
        // They do not look in every step.
        let passed = own[0].time - since;
        assert!(
            (seconds - 0.3..seconds + 1.5).contains(&passed),
            "{topic} after {passed}"
        );
    }
    // They go and look for him.
    assert_eq!(said.last().unwrap().topic, "go_alert", "{said:?}");
    play.player
        .teleport(DVec3::ZERO, DVec3::ZERO, &play.game.world);
    let said = phrases(&endure(&mut play, 3.0));
    assert_eq!(of(&said, "refind_enemy").len(), 1, "{said:?}");
    assert!(of(&said, "alert").is_empty());
}

/// The game of the test has no words at all: then everybody is silent.
#[test]
fn without_words_nobody_speaks() {
    let squad = [soldier("400 0 1", "red", &[])];
    let mut play = play([0.0; 3], Vec::new(), &[], &squad);
    let log = endure(&mut play, 5.0);
    assert!(phrases(&log).is_empty());
    assert!(
        log.iter()
            .any(|(_, _, event)| matches!(event, Event::Hurt(_)))
    );
}

// Policemen.

const LOCAL: &str = "
METROPOLICE_IDLE0 vo/ calm V_LOCATION_MAP__P V_MYNAMEP V_MYNUMP
METROPOLICE_IDLE_CR0 vo/ wanted V_DISTP
V_LOCATION_MAP00P0 nowhere
V_LOCATION_MAP02P0 canal
V_MYNAMEP0 union
V_MYNAMEP1 victor
V_MYNUMP0 one
V_MYNUMP1 two
";

/// One word for each group of these names.
fn police_radio(topics: &[&str]) -> Radio {
    let line = |topic: &&str| format!("METROPOLICE_{}0 vo/ word\n", topic.to_uppercase());
    let mut radio = recordings(&(topics.iter().map(line).collect::<String>() + LOCAL));
    radio.place = 2;
    radio
}

fn cop(place: &'static str, more: &[(&'static str, &'static str)]) -> Pairs {
    let own = [
        ("angles", "0 180 0"),
        ("additionalequipment", "weapon_pistol"),
        ("weapondrawn", "1"),
        ("squadname", "blue"),
    ];
    thing(POLICE, place, &[&own[..], more].concat())
}

fn topics(said: &[Phrase]) -> Vec<&str> {
    said.iter().map(|own| &own.topic[..]).collect()
}

/// "Пояснения авторов над группами говорят, когда что сказать" (3.3).
#[test]
fn policemen_have_words_of_their_own_for_what_happens() {
    let things = [cop("500 0 1", &[("manhacks", "1")]), cop("500 60 1", &[])];
    let mut play = play([0.0; 3], Vec::new(), &[], &things);
    play.game.timing.radio = police_radio(&["monst_player", "deploy_manhack", "manhack_killed"]);
    let mut said = phrases(&endure(&mut play, 4.0));
    let manhack = only(&play, "npc_manhack");
    said.extend(strike(&mut play, manhack, 100.0, harm::CLUB).0);
    assert_eq!(
        topics(&said),
        ["monst_player", "deploy_manhack", "manhack_killed"]
    );

    let all = [
        "pain",
        "pain_light",
        "pain_heavy",
        "on_fire",
        "hit_by_physobject",
        "die",
    ];
    let mut play = fights::play([0.0; 3], Vec::new(), &[], &[cop("-300 0 1", &[])]);
    play.game.timing.radio = police_radio(&all);
    let id = only(&play, POLICE);
    let mut said = Vec::new();
    for (amount, kind) in [
        (1.0, harm::BULLET),
        (1.0, harm::BULLET),
        (1.0, harm::FIRE),
        (28.0, harm::BULLET),
        (100.0, harm::BULLET),
    ] {
        said.extend(strike(&mut play, id, amount, kind).0);
        // Whoever burns cries less often.
        endure(&mut play, 2.0);
    }
    let expected = ["pain_light", "pain", "on_fire", "pain_heavy", "die"];
    assert_eq!(topics(&said), expected);
}

#[test]
fn an_attack_and_a_standoff_have_their_words() {
    let peace = ("relationship", "!player D_LI 1");
    let man = |place| cop(place, &[peace, ("targetname", "man")]);
    let goal = |class, more: &[(&'static str, &'static str)]| {
        thing(class, "0 0 0", &[&[("actor", "man")], more].concat())
    };
    let things = [
        man("0 0 1"),
        man("0 60 1"),
        goal(
            "ai_goal_assault",
            &[("targetname", "attack"), ("rallypoint", "rally")],
        ),
        goal(
            "ai_goal_standoff",
            &[("targetname", "standoff"), ("Aggressiveness", "3")],
        ),
        thing(
            "assault_rallypoint",
            "150 0 30",
            &[
                ("targetname", "rally"),
                ("assaultpoint", "point"),
                ("assaultdelay", "2"),
            ],
        ),
        thing(
            "assault_assaultpoint",
            "400 0 20",
            &[("targetname", "point"), ("nevertimeout", "1")],
        ),
    ];
    let mut play = play([-2000.0, 0.0, 0.0], Vec::new(), &[], &things);
    let attack = [
        "as_adv_rally",
        "as_hit_rally",
        "as_adv_assault",
        "as_hit_assault",
    ];
    play.game.timing.radio = police_radio(&[&attack[..], &["so_begin", "so_end"]].concat());
    play.game.signal("attack", "Activate");
    assert_eq!(topics(&phrases(&watch(&mut play, IDLE, 10.0))), attack);
    let mut say = |input| {
        play.game.signal("standoff", input);
        let said = phrases(&watch(&mut play, IDLE, 1.0));
        said.iter().map(|own| own.topic.clone()).collect::<Vec<_>>()
    };
    assert_eq!(
        [say("Activate"), say("Deactivate")],
        [["so_begin"], ["so_end"]]
    );
}

/// In peace they talk of the place where they are, and otherwise once they look for the player.
#[test]
fn policemen_in_peace_know_whether_the_player_is_wanted() {
    let state = thing(
        "env_global",
        "0 0 0",
        &[
            ("globalstate", "gordon_precriminal"),
            ("initialstate", "1"),
            ("spawnflags", "1"),
        ],
    );
    let wall: Boxes = vec![[[-1000.0, 200.0, 0.0], [1000.0, 220.0, 300.0]]];
    let mut play = play([0.0; 3], wall, &[], &[cop("0 590 1", &[]), state]);
    play.game.timing.radio = police_radio(&[]);
    play.game.kit.has_suit = false;
    let said = phrases(&watch(&mut play, IDLE, 70.0));
    assert_eq!(topics(&said), ["idle", "idle"]);
    assert_eq!(said[0].words[..2], ["calm", "canal"]);
    assert!(["union", "victor"].contains(&&said[0].words[2][..]));
    assert!(["one", "two"].contains(&&said[0].words[3][..]));
    assert_eq!(said[0].words, said[1].words);
    play.game.kit.has_suit = true;
    let said = phrases(&watch(&mut play, IDLE, 35.0));
    assert_eq!(topics(&said), ["idle_cr"]);
    // 590 units are 15 metres.
    assert_eq!(said[0].words, ["wanted", "n15"]);
}

const PRECRIMINAL: [(&str, &str); 3] = [
    ("globalstate", "gordon_precriminal"),
    ("initialstate", "1"),
    ("spawnflags", "1"),
];

/// The topics with their times.
fn times(said: &[Phrase]) -> Vec<(String, f64)> {
    said.iter()
        .map(|own| (own.topic.clone(), own.time))
        .collect()
}

/// "Первое, второе и последнее предупреждение". After the last one he takes his baton out, and puts it away
/// when the player has been gone for three seconds.
#[test]
fn a_guard_gets_nastier_with_each_warning() {
    let state = thing("env_global", "0 0 0", &PRECRIMINAL);
    let guard = [
        ("targetname", "guard"),
        ("additionalequipment", "weapon_stunstick"),
    ];
    let things = [
        thing(POLICE, "200 0 1", &guard),
        thing(
            "ai_goal_police",
            "200 0 8",
            &[
                ("targetname", "post"),
                ("policeradius", "120"),
                ("angles", "0 180 0"),
            ],
        ),
        thing(
            "logic_auto",
            "0 0 0",
            &[("OnMapSpawn", "guard,SetPoliceGoal,post,0,-1")],
        ),
        state,
    ];
    let mut play = play([140.0, 0.0, 0.0], Vec::new(), &[], &things);
    play.game.kit.has_suit = false;
    let warnings = ["back_up_a", "back_up_b", "back_up_c"];
    let others = ["activate_baton", "deactivate_baton", "move_along_a"];
    play.game.timing.radio = police_radio(&[&warnings[..], &others].concat());
    let log = watch(&mut play, IDLE, 12.0);
    assert_eq!(
        topics(&phrases(&log)),
        [&warnings[..], &others[..1]].concat()
    );
    assert_eq!(sounds(&log, "Weapon_StunStick.Activate").len(), 1);
    let far = dvec3(-400.0, 0.0, 0.0);
    play.player.teleport(far, DVec3::ZERO, &play.game.world);
    let since = play.game.time(1.0);
    let said = times(&phrases(&watch(&mut play, IDLE, 5.0)));
    assert_eq!(said[0].0, "deactivate_baton", "{said:?}");
    common::assert_near(said[0].1 - since, 3.0, 0.1);
}

/// Section 3.3: whoever stands nearer than 96 to a policeman without a post hears something every two seconds, and up to
/// 300 he teases the player in place of what he says otherwise.
#[test]
fn a_policeman_does_not_like_company() {
    let state = thing("env_global", "0 0 0", &PRECRIMINAL);
    let things = [cop("90 0 1", &[]), state];
    let mut play = play([0.0; 3], Vec::new(), &[], &things);
    play.game.kit.has_suit = false;
    let words = ["move_along_a", "move_along_b", "move_along_c"];
    play.game.timing.radio = police_radio(&[&words[..], &["idle_harass_player"]].concat());
    let said = times(&phrases(&watch(&mut play, IDLE, 9.0)));
    assert_eq!(said.len(), 3, "{said:?}");
    for (n, (topic, time)) in said.iter().enumerate() {
        assert_eq!(topic, words[n]);
        common::assert_near(*time, 2.0 * (n + 1) as f64, 0.1);
    }
    let mut go = |far: f64, seconds| {
        let there = dvec3(90.0 - far, 0.0, 0.0);
        play.player.teleport(there, DVec3::ZERO, &play.game.world);
        let said = times(&phrases(&watch(&mut play, IDLE, seconds)));
        said.into_iter().map(|own| own.0).collect::<Vec<_>>()
    };
    // Gone for a moment only: he has said everything.
    assert_eq!(go(100.0, 5.0), [""; 0]);
    assert_eq!(go(90.0, 5.0), [""; 0]);
    assert_eq!(go(100.0, 11.0), [""; 0]);
    assert!(go(90.0, 3.0).contains(&"move_along_a".to_owned()));
    assert_eq!(go(280.0, 38.0), ["idle_harass_player"]);
    assert_eq!(go(320.0, 38.0), ["idle"]);
}

/// `docs/behaviour/talk.md`, 2.1: whoever uses him hears the next warning at once.
#[test]
fn a_policeman_does_not_like_to_be_used() {
    let state = thing("env_global", "0 0 0", &PRECRIMINAL);
    let things = [cop("60 0 1", &[]), state];
    let mut play = play([0.0; 3], Vec::new(), &[], &things);
    play.game.kit.has_suit = false;
    let words = ["move_along_a", "move_along_b", "move_along_c"];
    play.game.timing.radio = police_radio(&words);
    play.step(IDLE, true);
    let said = times(&phrases(&watch(&mut play, IDLE, 0.5)));
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].0, words[0]);
    // The others come as they always do.
    let said = times(&phrases(&watch(&mut play, IDLE, 1.0)));
    assert_eq!(said, []);
    let said = times(&phrases(&watch(&mut play, IDLE, 1.0)));
    assert_eq!(said[0].0, words[1]);
}

/// The same with one who has a post, from where he usually says nothing.
#[test]
fn a_guard_does_not_like_to_be_used() {
    let keys = [("targetname", "post"), ("policeradius", "40")];
    let set = [("OnMapSpawn", "guard,SetPoliceGoal,post,0,-1")];
    let things = [
        cop("60 0 1", &[("targetname", "guard")]),
        thing("ai_goal_police", "60 0 8", &keys),
        thing("logic_auto", "0 0 0", &set),
        thing("env_global", "0 0 0", &PRECRIMINAL),
    ];
    let mut play = play([0.0; 3], Vec::new(), &[], &things);
    play.game.kit.has_suit = false;
    play.game.timing.radio = police_radio(&["back_up_a", "move_along_a"]);
    assert_eq!(topics(&phrases(&watch(&mut play, IDLE, 3.0))), [""; 0]);
    play.step(IDLE, true);
    let log = watch(&mut play, IDLE, 3.0);
    assert_eq!(topics(&phrases(&log)), ["back_up_a"]);
}

/// Only if it comes out of the hands of the player.
#[test]
fn a_policeman_tells_what_has_hit_him() {
    let cube = vec![[[-8.0; 3], [8.0; 3]]];
    let shelf = vec![[[-20.0, 30.0, 0.0], [20.0, 50.0, 42.0]]];
    let brush = [("model", "*1"), ("targetname", "cube")];
    let things = [
        cop("0 160 1", &[("relationship", "!player D_LI 1")]),
        thing("func_physbox", "0 40 50", &brush),
    ];
    let mut play = fights::weighed([0.0; 3], shelf, &[(cube, 20.0)], &things);
    play.game.timing.radio = police_radio(&["hit_by_physobject", "pain", "pain_light"]);
    play.press(10.0, 90.0);
    let ahead = common::look(0.0, 90.0, 0.0);
    play.run(ahead, 0.5);
    assert!(play.game.is_holding());
    play.game.wants.attack = true;
    let said = phrases(&watch(&mut play, ahead, 1.0));
    assert_eq!(topics(&said), ["hit_by_physobject"]);
}
