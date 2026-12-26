//! What the map shows to the player in place of what the eyes of the player see: `point_viewcontrol` and
//! `env_zoom`. Rules: `docs/behaviour/opening.md`, section 3.

use glam::{DAffine3, DMat3, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::{Controls, Player, between};
use headwater_world::keep;
use headwater_world::placement::{self, View};

use crate::Game;
use crate::object::{Id, Keys};
use crate::signals::steps;

/// `spawnflags` of a camera.
const FROM_PLAYER: u32 = 1;
const AT_PLAYER: u32 = 2;
const FREEZES: u32 = 4;
/// It does not end by itself.
const HOLDS: u32 = 8;
const IS_LEFT_BY_KEYS: u32 = 64;
/// The same of `env_zoom`: the player can use the glasses of the suit meanwhile.
const LETS_ZOOM: u32 = 1;

/// Through which camera the player looks.
pub(crate) struct Gaze {
    camera: Id,
    flags: u32,
    /// The step in which it began.
    since: u64,
    /// One step earlier, and now.
    places: [DAffine3; 2],
}

/// How much `env_zoom` lets the player see: `field` in degrees, and how much of that counts beside what the
/// user wants, from 0 to 1.
#[derive(Clone, Copy, Default)]
struct Field {
    field: f64,
    share: f64,
}
keep!(struct Field { field, share });

/// A way from one field to another.
#[derive(Clone, Copy, Default)]
pub(crate) struct Focus {
    from: Field,
    to: Field,
    since: u64,
    /// In seconds.
    length: f64,
    pub(crate) bars_glasses: bool,
}
keep!(struct Focus { from, to, since, length, bars_glasses });

impl Focus {
    fn at(&self, seconds: f64) -> Field {
        let passed = seconds - crate::seconds(self.since);
        let share = if self.length > 0.0 {
            (passed / self.length).clamp(0.0, 1.0)
        } else {
            1.0
        };
        // It begins and ends slowly.
        let share = share * share * (3.0 - 2.0 * share);
        let mix = |from: f64, to: f64| from + (to - from) * share;
        Field {
            field: mix(self.from.field, self.to.field),
            share: mix(self.from.share, self.to.share),
        }
    }

    /// The field and its share, together with that of glasses, which show `near` and are so much in front of
    /// the eyes.
    pub(crate) fn through(&self, seconds: f64, near: f64, glasses: f64) -> [f64; 2] {
        let own = self.at(seconds);
        let rest = own.share * (1.0 - glasses);
        let share = rest + glasses;
        if share <= 0.0 {
            return [near, 0.0];
        }
        [(own.field * rest + near * glasses) / share, share]
    }
}

/// Where something is and where it looks.
pub(crate) fn view_of(place: DAffine3) -> View {
    let (_, turn, origin) = place.to_scale_rotation_translation();
    View {
        position: origin.as_vec3(),
        angles: placement::angles(turn).map(|angle| angle as f32),
    }
}

impl Game {
    /// `Enable` and `Disable` of a camera. The one before does not have to be switched off.
    /// shortcut: every camera is there at once, also without the bit 16. Let one turn to its target if a map shows
    /// that it has to: only the scene after the credits lacks the bit and does not look at something anyway.
    /// shortcut: `moveto` does nothing. The only one that has it stands still on it.
    pub(crate) fn tell_gaze(&mut self, id: Id, input: &str, player: &Player) -> bool {
        let is_own = self.gaze.as_ref().is_some_and(|gaze| gaze.camera == id);
        match input {
            "enable" if is_own => {}
            "enable" => {
                let flags = self.entities[self.objects[&id].entity].flags();
                if flags & FROM_PLAYER != 0 {
                    let [pitch, yaw] = self.look;
                    let turn = placement::rotation([pitch, yaw, 0.0]).as_dmat3();
                    self.put(id, DAffine3::from_mat3_translation(turn, player.eyes()));
                }
                self.gaze = Some(Gaze {
                    camera: id,
                    flags,
                    since: self.now,
                    places: [self.objects[&id].place; 2],
                });
            }
            "disable" => self.end_gaze(id),
            _ => return false,
        }
        true
    }

    /// The player sees with the own eyes again, if this is the camera.
    pub(crate) fn end_gaze(&mut self, id: Id) {
        if self.gaze.take_if(|gaze| gaze.camera == id).is_some() {
            self.fire(id, "OnEndFollow", "", id);
        }
    }

    /// Whether the player can neither walk, look nor shoot.
    pub(crate) fn is_frozen(&self) -> bool {
        self.gaze
            .as_ref()
            .is_some_and(|gaze| gaze.flags & FREEZES != 0)
    }

    /// Whether a new game begins with something that the player can only watch, or skip (`opening.md`, 5).
    pub fn is_opening(&self) -> bool {
        self.opens && self.is_frozen() && self.intro().is_some()
    }

    /// Some cameras let go as soon as the player walks or shoots.
    pub(crate) fn leave_gaze(&mut self, controls: &Controls) {
        let Some(gaze) = &self.gaze else {
            return;
        };
        let wants = self.wants.attack || self.wants.attack2 || controls.jump;
        if gaze.flags & IS_LEFT_BY_KEYS != 0 && (wants || controls.walk != [0.0; 2]) {
            self.end_gaze(gaze.camera);
        }
    }

    /// Brings the camera to where it is after a step.
    pub(crate) fn follow_gaze(&mut self, player: &Player) {
        let Some(gaze) = &self.gaze else {
            // The signals of the start may need some steps.
            self.opens &= self.now < steps(1.0);
            return;
        };
        let (camera, flags, since) = (gaze.camera, gaze.flags, gaze.since);
        let entity = &self.entities[self.objects[&camera].entity];
        let wait = entity.number("wait").unwrap_or_default();
        if flags & HOLDS == 0 && self.now >= since + steps(wait) {
            return self.end_gaze(camera);
        }
        let place = self.place_of_gaze(camera, flags, entity, player);
        if let Some(gaze) = &mut self.gaze {
            let [_, before] = gaze.places;
            // The first one comes at once.
            let before = if since == self.now { place } else { before };
            gaze.places = [before, place];
        }
    }

    fn place_of_gaze(&self, id: Id, flags: u32, entity: &Entity, player: &Player) -> DAffine3 {
        let own = self.seen_at(id);
        let target = entity.name("target");
        let goal = if flags & AT_PLAYER != 0 {
            Some(player.eyes())
        } else if target.is_empty() {
            None
        } else {
            self.find(&target).first().map(|target| {
                let point = self.point_on(*target, &entity.name("targetattachment"));
                point.unwrap_or_else(|| self.seen_at(*target)).translation
            })
        };
        let way = goal.and_then(|goal| (goal - own.translation).try_normalize());
        way.map_or(own, |ahead| {
            let left = DVec3::Z.cross(ahead).normalize_or(DVec3::Y);
            let turn = DMat3::from_cols(ahead, left, ahead.cross(left));
            DAffine3::from_mat3_translation(turn, own.translation)
        })
    }

    /// What the player sees in place of what is before the own eyes, at the moment of [`Game::time`].
    pub fn gaze(&self, share: f64) -> Option<View> {
        let [before, now] = self.gaze.as_ref()?.places;
        Some(view_of(between(before, now, share)))
    }

    /// From where the player hears, and the yaw there: the ears are where the eyes are.
    pub fn ears(&self, player: &Player, yaw: f32) -> (DVec3, f32) {
        self.gaze(1.0).map_or((player.eyes(), yaw), |view| {
            (view.position.as_dvec3(), view.angles[1])
        })
    }

    /// `Zoom` and `UnZoom` of `env_zoom`.
    pub(crate) fn tell_zoom(&mut self, id: Id, input: &str) -> bool {
        let entity = &self.entities[self.objects[&id].entity];
        let number = |key: &str| entity.number(key).unwrap_or_default().max(0.0);
        let field = match input {
            "zoom" => number("fov"),
            "unzoom" => 0.0,
            _ => return false,
        };
        let mut from = self.focus.at(crate::seconds(self.now));
        let to = if field > 0.0 {
            Field { field, share: 1.0 }
        } else {
            // What the user wants to see is not known here.
            Field { share: 0.0, ..from }
        };
        if from.share == 0.0 {
            from.field = to.field;
        }
        self.focus = Focus {
            from,
            to,
            since: self.now,
            length: number("rate"),
            bars_glasses: to.share > 0.0 && entity.flags() & LETS_ZOOM == 0,
        };
        true
    }
}
