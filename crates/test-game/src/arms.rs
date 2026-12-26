//! Weapons, marks and the files of the screen for the test game. Nothing of it is written unless a
//! test asks for it: a game without a list of weapons is one without weapons.
//! `docs/behaviour/weapons.md` and `docs/behaviour/hud.md`.

use std::path::Path;

use crate::font::{LetterFile, font};
use crate::model::{Blob, MeshFile, ModelFile, Point};
use crate::rig::{
    AnimationFile, BoneFile, Place, RigFile, SequenceFile, Track, Turn, pose, sequence,
};
use crate::{Encoding, GAME, TextureFile, write_file};

pub const VIEW: &str = "models/weapons/v_lantern.mdl";
/// Boxes of the hand and of the barrel, in the space of the eyes, and the end of the barrel.
pub const HAND: [Point; 2] = [[10.0, -14.0, -14.0], [18.0, -4.0, -6.0]];
pub const BARREL: [Point; 2] = [[18.0, -8.0, -9.0], [30.0, -5.0, -6.0]];
pub const MUZZLE: Point = [30.0, -6.5, -7.5];
/// Movements by their name, and how long each takes.
pub const MOVEMENTS: [(&str, &str, f64); 10] = [
    ("idle01", "ACT_VM_IDLE", 2.0),
    ("draw", "ACT_VM_DRAW", 0.5),
    ("fire", "ACT_VM_PRIMARYATTACK", 0.4),
    ("fireempty", "ACT_VM_DRYFIRE", 0.3),
    ("reload", "ACT_VM_RELOAD", 1.2),
    ("holster", "ACT_VM_HOLSTER", 0.2),
    ("hitcenter1", "ACT_VM_HITCENTER", 0.5),
    ("misscenter1", "ACT_VM_MISSCENTER", 0.6),
    ("pump", "ACT_SHOTGUN_PUMP", 0.7),
    // Never asked for.
    ("inspect", "ACT_WALK", 1.0),
];
const RATE: f64 = 10.0;

const LIST: &str = r#"weapon_manifest
{
	"file" "scripts/weapon_crowbar.txt"
	"file" "scripts/weapon_pistol.txt"
}"#;
const CROWBAR: &str = r##"WeaponData
{
	"printname" "#Lantern_Club"
	"viewmodel" "models/weapons/v_lantern.mdl"
	"playermodel" "models/lantern/crate.mdl"
	"bucket" "0"
	"bucket_position" "0"
	"clip_size" "-1"
	"primary_ammo" "None"
	"secondary_ammo" "None"
	"weight" "0"
	SoundData { "single_shot" "Test.Swing" "melee_hit" "Test.Flesh" "melee_hit_world" "Test.Wall" }
	TextureData
	{
		"weapon" { "font" "WeaponIcons" "character" "k" }
		"weapon_s" { "font" "WeaponIconsSelected" "character" "k" }
		"crosshair" { "font" "Crosshairs" "character" "Q" }
	}
}"##;
const PISTOL: &str = r##"WeaponData
{
	"printname" "#Lantern_Gun"
	"viewmodel" "models/weapons/v_lantern.mdl"
	"playermodel" "models/lantern/crate.mdl"
	"bucket" "1"
	"bucket_position" "0"
	"clip_size" "18"
	"primary_ammo" "Pistol"
	"secondary_ammo" "None"
	"weight" "2"
	SoundData { "single_shot" "Test.Shot" "empty" "Test.Click" "reload" "Test.Reload" }
	TextureData
	{
		"weapon" { "font" "WeaponIcons" "character" "m" }
		"weapon_s" { "font" "WeaponIconsSelected" "character" "m" }
		"ammo" { "font" "WeaponIconsSmall" "character" "n" }
		"crosshair" { "font" "Crosshairs" "character" "Q" }
	}
}"##;
const SKILL: &str =
    "sk_healthkit\t\"25\"\nsk_plr_dmg_crowbar \"10\" // a comment\nsk_max_pistol \"150\"\n";
const STRENGTHS: &str = r#""PropData.txt"
{
	"Plank.Base" { "dmg.bullets" "0.6" "dmg.club" "2.5" }
	"Wooden.Small" { "base" "Plank.Base" "health" "24" }
	"Glass.Window" { "health" "11" "dmg.bullets" "0.4" }
}"#;
const SURFACE_LIST: &str =
    r#"surfaceproperties_manifest { "file" "scripts/surfaceproperties.txt" }"#;
pub const SURFACES: &str = r#"
"default" { "stepleft" "Any.Left" "stepright" "Any.Right" "bulletimpact" "Any.Hit" "gamematerial" "C" }
"concrete" { "base" "default" }
"wood" { "bulletimpact" "Wood.Hit" "break" "Wood.Break" "gamematerial" "W" }
"metal" { "bulletimpact" "Metal.Hit" "gamematerial" "M" }
"ladder" { "stepleft" "Ladder.Left" "stepright" "Ladder.Left" }
"#;
const MARKS: &str = r#"
"TranslationData" { "-" "" "C" "Impact.Concrete" "W" "Impact.Wood" }
"Impact.Concrete" { "decals/lantern_dark" "1" }
"Impact.Wood" { "decals/lantern_light" "1" }
"Blood" { "decals/not_there" "1" }
"Scorch" { "decals/lantern_light" "1" }
"#;
/// A sheet with a dark half and a bright one. Nothing of the other one may be seen.
const SHEET: &str = r#""DecalModulate" { "$basetexture" "decals/lantern_sheet" "$decal" 1 }"#;
/// The side of a mark in units: 32 pixels with a scale of 0.25.
pub const MARK_SIDE: f64 = 8.0;

const LAYOUT: &str = r#""Resource/HudLayout.res"
{
	HudHealth [!$DECK]
	{
		"xpos" "10" "ypos" "422" "wide" "124" "tall" "44"
		"text_xpos" "6" "text_ypos" "27" "digit_xpos" "61" "digit_ypos" "5"
	}
	HudHealth [$DECK] { "xpos" "210" "ypos" "90" "wide" "310" "tall" "280" }
	HudSuit
	{
		"xpos" "152" "ypos" "422" "wide" "118" "tall" "44"
		"text_xpos" "6" "text_ypos" "27" "digit_xpos" "58" "digit_ypos" "5"
	}
	HudAmmo
	{
		"xpos" "r174" "ypos" "422" "wide" "152" "tall" "44"
		"text_xpos" "6" "text_ypos" "27" "digit_xpos" "47" "digit_ypos" "5"
		"digit2_xpos" "107" "digit2_ypos" "21"
	}
	HudSuitPower
	{
		"xpos" "10" "ypos" "386" "wide" "124" "tall" "24"
		"BarInsetX" "6" "BarInsetY" "14" "BarWidth" "104" "BarHeight" "5"
		"BarChunkWidth" "11" [$DECK]
		"BarChunkWidth" "8" [!$DECK]
		"BarChunkGap" "2" "text_xpos" "6" "text_ypos" "3"
	}
	HudDamageIndicator { "dmg_xpos" "24" "dmg_ypos" "90" "dmg_wide" "42" "dmg_tall1" "220" "dmg_tall2" "170" }
	HudWeaponSelection { "ypos" "21" [$WIN32] "ypos" "44" [$X360] "SmallBoxSize" "27" "BoxGap" "6" }
	HudHistoryResource { "xpos" "r230" "ypos" "52" "wide" "222" "tall" "300" "history_gap" "47" }
}"#;
const SCHEME: &str = r#"Scheme
{
	BaseSettings
	{
		"FgColor" "240 160 40 95" "BrightFg" "240 160 40 250" "BgColor" "10 20 30 90"
		"DamagedFg" "150 0 10 210" "BrightDamagedFg" "245 0 15 250" "DamagedBg" "140 10 0 190"
	}
	Fonts
	{
		"HudNumbers" { "1" { "name" "HalfLife2" "tall" "30" "additive" "1" } }
		"HudNumbersGlow" { "1" { "name" "HalfLife2" "tall" "30" "blur" "3" "scanlines" "3" } }
		"HudNumbersSmall" { "1" { "name" "HalfLife2" "tall" "15" "weight" "800" } }
		"WeaponIcons" { "1" { "name" "HalfLife2" "tall" "58" } }
		"WeaponIconsSelected" { "1" { "name" "HalfLife2" "tall" "58" "blur" "6" } }
		"WeaponIconsSmall" { "1" { "name" "HalfLife2" "tall" "27" } }
		"QuickInfo" { "1" { "name" "HL2cross" "tall" "25" } }
		"Crosshairs"
		{
			"1" { "name" "HalfLife2" "tall" "35" "yres" "1 1499" }
			"2" { "name" "HalfLife2" "tall" "70" "yres" "1500 2999" }
		}
		"Default"
		{
			"1" { "name" "Lantern Sans" "tall" "10" "weight" "600" "yres" "400 799" }
			"2" { "name" "Lantern Sans" "tall" "22" "weight" "600" "yres" "800 5000" }
		}
	}
}"#;
const ANIMATIONS: &str = r#"// Made for the tests.
event HealthDamageTaken
{
	Animate HudHealth FgColor "BrightFg" Linear 0.0 0.08
	Animate HudHealth FgColor "FgColor" Linear 0.08 0.7
}
event HealthLow // it gets red
{
	Animate HudHealth FgColor "BrightDamagedFg" Linear 0.0 0.05
	RunEvent HealthPulse 1.3
}
event HealthPulse
{
}
event HealthIncreasedAbove20
{
	StopEvent HealthLow 0.0
	Animate HudHealth FgColor "FgColor" Linear 0.0 0.05
}
event SuitPowerIncreasedAbove20
{
	Animate HudSuit Alpha "245" Linear 0.0 0.05
}
event SuitPowerIncreasedBelow20
{
	Animate HudSuit Alpha "245" Linear 0.0 0.05
}
event SuitPowerZero
{
	Animate HudSuit Alpha "0" Linear 0.0 0.3
}
event SuitAuxPowerNotMax
{
	Animate HudSuitPower BgColor "BgColor" Linear 0.0 0.15
	Animate HudSuitPower AuxPowerColor "240 160 40 210" Linear 0.0 0.15
}
event SuitAuxPowerNoItemsActive
{
	Animate HudSuitPower Size "124 24" Linear 0.0 0.12
	Animate HudSuitPower Position "10 390" Linear 0.0 0.12
}
event SuitAuxPowerOneItemActive
{
	Animate HudSuitPower Size "124 35" Linear 0.0 0.12
	Animate HudSuitPower Position "10 379" Linear 0.0 0.12
}
event SuitAuxPowerTwoItemsActive
{
	Animate HudSuitPower Size "124 47" Linear 0.0 0.12
	Animate HudSuitPower Position "10 367" Linear 0.0 0.12
}
event OpenWeaponSelectionMenu
{
	Animate HudWeaponSelection Alpha "140" Linear 0.0 0.2
	Animate HudWeaponSelection SelectionAlpha "250" Linear 0.0 0.2
}
event FadeOutWeaponSelectionMenu
{
	Animate HudWeaponSelection Alpha "0" Linear 0.7 0.8
	Animate HudWeaponSelection SelectionAlpha "0" Linear 0.7 0.8
}
event HudTakeDamageLeft
{
	Animate HudDamageIndicator DmgColorLeft "230 0 0 190" Linear 0.0 0.0
	Animate HudDamageIndicator DmgColorLeft "230 0 0 0" Deaccel 0.2 0.7
}
event HudTakeDamageRight
{
	Animate HudDamageIndicator DmgColorRight "230 0 0 190" Linear 0.0 0.0
	Animate HudDamageIndicator DmgColorRight "230 0 0 0" Deaccel 0.2 0.7
}
event HudTakeDamageBehind
{
	RunEvent HudTakeDamageLeft 0.0
	RunEvent HudTakeDamageRight 0.0
}
event HudPlayerDeath
{
	Animate HudDamageIndicator DmgFullscreenColor "230 0 0 240" Linear 0.0 0.8
}
"#;

/// Signs of the test game that the screen needs. All are boxes, those of the weapons wide ones.
pub fn signs() -> Vec<LetterFile> {
    let mut signs: Vec<_> = "*+0123456789Qkmn".chars().map(LetterFile::plain).collect();
    for sign in &mut signs {
        if sign.letter.is_ascii_lowercase() {
            sign.corners = [[0, 100], [900, 600]];
            sign.step = 1000;
        }
    }
    signs
}

/// Writes all of it below the folder of the installed game.
pub fn arm(root: &Path) {
    let game = root.join(GAME);
    for (name, text) in [
        ("scripts/weapon_manifest.txt", LIST),
        ("scripts/weapon_crowbar.txt", CROWBAR),
        ("scripts/weapon_pistol.txt", PISTOL),
        ("cfg/skill.cfg", SKILL),
        ("scripts/propdata.txt", STRENGTHS),
        ("scripts/surfaceproperties_manifest.txt", SURFACE_LIST),
        ("scripts/surfaceproperties.txt", SURFACES),
        ("scripts/decals_subrect.txt", MARKS),
        ("scripts/hudlayout.res", LAYOUT),
        ("resource/clientscheme.res", SCHEME),
        ("scripts/hudanimations.txt", ANIMATIONS),
        ("materials/decals/lantern_sheet.vmt", SHEET),
    ] {
        write_file(&game.join(name), text);
    }
    for (name, corner) in [("dark", "0 0"), ("light", "32 0")] {
        let text = format!(
            "\"Subrect\" {{ \"$Material\" \"decals/lantern_sheet\" \"$Pos\" \"{corner}\" \
             \"$Size\" \"32 32\" \"$decalscale\" 0.25 }}"
        );
        write_file(
            &game.join(format!("materials/decals/lantern_{name}.vmt")),
            text,
        );
    }
    let sheet = TextureFile::paint(64, Encoding::Bgr888, |x, _| {
        let level = if x < 0.5 { 20 } else { 250 };
        [level, level, level, 255]
    });
    write_file(
        &game.join("materials/decals/lantern_sheet.vtf"),
        sheet.encode(),
    );
    let flash = TextureFile::paint(16, Encoding::Bgr888, |_, _| [250, 40, 250, 255]);
    write_file(
        &game.join("materials/effects/lantern_flash.vtf"),
        flash.encode(),
    );
    // What the glasses of the suit lay over the screen: dark on the right side of it.
    let glass = TextureFile::paint(32, Encoding::Bgra8888, |x, _| {
        [0, 0, 0, if x < 0.5 { 0 } else { 200 }]
    });
    write_file(&game.join("materials/vgui/zoom.vtf"), glass.encode());
    // The spot of the flashlight, half of it.
    let spot = TextureFile::paint(16, Encoding::Bgr888, |x, _| {
        let level = if x < 0.5 { 255 } else { 0 };
        [level, level, level, 255]
    });
    write_file(
        &game.join("materials/effects/flashlight001.vtf"),
        spot.encode(),
    );
    for number in 1..=4 {
        let text = "UnlitGeneric { $basetexture effects/lantern_flash $additive 1 }";
        write_file(
            &game.join(format!("materials/effects/muzzleflash{number}.vmt")),
            text,
        );
    }
    view_model(root);
    let mut kit = crate::model::crate_model();
    kit.meshes[0].boxes = vec![[[-6.0, -6.0, -4.0], [6.0, 6.0, 4.0]]];
    kit.meshes.truncate(1);
    kit.parts = vec![vec![0..1]];
    kit.bodies = kit.meshes[0].boxes.clone();
    for name in [
        "items/healthkit",
        "healthvial",
        "items/battery",
        "items/boxsrounds",
    ] {
        kit.write(root, &format!("models/{name}.mdl"));
    }
    let supplies = ModelFile {
        matter: Some((15.0, "\"base\" \"Wooden.Small\"".to_owned())),
        ..crate::model::crate_model()
    };
    supplies.write(root, "models/items/item_item_crate.mdl");
    write_file(&game.join("resource/halflife2.ttf"), font(&signs()));
    let arcs: Vec<_> = "()[]{}".chars().map(LetterFile::plain).collect();
    write_file(&game.join("resource/hl2crosshairs.ttf"), font(&arcs));
    write_file(
        &game.join("resource/valve_english.txt"),
        "\"lang\"\n{\n\"Tokens\"\n{\n\"Valve_Hud_HEALTH\" \"LIFE\"\n\"Lantern_Gun\" \"LAMP\"\n}\n}\n",
    );
    let russian = "\"lang\"\n{\n\"Valve_Hud_HEALTH\" \"ЗДОРОВЬЕ\"\n}\n";
    let units = [0xfeff].into_iter().chain(russian.encode_utf16());
    let units: Vec<u8> = units.flat_map(u16::to_le_bytes).collect();
    write_file(&game.join("resource/valve_russian.txt"), units);
}

/// A hand with a barrel that sinks while it is drawn.
fn view_model(root: &Path) {
    let bone = |name: &str, parent, place| BoneFile {
        name: name.to_owned(),
        parent,
        place,
        angles: [0.0; 3],
        place_step: 1.0 / 64.0,
        angle_step: 1.0 / 4096.0,
        helper: None,
    };
    let animations = MOVEMENTS.iter().map(|(name, _, seconds)| {
        let last = (seconds * RATE).round() as usize;
        // From 20 units below its place.
        let height = |frame: usize| {
            let share = 1.0 - frame as f64 / last as f64;
            let below = if *name == "draw" { 20.0 * share } else { 0.0 };
            [0, 0, (-below * 64.0) as i16]
        };
        AnimationFile {
            rate: RATE,
            frames: last + 1,
            ..pose(vec![Track {
                bone: 0,
                turn: Turn::Curves(vec![[0; 3]; last + 1]),
                place: Place::Curves((0..=last).map(height).collect()),
            }])
        }
    });
    let sequences = (0..)
        .zip(MOVEMENTS)
        .map(|(number, (name, activity, _))| SequenceFile {
            flags: if name == "idle01" { 1 } else { 0 },
            ..sequence(name, activity, 1, number)
        });
    let model = ModelFile {
        checksum: 0x00aa_00aa,
        middle: [0.0; 3],
        materials: vec!["crate".into()],
        folders: vec!["models/lantern/".into()],
        skins: vec![vec![0]],
        meshes: vec![MeshFile {
            slot: 0,
            boxes: vec![HAND, BARREL],
            far: 0,
            eye: None,
        }],
        parts: vec![vec![0..1]],
        bodies: Vec::new(),
        matter: None,
        rig: Some(RigFile {
            bones: vec![
                bone("Hand", None, [0.0; 3]),
                bone("Barrel", Some(0), [18.0, 0.0, 0.0]),
            ],
            follows: vec![vec![(0, 1.0)], vec![(0, 1.0)]],
            animations: animations.collect(),
            sequences: sequences.collect(),
            ..RigFile::default()
        }),
    };
    model.write(root, VIEW);
    let file = add_events(
        model.mdl(),
        &[
            ("fire", 0.25, "AE_MUZZLEFLASH", "PISTOL MUZZLE"),
            ("fire", 0.0, "6001", "0"),
        ],
        // In the space of its bone.
        &[("Muzzle", 1, [MUZZLE[0] - 18.0, MUZZLE[1], MUZZLE[2]])],
    );
    write_file(&root.join(GAME).join(VIEW), file);
}

/// The number at a place of a file.
pub(crate) fn number(data: &[u8], at: usize) -> usize {
    let bytes = data[at..at + 4].try_into().unwrap();
    u32::from_le_bytes(bytes) as usize
}

/// Adds events of sequences and points with a name to the file of a model.
pub fn add_events(
    file: Vec<u8>,
    events: &[(&str, f64, &str, &str)],
    points: &[(&str, usize, Point)],
) -> Vec<u8> {
    let mut file = Blob(file);
    let (count, table) = (number(&file.0, 188), number(&file.0, 192));
    for sequence in (0..count).map(|n| table + 212 * n) {
        let name = sequence + number(&file.0, sequence + 4);
        let length = file.0[name..].iter().position(|byte| *byte == 0).unwrap();
        let name = String::from_utf8(file.0[name..name + length].to_vec()).unwrap();
        let own: Vec<_> = events.iter().filter(|event| event.0 == name).collect();
        let events = file.table(sequence, 24, own.len(), 80);
        for (at, (_, share, name, text)) in (events..).step_by(80).zip(own) {
            file.put(at, &[0; 80]);
            file.floats(at, &[*share]);
            file.put(at + 12, text.as_bytes());
            if let Ok(number) = name.parse() {
                file.int(at + 4, number);
            } else {
                let place = file.text(name);
                file.int(at + 8, 0x400);
                file.int(at + 76, place - at);
            }
        }
    }
    let table = file.table(0, 240, points.len(), 92);
    for (at, (name, bone, [x, y, z])) in (table..).step_by(92).zip(points) {
        let place = file.text(name);
        file.int(at, place - at);
        file.int(at + 8, *bone);
        let rows = [1.0, 0.0, 0.0, *x, 0.0, 1.0, 0.0, *y, 0.0, 0.0, 1.0, *z];
        file.floats(at + 12, &rows);
    }
    let length = file.0.len();
    file.int(76, length);
    file.0
}
