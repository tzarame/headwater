//! What comes before the next map is loaded: `docs/behaviour/map-transition.md`, section 4.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use headwater_files::Game;
use headwater_formats::bsp::{Entity, Map};
use headwater_formats::printable;
use headwater_game::{Exit, Game as Logic, Luggage, add_company};
use headwater_movement::{PLACEHOLDERS, Player};
use headwater_sound::{Kept, Sounds};
use headwater_world::keep;
use headwater_world::marks::Spot;
use headwater_world::solid::Solids;

use crate::log::Log;
use crate::play::{Session, Start};
use crate::show::{State, open};

/// All that is remembered of maps together, in bytes. The largest part of the campaign needs less than half
/// of it, and a save can have twice as much.
const MOST: usize = 16 << 20;

/// A map as the player has left it.
pub struct Memory {
    /// Who and what has come along into it. The file of the map does not have them.
    pub company: Vec<Entity>,
    pub sounds: Option<Kept>,
    pub marks: Vec<Spot>,
    pub logic: Vec<u8>,
}
keep!(struct Memory { company, sounds, marks, logic });

/// The maps where the player has been in this part of the game: `docs/behaviour/menu-saves.md`, section 5.
/// The one that was left last comes last. That of the map that is played now is how it was when the player
/// came back to it.
#[derive(Clone, Default)]
pub struct Memories(Vec<(String, Arc<Memory>)>);
keep!(struct Memories(all));

impl Memories {
    pub fn of(&self, map: &str) -> Option<&Arc<Memory>> {
        let found = self.0.iter().find(|(name, _)| name == map);
        found.map(|(_, memory)| memory)
    }

    pub fn forget(&mut self, map: &str) {
        self.0.retain(|(name, _)| name != map);
    }

    pub fn add(&mut self, map: String, memory: Memory) {
        self.forget(&map);
        self.0.push((map, memory.into()));
        while self.size() > MOST && self.0.len() > 1 {
            self.0.remove(0);
        }
    }

    pub fn size(&self) -> usize {
        self.0.iter().map(|(_, memory)| memory.logic.len()).sum()
    }

    /// Puts everybody into the map who had come along before the player left it. Not if it is another map
    /// now: then it is forgotten.
    pub fn people(&mut self, map: &mut Map) -> bool {
        let Some(own) = self.of(&map.name) else {
            return false;
        };
        let before = map.entities.clone();
        add_company(map, &own.company);
        let fits = Logic::fits(map, &own.logic);
        if !fits {
            map.entities = before;
            self.forget(&map.name);
        }
        fits
    }
}

/// The key of a map with which a part of the game begins: nobody comes back to those before.
fn begins_part(map: &Map) -> bool {
    let world = map.entities.first();
    world.is_some_and(|world| world.get("newunit") == Some(b"1"))
}

/// Reads the next map, packs what goes there with the player, and remembers this one, which came with
/// `arrival`. After an error the player can go on in it: nothing has happened to it.
pub fn next_map(
    game: &mut Game,
    session: &mut Session,
    marks: Vec<Spot>,
    arrival: &Arrival,
    exit: &Exit,
    memories: &mut Memories,
    log: &mut Log,
) -> Result<(Map, Arrival), String> {
    // A map names another map of the game and not any file of the user.
    if exit.map.contains(['/', '\\']) {
        return Err("this is not the name of a map".to_owned());
    }
    let mut map = open(game, exit.map.as_ref(), log)?;
    let mut known = memories.clone();
    let is_back = known.people(&mut map);
    let luggage = if is_back {
        session.game.pack_again(exit, &mut map)?
    } else {
        session.game.pack(exit, &mut map)?
    };
    let [name, landmark] = [&exit.map, &exit.landmark].map(|name| printable(name.as_bytes()));
    log.write(&format!("the player goes to {name} by {landmark}"));
    if begins_part(&map) && !is_back {
        known = Memories::default();
    } else {
        let logic = &session.game;
        let name = logic.map().name.clone();
        let sounds = session.sounds.as_ref();
        let sounds = sounds.map(|own| own.kept(logic).without_player());
        let before = known.of(&name).map_or(0, |own| own.company.len());
        let entities = &logic.map().entities;
        let company = entities[entities.len() - before - arrival.count()..].to_vec();
        match session.game.leave_behind(&luggage) {
            Ok(logic) => {
                let memory = Memory {
                    company,
                    sounds,
                    marks,
                    logic,
                };
                known.add(name, memory);
            }
            Err(reason) => {
                known.forget(&name);
                log.warn(&[format!("{name} will begin anew: {reason}")]);
            }
        }
    }
    *memories = known;
    let arrival = Arrival::Way {
        luggage: luggage.into(),
        player: session.player.clone().into(),
        look: session.look(),
    };
    Ok((map, arrival))
}

/// How the player has come into the map, to begin it again after a death.
pub enum Arrival {
    /// From its beginning. `is_new` tells the map that a game begins here.
    Start { start: Start, is_new: bool },
    /// From another map: what came along, and the player in the moment of leaving that one.
    Way {
        luggage: Box<Luggage>,
        player: Box<Player>,
        look: [f32; 2],
    },
}

impl Arrival {
    /// Puts whoever came along into the map, which was opened again, and before them those who were there.
    pub fn unpack(&self, map: &mut Map, memories: &mut Memories) {
        memories.people(map);
        if let Self::Way { luggage, .. } = self {
            luggage.unpack(map);
        }
    }

    /// How many entities have come along.
    fn count(&self) -> usize {
        match self {
            Self::Start { .. } => 0,
            Self::Way { luggage, .. } => luggage.count(),
        }
    }

    /// The map goes on from there if the player comes back.
    pub fn state<'a>(&'a self, back: Option<&'a Memory>) -> Option<State<'a>> {
        match (self, back) {
            (
                Self::Way {
                    luggage, player, ..
                },
                Some(back),
            ) => Some(State {
                logic: &back.logic,
                way: Some((luggage, player)),
            }),
            _ => None,
        }
    }

    /// Makes the logic of the map.
    pub fn begin(&self, map: Rc<Map>, solids: Solids, own: &mut Player) -> Logic {
        match self {
            Self::Start { is_new, .. } => Logic::new(map, solids, *is_new),
            Self::Way {
                luggage, player, ..
            } => {
                *own = (**player).clone();
                Logic::arrive(map, solids, luggage, own)
            }
        }
    }

    /// Whoever begins to play begins in this map, with the player of [`Self::begin`].
    pub fn start(&self, logic: Logic, player: Player, now: Duration) -> Session {
        match self {
            Self::Start { start, .. } => Session::new(logic, PLACEHOLDERS, *start, now),
            Self::Way { look, .. } => Session::with(logic, player, *look, now),
        }
    }

    /// The map is there now.
    pub fn enter(&self, session: &mut Session, logic: Logic, sounds: Option<Sounds>) {
        match self {
            Self::Start { start, .. } => session.start_again(logic, sounds, *start),
            Self::Way { look, .. } => {
                session.enter(logic, sounds);
                session.turn_to(*look);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use headwater_formats::bsp::Map;
    use headwater_game::{Blow, harm};
    use headwater_test_game::{GAME, MAP, map, temporary, write_file};

    use super::*;
    use crate::keys::{Action, Key};

    #[test]
    fn a_map_leads_only_to_maps_of_the_game() {
        let dir = temporary();
        let mut file = map();
        let end = file.lumps[0].len() - 1;
        let entity = "{\n\"classname\" \"info_landmark\"\n\"targetname\" \"mark\"\n}\n";
        file.lumps[0].splice(end..end, entity.bytes());
        let path = dir.path().join(format!("{GAME}/maps/{MAP}.bsp"));
        write_file(&path, file.encode());
        let mut game = Game::open(dir.path(), GAME).unwrap();
        let here = Map::read(&file.encode()).unwrap();
        let start = Start {
            view: headwater_world::placement::middle(&here),
            is_exact: true,
            is_flying: true,
        };
        let logic = Logic::new(here.into(), Solids::default(), true);
        let mut session = Session::new(logic, PLACEHOLDERS, start, Duration::ZERO);
        let arrival = Arrival::Start {
            start,
            is_new: true,
        };
        let mut memories = Memories::default();
        let mut log = Log::start(None);
        let mut go = |map: &str| {
            let exit = Exit {
                map: map.to_owned(),
                landmark: "mark".to_owned(),
            };
            let next = next_map(
                &mut game,
                &mut session,
                Vec::new(),
                &arrival,
                &exit,
                &mut memories,
                &mut log,
            );
            next.map(|(map, _)| map.name)
        };
        assert_eq!(go(MAP).unwrap(), MAP);
        assert!(go("absent").is_err());
        let error = go(path.to_str().unwrap()).unwrap_err();
        assert!(error.contains("not the name of a map"), "{error}");
    }

    /// Scenario "Начать заново" of `openspec/changes/combat/specs/player-health/spec.md`.
    #[test]
    fn whoever_dies_begins_again_with_what_there_was_on_arrival() {
        let mut file = map();
        let end = file.lumps[0].len() - 1;
        let entity = "{\n\"classname\" \"info_landmark\"\n\"targetname\" \"mark\"\n}\n";
        file.lumps[0].splice(end..end, entity.bytes());
        let mut read = Map::read(&file.encode()).unwrap();
        // Their files are not read here.
        read.static_props = Default::default();
        let map = Rc::new(read);
        let solids = || Solids::new(&map, &Default::default());
        let start = Start {
            view: headwater_world::placement::View {
                position: [256.0, 336.0, 76.0].into(),
                angles: [0.0, 90.0, 0.0],
            },
            is_exact: false,
            is_flying: false,
        };
        let logic = Logic::new(map.clone(), solids(), true);
        let mut session = Session::new(logic, PLACEHOLDERS, start, Duration::ZERO);
        session.game.kit.health = 60.0;
        session.game.kit.ammo = [("pistol".to_owned(), 7)].into();
        session.advance(Duration::from_millis(200), Vec::new());
        let exit = Exit {
            map: MAP.to_owned(),
            landmark: "mark".to_owned(),
        };
        let kit = session.game.kit.clone();
        let feet = session.player.feet();
        let ways = [
            Arrival::Way {
                luggage: session
                    .game
                    .pack(&exit, &mut Map::read(&file.encode()).unwrap())
                    .unwrap()
                    .into(),
                player: session.player.clone().into(),
                look: [5.0, 45.0],
            },
            Arrival::Start {
                start,
                is_new: true,
            },
        ];
        let mut now = 200;
        for arrival in &ways {
            for _ in 0..2 {
                let mut pass = |session: &mut Session, millis: u64, key: Key| {
                    now += millis;
                    let now = Duration::from_millis(now);
                    session.advance(now, vec![(now, Action::Press(key))]);
                };
                let own = &mut session.player;
                let logic = arrival.begin(map.clone(), solids(), own);
                arrival.enter(&mut session, logic, None);
                assert!(!session.game.is_dead());
                match arrival {
                    Arrival::Way { look, .. } => {
                        assert_eq!((&session.game.kit, session.look()), (&kit, *look));
                        assert_eq!(session.player.feet(), feet);
                    }
                    Arrival::Start { .. } => {
                        assert_eq!((session.game.kit.health, session.look()[1]), (100.0, 90.0));
                    }
                }
                // Elsewhere, and with less.
                pass(&mut session, 200, Key::Forward);
                session.game.kit.ammo.clear();
                let blow = Blow {
                    amount: 500.0,
                    kind: harm::FALL,
                    from: None,
                    at: None,
                    by: 0,
                };
                session.game.hurt(0, blow);
                let high = session.view().position.z;
                for _ in 0..9 {
                    pass(&mut session, 200, Key::Use);
                }
                assert!(!session.restarts, "too early");
                assert!(session.view().position.z < high - 40.0);
                pass(&mut session, 230, Key::Use);
                pass(&mut session, 20, Key::Use);
                assert!(std::mem::take(&mut session.restarts));
            }
        }
    }
}
