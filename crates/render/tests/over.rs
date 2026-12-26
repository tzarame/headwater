//! Whole pictures that lie over the map or are there without any map, and the finish of the map
//! itself. Every Vulkan call is checked by the validation layer.

use std::rc::Rc;

use headwater_files::Game;
use headwater_render::{Finish, Gpu, Options, PictureRenderer, validation_errors};
use headwater_test_game::{GAME, MAP, temporary};
use headwater_world::figures::Frame;
use headwater_world::geometry::Geometry;
use headwater_world::materials::Materials;
use headwater_world::models::Models;
use headwater_world::overlay::{Corner, Image, Overlay, Picture, Sheet};
use headwater_world::placement::View;

const SIZE: [u32; 2] = [80, 60];
const CHECKED: Options = Options {
    baseline: false,
    is_dull: false,
    validate: true,
};
const VIEW: View = View {
    position: glam::Vec3::new(30.0, 30.0, 200.0),
    angles: [25.0, 45.0, 0.0],
};

fn is_near(seen: [u8; 3], expected: [f32; 3]) -> bool {
    let pairs = seen.iter().zip(expected);
    pairs
        .into_iter()
        .all(|(a, b)| (f32::from(*a) - b).abs() < 3.0)
}

/// The main menu is there before any map is.
#[test]
fn pictures_and_signs_lie_over_each_other_without_a_map() {
    let gpu = Rc::new(Gpu::open(CHECKED, None).unwrap());
    let (geometry, materials) = (Geometry::default(), Materials::default());
    let mut renderer = PictureRenderer::new(&gpu, &geometry, &materials, SIZE).unwrap();
    let image = |colors: [[u8; 3]; 2]| {
        let pixels = colors.map(|[r, g, b]| [r, g, b, 0]).concat();
        Rc::new(Image {
            size: [1, 2],
            pixels,
        })
    };
    let behind = image([[200, 100, 50], [20, 40, 60]]);
    let small = image([[10, 250, 10]; 2]);
    let sheet = Rc::new(Sheet {
        size: [1, 1],
        cover: vec![255],
    });
    // Half of the light is taken away from the left half of the picture.
    let shade = [[0.0, 0.0], [40.0, 0.0], [40.0, 60.0]];
    let shade = shade
        .into_iter()
        .chain([[0.0, 0.0], [40.0, 60.0], [0.0, 60.0]]);
    let corners = shade.map(|place| Corner {
        place,
        on_sheet: [0.5; 2],
        color: [0.0, 0.0, 0.0, 0.5],
    });
    let picture = |image: &Rc<Image>, area, shade, after| Picture {
        image: image.clone(),
        area,
        shade,
        after,
    };
    let overlay = Overlay {
        sheet,
        corners: corners.collect(),
        pictures: vec![
            picture(&behind, [0.0, 0.0, 80.0, 60.0], 0.5, 0),
            picture(&small, [10.0, 10.0, 20.0, 20.0], 1.0, 6),
        ],
    };
    let mut draw = |overlay: Overlay| {
        let frame = Frame {
            overlay,
            ..Frame::default()
        };
        let pixels = renderer.draw(&VIEW, frame).unwrap();
        move |x: usize, y: usize| pixels.as_chunks::<3>().0[y * SIZE[0] as usize + x]
    };
    let at = draw(overlay.clone());
    // Shown with half of its light, and with a quarter below the shade.
    assert!(is_near(at(60, 2), [100.0, 50.0, 25.0]), "{:?}", at(60, 2));
    assert!(is_near(at(60, 57), [10.0, 20.0, 30.0]));
    assert!(is_near(at(5, 2), [50.0, 25.0, 12.5]));
    // This one lies over the shade.
    assert!(is_near(at(20, 20), [10.0, 250.0, 10.0]));
    assert!(is_near(at(31, 9), [50.0, 25.0, 12.5]));
    // Another picture in the same place, and none at all.
    let other = image([[1, 2, 250]; 2]);
    let pictures = vec![picture(&other, [0.0, 0.0, 80.0, 60.0], 1.0, 0)];
    let at = draw(Overlay {
        pictures,
        ..Overlay::default()
    });
    assert!(is_near(at(5, 5), [1.0, 2.0, 250.0]));
    assert!(!is_near(draw(Overlay::default())(5, 5), [1.0, 2.0, 250.0]));
    drop((renderer, gpu));
    assert_eq!(validation_errors(), 0, "see the messages above");
}

#[test]
fn the_map_gets_brighter_and_coarser_but_what_lies_over_it_does_not() {
    let dir = temporary();
    let mut game = Game::open(dir.path(), GAME).unwrap();
    let map = game.open_map(MAP.as_ref()).unwrap();
    let models = Models::load(&game, &map);
    let materials = Materials::load(&game, &map, &models);
    let geometry = Geometry::new(&map, &models, &materials);
    let gpu = Rc::new(Gpu::open(CHECKED, None).unwrap());
    let mut renderer = PictureRenderer::new(&gpu, &geometry, &materials, SIZE).unwrap();
    let grey = Rc::new(Image {
        size: [1, 1],
        pixels: vec![60, 60, 60, 0],
    });
    let mut draw = |power, percent| {
        renderer.set_finish(Finish { power, percent });
        let overlay = Overlay {
            pictures: vec![Picture {
                image: grey.clone(),
                area: [0.0, 0.0, 10.0, 10.0],
                shade: 1.0,
                after: 0,
            }],
            ..Overlay::default()
        };
        let frame = Frame {
            overlay,
            ..Frame::default()
        };
        let pixels = renderer.draw(&VIEW, frame).unwrap();
        pixels.as_chunks::<3>().0.to_vec()
    };
    let plain = draw(1.0, 100);
    let bright = draw(0.6, 100);
    let coarse = draw(1.0, 50);
    let again = draw(1.0, 100);
    assert!(plain == again && plain != coarse);
    let mut changed = 0;
    for (number, (before, after)) in plain.iter().zip(&bright).enumerate() {
        if number % 80 < 10 && number / 80 < 10 {
            assert_eq!((before, after), (&[60; 3], &[60; 3]));
            continue;
        }
        let expected = before.map(|value| (f32::from(value) / 255.0).powf(0.6) * 255.0);
        assert!(is_near(*after, expected), "{before:?} {after:?}");
        changed += usize::from(before != after);
    }
    assert!(changed > 1000, "{changed}");
    assert_eq!(coarse[5 * 80 + 5], [60; 3]);
    // Neither moved nor stretched: the green patch, the plate and the pool keep their color. Fine
    // textures look different, as they do from farther away.
    let order = |[r, g, b]: [u8; 3]| (r > g, g > b, r > b);
    for (place, color) in [
        (44 * 80 + 15, (false, true, true)),
        (34 * 80 + 54, (true, true, true)),
        (38 * 80 + 74, (false, false, false)),
    ] {
        assert_eq!(order(plain[place]), color, "{:?}", plain[place]);
        assert_eq!(order(coarse[place]), color, "{:?}", coarse[place]);
    }
    drop((renderer, gpu));
    assert_eq!(validation_errors(), 0, "see the messages above");
}
