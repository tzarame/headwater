//! Plays maps for some seconds, saves them, loads them again and plays on, next to the same game that is
//! never saved: after each step both have to be the same to the last bit of what a save keeps.
//!
//! Only the simulation of loose things has states that nobody can read, and a heap that somebody walks
//! into falls another way if the smallest number is another one. Everything else can follow from that: an
//! enemy looks where a barrel has burst. So it counts what differs first: if that is no loose thing, the
//! save is wrong. With `--still` there are no loose things in the maps, and nothing may differ.
//!
//! Somebody goes from one volume, door and button of the map to the next one, looks around,
//! walks, jumps and uses all that is there. What nobody can save yet is taken out of the map before, and
//! told. Needs an installed game and changes nothing in it.
//!
//! cargo run --release -p headwater-game --example saves -- <GAME_FOLDER> <GAME> <SECONDS>[,<SECONDS>]...
//!     <SECONDS AFTER> [--still] [at=X,Y,Z] [SECOND:NAME.INPUT]... <MAP>...
//!
//! at: they stay around this place, for example where somebody fights them.
//! SECOND:NAME.INPUT: a signal for the map, for example to set a trap going.

use std::collections::BTreeSet;
use std::rc::Rc;
use std::time::Instant;

use glam::DVec3;
use headwater_files::Game;
use headwater_formats::bsp::Map;
use headwater_game::{Event, Game as Logic, Kit};
use headwater_movement::{Controls, PLACEHOLDERS, Player, TICK};
use headwater_world::keep::{Difference, Writer, differences};
use headwater_world::models::Models;
use headwater_world::objects::is_person;
use headwater_world::solid::Solids;
use headwater_world::timing::Timing;
use headwater_world::{items, pieces, placement, talk};

/// Steps at each place.
const STAY: usize = 100;
/// So far they may go from the only place.
const AWAY: f64 = 400.0;
/// How the classes of people and enemies begin, and that of those who lie there from the start.
const PEOPLE: &str = "npc_";
const BODIES: &str = "prop_ragdoll";
/// More differences are only counted.
const MOST_TOLD: usize = 12;
/// What the simulation moves. Whoever dies falls as a `corpse`.
const LOOSE: [&str; 7] = [
    "corpse",
    "prop_ragdoll",
    "func_physbox",
    "prop_physics",
    "prop_vehicle",
    "item_",
    "weapon_",
];
/// Farther away from where it would lie without the save, in units, a thing lies elsewhere.
const NEAR: f64 = 1.0;

/// Loose things and what hangs on them.
fn loose_things(saved: &Writer) -> BTreeSet<u32> {
    let mut loose = BTreeSet::new();
    let mut parents = Vec::new();
    let mut thing = 0;
    for (at, name) in saved.marks.iter().flatten() {
        if let Some((id, class)) = name.strip_prefix('#').and_then(|own| own.split_once(' ')) {
            thing = id.parse().unwrap();
            if LOOSE.iter().any(|own| class.starts_with(own)) {
                loose.insert(thing);
            }
        }
        // Whether there is one, and its number.
        if let ("Object.parent", [1, id @ ..]) = (&name[..], &saved.bytes[*at..]) {
            parents.push((thing, u32::from_be_bytes(*id.first_chunk().unwrap())));
        }
    }
    while let Some(own) = parents
        .iter()
        .position(|(_, parent)| loose.contains(parent))
    {
        loose.insert(parents.swap_remove(own).0);
    }
    loose
}

type Happened = (Vec<(u32, Event)>, Vec<String>);

/// The thing of the map that a difference belongs to.
fn id_of(own: &Difference) -> Option<u32> {
    own.name.strip_prefix('#')?.split(' ').next()?.parse().ok()
}

/// Whether the simulation has come to something else.
fn is_of_loose_things(found: &[Difference], state: &Writer) -> bool {
    let loose = loose_things(state);
    let is_loose = |own: &Difference| id_of(own).is_some_and(|id| loose.contains(&id));
    let is_simulated = |own: &Difference| own.name.starts_with("#physics");
    found.iter().any(is_loose) || !found.is_empty() && found.iter().all(is_simulated)
}

struct Test<'a> {
    game: &'a Game,
    map: Rc<Map>,
    models: Models,
    solids: Solids,
    places: Vec<DVec3>,
    /// By step: a name and an input.
    signals: &'a [(usize, String, String)],
}

impl<'a> Test<'a> {
    fn new(game: &'a Game, map: Rc<Map>, signals: &'a [(usize, String, String)]) -> Self {
        let models = Models::load(game, &map);
        let solids = Solids::new(&map, &models);
        let volumes = map.entities.iter().filter_map(|own| {
            let model = &map.models[own.model?];
            let [min, max] = [model.mins, model.maxs].map(|p| DVec3::from(p.map(f64::from)));
            let middle = min.midpoint(max).with_z(min.z + 1.0);
            Some(placement::exact(own).transform_point3(middle))
        });
        Self {
            places: volumes.collect(),
            signals,
            game,
            map,
            models,
            solids,
        }
    }

    fn timing(&self) -> Timing {
        Timing::load(self.game, &self.map, &self.models)
    }

    fn begin(&self) -> (Logic, Player) {
        let mut logic = Logic::new(self.map.clone(), self.solids.clone(), true);
        logic.learn(self.timing());
        logic.arms = self.models.arsenal.clone();
        logic.is_traced = true;
        let start = placement::start(&self.map).map(|(feet, _)| feet.as_dvec3());
        let mut player = Player::new(PLACEHOLDERS, start.unwrap_or_default());
        player.stop_flying(&logic.world);
        (logic, player)
    }

    /// What happens in a step, which is the same for the same number.
    fn step(&self, (logic, player): &mut (Logic, Player), step: usize) -> Happened {
        if step.is_multiple_of(STAY) && !self.places.is_empty() {
            // Not in the order of the map: neighbours belong together, and time is short.
            let place = self.places[step / STAY * 7919 % self.places.len()];
            // Whoever fights them there may stand on that very place.
            if self.places.len() > 1 || step == 0 || player.feet().distance(place) > AWAY {
                player.teleport(place, DVec3::ZERO, &logic.world);
            }
        }
        let angle = |every: usize| (step % every) as f32 / every as f32;
        let controls = Controls {
            walk: [
                if (step / 25).is_multiple_of(2) {
                    1.0
                } else {
                    0.0
                },
                0.0,
            ],
            jump: step % 90 == 45,
            crouch: step / 150 % 3 == 2,
            look: [angle(70) * 90.0 - 45.0, angle(130) * 360.0],
            ..Controls::default()
        };
        logic.kit.health = Kit::default().health;
        logic.notes.clear();
        for (_, target, input) in self.signals.iter().filter(|own| own.0 == step) {
            logic.signal(target, input);
        }
        logic.tick(player, &controls, (step / 10).is_multiple_of(2));
        logic.exit = None;
        (logic.events().to_vec(), std::mem::take(&mut logic.notes))
    }

    fn written((logic, player): &(Logic, Player)) -> Writer {
        let mut to = Writer::with_marks();
        logic.write(player, &mut to);
        to
    }

    /// `Err`: classes that nobody can save yet.
    fn run(&self, before: usize, after: usize) -> Result<String, BTreeSet<String>> {
        let (mut plain, mut other) = (self.begin(), self.begin());
        for step in 0..before {
            self.step(&mut plain, step);
            self.step(&mut other, step);
        }
        let begin = Instant::now();
        let data = other.0.save(&other.1).map_err(|reason| {
            let mut unsaved: BTreeSet<_> =
                other.0.unsaved().into_iter().map(str::to_owned).collect();
            if other.0.is_dead() {
                unsaved.insert("trigger_hurt".to_owned());
            }
            if unsaved.is_empty() {
                println!("    {reason}: people are taken out");
                unsaved.extend([PEOPLE, BODIES].map(str::to_owned));
            }
            unsaved
        })?;
        let saving = begin.elapsed();
        let saved = Self::written(&other);
        let (map, solids) = (self.map.clone(), self.solids.clone());
        let (timing, arms) = (self.timing(), self.models.arsenal.clone());
        let begin = Instant::now();
        let mut other = Logic::restore(map, solids, timing, arms, &data).unwrap();
        let loading = begin.elapsed();
        other.0.is_traced = true;
        let is_same = other.0.save(&other.1).as_ref() == Ok(&data);
        for own in differences(&saved, &Self::written(&other)) {
            println!("    AT ONCE {own:?}");
        }
        // The step in which both are different for the first time, how, and what happened there.
        let mut first = None;
        let mut happened = 0;
        for step in before..before + after {
            let [a, b] = [&mut plain, &mut other].map(|own| self.step(own, step));
            happened += a.0.len() + a.1.len();
            let is_same = || a == b && plain.0.save(&plain.1) == other.0.save(&other.1);
            if first.is_none() && !is_same() {
                let [own, loaded] = [&plain, &other].map(Self::written);
                let found = differences(&own, &loaded);
                let is_loose = is_of_loose_things(&found, &own);
                first = Some((step - before, found, is_loose, format!("{a:?} {b:?}")));
            }
        }
        let verdict = match first {
            None if is_same => "the same in every step".to_owned(),
            Some((step, begun, true, _)) if is_same => {
                let ways = begun
                    .iter()
                    .filter(|own| own.name.ends_with(" State.place"));
                let farthest = ways.filter_map(|own| own.far).fold(0.0, f64::max);
                let found = differences(&Self::written(&plain), &Self::written(&other));
                let is_far = |own: &&Difference| own.far.is_none_or(|far| far > NEAR);
                let far = found.iter().filter(is_far);
                let things = far.clone().filter(|own| own.name.ends_with(" State.place"));
                let others: BTreeSet<_> = far.filter_map(id_of).collect();
                format!(
                    "the same until step {step}, where a loose thing is {farthest:.0e} units off; in the end \
                     {} bodies lie elsewhere, and {} things of the map are different",
                    things.count(),
                    others.len()
                )
            }
            first => {
                let (step, found, _, what) = first.unwrap_or_default();
                for own in found.iter().take(MOST_TOLD) {
                    println!("    {own:?}");
                }
                println!("    {what}");
                format!("NOT THE SAME: again {is_same}, in step {step}")
            }
        };
        Ok(format!(
            "{verdict}; {happened} events and signals after loading, {} kB, saved in {:.2} ms, loaded in {:.1} ms",
            data.len() / 1000,
            saving.as_secs_f64() * 1e3,
            loading.as_secs_f64() * 1e3,
        ))
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, name, before, after, maps @ ..] = &args[..] else {
        panic!("see the first lines of this file");
    };
    let steps = |text: &str| (text.parse::<f64>().unwrap() / TICK.as_secs_f64()).round() as usize;
    let is_still = maps.first().is_some_and(|own| own == "--still");
    let signal = |text: &String| {
        let (second, signal) = text.split_once(':')?;
        let (target, input) = signal.split_once('.')?;
        Some((steps(second), target.to_owned(), input.to_owned()))
    };
    let signals: Vec<_> = maps.iter().filter_map(signal).collect();
    let at = maps.iter().find_map(|own| own.strip_prefix("at="));
    let at = at.map(|at| {
        let numbers: Vec<f64> = at.split(',').map(|own| own.parse().unwrap()).collect();
        DVec3::from(<[f64; 3]>::try_from(numbers).expect("X,Y,Z"))
    });
    let mut game = Game::open(folder.as_ref(), name).unwrap();
    let maps = maps.iter().skip(usize::from(is_still));
    for name in maps.filter(|own| !own.contains(':') && !own.starts_with("at=")) {
        let mut taken_out = BTreeSet::new();
        for before in before.split(',') {
            let report = loop {
                let mut map = game.open_map(name.as_ref()).unwrap();
                items::add_patterns(&mut map);
                pieces::add_patterns(&game, &mut map);
                talk::add_scenes(&game, &mut map);
                for own in &mut map.entities {
                    let class = String::from_utf8_lossy(own.class()).to_ascii_lowercase();
                    let is_person = class.starts_with(PEOPLE) || is_person(class.as_bytes());
                    let is_person = is_person && taken_out.contains(PEOPLE);
                    let is_loose = is_still && LOOSE.iter().any(|own| class.starts_with(own));
                    if is_person || is_loose || taken_out.contains(&class) {
                        own.pairs
                            .retain(|(key, _)| !key.eq_ignore_ascii_case(b"classname"));
                        own.pairs
                            .push((b"classname".to_vec(), b"info_null".to_vec()));
                    }
                }
                let mut test = Test::new(&game, map.into(), &signals);
                if let Some(at) = at {
                    test.places = vec![at];
                }
                match test.run(steps(before), steps(after)) {
                    Ok(report) => break report,
                    Err(unsaved) if unsaved.is_subset(&taken_out) => {
                        break "NOT SAVED, whatever is taken out".to_owned();
                    }
                    Err(unsaved) => taken_out.extend(unsaved),
                }
            };
            println!("{name}, {before} s: {report}");
        }
        println!("    without {}", Vec::from_iter(taken_out).join(", "));
    }
}
