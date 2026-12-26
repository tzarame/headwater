//! The test map: a small closed place, made from the boxes listed in `world`.
//! Layout of the data: `docs/formats/bsp-v20.md`.
//!
//! The displacement is symmetrical, but its light differs in every direction, as all light does, so
//! that a wrong order shows.

mod compile;
mod crowd;
mod file;
pub mod lamps;
mod shape;

use std::sync::OnceLock;

pub use compile::{AMBIENT, DIRECTED_LIGHT, Prop, Sticker, light};
pub use crowd::{CROWD, CROWD_STEP, crowded_map};
pub use file::{EmbeddedFile, MapFile, pack, zip};

use compile::{Compiler, Material};
use shape::{Plane, cuboid};

use crate::materials::embedded_files;
use crate::model::CRATE;

/// Name of the map in the test game.
pub const MAP: &str = "cellar";

pub const PLAYER_START: [f32; 3] = [256.0, 336.0, 16.0];

/// Stands for (0, 0, 0) of the map in the room with distant buildings, which is 16 times smaller.
pub const SKY_CAMERA: [f32; 3] = [764.0, 60.0, 4.0];

const SOLID: u32 = 0x1;
const WINDOW: u32 = 0x2;
const GRATE: u32 = 0x8;
const WATER: u32 = 0x20;
const PLAYERCLIP: u32 = 0x10000;

const SURF_SKY: u32 = 0x4;
const SURF_WARP: u32 = 0x8;
const SURF_TRANS: u32 = 0x10;
const SURF_TRIGGER: u32 = 0x40;
const SURF_NODRAW: u32 = 0x80;
const SURF_NOLIGHT: u32 = 0x400;
const SURF_BUMPLIGHT: u32 = 0x800;

const fn material(name: &'static str, flags: u32) -> Option<Material> {
    Some(Material { name, flags })
}

const WALL: Option<Material> = material("lantern/wall", 0);
const FLOOR: Option<Material> = material("lantern/floor", 0);
/// Has separate light for three directions.
const BRICK: Option<Material> = material("lantern/brick", SURF_BUMPLIGHT);
/// The same.
const GROUND: Material = Material {
    name: "lantern/ground",
    flags: SURF_BUMPLIGHT,
};
const ONLY_EMBEDDED: Option<Material> = material("lantern/embedded", 0);
const GRATING: Option<Material> = material("lantern/grate", 0);
const GLASS: Option<Material> = material("lantern/glass", SURF_TRANS);
const WATER_TOP: Option<Material> = material("lantern/water", SURF_WARP);
const TRIGGER: Option<Material> = material("tools/toolstrigger", SURF_TRIGGER | SURF_NOLIGHT);
const NODRAW: Option<Material> = material("tools/toolsnodraw", SURF_NODRAW);
const SKY: Option<Material> = material("tools/toolsskybox", SURF_SKY | SURF_NOLIGHT);
/// The compiler leaves no material on invisible barriers.
const NOTHING: Option<Material> = None;

struct Body {
    planes: Vec<Plane>,
    contents: u32,
    material: Option<Material>,
    /// Another material for the side that looks up.
    top: Option<Material>,
}

fn body(mins: [f64; 3], maxs: [f64; 3], contents: u32, material: Option<Material>) -> Body {
    Body {
        planes: cuboid(mins, maxs),
        contents,
        material,
        top: material,
    }
}

/// The room reaches from (0, 0, 0) to (512, 384, 256). East of it lies a second one, sealed off
/// from the first: neither can be seen from the other. The last one is the room of the 3D sky.
fn world() -> Vec<Body> {
    let solid = |mins, maxs, material| body(mins, maxs, SOLID, material);
    let floor = |x: [f64; 2], y: [f64; 2]| solid([x[0], y[0], -64.0], [x[1], y[1], 0.0], FLOOR);
    let mut bodies = vec![
        solid([-16.0, -16.0, 256.0], [528.0, 400.0, 272.0], WALL),
        solid([-16.0, -16.0, 0.0], [0.0, 400.0, 256.0], WALL),
        solid([512.0, -16.0, 0.0], [528.0, 400.0, 256.0], WALL),
        solid([0.0, -16.0, 0.0], [512.0, 0.0, 256.0], WALL),
        solid([0.0, 384.0, 0.0], [512.0, 400.0, 256.0], WALL),
        // The floor goes around the pool and has its own piece below the displacement.
        floor([-16.0, 32.0], [-16.0, 400.0]),
        floor([32.0, 160.0], [-16.0, 224.0]),
        Body {
            top: NODRAW,
            ..floor([32.0, 160.0], [224.0, 352.0])
        },
        floor([32.0, 160.0], [352.0, 400.0]),
        floor([160.0, 352.0], [-16.0, 400.0]),
        floor([352.0, 480.0], [-16.0, 32.0]),
        floor([352.0, 480.0], [160.0, 400.0]),
        floor([480.0, 528.0], [-16.0, 400.0]),
        solid([352.0, 32.0, -64.0], [480.0, 160.0, -48.0], FLOOR),
        Body {
            top: WATER_TOP,
            ..body([352.0, 32.0, -48.0], [480.0, 160.0, -8.0], WATER, NODRAW)
        },
        // Three steps up, then a slope down.
        solid([64.0, 0.0, 0.0], [96.0, 96.0, 16.0], BRICK),
        solid([96.0, 0.0, 0.0], [128.0, 96.0, 32.0], BRICK),
        solid([128.0, 0.0, 0.0], [192.0, 96.0, 48.0], BRICK),
        slope(),
        body([200.0, 200.0, 0.0], [204.0, 296.0, 128.0], GRATE, GRATING),
        body([260.0, 200.0, 0.0], [264.0, 296.0, 128.0], WINDOW, GLASS),
        body(
            [320.0, 200.0, 0.0],
            [328.0, 296.0, 128.0],
            PLAYERCLIP,
            NOTHING,
        ),
    ];
    // A slab that one has to crouch under.
    bodies.push(solid([215.0, 110.0, 56.0], [285.0, 180.0, 64.0], WALL));
    // A closet in the corner behind the start. The way in is behind a closed door, an entity.
    bodies.push(solid([432.0, 340.0, 0.0], [512.0, 344.0, 256.0], WALL));
    bodies.push(solid([432.0, 344.0, 112.0], [440.0, 384.0, 256.0], WALL));
    // Solid rock around the second room, from (600, 0, 0) to (728, 128, 128).
    for (mins, maxs) in [
        ([528.0, -16.0, -64.0], [600.0, 400.0, 272.0]),
        ([728.0, -16.0, -64.0], [744.0, 400.0, 72.0]),
        ([600.0, -16.0, -64.0], [728.0, 0.0, 272.0]),
        ([600.0, 128.0, -64.0], [728.0, 400.0, 272.0]),
        ([600.0, 0.0, -64.0], [728.0, 128.0, 0.0]),
    ] {
        bodies.push(solid(mins, maxs, ONLY_EMBEDDED));
    }
    // The ceiling of the second room and the wall above 72 are windows to the sky. So is everything
    // around the room of the 3D sky, from (760, 0, 0) to (888, 128, 128), except for its floor.
    for (mins, maxs, material) in [
        ([600.0, 0.0, 128.0], [728.0, 128.0, 272.0], SKY),
        ([728.0, -16.0, 72.0], [744.0, 400.0, 272.0], SKY),
        ([744.0, -16.0, -64.0], [760.0, 400.0, 272.0], SKY),
        ([888.0, -16.0, -64.0], [904.0, 400.0, 272.0], SKY),
        ([760.0, -16.0, -64.0], [888.0, 0.0, 272.0], SKY),
        ([760.0, 128.0, -64.0], [888.0, 400.0, 272.0], SKY),
        ([760.0, 0.0, 128.0], [888.0, 128.0, 272.0], SKY),
        ([760.0, 0.0, -64.0], [888.0, 128.0, 0.0], FLOOR),
        // A tower. It seems to reach from (1024, 160, -64) to (1152, 256, 192).
        ([828.0, 70.0, 0.0], [836.0, 76.0, 16.0], BRICK),
    ] {
        bodies.push(solid(mins, maxs, material));
    }
    bodies
}

fn slope() -> Body {
    // The far side of the box is not needed: the slope ends at the floor there.
    let mut planes = cuboid([192.0, 0.0, 0.0], [320.0, 96.0, 48.0]);
    planes.retain(|plane| plane.normal[0] != 1.0 && plane.normal[2] != 1.0);
    planes.push(Plane::new([48.0, 0.0, 128.0], [192.0, 0.0, 48.0]));
    Body {
        planes,
        contents: SOLID,
        material: BRICK,
        top: BRICK,
    }
}

const ENTITIES: &str = r#"{
"classname" "worldspawn"
"skyname" "lantern_sky"
}
{
"classname" "info_player_start"
"origin" "256 336 16"
"angles" "0 270 0"
}
{
"classname" "func_door"
"targetname" "door"
"model" "*1"
}
{
"classname" "trigger_multiple"
"model" "*2"
"OnTrigger" "door,Open"
"OnTrigger" "door,Close"
}
{
"classname" "func_door"
"model" "*3"
}
{
"classname" "info_lantern"
"origin" "300 340 0"
}
{
"classname" "info_lantern"
"origin" "340 340 0"
}
{
"classname" "sky_camera"
"origin" "764 60 4"
"scale" "16"
}
"#;

static BUILT: OnceLock<(Compiler, MapFile)> = OnceLock::new();

/// The map before it is put into a file. Always the same.
pub fn map() -> MapFile {
    BUILT.get_or_init(build).1.clone()
}

/// Other models for [`MapFile::static_props`], in the layout of version 6.
pub fn static_props(props: &[Prop]) -> Vec<u8> {
    BUILT.get_or_init(build).0.static_props(props)
}

/// A map that consists of boxes that are not drawn, each given by two opposite corners. The first list is the
/// world. The others are models that the entities name `*1`, `*2` and so on.
pub fn map_of_boxes(models: &[Vec<[[f64; 3]; 2]>], entities: &str) -> MapFile {
    let mut compiler = Compiler::default();
    // Far above everything: there has to be open space in a map, and something to see.
    let mut lid = vec![body([0.0, 0.0, 4000.0], [16.0, 16.0, 4016.0], SOLID, WALL)];
    for boxes in models {
        let bodies = boxes
            .iter()
            .map(|[min, max]| body(*min, *max, SOLID, NODRAW));
        lid.extend(bodies);
        compiler.add_model(&std::mem::take(&mut lid), None);
    }
    let mut lumps = compiler.lumps();
    lumps[0] = [entities.as_bytes(), b"\0"].concat();
    MapFile {
        version: 20,
        lumps,
        static_props_version: 6,
        static_props: compiler.static_props(&[]),
        embedded: Vec::new(),
    }
}

/// Other stickers for the lump OVERLAYS.
pub fn stickers(stickers: &[Sticker]) -> Vec<u8> {
    BUILT.get_or_init(build).0.stickers(stickers)
}

fn build() -> (Compiler, MapFile) {
    let mut compiler = Compiler::default();
    let ground = ([32.0, 224.0, 0.0], [160.0, 352.0, 0.0]);
    compiler.add_model(&world(), Some((ground, GROUND)));
    let door = body([2.0, 120.0, 0.0], [10.0, 184.0, 112.0], SOLID, BRICK);
    compiler.add_model(&[door], None);
    let trigger = body([400.0, 240.0, 0.0], [480.0, 340.0, 96.0], SOLID, TRIGGER);
    compiler.add_model(&[trigger], None);
    let closet_door = body([432.0, 344.0, 0.0], [440.0, 384.0, 112.0], SOLID, BRICK);
    compiler.add_model(&[closet_door], None);

    for name in ["lantern/poster", "lantern/stain"] {
        compiler.add_sticker_material(Material { name, flags: 0 });
    }

    let mut lumps = compiler.lumps();
    let (on_wall, normal, right) = ([400.0, 0.0, 128.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]);
    lumps[45] = compiler.stickers(&[Sticker::new("lantern/poster", on_wall, normal, right)]);
    // A zero byte ends the text.
    lumps[0] = [ENTITIES.as_bytes(), b"\0"].concat();
    let crates = [Prop {
        angles: [0.0, 45.0, 0.0],
        ..Prop::new(CRATE, [420.0, 300.0, 0.0])
    }];
    let map = MapFile {
        version: 20,
        lumps,
        static_props_version: 6,
        static_props: compiler.static_props(&crates),
        embedded: embedded_files(),
    };
    (compiler, map)
}
