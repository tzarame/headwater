//! What is far away: the flat sky, and the small room of the map with a model of distant buildings.
//! Rules: `docs/formats/bsp-v20.md`, section 16.

use std::collections::BTreeMap;

use glam::{Mat4, Vec3};
use headwater_formats::bsp::{Child, Entity, Map};

use crate::air::Fog;
use crate::geometry::corners;
use crate::materials::{Kind, kind_from_flags};
use crate::placement;

pub(crate) const SOLID: u32 = 0x1;
const DEFAULT_SCALE: f32 = 16.0;

/// Where a side of the flat sky lies and how its picture is turned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkySide {
    pub toward: Vec3,
    /// Where the upper edge of the picture is. The picture is never mirrored.
    pub top: Vec3,
}

const fn side(toward: Vec3, top: Vec3) -> SkySide {
    SkySide { toward, top }
}

/// The sides in the order of [`SKY_SIDES`](crate::materials::SKY_SIDES).
pub const SKY: [SkySide; 6] = [
    side(Vec3::X, Vec3::Z),
    side(Vec3::NEG_X, Vec3::Z),
    side(Vec3::Y, Vec3::Z),
    side(Vec3::NEG_Y, Vec3::Z),
    side(Vec3::Z, Vec3::NEG_X),
    side(Vec3::NEG_Z, Vec3::X),
];

/// The entity `sky_camera`. Its place in the small room stands for (0, 0, 0) of the map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkyCamera {
    pub origin: Vec3,
    /// How many times smaller the room is.
    pub scale: f32,
}

impl SkyCamera {
    /// Where the eyes are in the small room when they are at `eyes` in the map.
    pub fn eyes(self, eyes: Vec3) -> Vec3 {
        self.origin + eyes / self.scale
    }

    /// Moves things from the small room to where they seem to stand in the map.
    pub fn enlarge(self) -> Mat4 {
        Mat4::from_scale(Vec3::splat(self.scale)) * Mat4::from_translation(-self.origin)
    }
}

fn is_camera(entity: &Entity) -> bool {
    entity.class().eq_ignore_ascii_case(b"sky_camera")
}

/// The camera of the 3D sky and what stands around it.
pub(crate) struct Room {
    pub camera: SkyCamera,
    pub fog: Fog,
    /// By number of the leaf and of the face.
    leaves: Vec<bool>,
    faces: Vec<bool>,
}

impl Room {
    /// `None` if the map has no 3D sky or it cannot be used.
    pub fn find(map: &Map, warnings: &mut Vec<String>) -> Option<Self> {
        let mut cameras = map.entities.iter().filter(|entity| is_camera(entity));
        let entity = cameras.next()?;
        if cameras.next().is_some() {
            warnings.push("the map has several cameras for the 3D sky, the first is used".into());
        }
        let mut refuse = |reason: &str| {
            warnings.push(format!("the 3D sky is not shown: {reason}"));
            None
        };
        let Some(origin) = entity.numbers::<3>("origin").map(Vec3::from) else {
            return refuse("the place of its camera cannot be read");
        };
        let mut camera = leaf_at(map, origin);
        let is_solid = |leaf: usize| map.leaves[leaf].contents & SOLID != 0;
        if is_solid(camera) || map.leaves[camera].cluster.is_none() {
            // Some cameras lie exactly on the floor.
            camera = leaf_at(map, origin + Vec3::Z);
        }
        if is_solid(camera) {
            return refuse("its camera is inside something solid");
        }

        let area = map.leaves[camera].area;
        // A little above the feet, which can touch the floor.
        let start = placement::start(map).map(|(feet, _)| leaf_at(map, feet + Vec3::Z));
        let is_shared = start.is_some_and(|start| map.leaves[start].area == area);
        let leaves: Vec<_> = if !is_shared {
            map.leaves.iter().map(|leaf| leaf.area == area).collect()
        } else {
            // What can be seen from the camera instead.
            let visible = map.visibility.as_ref().zip(map.leaves[camera].cluster);
            let visible = visible.and_then(|(all, cluster)| all.visible_from(cluster).ok());
            let Some(visible) = visible else {
                return refuse("its room cannot be told from the rest of the map");
            };
            let is_visible = |cluster| visible.contains(cluster);
            let leaves = map.leaves.iter();
            leaves
                .map(|leaf| leaf.cluster.is_some_and(is_visible))
                .collect()
        };
        if start.is_some_and(|start| leaves[start]) {
            return refuse("the player starts in its room");
        }

        let mut faces = vec![false; map.faces.len()];
        for (leaf, _) in map.leaves.iter().zip(&leaves).filter(|(_, is_in)| **is_in) {
            for &face in &map.leaf_faces[leaf.faces.clone()] {
                faces[usize::from(face)] = true;
            }
        }

        let scale = entity.numbers::<1>("scale").map(|[scale]| scale);
        let scale = scale.filter(|scale| *scale > 0.0).unwrap_or_else(|| {
            warnings.push(format!(
                "the 3D sky has no usable scale, {DEFAULT_SCALE} is used"
            ));
            DEFAULT_SCALE
        });
        Some(Self {
            camera: SkyCamera { origin, scale },
            fog: Fog::new(entity),
            leaves,
            faces,
        })
    }

    /// Whether something that touches these leaves stands in the room. The room is closed, so one
    /// leaf is enough.
    pub fn has_leaves(&self, leaves: &[u16]) -> bool {
        leaves.iter().any(|&leaf| self.leaves[usize::from(leaf)])
    }

    /// Whether a point is in the air of the room. Displacements are in no list of any leaf, but they are
    /// in the room if one of their points is.
    pub fn is_open_at(&self, map: &Map, point: Vec3) -> bool {
        let leaf = leaf_at(map, point);
        self.leaves[leaf] && map.leaves[leaf].contents & SOLID == 0
    }

    /// Whether something stands in the room. `face` is given for faces of the world, `point` lies
    /// right in front of the thing: entities do not have to be in the lists of the leaves.
    pub fn has(&self, map: &Map, face: Option<usize>, point: Vec3) -> bool {
        face.is_some_and(|face| self.faces[face]) || self.leaves[leaf_at(map, point)]
    }
}

/// Tells whether the sky lies behind everything that the eyes see. Otherwise nothing does, and it is black,
/// even where one looks at a window to the sky: so it is in the pictures of the game
/// (`docs/formats/bsp-v20.md`, 16.3).
pub struct Openings {
    /// The windows to the sky: the clusters from which they are looked at, and their corners. `None` if the
    /// map has a 3D sky, and then nobody asks for them.
    windows: Option<Vec<(Vec<usize>, Vec<Vec3>)>>,
}

impl Openings {
    pub fn find(map: &Map) -> Self {
        if map.entities.iter().any(is_camera) {
            return Self { windows: None };
        }
        let mut clusters: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for leaf in &map.leaves {
            for &face in &map.leaf_faces[leaf.faces.clone()] {
                let face = usize::from(face);
                let info = map.faces[face]
                    .texture_info
                    .map(|info| &map.texture_infos[info]);
                let kind = info.and_then(|info| kind_from_flags(info.flags));
                if matches!(kind, Some(Kind::Sky { .. })) {
                    clusters.entry(face).or_default().extend(leaf.cluster);
                }
            }
        }
        let windows = clusters.into_iter();
        let windows = windows.map(|(face, own)| (own, corners(map, &map.faces[face])));
        Self {
            windows: Some(windows.collect()),
        }
    }

    /// Numbers of the windows of which this is true, by a ball around them.
    pub fn seen(&self, is_seen: impl Fn(Vec3, f32) -> bool) -> Vec<usize> {
        let windows = self.windows.iter().flatten().enumerate();
        let windows = windows.filter(|(_, (_, corners))| {
            let middle = corners.iter().sum::<Vec3>() / corners.len() as f32;
            let far = corners.iter().map(|corner| corner.distance(middle));
            is_seen(middle, far.fold(0.0, f32::max))
        });
        windows.map(|(number, _)| number).collect()
    }

    /// `in_view` are the windows that are in the picture, whatever is before them.
    pub fn show_sky(&self, map: &Map, eyes: Vec3, in_view: &[usize]) -> bool {
        /// From there one sees the sky with distant buildings, or the flat one.
        const SEES_SKY: u8 = 0x1 | 0x4;
        let leaf = &map.leaves[leaf_at(map, eyes)];
        if leaf.flags & SEES_SKY == 0 || leaf.contents & SOLID != 0 {
            return false;
        }
        let Some(windows) = &self.windows else {
            return true;
        };
        if in_view.is_empty() {
            return false;
        }
        let visible = map.visibility.as_ref().zip(leaf.cluster);
        let visible = visible.and_then(|(all, cluster)| all.visible_from(cluster).ok());
        visible.is_none_or(|visible| {
            let mut clusters = in_view.iter().flat_map(|number| &windows[*number].0);
            clusters.any(|cluster| visible.contains(*cluster))
        })
    }
}

/// Number of the leaf of the world around a point.
pub fn leaf_at(map: &Map, point: Vec3) -> usize {
    leaf_below(map, map.models[0].root, point)
}

/// The same in the tree of any model, in its own space.
pub fn leaf_below(map: &Map, root: Child, point: Vec3) -> usize {
    let mut child = root;
    loop {
        match child {
            Child::Leaf(leaf) => return leaf,
            Child::Node(node) => {
                let node = &map.nodes[node];
                let plane = &map.planes[node.plane];
                let is_front = Vec3::from(plane.normal).dot(point) > plane.distance;
                child = node.children[usize::from(!is_front)];
            }
        }
    }
}
