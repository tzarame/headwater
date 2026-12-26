//! Water in maps that are made of boxes.

#![allow(dead_code)]

use headwater_formats::bsp::{Child, Leaf, Map, Node, Plane};

const WATER: u32 = 0x20;

/// With the brushes of the world in it: they are found that way.
fn leaf(map: &Map, contents: u32) -> Leaf {
    Leaf {
        contents,
        cluster: None,
        area: 0,
        flags: 0,
        bounds: None,
        faces: 0..0,
        brushes: map.leaves[1].brushes.clone(),
        water: None,
        ambient_samples: 0..0,
    }
}

/// Everything on this side of a plane goes on to `child`, and the rest is in the air.
pub fn cut(map: &mut Map, normal: [f32; 3], distance: f32, child: Child) -> Child {
    let air = map.leaves.len();
    map.leaves.push(leaf(map, 0));
    map.planes.push(Plane { normal, distance });
    map.nodes.push(Node {
        plane: map.planes.len() - 1,
        children: [Child::Leaf(air), child],
        bounds: None,
        faces: 0..0,
        area: -1,
    });
    Child::Node(map.nodes.len() - 1)
}

pub fn wet_leaf(map: &mut Map) -> Child {
    map.leaves.push(leaf(map, WATER));
    Child::Leaf(map.leaves.len() - 1)
}

/// The whole map is under water up to this height.
pub fn flood(map: &mut Map, surface: f32) {
    let water = wet_leaf(map);
    map.models[0].root = cut(map, [0.0, 0.0, 1.0], surface, water);
}
