//! Files of particles, whole, damaged and random: `docs/formats/particles.md`, sections 1 to 3.

use headwater_formats::particles::Particles;
use headwater_formats::vtf::{Sequence, Vtf};
use headwater_test_game::particles::{FLAME, ParticleFile, SystemFile, flame};
use headwater_test_game::{Encoding, TextureFile};

/// A fire with sparks and smoke, and the smoke has sparks too.
fn fire() -> ParticleFile {
    let system = |name: &str, children: Vec<(usize, f32)>| SystemFile {
        children,
        ..flame(name)
    };
    ParticleFile {
        systems: vec![
            system("Fire", vec![(1, 0.5), (2, 1.0)]),
            system("sparks", Vec::new()),
            system("smoke", vec![(1, 0.25)]),
        ],
    }
}

#[test]
fn a_system_comes_with_everything_in_it() {
    let file = Particles::read(&fire().encode()).unwrap();
    assert_eq!(file.systems.len(), 3);
    let own = &file.systems[0];
    assert_eq!((&*own.name, own.values.text("material")), ("fire", FLAME));
    assert_eq!(own.values.number("Max_Particles"), 100.0);
    assert_eq!(own.values.color("color"), Some([255, 128, 0, 255]));
    let [emitters, starts, changes, forces, renderers] = &own.actions;
    let counts = [emitters, starts, changes, forces, renderers].map(Vec::len);
    assert_eq!(counts, [1, 2, 2, 0, 1]);
    let action = file.action(changes[0]);
    assert_eq!(action.name, "movement basic");
    assert_eq!(action.values.vector("gravity"), [0.0, 0.0, 10.0]);
    // What is not there, or is something else, is nothing.
    assert_eq!(action.values.number("gravity"), 0.0);
    assert_eq!(action.values.vector("drag"), [0.0; 3]);
    assert_eq!(file.tree("fire"), [(0, 0.0), (1, 0.5), (2, 1.0), (1, 1.25)]);
    assert_eq!(file.tree("water"), []);
}

#[test]
fn no_system_lives_in_itself_and_no_tree_is_endless() {
    let mut circle = fire();
    circle.systems[1].children = vec![(0, 0.0), (1, 0.0)];
    let file = Particles::read(&circle.encode()).unwrap();
    let numbers: Vec<_> = file.tree("fire").iter().map(|own| own.0).collect();
    assert_eq!(numbers, [0, 1, 2, 1]);
    // Each has two of the next one: together there would be more than a million.
    let systems = (0..20).map(|n: usize| SystemFile {
        children: vec![(n + 1, 0.0); if n < 19 { 2 } else { 0 }],
        ..flame(&format!("own{n}"))
    });
    let file = ParticleFile {
        systems: systems.collect(),
    };
    let file = Particles::read(&file.encode()).unwrap();
    assert_eq!(file.tree("own0").len(), 64);
}

#[test]
fn damaged_files_are_refused() {
    let whole = fire().encode();
    for length in 0..whole.len() {
        assert!(Particles::read(&whole[..length]).is_err(), "{length}");
    }
    assert!(Particles::read(&[&whole[..], &[0]].concat()).is_err());
    // The seed is fixed, so a failure repeats.
    let mut state = 0x7061_7274_6963_6c65_u64;
    let mut below = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % limit as u64) as usize
    };
    let mut fine = 0;
    for _ in 0..5000 {
        let mut data = whole.clone();
        for _ in 0..=below(3) {
            let at = 45 + below(data.len() - 45);
            data[at] = [0, 1, 0x7f, 0xff, below(256) as u8][below(5)];
        }
        let Ok(file) = Particles::read(&data) else {
            continue;
        };
        fine += 1;
        for system in &file.systems {
            assert!(file.tree(&system.name).len() <= 64);
            for number in system.actions.iter().flatten() {
                assert!(file.action(*number).values.number("drag").is_finite());
            }
        }
    }
    assert!((100..4900).contains(&fine), "{fine}");
}

#[test]
fn a_texture_tells_where_its_pictures_are() {
    let (left, right) = ([0.0, 0.0, 0.5, 1.0], [0.5, 0.0, 1.0, 1.0]);
    let mut texture = TextureFile::paint(16, Encoding::Dxt1, |_, _| [255; 4]);
    let read = |texture: &TextureFile| Vtf::read(texture.encode()).unwrap().sequences();
    assert_eq!(read(&texture), Ok(Vec::new()));
    texture.minor_version = 4;
    texture.sequences = vec![(1, vec![left, right]), (0, vec![right])];
    let sequence = |number, stops, pictures: &[[f32; 4]]| Sequence {
        number,
        stops,
        pictures: pictures.to_vec(),
    };
    let expected = [
        sequence(0, true, &[left, right]),
        sequence(1, false, &[right]),
    ];
    assert_eq!(read(&texture).unwrap(), expected);
    // Its image is as good as before, whatever becomes of the list.
    let whole = texture.encode();
    let cut = Vtf::read(whole[..whole.len() - 1].to_vec()).unwrap();
    assert!(cut.sequences().is_err() && cut.image(0, 0, 0, 0).is_some());
    texture.sequences[0].1[0] = [0.0, 0.0, 2.0, 1.0];
    assert!(read(&texture).is_err());
}
