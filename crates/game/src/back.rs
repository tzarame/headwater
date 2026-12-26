//! A map that the player leaves and comes back to: `docs/behaviour/menu-saves.md`, section 5. Its state is
//! the same as in a save, but the player brings the own things and leaves nothing of the own way there.

use std::rc::Rc;

use headwater_formats::bsp::Map;
use headwater_movement::{PLACEHOLDERS, Player};
use headwater_world::arms::Arsenal;
use headwater_world::objects::is_person;
use headwater_world::placement;
use headwater_world::solid::Solids;
use headwater_world::timing::Timing;

use crate::exits::Luggage;
use crate::object::{Id, Kind, PLAYER};
use crate::{Game, save};

/// Enemies so near to where the player comes in go back to where they have begun, in units (rule 8).
const TOO_NEAR: f64 = 256.0;

impl Game {
    /// The state of this map for the time until the player comes back. `luggage` has gone along. Nobody
    /// plays here after that.
    pub fn leave_behind(&mut self, luggage: &Luggage) -> Result<Vec<u8>, String> {
        self.exit = None;
        if luggage.held.is_some() {
            self.held = None;
        }
        self.drop_all();
        // They are not gone, but in another map.
        let gone = self.gone.clone();
        for id in &luggage.crossed {
            self.remove(*id, true);
        }
        self.gone = gone;
        for id in self.objects.keys().copied().collect::<Vec<_>>() {
            self.with_kind(id, |game, kind| match kind {
                // Without the signals of their end (rule 7).
                Kind::Scene(scene) if scene.is_going() => {
                    game.tell_scene(id, scene, "cancel", PLAYER);
                }
                Kind::Script(script) if script.is_going() => {
                    game.tell_script(id, script, "cancelsequence", PLAYER);
                }
                Kind::Trigger(trigger) => trigger.forget(PLAYER),
                Kind::Enemy(enemy) => {
                    enemy.calm_down();
                    game.end_hunt(id);
                }
                _ => {}
            });
        }
        // What the player was in the middle of.
        self.leaders.remove(&PLAYER);
        (self.ride, self.mans) = (None, None);
        (self.hands, self.breath, self.jolts) = Default::default();
        self.sprint = Default::default();
        (self.zoom, self.quakes, self.shaken) = Default::default();
        (self.noises, self.current, self.pushed_along) = Default::default();
        (self.falls_softly, self.keeps_low, self.wants_throw) = Default::default();
        self.falls_free = 0;
        self.bodies.place_player(None, glam::DVec3::ZERO);
        self.save(&Player::new(PLACEHOLDERS, glam::DVec3::ZERO))
    }

    /// Whether this state can go on in the map.
    pub fn fits(map: &Map, data: &[u8]) -> bool {
        save::fits(map, data)
    }

    pub fn map(&self) -> &Map {
        &self.map
    }

    /// The map as the player has left it, and the player in it. `luggage` is unpacked in it already.
    pub fn come_back(
        map: Rc<Map>,
        solids: Solids,
        timing: Timing,
        arms: Rc<Arsenal>,
        data: &[u8],
        luggage: &Luggage,
        player: &Player,
    ) -> Result<(Self, Player), String> {
        let known = map.entities.len() - luggage.count();
        let (mut game, _) = Self::restore_part(map, solids, timing, arms, data, known)?;
        let mut player = player.clone();
        game.kit = luggage.kit.clone();
        game.veil = luggage.veil;
        game.globals = luggage.globals.clone();
        game.gone.extend(luggage.gone.iter().cloned());

        let entities = game.entities.clone();
        let mut made = Vec::new();
        for (number, entity) in entities.iter().enumerate().skip(known) {
            let id = game.create(number, entity, placement::exact(entity));
            let object = &game.objects[&id];
            // Nobody is there twice.
            let is_there = |other: &Id| *other != id && game.people.contains(other);
            if is_person(object.class.as_bytes())
                && !object.name.is_empty()
                && game.find(&object.name).iter().any(is_there)
            {
                game.remove(id, false);
            } else {
                made.push(id);
            }
        }
        game.settle(&made);
        game.put_down(&made);
        game.take_from(luggage);
        let all: Vec<_> = game.objects.keys().copied().collect();
        game.start_map(&all, Some("OnMapTransition"));

        let feet = player.feet() + luggage.shift;
        for id in all {
            let is_enemy = |object: &crate::Object| matches!(object.kind, Kind::Enemy(_));
            let near = game.objects.get(&id).filter(|object| is_enemy(object));
            let near = near.filter(|own| own.place.translation.distance(feet) < TOO_NEAR);
            if let Some(start) = near.map(|own| own.start) {
                game.put(id, start);
            }
        }
        game.let_player_in(luggage, &mut player);
        Ok((game, player))
    }
}
