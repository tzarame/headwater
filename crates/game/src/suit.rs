//! What the suit has for the eyes: a flashlight, and glasses that bring near what is far away.
//! `docs/behaviour/flashlight-zoom.md`.

use glam::{DVec2, DVec3};
use headwater_movement::TICK;
use headwater_world::decisions::{
    LAMP_AIMS, LAMP_FROM, LAMP_NEEDS, LAMP_TIME, SIGHT_FIELD, SIGHT_TURNS, ZOOM_FIELD, ZOOM_TIME,
    ZOOM_TURNS,
};
use headwater_world::figures::Beam;
use headwater_world::keep;
use headwater_world::placement::{View, rotation};

use crate::object::PLAYER;
use crate::{Event, Game};

const LIGHTS_UP: &str = "HL2Player.FlashLightOn";
const GOES_OUT: &str = "HL2Player.FlashLightOff";
const DENIED: &str = "HL2Player.UseDeny";
const BOAT_LIGHTS_UP: &str = "Airboat_headlight_on";
const BOAT_GOES_OUT: &str = "Airboat_headlight_off";
pub const SOUNDS: [&str; 3] = [LIGHTS_UP, GOES_OUT, DENIED];

pub const BOAT_SOUNDS: [&str; 2] = [BOAT_LIGHTS_UP, BOAT_GOES_OUT];

/// What brings the picture nearer: the glasses of the suit, or the sight of a weapon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zoom {
    /// How wide the picture is in the end, in degrees across one of 4:3, and how much slower the view
    /// turns then.
    pub field: f32,
    pub turns: f32,
    /// How far it is on the way there, from 0 to 1.
    pub share: f32,
}

/// The flashlight of the player.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Lamp {
    #[default]
    Off,
    On,
    /// The map does not allow it.
    Barred,
}
keep!(
    enum Lamp {
        Off,
        On,
        Barred,
    }
);

impl Game {
    /// One step of both keys.
    pub(crate) fn use_suit(&mut self) {
        let wants = self.wants;
        if !self.kit.has_suit {
            self.darken();
        }
        let is_free = !self.is_helpless() && !self.leaders.contains_key(&PLAYER);
        let is_worn = self.kit.has_suit && is_free;
        let step = TICK.as_secs_f64() / ZOOM_TIME;
        // The sight of the crossbow is stronger.
        let is_wanted = wants.zooms && is_worn && !self.has_sight() && !self.focus.bars_glasses;
        let step = if is_wanted { step } else { -step };
        let [_, now] = self.zoom;
        self.zoom = [now, (now + step).clamp(0.0, 1.0)];
        if !wants.light || self.is_helpless() {
            return;
        }
        // A boat has a lamp of its own, which takes nothing from the suit.
        if self.light_boat() || !self.kit.has_suit {
            return;
        }
        match self.kit.lamp {
            Lamp::On => self.darken(),
            Lamp::Off if self.breath.air >= LAMP_NEEDS => {
                self.kit.lamp = Lamp::On;
                self.tell(PLAYER, Event::Plays(LIGHTS_UP.to_owned()));
            }
            Lamp::Off => self.tell(PLAYER, Event::Plays(DENIED.to_owned())),
            Lamp::Barred => {}
        }
    }

    /// The flashlight goes out, if it was on.
    pub(crate) fn darken(&mut self) {
        if self.kit.lamp == Lamp::On {
            self.kit.lamp = Lamp::Off;
            self.tell(PLAYER, Event::Plays(GOES_OUT.to_owned()));
        }
    }

    /// The map allows it, or does not.
    pub(crate) fn allow_lamp(&mut self, is_allowed: bool) {
        self.darken();
        self.kit.lamp = if is_allowed { Lamp::Off } else { Lamp::Barred };
    }

    /// What it takes from the energy of the suit in a second.
    pub(crate) fn lamp_takes(&self) -> f64 {
        if self.has_light() {
            1.0 / LAMP_TIME
        } else {
            0.0
        }
    }

    pub fn has_light(&self) -> bool {
        self.kit.lamp == Lamp::On
    }

    /// Switches the lamp of the boat that the player drives. Returns whether there is one.
    fn light_boat(&mut self) -> bool {
        let Some(id) = self.ridden() else {
            return false;
        };
        let boat = self.boats.get_mut(&id);
        if let Some(boat) = boat.filter(|boat| boat.crane.is_none()) {
            boat.has_light = !boat.has_light;
            let sound = if boat.has_light {
                BOAT_LIGHTS_UP
            } else {
                BOAT_GOES_OUT
            };
            self.tell(id, Event::Plays(sound.to_owned()));
        }
        true
    }

    /// The light in the hand or on the boat of the player, for a picture that `view` shows, this share of the
    /// way from the step before to the last one.
    pub fn beam(&self, view: &View, share: f64) -> Option<Beam> {
        // shortcut: an empty boat stays dark, give the picture a second beam if that is ever missed.
        if let Some(id) = self.ridden() {
            self.boats.get(&id).filter(|boat| boat.has_light)?;
            let object = self.objects.get(&id)?;
            let lamp = self.vehicles.get(&object.entity)?.lamp;
            let place = object.place_at(share);
            let nose = place.transform_vector3(DVec3::Y);
            let from = toward(place.transform_point3(lamp), nose, 0.0);
            return Some(Beam::of_vehicle(from));
        }
        if !self.has_light() {
            return None;
        }
        let eyes = view.position.as_dvec3();
        let turn = rotation(view.angles).as_dmat3();
        let [right, down] = LAMP_FROM;
        let beside = turn * DVec3::new(0.0, -right, -down);
        // In a wall it would light nothing.
        let from = if self.world.is_open(eyes, eyes + beside) {
            eyes + beside
        } else {
            eyes
        };
        let way = eyes + turn * DVec3::X * LAMP_AIMS - from;
        Some(Beam::new(toward(from, way, view.angles[2])))
    }

    pub fn zoom(&self, share: f64) -> Zoom {
        if self.has_sight() {
            return Zoom {
                field: SIGHT_FIELD,
                turns: SIGHT_TURNS,
                share: self.sight(share) as f32,
            };
        }
        let glasses = self.glasses(share);
        let seconds = self.time(share);
        let [field, share] = self.focus.through(seconds, ZOOM_FIELD.into(), glasses);
        // What the map does to the picture does not slow the mouse.
        let turns = if share > 0.0 {
            1.0 + (f64::from(ZOOM_TURNS) - 1.0) * glasses / share
        } else {
            1.0
        };
        Zoom {
            field: field as f32,
            turns: turns as f32,
            share: share as f32,
        }
    }

    /// How much of what the player sees the glasses of the suit show, from 0 to 1.
    pub fn glasses(&self, share: f64) -> f64 {
        let [before, now] = self.zoom;
        let part = before + (now - before) * share;
        // It begins and ends slowly.
        part * part * (3.0 - 2.0 * part)
    }

    /// Whether the player looks through the glasses, or did so a moment ago. The hands are down then.
    pub fn is_zooming(&self) -> bool {
        self.zoom != [0.0; 2]
    }
}

fn toward(from: DVec3, way: DVec3, roll: f32) -> View {
    let pitch = -way.z.atan2(DVec2::new(way.x, way.y).length());
    let yaw = way.y.atan2(way.x);
    View {
        position: from.as_vec3(),
        angles: [pitch.to_degrees() as f32, yaw.to_degrees() as f32, roll],
    }
}
