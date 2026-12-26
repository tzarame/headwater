//! Cameras of the map, and the screens that show what they see. Rules: `docs/behaviour/screens.md`.

use glam::{Affine3A, DAffine3, Vec3};

use crate::air::{Fog, Haze};
use crate::geometry::Vertex;
use crate::placement::View;

/// A camera of the map that is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    /// Different for every camera.
    pub id: u32,
    pub view: View,
    /// How wide and how high its picture is, in degrees.
    pub field: f32,
    /// Its own, in place of that of the map if it is on.
    pub fog: Fog,
    /// Number of the entity that carries it, if that would only be in the way.
    pub hides: Option<usize>,
}

/// A screen of the map that is not hidden.
pub struct Showing {
    /// Number of the entity.
    pub entity: usize,
    /// How far it is from where the map has it.
    pub way: DAffine3,
    /// `None`: it has no camera, or one that is off.
    pub lens: Option<Lens>,
}

/// How many points the picture of a camera has to each side: `docs/behaviour/screens.md`, section 4.
pub const SIDE: u32 = 256;

/// What a camera sees in one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Film {
    pub id: u32,
    pub view: View,
    /// How high its picture is, in degrees, and how much wider than high.
    pub field: f32,
    pub aspect: f32,
    /// The size of a point of the picture at a distance of 1.
    pub pixel: f32,
    /// See [`Lens::hides`].
    pub hides: Option<usize>,
    /// In the map and in the room of the 3D sky.
    pub fog: [Option<Haze>; 2],
    /// See [`Frame::hides_sky`](crate::figures::Frame::hides_sky).
    pub hides_sky: bool,
    /// Nobody would notice if it were drawn less often.
    pub is_small: bool,
}

/// A surface that shows what a camera sees, where the map has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pane {
    pub center: Vec3,
    pub radius: f32,
    normal: Vec3,
    is_two_sided: bool,
}

impl Pane {
    pub fn new(center: Vec3, corners: impl Iterator<Item = Vertex>, is_two_sided: bool) -> Self {
        let mut pane = Self {
            center,
            radius: 0.0,
            normal: Vec3::ZERO,
            is_two_sided,
        };
        for corner in corners {
            pane.radius = pane.radius.max(center.distance(corner.position.into()));
            pane.normal = corner.normal.into();
        }
        pane
    }

    /// Its middle, a little in front of it on the side of the eyes. `None` if it is seen from behind.
    pub fn toward(&self, way: &Affine3A, eyes: Vec3) -> Option<Vec3> {
        let center = way.transform_point3(self.center);
        let normal = way.transform_vector3(self.normal);
        let ahead = normal.dot(eyes - center);
        (ahead > 0.0 || self.is_two_sided).then(|| center + normal * ahead.signum())
    }

    /// Whether both are layers of one screen: the maps lay up to six on each other, one unit apart.
    pub fn is_layer_with(&self, other: &Self) -> bool {
        const THICKEST: f32 = 8.0;
        self.center.distance(other.center) < THICKEST
            && (self.radius - other.radius).abs() < 1.0
            && self.normal.dot(other.normal) > 0.99
    }
}

/// How the picture is mixed with a second one before anything lies over it, see `script_intro`:
/// `docs/behaviour/opening.md`, 2.2.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blend {
    /// By their numbers there: the way of mixing that goes, and the one that comes.
    pub modes: [u32; 2],
    /// How much of the second one counts, from 0 to 1.
    pub share: f32,
    /// The second picture is that of [`Frame::film`](crate::figures::Frame::film). Without it that is black.
    pub has_second: bool,
}

impl Blend {
    /// Whether nothing comes of it.
    pub fn is_plain(&self) -> bool {
        /// Only the first picture, whatever the second one shows.
        const FIRST: u32 = 8;
        const PLAIN: [u32; 4] = [0, 6, FIRST, 9];
        let is_plain = |mode: &u32| *mode == FIRST || !self.has_second && PLAIN.contains(mode);
        self.modes.iter().all(is_plain)
    }
}
