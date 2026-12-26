//! Materials and textures of the test game and its map, all made here.
//! Rules: `docs/formats/materials.md`.

use crate::map::EmbeddedFile;
use crate::texture::{Encoding, TextureFile};

/// A material that lies both in the game and in the map, with different content.
pub const REPLACED_MATERIAL: &str = "materials/lantern/wall.vmt";
/// A material that lies only in the map.
pub const EMBEDDED_MATERIAL: &str = "materials/lantern/embedded.vmt";

pub const WALL_IN_GAME: &str = r#"LightmappedGeneric
{
	$basetexture "lantern/wall"
	$surfaceprop concrete // sounds of steps
	%keywords "lantern"
}
"#;
/// The same wall in another color.
pub const WALL_IN_MAP: &str = r#""LightmappedGeneric"
{
	"$baseTexture" "Lantern\Wall"
	"$color" "[1 0.5 .25]"
}
"#;
/// Changes a material of the game, the way the map compiler makes its copies.
pub const EMBEDDED_TEXT: &str = r#"patch
{
	include "materials/lantern/brick.vmt"
	replace
	{
		$basetexture "lantern/embedded"
	}
}
"#;

const MATERIALS: &[(&str, &str)] = &[
    ("lantern/Wall", WALL_IN_GAME),
    (
        "lantern/floor",
        r#"LightmappedGeneric
{
	$basetexture lantern/floor
	$detail lantern/noise
	$detailscale 2
	$detailblendfactor .5
	$detailblendmode 0
}
"#,
    ),
    (
        "lantern/brick",
        r#"LightmappedGeneric
{
	$basetexture lantern/brick
	$basetexturetransform "center .5 .5 scale 2 2 rotate 0 translate 0 0"
	$bumpmap lantern/brick_normal
}
"#,
    ),
    (
        "lantern/ground",
        r#"WorldVertexTransition
{
	$basetexture lantern/ground
	$basetexture2 lantern/moss
	$bumpmap lantern/brick_normal
	$bumpmap2 lantern/moss_normal
}
"#,
    ),
    (
        "lantern/grate",
        r#"LightmappedGeneric
{
	$basetexture lantern/grate
	$alphatest 1
	$nocull 1
}
"#,
    ),
    (
        "lantern/glass",
        r#"LightmappedGeneric
{
	$basetexture lantern/glass
	$translucent 1
}
"#,
    ),
    (
        "lantern/water",
        r#"Water
{
	%compilewater 1
	$abovewater 1
	$fogenable 1
	$fogcolor "{20 60 70}"
	$normalmap lantern/waves
	$reflectamount .3
	$refractamount .5
	Proxies
	{
		AnimatedTexture { animatedtextureframerate 30 }
		WaterLOD { }
	}
}
"#,
    ),
    (
        "lantern/poster",
        r#"LightmappedGeneric { $basetexture lantern/poster $translucent 1 }"#,
    ),
    (
        "lantern/stain",
        r#"LightmappedGeneric { $basetexture lantern/moss $translucent 1 }"#,
    ),
    (
        "models/lantern/crate",
        r#"VertexLitGeneric { $basetexture models/lantern/crate $surfaceprop wood }"#,
    ),
    (
        "models/lantern/crate_painted",
        r#"VertexLitGeneric { $basetexture models/lantern/crate $color2 "{80 160 255}" }"#,
    ),
    (
        "models/lantern/iron",
        r#"VertexLitGeneric { $basetexture lantern/wall }"#,
    ),
    (
        "models/lantern/pane",
        r#"VertexLitGeneric { $basetexture lantern/glass $translucent 1 }"#,
    ),
    (
        "tools/toolsskybox",
        r#"LightmappedGeneric { %compilesky 1 $basetexture tools/none }"#,
    ),
    (
        "tools/toolsnodraw",
        r#"LightmappedGeneric { %compilenodraw 1 $basetexture tools/none }"#,
    ),
    (
        "tools/toolstrigger",
        r#"LightmappedGeneric { %compiletrigger 1 $basetexture tools/none }"#,
    ),
];

const ONE_BIT_ALPHA: u32 = 0x1000;
const EIGHT_BIT_ALPHA: u32 = 0x2000;
const NORMAL_MAP: u32 = 0x80;
/// Clamp S, Clamp T, No Mipmaps and No LOD.
const SKY_FLAGS: u32 = 0x4 | 0x8 | 0x100 | 0x200;
/// As the map says.
const SIDE: u16 = 64;

/// Files below the folder of the game. Some capital letters on purpose: references have none.
pub fn files() -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    for (name, text) in MATERIALS {
        files.push((format!("Materials/{name}.vmt"), text.as_bytes().to_vec()));
    }
    for (name, texture) in textures() {
        files.push((format!("Materials/lantern/{name}.vtf"), texture.encode()));
    }
    // Another color in each quarter, so that a turned or mirrored picture can be seen.
    let crate_side = TextureFile::paint(SIDE, Encoding::Bgr888, |x, y| {
        let is_edge = [x, y].iter().any(|v| !(0.06..0.94).contains(v));
        match (is_edge, x < 0.5, y < 0.5) {
            (true, ..) => [90, 60, 30, 255],
            (_, true, true) => [220, 170, 60, 255],
            (_, false, true) => [170, 110, 60, 255],
            (_, true, false) => [150, 90, 40, 255],
            (_, false, false) => [120, 80, 50, 255],
        }
    });
    let name = "Materials/models/lantern/crate.vtf".to_owned();
    files.push((name, crate_side.encode()));
    // A color for each side, so that a wrong side can be seen.
    for (side, color) in [
        ("rt", [200, 60, 60]),
        ("lf", [60, 200, 60]),
        ("bk", [60, 60, 200]),
        ("ft", [200, 200, 60]),
        ("up", [90, 150, 230]),
        ("dn", [80, 70, 60]),
    ] {
        let name = format!("skybox/lantern_sky{side}");
        let [r, g, b] = color;
        let mut texture = TextureFile::paint(16, Encoding::Dxt1, |_, _| [r, g, b, 255]);
        texture.flags = SKY_FLAGS;
        files.push((format!("Materials/{name}.vtf"), texture.encode()));
        let text = format!("UnlitGeneric {{ $basetexture {name} $nofog 1 $ignorez 1 }}");
        files.push((format!("Materials/{name}.vmt"), text.into_bytes()));
    }
    files
}

/// Different formats and versions on purpose.
fn textures() -> [(&'static str, TextureFile); 12] {
    let is_odd = |x: f64, y: f64| ((x * 8.0) as u32 + (y * 8.0) as u32) % 2 == 1;
    let lines = |x: f64, count: f64| (x * count).fract() < 0.25;
    let wall = TextureFile::paint(SIDE, Encoding::Bgr888, |_, y| {
        let level = if lines(y, 4.0) { 150 } else { 190 };
        [level, level, level - 20, 255]
    });
    let floor = TextureFile::paint(SIDE, Encoding::Dxt1, |x, y| {
        let level = if is_odd(x, y) { 110 } else { 140 };
        [level, level, level, 255]
    });
    let brick = TextureFile::paint(SIDE, Encoding::Dxt1, |x, y| {
        if lines(x, 4.0) || lines(y, 8.0) {
            [130, 120, 110, 255]
        } else {
            [160, 70, 50, 255]
        }
    });
    let ground = TextureFile::paint(SIDE, Encoding::Dxt1, |_, _| [120, 90, 60, 255]);
    let moss = TextureFile::paint(SIDE, Encoding::Dxt3, |_, _| [60, 130, 50, 255]);
    let mut grate = TextureFile::paint(SIDE, Encoding::Dxt1, |x, y| {
        let is_bar = lines(x, 4.0) || lines(y, 4.0);
        [90, 90, 100, if is_bar { 255 } else { 0 }]
    });
    let mut glass = TextureFile::paint(SIDE, Encoding::Bgra8888, |x, _| {
        [150, 200, 210, if lines(x, 2.0) { 120 } else { 60 }]
    });
    // Leans along u in one part and along v in another, and never the same way in both directions.
    let mut brick_normal =
        TextureFile::paint(SIDE, Encoding::Dxt1, |x, y| match (x < 0.25, y < 0.25) {
            (true, _) => [200, 128, 230, 255],
            (_, true) => [120, 60, 220, 255],
            _ => [128, 128, 255, 255],
        });
    let mut moss_normal = TextureFile::paint(SIDE, Encoding::Dxt5, |x, _| {
        [if x < 0.5 { 90 } else { 150 }, 140, 240, 255]
    });
    (brick_normal.flags, moss_normal.flags) = (NORMAL_MAP, NORMAL_MAP | EIGHT_BIT_ALPHA);
    let noise = TextureFile::paint(SIDE, Encoding::Dxt1, |x, y| {
        let level = if is_odd(x, y * 0.5) { 100 } else { 170 };
        [level, level, level, 255]
    });
    // Another color in each quarter, and nothing around them.
    let mut poster = TextureFile::paint(SIDE, Encoding::Dxt5, |x, y| {
        let is_edge = [x, y].iter().any(|v| !(0.06..0.94).contains(v));
        match (is_edge, x < 0.5, y < 0.5) {
            (true, ..) => [120, 120, 120, 0],
            (_, true, true) => [200, 40, 40, 255],
            (_, false, true) => [40, 180, 60, 255],
            (_, true, false) => [50, 70, 200, 255],
            (_, false, false) => [220, 210, 60, 255],
        }
    });
    poster.flags = EIGHT_BIT_ALPHA;
    grate.flags = ONE_BIT_ALPHA;
    grate.minor_version = 4;
    glass.flags = EIGHT_BIT_ALPHA;
    glass.minor_version = 0;
    // Two frames that lean to opposite sides.
    let mut waves = TextureFile::paint(1, Encoding::Bgra8888, |_, _| [140, 128, 255, 255]);
    let second = TextureFile::paint(1, Encoding::Bgra8888, |_, _| [116, 128, 255, 255]);
    waves.frames = 2;
    waves.image.extend(second.image);
    [
        ("waves", waves),
        ("wall", wall),
        ("floor", floor),
        ("brick", brick),
        ("ground", ground),
        ("moss", moss),
        ("grate", grate),
        ("glass", glass),
        ("brick_normal", brick_normal),
        ("moss_normal", moss_normal),
        ("noise", noise),
        ("poster", poster),
    ]
}

/// Files inside the test map. Capital letters on purpose: names are looked up without regard to
/// case.
pub fn embedded_files() -> Vec<EmbeddedFile> {
    // Smaller than the map says, which is allowed; it keeps the map small.
    let texture = TextureFile::paint(16, Encoding::Dxt5, |x, _| {
        [180, 140, (x * 200.0) as u8, 255]
    });
    let file = |name: &str, data: Vec<u8>| EmbeddedFile {
        name: name.to_owned(),
        data,
    };
    vec![
        file(REPLACED_MATERIAL, WALL_IN_MAP.into()),
        file("Materials/Lantern/Embedded.vmt", EMBEDDED_TEXT.into()),
        file("materials/lantern/Embedded.vtf", texture.encode()),
    ]
}
