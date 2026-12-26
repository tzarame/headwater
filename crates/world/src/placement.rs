//! Where things stand in the map and which way they look.

use glam::{DAffine3, DQuat, EulerRot, Mat3, Vec3};
use headwater_formats::bsp::{Entity, Map};

/// `spawnflags` bit of the starting place that wins over others.
const MASTER: u32 = 0x1;

/// A place and a direction to look in. Angles are in degrees, see [`rotation`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub position: Vec3,
    pub angles: [f32; 3],
}

/// Turns the axes of a thing: x looks forward, y to the left, z up.
///
/// The angles are pitch around y, yaw around z and roll around x, all counterclockwise when seen
/// from the end of the axis, so that a positive pitch looks down. Roll applies first, yaw last.
pub fn rotation([pitch, yaw, roll]: [f32; 3]) -> Mat3 {
    let [yaw, pitch, roll] = [yaw, pitch, roll].map(f32::to_radians);
    Mat3::from_euler(EulerRot::ZYX, yaw, pitch, roll)
}

/// Where an entity stands: its turn and its origin.
pub fn of_entity(entity: &Entity) -> (Mat3, Vec3) {
    let origin = entity.numbers::<3>("origin").unwrap_or_default();
    let angles = entity.numbers::<3>("angles").unwrap_or_default();
    (rotation(angles), origin.into())
}

/// The same with the precision that movement needs: from the space of the entity to that of the map.
pub fn exact(entity: &Entity) -> DAffine3 {
    let numbers = |key| entity.numbers::<3>(key).unwrap_or_default().map(f64::from);
    let [pitch, yaw, roll] = numbers("angles").map(f64::to_radians);
    let turn = DQuat::from_euler(EulerRot::ZYX, yaw, pitch, roll);
    DAffine3::from_rotation_translation(turn, numbers("origin").into())
}

/// The angles of a turn, as [`exact`] reads them.
pub fn angles(turn: DQuat) -> [f64; 3] {
    let (yaw, pitch, roll) = turn.to_euler(EulerRot::ZYX);
    [pitch, yaw, roll].map(f64::to_degrees)
}

/// Where the player starts: the origin of the starting place and its angles, or `None` if the map
/// has no such place.
pub fn start(map: &Map) -> Option<(Vec3, [f32; 3])> {
    let is_start = |entity: &&Entity| entity.class().eq_ignore_ascii_case(b"info_player_start");
    let is_master = |entity: &&Entity| {
        let flags = entity.numbers::<1>("spawnflags").unwrap_or_default();
        flags[0] as u32 & MASTER != 0
    };
    let mut starts = map.entities.iter().filter(is_start);
    let first = starts.clone().next()?;
    let entity = starts.find(is_master).unwrap_or(first);
    let origin = Vec3::from(entity.numbers::<3>("origin").unwrap_or_default());
    let angles = entity.numbers::<3>("angles").unwrap_or_default();
    Some((origin, angles))
}

/// The middle of the world, for maps without a starting place.
pub fn middle(map: &Map) -> View {
    let world = &map.models[0];
    View {
        position: Vec3::from(world.mins).midpoint(Vec3::from(world.maxs)),
        angles: [0.0; 3],
    }
}
