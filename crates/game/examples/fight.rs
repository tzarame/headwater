//! Lets policemen of a map fight the player and counts what comes of it. Needs an installed game and
//! changes nothing in it.
//!
//! cargo run --release -p headwater-game --example fight -- <GAME_FOLDER> <GAME> <MAP> <SECONDS> <NAME[*]> <PLAYER> <WHAT> [PLACE] [SIGNAL]...
//!
//! NAME: whoever fights, others are not there. Those who are only patterns for makers are there too.
//! PLAYER: X,Y,Z of the feet. WHAT the player does:
//!   stand   nothing
//!   shoot   aims at the nearest one in sight and fires the pistol without a pause
//!   hide    runs to PLACE (X,Y) after five seconds and stays there
//!
//! SIGNAL: NAME.INPUT, sent one after another, a second apart. For example to an `ai_goal_assault`.
//!
//! The player gets a suit without a charge and a pistol. Nobody dies of it: health that is lost is
//! only counted.

use std::rc::Rc;

use glam::{DVec2, DVec3};
use headwater_files::Game;
use headwater_game::{Event, Game as Logic, PLAYER, Wants};
use headwater_movement::{Controls, PLACEHOLDERS, Player};
use headwater_world::models::Models;
use headwater_world::solid::Solids;
use headwater_world::timing::Timing;

#[path = "common/clock.rs"]
mod clock;

/// Seconds until the player runs.
const RUNS_AT: f64 = 5.0;
/// Bit of `spawnflags`: only a pattern.
const IS_SAMPLE: i64 = 2048;

fn numbers<const N: usize>(text: &str) -> [f64; N] {
    let numbers = text.split(',').map(|number| number.parse().unwrap());
    numbers.collect::<Vec<_>>().try_into().unwrap()
}

/// People do not hide each other.
fn sees(logic: &mut Logic, eyes: DVec3, place: DVec3) -> bool {
    logic.without_people(|logic| logic.world.is_open(eyes, place))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, name, map, seconds, who, place, what, rest @ ..] = &args[..] else {
        panic!("see the first lines of this file");
    };
    let (places, signals): (Vec<_>, Vec<_>) = rest.iter().partition(|own| own.contains(','));
    let hides = places
        .first()
        .map(|place| DVec2::from(numbers::<2>(place.as_str())));
    let steps = (seconds.parse::<f64>().unwrap() * 100.0) as usize;
    let mut game = Game::open(folder.as_ref(), name).unwrap();
    let mut map = game.open_map(map.as_ref()).unwrap();
    let text = |own: Option<&[u8]>| String::from_utf8_lossy(own.unwrap_or_default()).to_string();
    map.entities.retain_mut(|own| {
        let class = text(own.get("classname"));
        let name = text(own.get("targetname"));
        let is_named = match who.strip_suffix('*') {
            Some(start) => name.starts_with(start),
            None => name == *who,
        };
        let is_named = is_named && class.starts_with("npc_") && !class.ends_with("maker");
        for (key, value) in &mut own.pairs {
            if key.eq_ignore_ascii_case(b"spawnflags") && is_named {
                let flags: i64 = text(Some(value)).parse().unwrap_or_default();
                *value = (flags & !IS_SAMPLE).to_string().into_bytes();
            }
        }
        let is_peaceful = !class.starts_with("npc_") && class != "point_template";
        is_peaceful && class != "ai_relationship" || is_named
    });
    headwater_world::items::add_patterns(&mut map);
    let map = Rc::new(map);
    let models = Models::load(&game, &map);
    let mut logic = Logic::new(map.clone(), Solids::new(&map, &models), true);
    logic.learn(Timing::load(&game, &map, &models));
    logic.arms = models.arsenal.clone();
    logic.kit.has_suit = true;
    logic.kit.weapons.insert("weapon_pistol".to_owned(), 18);
    logic.kit.ammo.insert("pistol".to_owned(), 150);
    logic.kit.in_hands = Some("weapon_pistol".to_owned());
    let mut player = Player::new(PLACEHOLDERS, numbers::<3>(place).into());
    player.stop_flying(&logic.world);

    let (mut shots, mut hits, mut lost, mut own_shots) = (Vec::new(), Vec::new(), 0.0, 0);
    let mut look = [0.0_f32; 2];
    let mut times = Vec::new();
    for step in 0..steps {
        let now = step as f64 / 100.0;
        logic.kit.health = 100.0;
        if step % 100 == 0
            && let Some(signal) = signals.get(step / 100)
        {
            let (name, input) = signal.rsplit_once('.').expect("NAME.INPUT");
            logic.signal(name, input);
        }
        let enemies: Vec<_> = logic.enemies().map(|own| (own.0, own.2, own.3)).collect();
        if step % 500 == 0 {
            let places = enemies.iter().map(|(id, feet, _)| (*id, feet.as_ivec3()));
            let places: Vec<_> = places.collect();
            println!("{now:6.2} player {}, {places:?}", player.feet().as_ivec3());
        }
        let mut controls = Controls::default();
        if let Some(to) = hides.filter(|_| what == "hide" && now >= RUNS_AT) {
            let way = to - player.feet().truncate();
            if way.length() > 8.0 {
                look = [0.0, way.y.atan2(way.x).to_degrees() as f32];
                controls.walk = [1.0, 0.0];
                controls.is_fast = true;
            }
        }
        let chests = enemies
            .iter()
            .map(|(_, feet, body)| *feet + DVec3::Z * body.height / 2.0);
        let mut seen: Vec<_> = chests
            .filter(|chest| sees(&mut logic, player.eyes(), *chest))
            .collect();
        seen.sort_by(|a, b| {
            a.distance(player.eyes())
                .total_cmp(&b.distance(player.eyes()))
        });
        if what == "shoot"
            && let Some(chest) = seen.first()
        {
            let way = *chest - player.eyes();
            let up = way.z.atan2(way.truncate().length());
            look = [
                -up.to_degrees() as f32,
                way.y.atan2(way.x).to_degrees() as f32,
            ];
            logic.wants = Wants {
                attack: true,
                ..Wants::default()
            };
        }
        controls.look = look;
        times.push(clock::cost(|| {
            logic.tick(&mut player, &controls, false);
        }));
        logic.exit = None;
        for (id, event) in logic.events() {
            match event {
                Event::Hurt(blow) => {
                    hits.push(now);
                    lost += blow.amount;
                }
                Event::Plays(sound) if *id != PLAYER => {
                    if sound.ends_with("NPC_Single") {
                        shots.push(now);
                    } else if !sound.contains("ootstep") {
                        println!("{now:6.2} {id} {sound}");
                    }
                }
                Event::Plays(sound) if sound == "Weapon_Pistol.Single" => own_shots += 1,
                _ => {}
            }
        }
    }
    let time = steps as f64 / 100.0;
    times.sort_unstable();
    let share = |part: usize| times[(times.len() - 1) * part / 100];
    println!(
        "a step takes {} us, one of a hundred {}, the longest {}; all together {} ms",
        share(50),
        share(99),
        share(100),
        times.iter().sum::<u128>() / 1000
    );
    println!("shots at {shots:.2?}");
    println!("hits at {hits:.2?}");
    println!(
        "first shot {:.2?}, shots {}, hits {}, a minute: shots {:.0}, hits {:.0}; health lost {lost}, \
         100 of it after {:.1?} s; shots of the player {own_shots}",
        shots.first(),
        shots.len(),
        hits.len(),
        shots.len() as f64 * 60.0 / time,
        hits.len() as f64 * 60.0 / time,
        hits.get(33),
    );
    for note in &logic.notes {
        println!("{note}");
    }
}
