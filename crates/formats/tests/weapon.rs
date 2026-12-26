//! Scripts of weapons, numbers of the game, events and points of models, texts about the screen.

use headwater_formats::keyvalues::{Value, find_block, find_text, parse};
use headwater_formats::model::{Event, HitBox, Rig, boxes};
use headwater_formats::weapon::{Script, Skill};
use headwater_test_game::arms::{MUZZLE, VIEW, add_events, arm};
use headwater_test_game::rig::{ARM, TORSO, puppet};
use headwater_test_game::{GAME, temporary};

#[test]
fn a_script_tells_everything_about_a_weapon() {
    let text = br##"// Comment
        WeaponData {
            "printname" "#Lamp" "viewmodel" "models/v.mdl" "playermodel" "models/w.mdl"
            "bucket" "1" "bucket_position" "2" "clip_size" "18" "primary_ammo" "Pistol"
            "secondary_ammo" "None" "weight" "2" "autoswitchto" "0"
            SoundData { "single_shot" "A.Single" "Empty" "A.Empty" }
            TextureData {
                "weapon" { "font" "WeaponIcons" "character" "d" }
                "autoaim" { "file" "sprites/crosshairs" "x" "0" }
            }
        }"##;
    let script = Script::read(text).unwrap();
    assert_eq!(
        (&*script.view_model, &*script.title),
        ("models/v.mdl", "#Lamp")
    );
    assert_eq!(
        (script.slot, script.clip, script.weight),
        ([1, 2], Some(18), 2)
    );
    assert_eq!(script.ammo, [Some("pistol".to_owned()), None]);
    assert!(!script.is_wanted);
    assert_eq!(script.sounds["empty"], "A.Empty");
    assert_eq!(script.glyphs["weapon"], ("WeaponIcons".to_owned(), 'd'));
    assert_eq!(script.glyphs.len(), 1);
}

#[test]
fn numbers_of_a_script_have_limits() {
    let clip = |text: &str| {
        let read = |ammo: &str| {
            let text = format!("WeaponData {{ \"clip_size\" \"{text}\" {ammo} }}");
            Script::read(text.as_bytes()).unwrap().clip
        };
        // Without anything to put into it there is no magazine.
        assert_eq!([read(""), read("primary_ammo None")], [None; 2]);
        read("primary_ammo Pistol")
    };
    assert_eq!(
        ["-1", "0", "x", "", "-99999999999999999999"].map(clip),
        [None; 5]
    );
    assert_eq!(
        ["1", "1000", "99999"].map(clip),
        [Some(1), Some(1000), Some(1000)]
    );
    assert!(Script::read(b"Other { }").is_err());
    assert!(Script::read(b"WeaponData { \"a").is_err());
}

#[test]
fn numbers_of_the_game_are_one_in_a_line() {
    let skill = Skill::read(
        b"sk_a \"10\"\n\tSK_B\t2.5 // \"3\"\n# sk_c \"1\"\n// sk_d \"1\"\nsk_e \"inf\"\nsk_f \"-1\"\n\
          sk_g \"99999\"\nsk_h\nsk_i \"1\" \xff\nsk_a \"11\"",
    );
    assert_eq!(
        (skill.get("sk_a"), skill.get("sk_b")),
        (Some(11.0), Some(2.5))
    );
    for name in ["sk_c", "sk_d", "sk_e", "sk_f", "sk_g", "sk_h"] {
        assert_eq!(skill.get(name), None, "{name}");
    }
    assert_eq!(Skill::read(b""), Skill::default());
}

fn view_model() -> Vec<u8> {
    let dir = temporary();
    arm(dir.path());
    std::fs::read(dir.path().join(GAME).join(VIEW)).unwrap()
}

#[test]
fn events_and_points_of_a_model_are_read() {
    let rig = Rig::read(&view_model()).unwrap();
    let all = rig.sequences.iter().map(|(_, own)| own);
    let all: Vec<_> = all.filter(|own| !own.events.is_empty()).collect();
    let [own] = &all[..] else {
        panic!("{all:?}");
    };
    assert_eq!(own.name, b"fire");
    let event = |share, name: &str, text: &str| Event {
        share,
        name: name.to_owned(),
        text: text.to_owned(),
    };
    // In the order of time.
    let flash = event(0.25, "ae_muzzleflash", "PISTOL MUZZLE");
    assert_eq!(own.events, [event(0.0, "6001", "0"), flash]);
    let points = rig.points;
    assert_eq!(
        (points.len(), &*points[0].name, points[0].bone),
        (1, "muzzle", 1)
    );
    let shift = points[0].place.map(|[.., shift]| f64::from(shift));
    assert_eq!(shift, [MUZZLE[0] - 18.0, MUZZLE[1], MUZZLE[2]]);
    // A model without any.
    let plain = Rig::read(&add_events(puppet().mdl(), &[], &[])).unwrap();
    let mut sequences = plain.sequences.iter();
    assert!(sequences.all(|(_, own)| own.events.is_empty()) && plain.points.is_empty());
}

#[test]
fn boxes_for_blows_tell_their_bone_and_the_part_of_the_body() {
    let own = |bone, group, corners: [[f64; 3]; 2]| HitBox {
        bone,
        group,
        corners: corners.map(|corner| corner.map(|v| v as f32)),
    };
    let expected = [own(1, 5, ARM), own(0, 2, TORSO)];
    assert_eq!(boxes(&puppet().mdl()).unwrap(), expected);
    // The hands of the player have none.
    assert_eq!(boxes(&view_model()).unwrap(), []);
}

#[test]
fn damaged_models_are_no_reason_to_stop() {
    let file = puppet().mdl();
    for length in (0..file.len()).step_by(7) {
        let _ = boxes(&file[..length]);
    }
    let file = view_model();
    for length in (0..file.len()).step_by(7) {
        let _ = Rig::read(&file[..length]);
    }
    let mut seed = 5_u32;
    for _ in 0..4000 {
        let mut other = file.clone();
        for _ in 0..4 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let place = seed as usize % other.len();
            other[place] = (seed >> 24) as u8;
        }
        let _ = (Rig::read(&other), boxes(&other));
    }
}

/// `docs/behaviour/hud.md`, 1.1.
#[test]
fn entries_for_other_machines_are_left_out() {
    let text = br#"Layout {
        Health [!$DECK] { "tall" "36" "wide" "9" [$DECK] "wide" "7" }
        Health [$DECK] { "tall" "42" inner { "a" "b" } }
        Power { "chunk" "7" [$X360] "chunk" "6" [!$X360] "size" "20" [$LINUX] "size" "16" }
        "xpos" "1" [$OSX]
        "ypos" "[1 2]"
    }"#;
    let document = parse(text).unwrap();
    assert_eq!(document.warnings, [""; 0]);
    let layout = find_block(&document.pairs, "Layout").unwrap();
    let keys: Vec<_> = layout.iter().map(|pair| pair.key.as_str()).collect();
    assert_eq!(keys, ["Health", "Power", "ypos"]);
    let health = find_block(layout, "Health").unwrap();
    assert_eq!(
        (find_text(health, "tall"), find_text(health, "wide")),
        (Some("36"), Some("7"))
    );
    let power = find_block(layout, "Power").unwrap();
    let chunks: Vec<_> = power.iter().map(|pair| &pair.value).collect();
    assert_eq!(chunks.len(), 3);
    assert_eq!(chunks[0], &Value::Text("6".to_owned()));
    assert_eq!(find_text(power, "size"), Some("20"));
}
