//! Scenarios about materials and missing content from
//! `openspec/changes/open-first-map/specs/map-rendering/spec.md`, as far as they need no picture,
//! and the one about a material packed into the map from `map-loading/spec.md`.

use std::ffi::OsStr;
use std::fs;

use headwater_files::Game;
use headwater_formats::bsp::{Cubemap, Map, TextureInfo};
use headwater_formats::vmt::Transform;
use headwater_formats::vtf::Format;
use headwater_test_game::{
    Archive, CRATE, Encoding, GAME, MAP, MapFile, PackedFile, Prop, TempDir, TextureFile, map,
    static_props, temporary, write_file,
};
use headwater_world::materials::{
    CHECKERBOARD, Counts, Kind, Material, Materials, Normals, Outcome, SKY_SIDES, Second,
};
use headwater_world::models::Models;

/// The test game, some files of which a test replaces. Its map has no models.
struct Place(TempDir);

impl Place {
    fn new() -> Self {
        let place = Self(temporary());
        place.write_map(&map());
        place
    }

    fn write(&self, name: &str, content: impl AsRef<[u8]>) {
        let name = format!("Materials/{name}");
        write_file(&self.0.path().join(GAME).join(name), content);
    }

    fn remove(&self, name: &str) {
        let name = format!("Materials/{name}");
        fs::remove_file(self.0.path().join(GAME).join(name)).unwrap();
    }

    fn write_map(&self, file: &MapFile) {
        let name = format!("maps/{MAP}.bsp");
        let mut file = file.clone();
        file.static_props = static_props(&[]);
        write_file(&self.0.path().join(GAME).join(name), file.encode());
    }

    fn load(&self) -> (Map, Materials) {
        let mut game = Game::open(self.0.path(), GAME).unwrap();
        let map = game.open_map(OsStr::new(MAP)).unwrap();
        let materials = Materials::load(&game, &map, &Models::load(&game, &map));
        // Every number must be usable without checks.
        for material in &materials.materials {
            let normals = [material.normals, material.second_normals];
            let others = [material.base, material.second, material.detail];
            for texture in normals.into_iter().chain(others).flatten() {
                assert!(materials.textures[texture].level_count() > 0);
            }
        }
        (map, materials)
    }

    /// Loads the game with this text as the material of the floor.
    fn floor(&self, text: &str) -> (Material, Materials) {
        self.write("lantern/floor.vmt", text);
        let (_, materials) = self.load();
        (find(&materials, "lantern/floor").clone(), materials)
    }
}

fn find<'a>(materials: &'a Materials, name: &str) -> &'a Material {
    let file = format!("materials/{name}.vmt");
    let mut found = materials.materials.iter().filter(|m| m.name == file);
    let material = found.next().expect(name);
    assert!(found.next().is_none(), "{name} is loaded once");
    material
}

fn counts(resolved: usize, substituted: usize, unsupported: usize) -> Counts {
    Counts {
        resolved,
        substituted,
        unsupported,
    }
}

/// The test map with other flags on the surfaces of its trigger.
fn map_with_trigger_flags(flags: u32) -> MapFile {
    let mut file = map();
    for info in file.lumps[6].as_chunks_mut::<72>().0 {
        if info[64..68] == 0x440_u32.to_le_bytes() {
            info[64..68].copy_from_slice(&flags.to_le_bytes());
        }
    }
    file
}

fn texture_name(materials: &Materials, number: Option<usize>) -> &str {
    &materials.textures[number.expect("there is a texture")].name
}

#[test]
fn every_kind_of_surface_is_recognised() {
    let (map, materials) = Place::new().load();
    assert_eq!(materials.warnings, [""; 0]);
    assert_eq!(materials.material_counts, counts(19, 0, 0));
    assert_eq!(materials.texture_counts, counts(19, 0, 0));

    let mut seen = Vec::new();
    for info in map.faces.iter().filter_map(|face| face.texture_info) {
        let (material, kind) = materials.of_surface(&map.texture_infos[info]);
        let name = material.name.strip_prefix("materials/").unwrap();
        let expected = match name {
            "lantern/grate.vmt" => Kind::Cutout { threshold: 0.5 },
            "lantern/glass.vmt" => Kind::Transparent {
                uses_texture_alpha: true,
                is_additive: false,
            },
            "lantern/water.vmt" => Kind::Water,
            "tools/toolsskybox.vmt" => Kind::Sky { is_flat: false },
            "tools/toolstrigger.vmt" => Kind::NotDrawn,
            _ => Kind::Opaque,
        };
        assert_eq!(kind, expected, "{name}");
        let is_lit = !name.starts_with("tools/") && kind != Kind::Water;
        assert_eq!(material.is_lit, is_lit, "{name}");
        // Only the ground mixes two textures, only the grate has two sides.
        assert_eq!(material.second.is_some(), name == "lantern/ground.vmt");
        assert_eq!(material.is_two_sided, name == "lantern/grate.vmt");
        seen.push(name.to_owned());
    }
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), 10, "{seen:?}");

    let ground = find(&materials, "lantern/ground");
    let names = [ground.base, ground.second].map(|n| texture_name(&materials, n));
    assert_eq!(
        names,
        ["materials/lantern/ground.vtf", "materials/lantern/moss.vtf"]
    );
    let water = find(&materials, "lantern/water");
    assert_eq!((water.base, water.opacity), (None, 0.8));
    assert_eq!(water.color, [20.0, 60.0, 70.0].map(|value| value / 255.0));
    let brick = find(&materials, "lantern/brick");
    assert!(matches!(brick.transform, Some(Transform::Parts { scale, .. }) if scale == [2.0; 2]));
    // What is not interpreted can still be looked up.
    let source = water.source.as_ref().unwrap();
    assert_eq!(source.text("$fogenable"), Some("1"));
}

#[test]
fn textures_are_kept_as_stored_and_can_be_unpacked() {
    let (_, materials) = Place::new().load();
    let texture = |name: &str| {
        let number = find(&materials, name).base.unwrap();
        &materials.textures[number]
    };
    for (name, format, size) in [
        ("lantern/wall", Format::Bgr888, 64 * 64 * 3),
        ("lantern/floor", Format::Dxt1, 64 * 64 / 2),
        ("lantern/grate", Format::Dxt1OneBitAlpha, 64 * 64 / 2),
        ("lantern/glass", Format::Bgra8888, 64 * 64 * 4),
    ] {
        let texture = texture(name);
        assert_eq!((texture.format, texture.level_count()), (format, 7));
        assert_eq!(texture.repeats(), [true; 2]);
        let level = texture.level(0);
        assert_eq!((level.width, level.height), (64, 64));
        assert_eq!(level.data.len(), size);
        assert_eq!(texture.level(6).width, 1);
        assert_eq!(level.to_rgba().unwrap().len(), 64 * 64 * 4);
        let pixels = 4096 + 1024 + 256 + 64 + 16 + 4 + 1;
        assert_eq!(texture.unpacked_size(), 4 * pixels);
    }
    // The middle of a gap in the grate, and two bars.
    let grate = texture("lantern/grate").level(0).to_rgba().unwrap();
    let alpha = |x: usize, y: usize| grate[(y * 64 + x) * 4 + 3];
    assert_eq!((alpha(10, 10), alpha(1, 10), alpha(10, 1)), (0, 255, 255));
    let glass = texture("lantern/glass").level(0).to_rgba().unwrap();
    assert_eq!((glass[3], glass[20 * 4 + 3]), (120, 60));
}

#[test]
fn files_in_the_map_come_first() {
    let (_, materials) = Place::new().load();
    // The wall lies in both places, and the map colors it.
    let wall = find(&materials, "lantern/wall");
    assert_eq!(wall.color, [1.0, 0.5, 0.25]);
    // A patch in the map changes a material of the game and brings its own texture.
    let embedded = find(&materials, "lantern/embedded");
    assert_eq!(embedded.outcome, Outcome::Resolved);
    let name = texture_name(&materials, embedded.base);
    assert_eq!(name, "materials/lantern/embedded.vtf");
    let source = embedded.source.as_ref().unwrap();
    assert_eq!(source.shader, "LightmappedGeneric");
    assert!(embedded.transform.is_some(), "kept from the original");
}

#[test]
fn the_sky_has_six_sides() {
    let place = Place::new();
    let (_, materials) = place.load();
    for (number, side) in materials.sky.unwrap().into_iter().zip(SKY_SIDES) {
        let material = &materials.materials[number];
        assert_eq!(
            texture_name(&materials, material.base),
            format!("materials/skybox/lantern_sky{side}.vtf")
        );
        assert!(!material.is_lit);
        let texture = &materials.textures[material.base.unwrap()];
        assert_eq!(texture.repeats(), [false; 2]);
        // Its flags allow only the largest level.
        assert_eq!((texture.level_count(), texture.level(0).width), (1, 16));
    }

    place.remove("skybox/lantern_skyup.vmt");
    let mut wide = TextureFile::paint(16, Encoding::Bgr888, |_, _| [9; 4]);
    (wide.height, wide.levels) = (8, 1);
    wide.image = vec![0; 16 * 8 * 3];
    place.write("skybox/lantern_skydn.vtf", wide.encode());
    let (_, materials) = place.load();
    let up = &materials.materials[materials.sky.unwrap()[4]];
    assert_eq!(up.outcome, Outcome::Substituted);
    assert_eq!(up.base, Some(CHECKERBOARD));
    // A side may be wide: its material tells how it lies.
    assert_eq!(materials.warnings.len(), 1, "{:?}", materials.warnings);
    assert!(materials.warnings[0].contains("lantern_skyup.vmt"));

    // Without a usable name there is no sky, and nothing else changes.
    for (name, warnings) in [("", 0), ("../../a", 1)] {
        let mut file = map();
        let text = String::from_utf8(file.lumps[0].clone()).unwrap();
        file.lumps[0] = text.replace("lantern_sky", name).into_bytes();
        place.write_map(&file);
        let (_, materials) = place.load();
        assert_eq!(materials.sky, None);
        assert_eq!(materials.warnings.len(), warnings);
        assert_eq!(materials.material_counts, counts(13, 0, 0));
    }
}

#[test]
fn flags_of_the_map_come_before_the_material() {
    let (map, materials) = Place::new().load();
    let mut infos = map.texture_infos.iter();
    let is_wall =
        |info: &&TextureInfo| materials.of_surface(info).0.name == "materials/lantern/wall.vmt";
    let wall = infos.find(is_wall).unwrap();
    for (flags, kind) in [
        (0, Kind::Opaque),
        (0x10, Kind::Opaque),
        (0x2, Kind::Sky { is_flat: true }),
        (0x4, Kind::Sky { is_flat: false }),
        (0x440, Kind::NotDrawn),
        (0x80, Kind::NotDrawn),
        (0x100, Kind::NotDrawn),
        (0x200, Kind::NotDrawn),
    ] {
        let info = TextureInfo { flags, ..*wall };
        assert_eq!(materials.of_surface(&info).1, kind, "{flags:#x}");
    }
}

#[test]
fn surfaces_with_one_material_are_judged_together() {
    const TEXDATA: usize = 2;
    const TEXINFO: usize = 6;
    let place = Place::new();
    let (original, _) = place.load();
    let number = |name: &str| {
        let is_it = |data| original.material(data).unwrap().lowercase() == name.as_bytes();
        original.texture_data.iter().position(is_it).unwrap()
    };
    let floor = number("materials/lantern/floor.vmt");
    let wall = number("materials/lantern/wall.vmt");
    let brick = number("materials/lantern/brick.vmt");
    let mut file = map();
    // Only the first of several surfaces is hidden, only the first is water.
    for (data, flag) in [(wall, 0x80_u32), (floor, 0x8)] {
        let mut infos = original.texture_infos.iter();
        let info = infos.position(|info| info.data == data).unwrap();
        assert!(infos.any(|info| info.data == data));
        file.lumps[TEXINFO][info * 72 + 64..][..4].copy_from_slice(&flag.to_le_bytes());
    }
    // The bricks get the name of the wall.
    let name = file.lumps[TEXDATA][wall * 32 + 12..][..4].to_vec();
    file.lumps[TEXDATA][brick * 32 + 12..][..4].copy_from_slice(&name);
    place.write_map(&file);
    place.remove("lantern/floor.vmt");

    let (_, materials) = place.load();
    assert!(find(&materials, "lantern/wall").base.is_some());
    assert_eq!(find(&materials, "lantern/floor").kind, Kind::Water);
    assert_eq!(materials.material_counts, counts(17, 1, 0));
}

#[test]
fn hidden_materials_need_no_files() {
    let place = Place::new();
    for name in ["toolsskybox", "toolsnodraw", "toolstrigger"] {
        place.remove(&format!("tools/{name}.vmt"));
    }
    place.write_map(&map_with_trigger_flags(0x400));
    let (_, materials) = place.load();
    assert_eq!(materials.warnings, [""; 0]);
    assert_eq!(materials.material_counts, counts(19, 0, 0));
    // The flags of its surfaces do not hide it, its name does.
    let trigger = find(&materials, "tools/toolstrigger");
    assert_eq!(trigger.kind, Kind::NotDrawn);

    for (text, kind) in [
        ("$no_draw 1", Kind::NotDrawn),
        ("%compileclip 1", Kind::NotDrawn),
        ("%compilesky 1", Kind::Sky { is_flat: false }),
        ("%compileclip 0 $color 1", Kind::Opaque),
    ] {
        let (floor, materials) = place.floor(&format!("LightmappedGeneric {{ {text} }}"));
        assert_eq!((floor.kind, floor.outcome), (kind, Outcome::Resolved));
        assert_eq!(materials.warnings, [""; 0]);
    }
}

#[test]
fn unknown_tool_materials_are_drawn() {
    let place = Place::new();
    // Names that are not longer, so that nothing else in the map moves.
    for (name, warnings) in [("tools/toolsmystery", 1), ("tools/toolsblack", 0)] {
        let mut file = map_with_trigger_flags(0);
        let text = &mut file.lumps[43];
        let old = b"tools/toolstrigger";
        let at = text.windows(old.len()).position(|part| part == old);
        text[at.unwrap()..][..old.len()].fill(0);
        text[at.unwrap()..][..name.len()].copy_from_slice(name.as_bytes());
        place.write_map(&file);
        place.write(
            &format!("{name}.vmt"),
            "UnlitGeneric { $basetexture lantern/floor }",
        );
        let (_, materials) = place.load();
        let material = find(&materials, name);
        assert_eq!(material.kind, Kind::Opaque);
        assert!(material.base.is_some());
        let found = &materials.warnings;
        assert_eq!(found.len(), warnings, "{found:?}");
        assert!(found.iter().all(|line| line.contains(name)), "{found:?}");
    }
}

#[test]
fn transparency_follows_the_parameters() {
    let cutout = |threshold| Kind::Cutout { threshold };
    let transparent = |uses_texture_alpha, is_additive| Kind::Transparent {
        uses_texture_alpha,
        is_additive,
    };
    let place = Place::new();
    for (text, kind, opacity, warnings) in [
        ("$alphatest 1 $alphatestreference .3", cutout(0.3), 1.0, 0),
        ("$alphatest 1 $translucent 1", cutout(0.5), 1.0, 1),
        ("$alphatest 1 $alpha .5", cutout(0.5), 0.5, 0),
        ("$translucent 1 $alpha .5", transparent(true, false), 0.5, 0),
        ("$alpha .5", transparent(false, false), 0.5, 0),
        ("$additive 1", transparent(false, true), 1.0, 0),
        (
            "$additive 1 $translucent 1",
            transparent(true, true),
            1.0,
            0,
        ),
        ("$translucent 0", Kind::Opaque, 1.0, 0),
        ("$translucent maybe $alpha nan", Kind::Opaque, 1.0, 2),
    ] {
        let text = format!("LightmappedGeneric {{ $basetexture lantern/glass {text} }}");
        let (floor, materials) = place.floor(&text);
        assert_eq!((floor.kind, floor.opacity), (kind, opacity), "{text}");
        assert_eq!(floor.outcome, Outcome::Resolved);
        let found = &materials.warnings;
        assert_eq!(found.len(), warnings, "{found:?}");
    }
}

#[test]
fn shaders_decide_about_light_and_color() {
    let place = Place::new();
    let base = "$basetexture lantern/floor";
    for (shader, is_lit, warnings) in [
        ("unlitgeneric", false, 0),
        ("Sky_HDR_DX9", false, 0),
        ("LightmappedGeneric_DX9", true, 0),
        ("VertexLitGeneric", true, 1),
    ] {
        let (floor, materials) = place.floor(&format!("{shader} {{ {base} }}"));
        assert_eq!(floor.outcome, Outcome::Resolved, "{shader}");
        assert_eq!(floor.is_lit, is_lit, "{shader}");
        assert_eq!(materials.warnings.len(), warnings, "{shader}");
    }

    let (floor, _) = place.floor(&format!(
        r#"UnlitGeneric
{{
	{base}
	$color "[2 1 .5]"
	$color2 .5
	$selfillum 1
	$selfillumtint "{{0 255 0}}"
}}"#
    ));
    assert_eq!(floor.color, [1.0, 0.5, 0.25]);
    assert_eq!(floor.glow, Some([0.0, 1.0, 0.0]));

    let (floor, _) = place.floor(r#"LightmappedGeneric { $color "[0 1 0]" }"#);
    assert_eq!((floor.base, floor.color), (None, [0.0, 1.0, 0.0]));

    let (floor, _) = place.floor(r#"Refract_DX90 { $refracttint "[0 1 1]" $normalmap x }"#);
    assert_eq!((floor.base, floor.color), (None, [0.0, 1.0, 1.0]));
    assert_eq!((floor.opacity, floor.is_lit), (0.2, false));
    assert!(matches!(floor.kind, Kind::Transparent { .. }));

    let (floor, materials) = place.floor("Water_DX90 { }");
    assert_eq!(floor.kind, Kind::Water);
    assert_eq!(floor.outcome, Outcome::Resolved);
    assert!(materials.warnings[0].contains("$fogcolor"));
}

/// `docs/behaviour/flashlight-zoom.md`, 1.4.
#[test]
fn materials_tell_what_the_flashlight_does_to_them() {
    let place = Place::new();
    let of = |text: &str| {
        let (floor, materials) = place.floor(text);
        assert_eq!(materials.warnings, [""; 0]);
        assert!(materials.spot.is_none(), "nobody has a suit there");
        (floor.takes_beam, floor.is_lit_evenly)
    };
    let base = "$basetexture lantern/moss";
    let takes = "$receiveflashlight 1 $flashlightnolambert 1";
    assert_eq!(of(&format!("UnlitGeneric {{ {base} }}")), (false, false));
    assert_eq!(
        of(&format!("UnlitGeneric {{ {base} {takes} }}")),
        (true, true)
    );
    // What the map lights needs no word for it.
    assert_eq!(
        of(&format!("LightmappedGeneric {{ {base} {takes} }}")),
        (false, true)
    );
}

#[test]
fn an_unknown_shader_is_reported_once_and_shows_its_texture() {
    let place = Place::new();
    let text = "Marble { $basetexture lantern/floor }";
    place.write("lantern/glass.vmt", text);
    let (floor, materials) = place.floor(text);
    assert_eq!(floor.outcome, Outcome::Unsupported);
    let name = texture_name(&materials, floor.base);
    assert_eq!(name, "materials/lantern/floor.vtf");
    assert_eq!(materials.material_counts, counts(17, 0, 2));
    assert_eq!(materials.warnings.len(), 1, "{:?}", materials.warnings);
    assert!(materials.warnings[0].contains("Marble"));

    let (floor, _) = place.floor("Marble { }");
    assert_eq!(floor.outcome, Outcome::Unsupported);
    assert_eq!(floor.base, Some(CHECKERBOARD));
}

#[test]
fn a_missing_file_gets_a_substitute_and_one_warning() {
    let place = Place::new();
    place.write(
        "lantern/glass.vmt",
        "LightmappedGeneric { $basetexture lantern/absent $translucent 1 }",
    );
    let (floor, materials) = place.floor("LightmappedGeneric { $basetexture LANTERN/Absent }");
    // Two materials, one texture.
    assert_eq!(materials.material_counts, counts(17, 2, 0));
    assert_eq!(materials.texture_counts, counts(16, 1, 0));
    assert_eq!(materials.warnings.len(), 1, "{:?}", materials.warnings);
    let warning = materials.warnings[0].to_lowercase();
    assert!(warning.contains("lantern/absent.vtf ← materials/lantern/"));
    // The substitute has to be seen, whatever the material wanted.
    for material in [&floor, find(&materials, "lantern/glass")] {
        assert_eq!(material.base, Some(CHECKERBOARD));
        assert_eq!((material.kind, material.is_lit), (Kind::Opaque, false));
    }
    let board = materials.textures[CHECKERBOARD].level(0);
    let board = board.to_rgba().unwrap();
    assert_eq!(board[..4], [255, 0, 255, 255]);
    assert_eq!(board[8 * 4..][..4], [0, 0, 0, 255]);

    for name in ["floor", "water"] {
        place.remove(&format!("lantern/{name}.vmt"));
    }
    let (_, materials) = place.load();
    assert_eq!(materials.warnings.len(), 3, "{:?}", materials.warnings);
    let floor = find(&materials, "lantern/floor");
    assert_eq!(floor.outcome, Outcome::Substituted);
    assert_eq!(floor.base, Some(CHECKERBOARD));
    // Water stays water.
    let water = find(&materials, "lantern/water");
    assert_eq!(water.outcome, Outcome::Substituted);
    assert_eq!((water.kind, water.base), (Kind::Water, None));
    assert_eq!(water.opacity, 1.0);
}

#[test]
fn a_missing_second_texture_leaves_the_first() {
    let place = Place::new();
    place.remove("lantern/moss.vtf");
    let (_, materials) = place.load();
    let ground = find(&materials, "lantern/ground");
    let name = texture_name(&materials, ground.base);
    assert_eq!(name, "materials/lantern/ground.vtf");
    assert_eq!(ground.second, None);
    assert_eq!(ground.outcome, Outcome::Substituted);
    assert_eq!(materials.warnings.len(), 1);
}

#[test]
fn normals_and_detail_come_with_their_settings() {
    let place = Place::new();
    let (_, materials) = place.load();
    let name = |number: Option<usize>| {
        let name = &materials.textures[number?].name;
        Some(name.strip_prefix("materials/lantern/").unwrap())
    };
    let floor = find(&materials, "lantern/floor");
    assert_eq!(
        (name(floor.normals), name(floor.detail)),
        (None, Some("noise.vtf"))
    );
    assert_eq!((floor.detail_scale, floor.detail_strength), (2.0, 0.5));
    let ground = find(&materials, "lantern/ground");
    let names = [ground.normals, ground.second_normals, ground.detail].map(name);
    assert_eq!(
        names,
        [Some("brick_normal.vtf"), Some("moss_normal.vtf"), None]
    );
    let brick = find(&materials, "lantern/brick");
    assert_eq!(
        [brick.normals, brick.second_normals],
        [ground.normals, None]
    );
    assert_eq!(brick.normals_hold, Normals::Directions);

    let base = "$basetexture lantern/moss";
    let bump = "$bumpmap lantern/brick_normal";
    let detail = "$detail lantern/noise";
    for (text, has_normals, detail_settings, warning) in [
        (
            format!("LightmappedGeneric {{ {base} {bump} {detail} }}"),
            true,
            Some((4.0, 1.0)),
            "",
        ),
        // Only reflections would need them.
        (
            format!("LightmappedGeneric {{ {base} {bump} $nodiffusebumplighting 1 }}"),
            false,
            None,
            "",
        ),
        // Nothing falls on it that they could change.
        (
            format!("UnlitGeneric {{ {base} {bump} {detail} }}"),
            false,
            Some((4.0, 1.0)),
            "",
        ),
        (
            format!("Water {{ {bump} {detail} $fogcolor 1 }}"),
            false,
            None,
            "no waves",
        ),
        (
            format!("LightmappedGeneric {{ {base} {detail} $detailblendmode 5 }}"),
            false,
            None,
            "5",
        ),
        (
            format!("LightmappedGeneric {{ {base} $bumpmap x/absent {detail} }}"),
            false,
            Some((4.0, 1.0)),
            "absent",
        ),
    ] {
        let (floor, materials) = place.floor(&text);
        assert_eq!(floor.normals.is_some(), has_normals, "{text}");
        let settings = floor
            .detail
            .map(|_| (floor.detail_scale, floor.detail_strength));
        assert_eq!(settings, detail_settings, "{text}");
        assert_ne!(floor.base, Some(CHECKERBOARD), "{text}");
        let warnings = &materials.warnings;
        assert_eq!(
            warnings.len(),
            usize::from(!warning.is_empty()),
            "{warnings:?}"
        );
        assert!(warnings.iter().all(|w| w.contains(warning)), "{warnings:?}");
    }
    let turned = "$bumptransform \"center 0 0 scale 3 1 rotate 0 translate 0 0\"";
    let (floor, _) = place.floor(&format!("LightmappedGeneric {{ {base} {bump} {turned} }}"));
    assert!(floor.transform.is_none() && floor.normal_transform.is_some());
}

#[test]
fn normals_with_their_own_shadows_are_told_by_the_material_or_the_texture() {
    const SELF_SHADOWED: u32 = 0x800_0000;
    let place = Place::new();
    let mut texture = TextureFile::paint(16, Encoding::Bgr888, |_, _| [85, 85, 85, 255]);
    let mut check = |flags, setting: &str, holds, warnings| {
        texture.flags = flags;
        place.write("lantern/shares.vtf", texture.encode());
        let text = "$basetexture lantern/moss $bumpmap lantern/shares";
        let (floor, materials) = place.floor(&format!("LightmappedGeneric {{ {text} {setting} }}"));
        assert_eq!((floor.normals.is_some(), floor.normals_hold), (true, holds));
        assert_eq!(
            materials.warnings.len(),
            warnings,
            "{:?}",
            materials.warnings
        );
    };
    check(0, "", Normals::Directions, 0);
    check(SELF_SHADOWED, "$ssbump 1", Normals::Shares, 0);
    check(0, "$ssbump 1", Normals::Shares, 1);
    check(SELF_SHADOWED, "", Normals::Shares, 1);
}

#[test]
fn stickers_and_screens_have_shaders_of_their_own() {
    let over = Kind::Transparent {
        uses_texture_alpha: true,
        is_additive: false,
    };
    let twice = Kind::Modulated { is_doubled: true };
    let once = Kind::Modulated { is_doubled: false };
    let moss = Some("materials/lantern/moss.vtf");
    let place = Place::new();
    for (text, kind, is_lit, glow, second) in [
        ("UnLitTwoTexture { }", Kind::Opaque, false, None, None),
        (
            "UnLitTwoTexture { $texture2 lantern/moss $selfillum 1 }",
            Kind::Opaque,
            false,
            None,
            Some((moss, Second::Multiplies)),
        ),
        ("DecalModulate { $translucent 1 }", twice, false, None, None),
        ("Modulate { }", once, false, None, None),
        ("Modulate { $mod2x 1 }", twice, false, None, None),
        (
            "DecalBaseTimesLightmapAlphaBlendSelfIllum { $selfillumtexture lantern/moss \
             $selfillumtint .5 }",
            over,
            true,
            Some([0.5; 3]),
            Some((moss, Second::GlowAlpha)),
        ),
        // Without its mask nothing tells what glows.
        (
            "DecalBaseTimesLightmapAlphaBlendSelfIllum { }",
            over,
            true,
            None,
            None,
        ),
    ] {
        let text = text.replacen('{', "{ $basetexture lantern/floor", 1);
        let (floor, materials) = place.floor(&text);
        assert_eq!(
            (floor.kind, floor.is_lit, floor.glow),
            (kind, is_lit, glow),
            "{text}"
        );
        let found = floor
            .second
            .map(|n| (Some(&*materials.textures[n].name), floor.second_does));
        assert_eq!(found, second, "{text}");
        assert_eq!(
            texture_name(&materials, floor.base),
            "materials/lantern/floor.vtf"
        );
        assert_eq!((floor.outcome, floor.color), (Outcome::Resolved, [1.0; 3]));
        assert_eq!(materials.warnings, [""; 0]);
    }
    let (floor, materials) = place.floor(
        "UnlitTwoTexture { $basetexture lantern/floor $texture2 lantern/moss $mod2x 1 $color .3
         $texture2transform \"center 0 0 scale 3 1 rotate 0 translate 0 0\" }",
    );
    assert_eq!(floor.color, [0.6; 3]);
    assert!(floor.transform.is_none() && floor.normal_transform.is_some());
    assert_eq!(materials.warnings, [""; 0]);
    // A mask that is missing.
    let (floor, materials) = place.floor(
        "DecalBaseTimesLightmapAlphaBlendSelfIllum { $basetexture lantern/floor \
         $selfillumtexture lantern/absent }",
    );
    assert_eq!((floor.glow, floor.outcome), (None, Outcome::Substituted));
    assert_eq!(materials.warnings.len(), 1);
}

#[test]
fn eyes_and_teeth_are_lit_like_the_rest_of_a_model() {
    let vmt = |text: &str| {
        let place = Place::new();
        let mut file = map();
        file.static_props = static_props(&[Prop::new(CRATE, [100.0, 100.0, 0.0])]);
        write_file(
            &place.0.path().join(format!("{GAME}/maps/{MAP}.bsp")),
            file.encode(),
        );
        place.write("models/lantern/crate.vmt", text);
        let (_, materials) = place.load();
        // An eye with an iris alone is not what its author wanted.
        let is_whole = text.contains("$basetexture");
        assert_eq!(materials.warnings.len(), usize::from(!is_whole));
        // The model writes its folder with a capital letter.
        let mut all = materials.materials.iter();
        let material = all.find(|m| m.name.to_lowercase().ends_with("lantern/crate.vmt"));
        let material = material.unwrap().clone();
        assert!(material.is_lit && material.outcome == Outcome::Resolved);
        (material, materials)
    };
    let (moss, floor) = ("$basetexture lantern/moss", "$iris lantern/floor");
    for shader in ["Eyes", "EyeRefract"] {
        let (eye, all) = vmt(&format!("{shader} {{ {moss} {floor} $halflambert 1 }}"));
        assert_eq!(texture_name(&all, eye.base), "materials/lantern/moss.vtf");
        assert_eq!(
            texture_name(&all, eye.second),
            "materials/lantern/floor.vtf"
        );
        assert_eq!((eye.second_does, eye.is_softly_lit), (Second::Iris, true));
        assert!(!eye.is_in_mouth);
    }
    let (eye, all) = vmt(&format!("EyeRefract {{ {floor} }}"));
    assert_eq!(texture_name(&all, eye.base), "materials/lantern/floor.vtf");
    assert_eq!(eye.second, None);
    let (teeth, _) = vmt(&format!("Teeth {{ {moss} $bumpmap lantern/brick_normal }}"));
    assert!(teeth.normals.is_some() && !teeth.is_softly_lit && teeth.is_in_mouth);
    let mask = "$selfillum 1 $selfillummask lantern/floor";
    let (glowing, _) = vmt(&format!("VertexLitGeneric {{ {moss} {mask} }}"));
    assert_eq!(
        (glowing.glow, glowing.second_does),
        (Some([1.0; 3]), Second::GlowColor)
    );
}

#[test]
fn what_only_shows_from_afar_or_adds_nothing_is_not_drawn() {
    let place = Place::new();
    let near = "Proxies { TextureScroll { } PlayerProximity { scale .1 } }";
    let base = "$basetexture lantern/floor";
    for (text, kind) in [
        (
            "WindowImposter { $envmap env_cubemap }".to_owned(),
            Kind::NotDrawn,
        ),
        (
            format!("UnlitTwoTexture {{ {base} $additive 1 {near} }}"),
            Kind::NotDrawn,
        ),
        (
            "UnlitTwoTexture { $basetexture _rt_CameraHD $additive 1 }".to_owned(),
            Kind::NotDrawn,
        ),
        (format!("UnlitTwoTexture {{ {base} }}"), Kind::Opaque),
        (format!("UnlitGeneric {{ {base} {near} }}"), Kind::Opaque),
    ] {
        let (floor, materials) = place.floor(&text);
        assert_eq!(
            (floor.kind, floor.outcome),
            (kind, Outcome::Resolved),
            "{text}"
        );
        assert_eq!(materials.warnings, [""; 0]);
    }
    // A picture that nobody draws is black.
    let (floor, materials) = place.floor("UnlitTwoTexture { $basetexture _rt_CameraHD }");
    assert_eq!(
        (floor.kind, floor.color, floor.base),
        (Kind::Opaque, [0.0; 3], None)
    );
    assert_eq!(materials.warnings.len(), 1);
}

/// Three of the materials in `docs/formats/materials.md`, 10.6.1.
#[test]
fn screens_show_a_camera_and_change_with_time() {
    let place = Place::new();
    let sines = "Sine { resultVar $color[0] sineperiod 1 sinemin .2 sinemax .3 } \
                 Sine { resultVar $color[1] sineperiod .01 sinemin .3 sinemax .4 }";
    let scroll = "TextureScroll { texturescrollvar $texture2transform texturescrollrate .06 \
                  texturescrollangle -90 }";
    let text = format!(
        "UnlitTwoTexture {{ $basetexture _rt_Camera $additive 1 $texture2 lantern/moss \
         Proxies {{ {sines} {scroll} }} }}"
    );
    let (floor, materials) = place.floor(&text);
    assert_eq!(materials.warnings, [""; 0]);
    let is_added = matches!(
        floor.kind,
        Kind::Transparent {
            is_additive: true,
            ..
        }
    );
    assert!(is_added && !floor.is_lit && floor.base.is_none());
    assert_eq!(
        texture_name(&materials, floor.second),
        "materials/lantern/moss.vtf"
    );
    let screen = floor.screen.unwrap();
    let is_near = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4);
    // What is faster than the eye stays in the middle.
    for (seconds, red) in [(0.0, 0.25), (0.25, 0.3), (7.75, 0.2)] {
        let color = screen.color(seconds);
        assert!(is_near(&color, &[red, 0.35, 1.0]), "{seconds}: {color:?}");
    }
    let place_of_second = screen.place(5.0);
    assert!(
        is_near(&place_of_second[1..], &[0.7]),
        "{place_of_second:?}"
    );

    let ramp = "LinearRamp { resultVar $tex2offset[1] rate -.91 }";
    let text = format!("UnlitTwoTexture {{ $basetexture _rt_Camera Proxies {{ {ramp} }} }}");
    let screen = place.floor(&text).0.screen.unwrap();
    assert!(is_near(&screen.place(1.0), &[0.0, 0.09]) && screen.saturation == 1.0);

    let snow = "TextureScroll { texturescrollrate 60 texturescrollangle 90 }";
    let text = format!(
        "MonitorScreen {{ $basetexture _rt_Camera $saturation 0 $tint \"[.8 .9 1]\" \
         Proxies {{ {snow} }} }}"
    );
    let (floor, materials) = place.floor(&text);
    assert_eq!((materials.warnings.len(), floor.kind), (0, Kind::Opaque));
    let screen = floor.screen.unwrap();
    assert!(screen.saturation == 0.0 && is_near(&screen.color(3.0), &[0.8, 0.9, 1.0]));
    let places = [1.0, 2.0, 3.0].map(|seconds| screen.place(seconds)[1]);
    assert!(
        places[0] != places[1] && places[1] != places[2],
        "{places:?}"
    );
}

/// Their folder has the name of the map, whatever the archive is called in which the map lies.
#[test]
fn pictures_for_reflections_are_found_for_a_map_in_an_archive() {
    let place = Place::new();
    let archive = Archive {
        version: 2,
        files: vec![PackedFile::new("maps/packed.bsp", map().encode())],
    };
    archive.write(&place.0.path().join(GAME).join("custom"), "maps");
    let mut cube = TextureFile::paint(1, Encoding::Bgra8888, |_, _| [128; 4]);
    cube.flags = 0x4000;
    cube.image = cube.image.repeat(6);
    place.write("maps/packed/c1_-2_3.vtf", cube.encode());
    let mut game = Game::open(place.0.path(), GAME).unwrap();
    let mut map = game.open_map(OsStr::new("packed")).unwrap();
    map.cubemaps = vec![Cubemap {
        origin: [1, -2, 3],
        side: 1,
    }];
    let materials = Materials::load(&game, &map, &Models::load(&game, &map));
    assert_eq!(materials.cubemaps.len(), 1);
}

#[test]
fn unknown_shaders_are_reported() {
    let (floor, materials) = Place::new().floor("Marble { $basetexture lantern/moss }");
    assert_eq!((floor.kind, floor.is_lit), (Kind::Opaque, true));
    assert_eq!(floor.outcome, Outcome::Unsupported);
    assert_eq!(
        texture_name(&materials, floor.base),
        "materials/lantern/moss.vtf"
    );
    let warnings = &materials.warnings;
    assert!(
        warnings.len() == 1 && warnings[0].contains("Marble"),
        "{warnings:?}"
    );
}

#[test]
fn unusable_materials_and_textures_are_told_apart() {
    let place = Place::new();
    let mut texture = TextureFile::paint(4, Encoding::Bgr888, |_, _| [1; 4]);
    place.write("a/damaged.vtf", &texture.encode()[..70]);
    texture.format = 99;
    place.write("a/unknown.vtf", texture.encode());
    // RGB565, whose channels are not confirmed.
    texture.format = 4;
    texture.image.truncate((1 + 4 + 16) * 2);
    place.write("a/unconfirmed.vtf", texture.encode());
    let (missing, unsupported) = (Outcome::Substituted, Outcome::Unsupported);
    let board = Some(CHECKERBOARD);
    for (text, outcome, base, reason) in [
        ("$basetexture a/damaged", missing, board, "truncated"),
        ("$basetexture a/unknown", unsupported, board, "format 99"),
        ("$basetexture a/unconfirmed", unsupported, board, "Rgb565"),
        ("$basetexture ../../a", missing, board, "`..`"),
        ("$basetexture _rt_Water", unsupported, None, "_rt_Water"),
        ("$surfaceprop metal", missing, board, "$basetexture"),
        ("$basetexture", missing, board, "without a value"),
    ] {
        let (floor, materials) = place.floor(&format!("LightmappedGeneric {{ {text} }}"));
        assert_eq!((floor.outcome, floor.base), (outcome, base), "{text}");
        let found = &materials.warnings;
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains(reason), "{found:?}");
    }
}

#[test]
fn only_the_wanted_frame_is_kept() {
    let place = Place::new();
    let mut texture = TextureFile::paint(1, Encoding::Bgr888, |_, _| [0; 4]);
    texture.frames = 3;
    texture.image = vec![1, 1, 1, 2, 2, 2, 3, 3, 3];
    place.write("a/frames.vtf", texture.encode());
    for (frame, expected, warnings) in [("2", 3, 0), ("0", 1, 0), ("3", 1, 1), ("-1", 1, 1)] {
        let text = format!("UnlitGeneric {{ $basetexture a/frames $frame {frame} }}");
        let (floor, materials) = place.floor(&text);
        let texture = &materials.textures[floor.base.unwrap()];
        assert_eq!(texture.level(0).data, [expected; 3]);
        assert_eq!(texture.size(), 3);
        assert_eq!(materials.warnings.len(), warnings, "{frame}");
    }
}

#[test]
fn an_hdr_sky_is_the_last_resort() {
    let place = Place::new();
    let texture = TextureFile::paint(4, Encoding::Bgra8888, |_, _| [1, 2, 3, 4]);
    place.write("a/hdr.vtf", texture.encode());
    let hdr = "$hdrcompressedtexture a/hdr";
    let (floor, materials) = place.floor(&format!("Sky {{ {hdr} }}"));
    assert!(materials.textures[floor.base.unwrap()].is_compressed_hdr);
    assert_eq!(materials.warnings.len(), 1);

    let text = format!("Sky {{ {hdr} $basetexture lantern/floor }}");
    let (floor, materials) = place.floor(&text);
    assert!(!materials.textures[floor.base.unwrap()].is_compressed_hdr);
    assert_eq!(materials.warnings, [""; 0]);
}

#[test]
fn patches_are_followed_up_to_a_limit() {
    let place = Place::new();
    let patch = |include: &str, change: &str| {
        format!("patch {{ include {include} insert {{ {change} }} }}")
    };
    // The file nearest to the surface has the last word.
    place.write(
        "a/base.vmt",
        "UnlitGeneric { $basetexture lantern/floor $alpha .1 }",
    );
    place.write(
        "a/1.vmt",
        patch("materials/a/base.vmt", "$alpha .2 $color .2"),
    );
    let (floor, materials) = place.floor(&patch(r"Materials\A\1.vmt", "$alpha .3"));
    assert_eq!((floor.opacity, floor.color), (0.3, [0.2; 3]));
    assert_eq!(materials.warnings, [""; 0]);

    for n in 2..=16 {
        let include = format!("materials/a/{}.vmt", n - 1);
        place.write(&format!("a/{n}.vmt"), patch(&include, ""));
    }
    // The floor itself is the 16th patch here, and the 17th below.
    let (floor, _) = place.floor(&patch("materials/a/15.vmt", ""));
    assert_eq!(floor.outcome, Outcome::Resolved);
    let absent = "absent.vmt ← materials/lantern/floor.vmt";
    for (text, reason) in [
        (patch("materials/a/16.vmt", ""), "16 patches"),
        (patch("materials/lantern/FLOOR.vmt", ""), "circle"),
        (patch("materials/a/absent.vmt", ""), absent),
        ("patch { }".to_owned(), "include"),
        (patch("../a.vmt", ""), "`..`"),
    ] {
        let (floor, materials) = place.floor(&text);
        assert_eq!(floor.outcome, Outcome::Substituted);
        assert_eq!(floor.base, Some(CHECKERBOARD));
        let found = &materials.warnings;
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains(reason), "{found:?}");
    }
    // A circle that does not lead back to the start.
    place.write("a/1.vmt", patch("materials/a/2.vmt", ""));
    let (floor, materials) = place.floor(&patch("materials/a/1.vmt", ""));
    assert_eq!(floor.outcome, Outcome::Substituted);
    assert!(materials.warnings[0].contains("circle"));
}

/// The way of the slime in Half-Life 2: the texture is named only inside conditions, and the map
/// has a patch that changes something else there.
#[test]
fn conditions_apply_after_patches() {
    let place = Place::new();
    place.write(
        "a/slime.vmt",
        "LightmappedGeneric
{
	%compileslime 1
	$color .5
	>=DX90 { $basetexture lantern/floor $color .25 $envmap env_cubemap }
	<DX90 { $basetexture lantern/absent }
	LightmappedGeneric_DX9 { $alpha .5 }
	LightmappedGeneric_HDR_DX9 { $alpha .1 }
}",
    );
    let (floor, materials) = place.floor(
        "patch
{
	include materials/a/slime.vmt
	replace { >=DX90 { $envmap maps/cellar/c0_0_0 } LightmappedGeneric_DX9 { $alpha .75 } }
}",
    );
    // The patch has the last word on what is reflected, and this map lacks that picture.
    let warnings = &materials.warnings;
    let is_told = warnings.len() == 1 && warnings[0].contains("maps/cellar/c0_0_0.vtf");
    assert!(is_told, "{warnings:?}");
    assert_eq!(floor.outcome, Outcome::Resolved);
    let name = texture_name(&materials, floor.base);
    assert_eq!(name, "materials/lantern/floor.vtf");
    assert_eq!((floor.color, floor.opacity), ([0.25; 3], 0.75));
    let source = floor.source.as_ref().unwrap();
    assert_eq!(source.text("$envmap"), Some("maps/cellar/c0_0_0"));
    assert!(!materials.ignored.keys().any(|name| name.contains("block")));
}

#[test]
fn what_has_no_effect_is_counted() {
    let (_, materials) = Place::new().floor(
        "LightmappedGeneric
{
	$basetexture lantern/floor
	$Envmap x
	$envmap y
	%keywords z
	$surfaceprop metal
	<dx90 { $a b }
	<dx95 { $a b }
	Proxies { Sine { } }
}",
    );
    let ignored = materials.ignored.iter();
    let ignored: Vec<_> = ignored.map(|(name, n)| (name.as_str(), *n)).collect();
    let expected = [
        ("$abovewater", 1),
        ("$fogenable", 1),
        ("$ignorez", 6),
        ("block <dx95", 1),
        ("proxy sine", 1),
        ("proxy waterlod", 1),
    ];
    assert_eq!(ignored, expected);
}

#[test]
fn one_file_cannot_flood_the_log_or_the_memory() {
    let place = Place::new();
    let text = format!("UnlitGeneric {{ {} }}", "$color 1\n".repeat(1000));
    let (floor, materials) = place.floor(&text);
    assert_eq!(floor.outcome, Outcome::Resolved);
    assert_eq!(materials.warnings.len(), 9);
    assert!(materials.warnings[8].contains("991 more"));

    let text = format!("UnlitGeneric {{ $color {} }}", "x".repeat(100_000));
    let (_, materials) = place.floor(&text);
    assert!(materials.warnings[0].contains("$color has the unreadable value"));
    assert!(materials.warnings[0].len() < 1000);

    let text = format!("UnlitGeneric {{ }} //{}", "x".repeat(1 << 20));
    let (floor, materials) = place.floor(&text);
    assert_eq!(floor.outcome, Outcome::Substituted);
    assert!(materials.warnings[0].contains("larger than"));
}

#[test]
fn random_damage_never_panics() {
    let place = Place::new();
    let folder = place.0.path().join(GAME).join("Materials/lantern");
    let names = [
        "brick.vmt",
        "ground.vmt",
        "water.vmt",
        "grate.vtf",
        "moss.vtf",
        "brick_normal.vtf",
    ];
    let whole = names.map(|name| fs::read(folder.join(name)).unwrap());
    // The seed is fixed, so a failure repeats.
    let mut state = 0x4865_6164_7761_7465_u64;
    let mut below = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % limit as u64) as usize
    };
    let (mut fine, mut damaged) = (0, 0);
    for round in 0..200 {
        let number = round % names.len();
        let mut data = whole[number].clone();
        let at = below(data.len().min(200));
        data[at] = [0, b'{', b'}', b'"', 0xff, below(256) as u8][below(6)];
        write_file(&folder.join(names[number]), data);
        let (_, materials) = place.load();
        write_file(&folder.join(names[number]), &whole[number]);
        if materials.material_counts == counts(19, 0, 0) {
            fine += 1;
        } else {
            damaged += 1;
        }
    }
    assert!(fine > 20 && damaged > 20, "{fine} {damaged}");
}

/// `docs/formats/materials.md`, 9.1.
#[test]
fn the_waves_of_water_move_as_its_material_says() {
    let place = Place::new();
    let mut texture = TextureFile::paint(1, Encoding::Bgr888, |_, _| [0; 4]);
    texture.frames = 3;
    texture.image = vec![1, 1, 1, 2, 2, 2, 3, 3, 3];
    place.write("a/frames.vtf", texture.encode());
    let water = |text: &str| {
        let text = format!("Water {{ $fogcolor \"{{20 60 70}}\" {text} }}");
        place.write("lantern/water.vmt", &text);
        let (_, materials) = place.load();
        let waves = find(&materials, "lantern/water").waves;
        let frames = waves.picture.map(|number| {
            let texture = &materials.textures[number];
            let color = |n: usize| texture.level_of(n, 0).data[0];
            (0..texture.frame_count()).map(color).collect::<Vec<_>>()
        });
        (waves, frames.unwrap_or_default(), materials.warnings)
    };
    let keys = "$NormalMap a/frames $bumpframe 1 $reflectamount .3 $refractamount .5
        $scroll1 \"[.01 .02 .05]\" $scroll2 \"[-.025 .03 .075]\"";
    let proxies = "Proxies {
        AnimatedTexture { AnimatedTextureVar $normalmap animatedtextureframerate 20 }
        TextureScroll { texturescrollvar $bumptransform texturescrollrate .05 texturescrollangle 90 }
        WaterLOD { }
    }";
    let (waves, frames, warnings) = water(&format!("{keys} {proxies}"));
    assert_eq!(warnings, [""; 0]);
    assert_eq!(frames, [1, 2, 3]);
    assert_eq!(waves.rate, 20.0);
    assert_eq!([waves.bends_mirrored, waves.bends_seen], [0.3, 0.5]);
    let [first, second, third] = waves.shifts;
    assert!(first[0].abs() < 1e-6 && (first[1] - 0.05).abs() < 1e-6);
    assert_eq!([second, third], [[0.01, 0.02], [-0.025, 0.03]]);
    // Nothing moves it, so one frame is enough.
    let (waves, frames, _) = water("$normalmap a/frames $bumpframe 1");
    assert_eq!((waves.rate, waves.shifts), (0.0, [[0.0; 2]; 3]));
    assert_eq!([waves.bends_mirrored, waves.bends_seen], [0.0; 2]);
    assert_eq!(frames, [2]);
    let (waves, _, warnings) = water("");
    assert_eq!(waves.picture, None);
    assert!(warnings[0].contains("has no waves"), "{warnings:?}");
}
