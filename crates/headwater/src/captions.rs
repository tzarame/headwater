//! What people say near the player, to be read on the screen. `docs/behaviour/acting.md`, 6.2.

use std::collections::HashMap;

use headwater_files::Game as Files;
use headwater_formats::GamePath;
use headwater_formats::captions::Captions as Texts;
use headwater_game::{Event, Game, Id};

/// Words are shown for so many seconds longer than they are heard: `docs/behaviour/acting.md`, 6.2.
const LONGER: f64 = 1.75;

// Choices of the engine.

/// They are never shown for a shorter time than one needs to read them, in seconds for each letter.
const READING: f64 = 0.06;
/// People who speak farther away than this, in units, are not worth reading.
const NEAR: f64 = 1000.0;
/// Of what several people say at once only the last ones are shown.
const MOST: usize = 3;

/// That of the game has 1 MB for each language.
const MAX_FILE: u64 = 64 << 20;

/// Who says what, and until when it is shown, in seconds after the start of the map.
pub type Shown = (Id, String, f64);

pub struct Captions {
    texts: Texts,
    /// Also what a save keeps.
    pub shown: Vec<Shown>,
    /// By name: until when it is not shown again.
    /// shortcut: a save forgets that. Keep it too if a caption is seen twice in a row after loading.
    pauses: HashMap<String, f64>,
}

impl Captions {
    /// `language` as in the name of the file, for example `english`.
    pub fn open(files: &Files, language: &str) -> Result<Self, String> {
        let name = format!(
            "resource/closecaption_{}.dat",
            language.to_ascii_lowercase()
        );
        let read = || {
            let found = files.find(&GamePath::new(&name)?);
            let found = found.ok_or("the file is not found")?;
            Texts::read(files.read_limited(&found, MAX_FILE)?)
        };
        let texts = read().map_err(|reason| format!("no captions, {name}: {reason}"))?;
        Ok(Self {
            texts,
            shown: Vec::new(),
            pauses: HashMap::new(),
        })
    }

    /// Nobody of the last map is there any more.
    pub fn clear(&mut self) {
        self.shown.clear();
        self.pauses.clear();
    }

    /// Follows one step of the game.
    pub fn tick(&mut self, game: &Game, eyes: glam::DVec3) {
        let now = game.time(1.0);
        self.shown.retain(|(_, _, end)| *end > now);
        for (id, event) in game.events() {
            match event {
                Event::Speaks {
                    caption, seconds, ..
                }
                | Event::Radios {
                    caption, seconds, ..
                } => {
                    let text = self.texts.get(caption);
                    let is_same = |(who, own, _): &Shown| who == id && Some(own) == text.as_ref();
                    if self.shown.iter().any(is_same) {
                        // Whoever says the same in a circle does not keep it there forever.
                        continue;
                    }
                    // Whoever says something new has stopped saying the rest.
                    self.shown.retain(|(who, ..)| who != id);
                    let is_near = game.mouth_of(*id).is_some_and(|m| m.distance(eyes) <= NEAR);
                    let again = self.pauses.get(caption).copied().unwrap_or_default();
                    let is_wanted = is_near && now >= again;
                    if let Some(text) = text.filter(|_| is_wanted) {
                        if let Some(pause) = self.texts.pause(caption) {
                            self.pauses.insert(caption.clone(), now + pause);
                        }
                        let reading = text.chars().count() as f64 * READING;
                        let end = now + reading.max(seconds + LONGER);
                        self.shown.push((*id, text, end));
                    }
                }
                Event::Hushes => self.shown.retain(|(who, ..)| who != id),
                _ => {}
            }
        }
        let surplus = self.shown.len().saturating_sub(MOST);
        self.shown.drain(..surplus);
    }

    /// The last words come last.
    pub fn text(&self) -> String {
        let texts: Vec<_> = self
            .shown
            .iter()
            .map(|(_, text, _)| text.as_str())
            .collect();
        texts.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use glam::DVec3;
    use headwater_movement::{Controls, PLACEHOLDERS, Player};
    use headwater_test_game::acting::captions;
    use headwater_test_game::actor::ACTOR;
    use headwater_test_game::scenes::{
        EventFile, LOOP, SCENES, SPEAK, event, moment, play, scenes_image,
    };
    use headwater_test_game::{GAME, MAP, TempDir, map, temporary, write_file};
    use headwater_world::models::Models;
    use headwater_world::solid::Solids;
    use headwater_world::timing::Timing;

    use super::*;

    /// Three people, one of them far below the player, and a scene with the name `scene`.
    fn yard(scene: &[EventFile], texts: &[(&str, &str)]) -> (TempDir, Files, Game, Player) {
        let dir = temporary();
        let write = |name: &str, data: Vec<u8>| write_file(&dir.path().join(GAME).join(name), data);
        write(SCENES, scenes_image(&[play("scenes\\a.vcd", 9000, scene)]));
        write("resource/closecaption_russian.dat", captions(texts));
        let mut file = map();
        file.lumps[0].pop();
        for (name, origin) in [
            ("ann", "300 150 0"),
            ("bob", "350 150 0"),
            ("far", "300 150 1500"),
        ] {
            let person = format!(
                "{{\n\"classname\" \"npc_citizen\"\n\"targetname\" \"{name}\"\n\"model\" \
                 \"{ACTOR}\"\n\"origin\" \"{origin}\"\n}}\n"
            );
            file.lumps[0].extend(person.into_bytes());
        }
        let scene = "{\n\"classname\" \"logic_choreographed_scene\"\n\"targetname\" \"scene\"\n\
                     \"SceneFile\" \"scenes/a.vcd\"\n}\n\0";
        file.lumps[0].extend(scene.bytes());
        write_file(
            &dir.path().join(format!("{GAME}/maps/{MAP}.bsp")),
            file.encode(),
        );
        let mut files = Files::open(dir.path(), GAME).unwrap();
        let map = Rc::new(files.open_map(MAP.as_ref()).unwrap());
        let models = Models::load(&files, &map);
        let mut game = Game::new(map.clone(), Solids::new(&map, &models), false);
        game.learn(Timing::load(&files, &map, &models));
        let mut player = Player::new(PLACEHOLDERS, DVec3::new(300.0, 100.0, 0.1));
        player.stop_flying(&game.world);
        (dir, files, game, player)
    }

    /// Scenario "Субтитры включены" of `openspec/changes/acting/specs/speech/spec.md`.
    #[test]
    fn words_are_shown_while_they_are_heard_and_long_enough_to_be_read() {
        let mut late = event("bob", SPEAK, 1.0, 1.5, "yard.long");
        late.caption = "Yard.Long_Text".to_owned();
        let scene = [
            event("ann", SPEAK, 0.0, 2.0, "yard.hello"),
            late,
            event("bob", SPEAK, 1.2, 1.4, "yard.silent"),
            event("far", SPEAK, 0.0, 2.0, "yard.hello"),
        ];
        let long = "слово ".repeat(20);
        let texts = [
            ("yard.hello", "<norepeat:60><clr:1,2,3>Привет!"),
            ("yard.long_text", &long),
        ];
        let (_dir, files, mut game, mut player) = yard(&scene, &texts);
        assert!(Captions::open(&files, "klingon").is_err_and(|reason| reason.contains("found")));
        let mut captions = Captions::open(&files, "Russian").unwrap();

        game.signal("scene", "Start");
        let mut shown = Vec::new();
        for step in 1..=1500 {
            game.tick(&mut player, &Controls::default(), false);
            captions.tick(&game, player.eyes());
            let text = captions.text();
            if shown.last().is_none_or(|(_, last)| *last != text) {
                shown.push((f64::from(step) / 100.0, text));
            }
        }
        let long = long.trim();
        let texts: Vec<_> = shown.iter().map(|(_, text)| text.as_str()).collect();
        // Bob says something without a text after that: then his words are over.
        let both = format!("Привет!\n{long}");
        assert_eq!(texts, ["", "Привет!", &both, "Привет!", ""]);
        // Longer than the words. The far one is not shown at all.
        assert!((shown[4].0 - 2.0 - LONGER).abs() < 0.05, "{shown:?}");

        // Without any interruption long words stay for the time that reading takes.
        let mut captions = Captions::open(&files, "russian").unwrap();
        game.signal("scene", "Start");
        let mut last = 0;
        for step in 0..1500 {
            game.tick(&mut player, &Controls::default(), false);
            let is_silent = game.events().iter().any(
                |(_, event)| matches!(event, Event::Speaks { sound, .. } if sound == "yard.silent"),
            );
            if !is_silent {
                captions.tick(&game, player.eyes());
            }
            if captions.text().contains("слово") {
                last = step;
            }
        }
        // Some texts want to be left out for a while, but not in the next map.
        for is_next_map in [false, true] {
            if is_next_map {
                captions.clear();
            }
            game.signal("scene", "Start");
            for _ in 0..20 {
                game.tick(&mut player, &Controls::default(), false);
                captions.tick(&game, player.eyes());
            }
            assert_eq!(captions.text().contains("Привет"), is_next_map);
            // The scene takes nine seconds.
            for _ in 0..1000 {
                game.tick(&mut player, &Controls::default(), false);
            }
        }
        // In the next map nobody of this one speaks any more.
        captions.shown.push((1, long.to_owned(), f64::INFINITY));
        captions.clear();
        assert_eq!(captions.text(), "");
        let expected = 1.0 + long.chars().count() as f64 * READING;
        assert!(
            (f64::from(last) / 100.0 - expected).abs() < 0.1,
            "{last} {expected}"
        );
    }

    /// In the hall of the first station somebody says 240 letters again and again, every nine seconds.
    #[test]
    fn whoever_repeats_the_same_words_does_not_fill_the_screen() {
        let long = "слово ".repeat(20);
        let marked = format!("<norepeat:60>{long}");
        let mut circle = moment(LOOP, 3.0, "0");
        circle.times = -1;
        let scene = [event("ann", SPEAK, 0.1, 2.9, "yard.circle"), circle];
        let reading = long.trim().chars().count() as f64 * READING;
        for (text, pause) in [(&long, 9.0), (&marked, 60.0)] {
            let (_dir, files, mut game, mut player) = yard(&scene, &[("yard.circle", text)]);
            let mut captions = Captions::open(&files, "russian").unwrap();
            game.signal("scene", "Start");
            let (mut begins, mut seconds) = (Vec::new(), 0.0);
            for step in 0..7000 {
                game.tick(&mut player, &Controls::default(), false);
                let was_there = !captions.shown.is_empty();
                captions.tick(&game, player.eyes());
                if !captions.shown.is_empty() {
                    seconds += 0.01;
                    if !was_there {
                        begins.push(f64::from(step) / 100.0);
                    }
                }
            }
            // It can be read to its end, and is gone after that until it is said again.
            let mean = seconds / begins.len() as f64;
            assert!((mean - reading).abs() < 0.6, "{mean} {reading} {begins:?}");
            let next = begins[1] - begins[0];
            assert!((next - pause).abs() < 3.1, "{next} {pause}");
        }
    }
}
