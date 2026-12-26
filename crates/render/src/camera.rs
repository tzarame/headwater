use std::sync::atomic::{AtomicU32, Ordering};

use glam::camera::rh::proj::vulkan::perspective_infinite_reverse;
use glam::camera::rh::view::look_to_mat4;
use glam::{Mat4, Vec3, Vec4Swizzles};
use headwater_world::decisions::{HANDS_FIELD, HANDS_NEAR};
use headwater_world::figures::Beam;
use headwater_world::films::{Film, Lens};
use headwater_world::placement::{View, rotation};

/// The beam of a lamp begins so far from it, in units: the lamp is 6 beside the eyes and the body of the player
/// reaches 15, so no wall is ever nearer (`docs/behaviour/flashlight-zoom.md`, 1.3).
const BEAM_NEAR: f32 = 9.0;

/// Between the upper and the lower edge of the picture, in degrees. A choice of the engine: what
/// the game shows is not measured yet.
const FIELD_OF_VIEW: f32 = 60.0;
/// What the user calls that (`docs/behaviour/menu-saves.md`, 2.3).
pub const USUAL_FIELD: u32 = 75;

/// What the user wants to see instead of [`USUAL_FIELD`]: one for the whole program, like its window.
static FIELD: AtomicU32 = AtomicU32::new(USUAL_FIELD);

/// Changes how much is seen in all pictures from now on, in degrees across a picture of 4:3.
pub fn set_field(degrees: u32) {
    FIELD.store(degrees.clamp(10, 160), Ordering::Relaxed);
}

/// What glasses show and how far they have brought the picture nearer: the bits of two numbers.
static ZOOM: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)];

/// Shows less of the map, but larger: a `share` of 1 is `field`, in degrees across a picture of 4:3, whatever
/// the user wants to see otherwise.
pub fn set_zoom(field: f32, share: f32) {
    for (own, value) in ZOOM.iter().zip([field, share]) {
        own.store(value.to_bits(), Ordering::Relaxed);
    }
}

/// Half of the height of the picture at a distance of 1.
fn rise() -> f32 {
    let zoom = [0, 1].map(|n| f32::from_bits(ZOOM[n].load(Ordering::Relaxed)));
    rise_of(FIELD.load(Ordering::Relaxed), zoom)
}

/// How much nearer things seem through the glasses: their distance is multiplied with this.
pub fn closeness() -> f32 {
    rise() / rise_of(FIELD.load(Ordering::Relaxed), [0.0; 2])
}

fn rise_of(field: u32, [near, share]: [f32; 2]) -> f32 {
    let half = |degrees: f32| (degrees.to_radians() / 2.0).tan();
    let share = match field {
        USUAL_FIELD if share == 0.0 => 1.0,
        degrees => {
            let degrees = degrees as f32 + (near - degrees as f32) * share;
            half(degrees) / half(USUAL_FIELD as f32)
        }
    };
    half(FIELD_OF_VIEW) * share
}

/// Nothing closer is shown, in units: the bits of a number.
static NEAR: AtomicU32 = AtomicU32::new(2.0_f32.to_bits());

/// Leaves out more of what is close: a picture that is compared with one of the game has to.
pub fn set_near(units: f32) {
    NEAR.store(units.to_bits(), Ordering::Relaxed);
}

pub fn near() -> f32 {
    f32::from_bits(NEAR.load(Ordering::Relaxed))
}

/// Turns a point of the map into its place in the picture. Depth goes from 1 near the eyes to 0
/// far away, which keeps it exact at any distance.
pub fn matrix(view: &View, [width, height]: [u32; 2]) -> Mat4 {
    let turn = rotation(view.angles);
    let aspect = width as f32 / height as f32;
    let field = 2.0 * rise().atan();
    // In Vulkan y goes down the picture, this function takes care of it.
    let projection = perspective_infinite_reverse(field, aspect, near());
    projection * look_to_mat4(view.position, turn * Vec3::X, turn * Vec3::Z)
}

/// The same for what the hands hold: they have a narrower view of their own, or their cut ends would
/// be seen (`docs/behaviour/weapons.md`, 4.2). As high on every screen.
pub fn hands(view: &View, [width, height]: [u32; 2]) -> Mat4 {
    let across = (HANDS_FIELD.to_radians() / 2.0).tan();
    let field = 2.0 * (across * 3.0 / 4.0).atan();
    let aspect = width as f32 / height as f32;
    let turn = rotation(view.angles);
    let projection = perspective_infinite_reverse(field, aspect, HANDS_NEAR);
    projection * look_to_mat4(view.position, turn * Vec3::X, turn * Vec3::Z)
}

/// The picture that a lamp throws, and what it would see itself: as wide as high.
pub fn beam(beam: &Beam) -> Mat4 {
    let turn = rotation(beam.from.angles);
    let projection = perspective_infinite_reverse(beam.field.to_radians(), 1.0, BEAM_NEAR);
    projection * look_to_mat4(beam.from.position, turn * Vec3::X, turn * Vec3::Z)
}

/// The camera of a second picture, whose field is that of a picture of 4:3 like that of the player, for a screen of
/// this size: with its own field, and the shape and the size of a pixel of the picture. It is half as wide and
/// half as high, because it lies below another one or moves fast (`docs/behaviour/opening.md`, 2.2).
pub fn second(lens: Lens, size: [u32; 2]) -> (Lens, (f32, f32)) {
    let rise = rise_of(USUAL_FIELD, [lens.field, 1.0]);
    let [width, height] = size.map(|side| side as f32);
    let lens = Lens {
        field: 2.0 * rise.atan().to_degrees(),
        ..lens
    };
    (lens, (width / height, 2.0 * rise / (height / 2.0)))
}

/// What a camera of the map sees, and the flat sky around it.
pub fn film(film: &Film) -> (Mat4, Mat4) {
    let turn = rotation(film.view.angles);
    let projection = perspective_infinite_reverse(film.field.to_radians(), film.aspect, near());
    let from = |eyes| projection * look_to_mat4(eyes, turn * Vec3::X, turn * Vec3::Z);
    (from(film.view.position), from(Vec3::ZERO))
}

/// Whether a ball can be in the picture of a camera. Never `false` if a part of it is.
pub fn films(own: &Film, center: Vec3, radius: f32) -> bool {
    holds(film(own).0, center, radius)
}

/// The same picture as a level mirror at a height shows it, upside down. So triangles keep the
/// direction in which their corners follow each other. For points of the map, for the flat sky
/// around the eyes, and where the eyes seem to be.
///
/// Nothing below the mirror is shown: depth is 1 there and not at a distance from the eyes.
pub fn mirrored(view: &View, size: [u32; 2], height: f32) -> (Mat4, Mat4, Vec3) {
    let turn = rotation(view.angles);
    let upside_down = Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0));
    let flip = Mat4::from_scale(Vec3::new(1.0, 1.0, -1.0));
    let mirror = Mat4::from_translation(Vec3::Z * 2.0 * height) * flip;
    let map = upside_down * matrix(view, size) * mirror;
    let around_eyes = View {
        position: Vec3::ZERO,
        ..*view
    };
    let sky = upside_down * matrix(&around_eyes, size) * flip;

    // How steeply the picture looks up at most, and so how fast depth may fall with the height.
    let up = rise();
    let left = up * size[0] as f32 / size[1] as f32;
    let corners = [[1.0, 1.0], [1.0, -1.0], [-1.0, 1.0], [-1.0, -1.0]];
    let rise = corners.map(|[x, y]| -(turn * Vec3::new(1.0, x * left, y * up)).z);
    let steepest = rise.into_iter().fold(0.01, f32::max);
    let [x, y, w] = [0, 1, 3].map(|row| map.row(row));
    let above = Vec3::Z.extend(-height);
    let map = Mat4::from_cols(x, y, w - above / steepest, w).transpose();
    (map, sky, mirror.transform_point3(view.position))
}

/// The size of a pixel of a picture at a distance of 1.
pub fn pixel([_, height]: [u32; 2]) -> f32 {
    2.0 * rise() / height as f32
}

/// How near to the eyes everything counts as seen, in units: the bits of a number.
static REACH: AtomicU32 = AtomicU32::new(0);

/// Rays can show what is behind the eyes. One for the whole program, 0 without rays.
pub(crate) fn set_reach(units: f32) {
    REACH.store(units.to_bits(), Ordering::Relaxed);
}

/// Whether a ball can be in a picture of this size or in what shiny things show there. Never `false`
/// if a part of it is.
pub fn sees(view: &View, size: [u32; 2], center: Vec3, radius: f32) -> bool {
    let reach = f32::from_bits(REACH.load(Ordering::Relaxed));
    let is_near = reach > 0.0 && view.position.distance(center) - radius < reach;
    is_near || in_view(view, size, center, radius)
}

/// The same without reflections.
pub(crate) fn in_view(view: &View, size: [u32; 2], center: Vec3, radius: f32) -> bool {
    holds(matrix(view, size), center, radius)
}

fn holds(matrix: Mat4, center: Vec3, radius: f32) -> bool {
    let [x, y, depth, w] = [0, 1, 2, 3].map(|row| matrix.row(row));
    // The four edges of the picture, and what is too near or behind the eyes.
    let planes = [w + x, w - x, w + y, w - y, w - depth];
    planes.iter().all(|plane| {
        let normal = plane.xyz();
        normal.dot(center) + plane.w >= -radius * normal.length()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What lies on the mirror is where the other picture has it, and what is above it is seen
    /// where its image below would be.
    #[test]
    fn a_mirror_shows_what_is_above_it() {
        let view = View {
            position: Vec3::new(100.0, 200.0, 50.0),
            angles: [20.0, 60.0, 0.0],
        };
        let size = [200, 100];
        let height = -10.0;
        let (map, sky, eyes) = mirrored(&view, size, height);
        assert_eq!(eyes, Vec3::new(100.0, 200.0, -70.0));
        let plain = matrix(&view, size);
        let ahead = Vec3::new(0.5, 0.75_f32.sqrt(), 0.0);
        let mut depths = Vec::new();
        for (distance, above) in [(150.0, 5.0), (400.0, 0.0), (400.0, 60.0), (4000.0, 90.0)] {
            let point = view.position + ahead * distance;
            let point = Vec3::new(point.x, point.y, height + above);
            let image = Vec3::new(point.x, point.y, height - above);
            let (seen, expected) = (map.project_point3(point), plain.project_point3(image));
            assert!((seen.x - expected.x).abs() < 1e-4, "{seen} {expected}");
            assert!((seen.y + expected.y).abs() < 1e-4, "{seen} {expected}");
            assert!((0.0..=1.0 + 1e-6).contains(&seen.z), "{seen}");
            depths.push(seen.z);
            // Below the mirror it is too near to be drawn.
            let below = point - Vec3::Z * (above + 1.0);
            assert!(map.project_point3(below).z > 1.0);
        }
        // On the mirror itself nothing is nearer.
        assert!((depths[1] - 1.0).abs() < 1e-5);
        // Along one way farther things have less depth.
        let way = Vec3::new(ahead.x, ahead.y, 0.2);
        let [near, far] = [500.0, 900.0].map(|t| map.project_point3(eyes + way * t).z);
        assert!(near > far && far > 0.0, "{near} {far}");
        let up = sky.project_point3(Vec3::new(ahead.x, ahead.y, 0.3) * 1000.0);
        let down = Vec3::new(ahead.x, ahead.y, -0.3) * 1000.0 + view.position;
        assert!((up.y + plain.project_point3(down).y).abs() < 1e-4);
    }

    /// Not the static itself: other tests draw at the same time.
    #[test]
    fn glasses_show_less_whatever_else_the_user_wants() {
        let half = |degrees: f32| (degrees / 2.0).to_radians().tan();
        let usual = rise_of(USUAL_FIELD, [30.0, 0.0]);
        assert_eq!(usual, half(FIELD_OF_VIEW));
        for field in [USUAL_FIELD, 110] {
            let rise = |share: f32| rise_of(field, [30.0, share]);
            let near = rise(1.0) / usual;
            assert!((near - half(30.0) / half(75.0)).abs() < 1e-5, "{near}");
            assert!(rise(1.0) < rise(0.5) && rise(0.5) < rise(0.0));
        }
    }

    #[test]
    fn a_ball_is_seen_until_all_of_it_is_outside_of_the_picture() {
        // Along y, twice as wide as high.
        let view = View {
            position: Vec3::new(100.0, 200.0, 50.0),
            angles: [0.0, 90.0, 0.0],
        };
        let sees = |x: f32, y: f32, z: f32| {
            let center = view.position + Vec3::new(x, y, z);
            super::sees(&view, [200, 100], center, 10.0)
        };
        assert!(sees(0.0, 100.0, 0.0));
        assert!(!sees(0.0, -100.0, 0.0));
        // Around the eyes, and just behind them.
        assert!(sees(0.0, 0.0, 0.0));
        assert!(sees(0.0, -7.0, 0.0) && !sees(0.0, -9.0, 0.0));
        // Half of the field of view upwards is 30 degrees, so the edge is at 57.7 at this distance.
        // The ball touches it with its nearest side.
        let edge = 100.0 * 30.0_f32.to_radians().tan();
        let reach = 10.0 / 30.0_f32.to_radians().cos();
        for side in [-1.0, 1.0] {
            assert!(sees(0.0, 100.0, side * (edge + reach - 0.1)));
            assert!(!sees(0.0, 100.0, side * (edge + reach + 0.1)));
            assert!(sees(side * (2.0 * edge + 10.0), 100.0, 0.0));
            assert!(!sees(side * (2.0 * edge + 20.0), 100.0, 0.0));
        }
    }
}
