//! `func_monitor` and `point_camera`: which screen shows what which camera sees. Rules:
//! `docs/behaviour/screens.md`.

use headwater_formats::bsp::Entity;
use headwater_world::air::Fog;
use headwater_world::films::{Lens, Showing};
use headwater_world::keep;

use crate::Game;
use crate::gaze::view_of;
use crate::object::{Id, Keys, Kind};

/// For a camera without `FOV`. A choice of the engine: no camera of Half-Life 2 lacks it, and most of those
/// that watch rooms have 60 to 90.
const USUAL_FIELD: f64 = 75.0;
/// `spawnflags` of a camera that is off at first.
const STARTS_OFF: u32 = 1;

pub struct Camera {
    is_on: bool,
    /// In degrees.
    field: f32,
    fog: Fog,
}
keep!(struct Camera { is_on, field, fog });

impl Camera {
    pub fn new(entity: &Entity) -> Self {
        let field = entity.number("FOV").filter(|field| *field > 0.0);
        Self {
            is_on: entity.flags() & STARTS_OFF == 0,
            field: field.unwrap_or(USUAL_FIELD).min(170.0) as f32,
            fog: Fog::new(entity),
        }
    }
}

impl Game {
    /// `target` is the name of the camera.
    pub(crate) fn tell_monitor(
        &mut self,
        id: Id,
        target: &mut String,
        input: &str,
        parameter: &str,
    ) -> bool {
        let is_shown = match input {
            "enable" => true,
            "disable" => false,
            "setcamera" => {
                let name = parameter.trim().to_ascii_lowercase();
                if self.camera(&name).is_some() {
                    *target = name;
                } else {
                    self.miss_camera(&name);
                }
                return true;
            }
            _ => return false,
        };
        self.switch_on(id, 0, is_shown);
        true
    }

    /// Returns `false` for an input that is not known.
    pub(crate) fn tell_camera(&mut self, camera: &mut Camera, input: &str) -> bool {
        match input {
            "seton" => camera.is_on = true,
            "setoff" => camera.is_on = false,
            "setonandturnothersoff" => {
                // This one is not among them while a signal reaches it.
                for object in self.objects.values_mut() {
                    if let Kind::Camera(other) = &mut object.kind {
                        other.is_on = false;
                    }
                }
                camera.is_on = true;
            }
            _ => return false,
        }
        true
    }

    /// For the log: the screen keeps what it has.
    pub(crate) fn miss_camera(&mut self, name: &str) {
        self.notes.push(format!(
            "a screen asks for the camera {name}, which is not there"
        ));
    }

    /// The first camera with a name.
    pub(crate) fn camera(&self, name: &str) -> Option<(Id, &Camera)> {
        let mut found = self.find(name).into_iter();
        found.find_map(|id| match &self.objects.get(&id)?.kind {
            Kind::Camera(camera) => Some((id, camera)),
            _ => None,
        })
    }

    /// All screens that are not hidden, at the moment of [`Game::time`].
    pub fn showings(&self, share: f64) -> impl Iterator<Item = Showing> {
        self.objects.values().filter_map(move |object| {
            let Kind::Monitor(target) = &object.kind else {
                return None;
            };
            object.is_visible.then(|| Showing {
                entity: object.entity,
                way: object.place_at(share) * object.from_map,
                lens: self.lens(target, share),
            })
        })
    }

    fn lens(&self, target: &str, share: f64) -> Option<Lens> {
        let (id, camera) = self.camera(target).filter(|(_, camera)| camera.is_on)?;
        Some(Lens {
            id,
            view: view_of(self.objects[&id].place_at(share)),
            field: camera.field,
            fog: camera.fog,
            hides: None,
        })
    }
}
