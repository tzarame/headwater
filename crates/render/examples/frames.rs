//! Compares pictures of this engine with those that the game itself drew into its maps, to judge
//! changes of light and materials. Needs an installed game, writes nothing.
//!
//! cargo run --release -p headwater-render --example frames -- "/games/Half-Life 2" hl2 \
//!     d1_trainstation_01 -4632,-2048,25 -4992,-1248,41 d1_canals_01
//!
//! A map without places stands for all its places. `docs/formats/bsp-v20.md`, 17.2, tells what the
//! pictures show, and `docs/formats/textures.md`, section 8, how their sides are turned.
//!
//! `menu` in place of the maps compares the pictures behind the menu instead, which show everything:
//! `docs/formats/bsp-v20.md`, 17.2.1. Names of maps after it choose some of them.

use std::ffi::OsString;
use std::path::Path;
use std::rc::Rc;

use glam::Vec3;
use headwater_files::Game;
use headwater_formats::GamePath;
use headwater_formats::bsp::Entity;
use headwater_formats::vtf::{MAX_SIZE, Vtf};
use headwater_game::Game as Logic;
use headwater_render::{Gpu, Options, PictureRenderer, pixel, sees, set_near};
use headwater_world::figures::{Figures, Frame};
use headwater_world::geometry::Geometry;
use headwater_world::materials::{Kind, Materials};
use headwater_world::models::Models;
use headwater_world::placement::{View, rotation};
use headwater_world::sky::Openings;
use headwater_world::solid::Solids;

/// The engine shows 60 degrees from top to bottom, so with this shape it shows 90 from left to
/// right, as the game did. The upper and the lower fifth of its pictures are not compared.
const SIZE: [u32; 2] = [256, 148];

/// What is closer than this is missing in the pictures of the game, in units. Measured on 8 maps: with
/// it 134 places come out better than with 2 and 8 worse. With 7 only 72 do, and with 8 floors are
/// missing on which the camera stands that high.
const NEAR: f32 = 7.99;

/// Smaller pictures show nothing.
const LEAST_SIDE: u32 = 32;

/// For each side of a cube the angles of a camera, where it looks and what is up. The pictures are
/// mirrored, so what is right for the camera is left there.
const SIDES: [([f32; 3], Vec3, Vec3); 6] = [
    ([0.0, 0.0, -90.0], Vec3::X, Vec3::Y),
    ([0.0, 180.0, 90.0], Vec3::NEG_X, Vec3::Y),
    ([0.0, 90.0, 180.0], Vec3::Y, Vec3::NEG_Z),
    ([0.0, -90.0, 0.0], Vec3::NEG_Y, Vec3::Z),
    ([-90.0, -90.0, 0.0], Vec3::Z, Vec3::Y),
    ([90.0, 90.0, 0.0], Vec3::NEG_Z, Vec3::Y),
];

/// Red, green and blue of a pixel together, from 0 to 1.
fn brightness(pixel: &[u8]) -> f32 {
    pixel[..3].iter().map(|v| f32::from(*v)).sum::<f32>() / 765.0
}

/// Pairs of the brightness in the picture of the game and in that of the engine, for each pixel of
/// the smaller one, which is the first. Pixels are averaged as they are, like the small levels of
/// textures that the game used.
fn pairs(side: usize, game: &[u8], engine: &[u8]) -> Vec<[f32; 2]> {
    let [width, height] = SIZE.map(|v| v as usize);
    let mut sums = vec![(0.0, 0_usize); side * side];
    for (number, pixel) in engine.chunks(3).enumerate() {
        let (x, y) = (number % width, number / width);
        let down = 30_f32.to_radians().tan() * (2.0 * (y as f32 + 0.5) / height as f32 - 1.0);
        let row = ((down + 1.0) / 2.0 * side as f32) as usize;
        let sum = &mut sums[row * side + (width - 1 - x) * side / width];
        *sum = (sum.0 + brightness(pixel), sum.1 + 1);
    }
    let most = sums.iter().map(|sum| sum.1).max().unwrap_or(0);
    let is_whole = |(_, (_, count)): &(_, &(f32, usize))| *count > most / 2;
    let pixels = game.chunks(4).zip(&sums).filter(is_whole);
    let pair = |(pixel, sum): (&[u8], &(f32, usize))| [brightness(pixel), sum.0 / sum.1 as f32];
    pixels.map(pair).collect()
}

fn compare(game: &mut Game, name: &str, places: &[String]) -> Result<(), String> {
    set_near(NEAR);
    let mut map = game.open_map(name.as_ref())?;
    let models = Models::load(game, &map);
    // The game drew its pictures with all lamps on, also those that start dark, and without anything
    // that can move: neither props nor the brushes of entities. An empty `Frame` has none.
    for entity in &mut map.entities {
        let is_flags = |key: &[u8]| key.eq_ignore_ascii_case(b"spawnflags");
        entity.pairs.retain(|(key, _)| !is_flags(key));
    }
    let materials = Materials::load(game, &map, &models);
    let mut geometry = Geometry::new(&map, &models, &materials);
    // Nor did it draw water, only the dry ground below, or reflections.
    geometry
        .surfaces
        .retain(|surface| surface.kind != Kind::Water);
    // It counted how far away models are from a place that the map does not tell.
    for instance in &mut geometry.props.instances {
        instance.fade = None;
    }
    let options = Options {
        is_dull: true,
        ..Options::default()
    };
    let gpu = Rc::new(Gpu::open(options, None)?);
    let mut renderer = PictureRenderer::new(&gpu, &geometry, &materials, SIZE)?;
    let openings = Openings::find(&map);

    let all = map
        .cubemaps
        .iter()
        .map(|cubemap| cubemap.origin.map(|v| v.to_string()).join(","));
    let places = if places.is_empty() {
        all.collect()
    } else {
        places.to_vec()
    };
    println!("{name}: engine / game: all light, median of pixels; mean difference in 255 steps");
    for place in places {
        let path = format!("materials/maps/{name}/c{}.vtf", place.replace(',', "_"));
        let file = game
            .find(&GamePath::new(&path)?)
            .ok_or(format!("{path} is not found"))?;
        let cube = Vtf::read(game.read_limited(&file, MAX_SIZE)?).map_err(|e| e.to_string())?;
        if cube.width < LEAST_SIDE {
            continue;
        }
        let position: Vec<f32> = place.split(',').filter_map(|v| v.parse().ok()).collect();
        let position =
            <[f32; 3]>::try_from(position).map_err(|_| format!("{place} is no place"))?;
        let mut all = Vec::new();
        for (side, (angles, ..)) in SIDES.into_iter().enumerate() {
            let view = View {
                position: position.into(),
                angles,
            };
            // The game saw as much to all sides, also above and below what is compared.
            let turn = rotation(angles).transpose();
            let in_view = openings.seen(|middle, radius| {
                let middle = turn * (middle - view.position);
                // The four edges of a picture of 90 degrees are slanted by half a right angle.
                let reach = radius * std::f32::consts::SQRT_2;
                let edges = [Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z];
                edges
                    .iter()
                    .all(|edge| middle.dot(*edge) <= middle.x + reach)
            });
            let frame = Frame {
                hides_sky: !openings.show_sky(&map, view.position, &in_view),
                ..Frame::default()
            };
            let engine = renderer.draw(&view, frame)?;
            let picture = cube
                .image(cube.levels.start, 0, side as u32, 0)
                .ok_or("a side is missing")?;
            all.extend(pairs(picture.width as usize, &picture.to_rgba()?, &engine));
        }
        // As light, not as the numbers on the screen.
        let light = |value: f32| value.powf(2.2);
        let mean = |which: usize| all.iter().map(|p| light(p[which])).sum::<f32>();
        let mut ratios: Vec<_> = all
            .iter()
            .map(|p| light((p[1] + 0.004) / (p[0] + 0.004)))
            .collect();
        ratios.sort_by(f32::total_cmp);
        let error = all.iter().map(|p| (p[0] - p[1]).abs()).sum::<f32>() / all.len() as f32;
        println!(
            "{place:>22}  {:6.2} {:6.2} {:6.1}",
            mean(1) / mean(0),
            ratios[ratios.len() / 2],
            255.0 * error
        );
    }
    Ok(())
}

/// Maps behind the menu whose picture shows what the engine shows.
const MENU: [&str; 6] = [
    "background01",
    "background02",
    "background03",
    "background04",
    "background05",
    "background06",
];

/// Endings of the files, and the shapes that the pictures had before they were squeezed into a
/// square. Their field of view from top to bottom is that of the engine.
const SHAPES: [(&str, [u32; 2]); 2] = [("", [512, 384]), ("_widescreen", [640, 360])];

/// Cells that are compared, in a row and in a column. The pictures of the game are blurred, so
/// smaller ones would not tell more.
const CELLS: [usize; 2] = [64, 48];

/// Average colors of the cells of a picture, from 0 to 1.
fn cells(pixels: &[u8], [width, height]: [u32; 2], channels: usize) -> Vec<Vec3> {
    let [width, height] = [width, height].map(|side| side as usize);
    let mut sums = vec![(Vec3::ZERO, 0.0); CELLS[0] * CELLS[1]];
    for (number, pixel) in pixels.chunks(channels).enumerate() {
        let (x, y) = (number % width, number / width);
        let sum = &mut sums[y * CELLS[1] / height * CELLS[0] + x * CELLS[0] / width];
        let color = Vec3::new(pixel[0].into(), pixel[1].into(), pixel[2].into()) / 255.0;
        *sum = (sum.0 + color, sum.1 + 1.0);
    }
    sums.into_iter().map(|(sum, count)| sum / count).collect()
}

/// Everything that the engine shows from the camera of the menu, a moment after the start.
fn compare_menu(game: &mut Game, name: &str) -> Result<(), String> {
    let map = Rc::new(game.open_map(name.as_ref())?);
    let models = Models::load(game, &map);
    let materials = Materials::load(game, &map, &models);
    let geometry = Geometry::new(&map, &models, &materials);
    let place = |wanted: &str| {
        let is_wanted = |e: &&Entity| e.get("targetname") == Some(wanted.as_bytes());
        let entity = map.entities.iter().find(is_wanted);
        entity.and_then(|entity| entity.numbers::<3>("origin").map(Vec3::from))
    };
    let position = place("view_controller").ok_or("the map has no camera")?;
    let way = place("view_target").ok_or("the camera has no target")? - position;
    let pitch = -way.z.atan2(way.truncate().length()).to_degrees();
    let view = View {
        position,
        angles: [pitch, way.y.atan2(way.x).to_degrees(), 0.0],
    };
    let logic = Logic::new(map.clone(), Solids::new(&map, &models), true);
    let mut figures = Figures::new(&map, models, &geometry);
    for (ending, size) in SHAPES {
        let path = format!("materials/console/{name}{ending}.vtf");
        let file = game
            .find(&GamePath::new(&path)?)
            .ok_or(format!("{path} is not found"))?;
        let picture = Vtf::read(game.read_limited(&file, MAX_SIZE)?).map_err(|e| e.to_string())?;
        let picture = picture
            .image(picture.levels.start, 0, 0, 0)
            .ok_or("the picture is missing")?;
        let theirs = cells(&picture.to_rgba()?, [picture.width, picture.height], 4);
        let gpu = Rc::new(Gpu::open(Options::default(), None)?);
        let mut renderer = PictureRenderer::new(&gpu, &geometry, &materials, size)?;
        let is_seen = |center, radius| sees(&view, size, center, radius);
        let mut frame = figures.frame(logic.placed(1.0), 0.0, is_seen);
        let hides = |eyes, lamp, near| logic.hides(eyes, lamp, near);
        figures.add_air(&mut frame, logic.fog(), &view, pixel(size), 0.0, hides);
        let ours = cells(&renderer.draw(&view, frame)?, size, 3);
        let error = |factor: f32| {
            let pairs = theirs.iter().zip(&ours);
            let errors = pairs.map(|(a, b)| (*a - *b * factor).abs().element_sum() / 3.0);
            errors.sum::<f32>() / theirs.len() as f32
        };
        // The game adjusts the brightness of the whole picture there.
        let factors = (50..=200).map(|n| n as f32 / 100.0);
        let best = factors.min_by(|a, b| error(*a).total_cmp(&error(*b)));
        let best = best.expect("there are some");
        println!(
            "{:>24}  {:.3} {:.3} {best:5.2}",
            format!("{name}{ending}"),
            error(best),
            error(1.0)
        );
    }
    Ok(())
}

fn main() -> Result<(), String> {
    for (angles, ahead, up) in SIDES {
        let turn = rotation(angles);
        assert!((turn * Vec3::X).distance(ahead) < 1e-4 && (turn * Vec3::Z).distance(up) < 1e-4);
    }
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let [folder, game, wanted @ ..] = &args[..] else {
        return Err("needed: folder of the game, its name, and maps with places after each".into());
    };
    let mut game = Game::open(Path::new(folder), &game.to_string_lossy())?;
    let wanted: Vec<_> = wanted
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    if let ["menu", maps @ ..] = &wanted.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        println!(
            "difference from the game, from 0 to 1: at the best brightness, as it is; that brightness"
        );
        let maps = if maps.is_empty() { &MENU[..] } else { maps };
        return maps
            .iter()
            .try_for_each(|name| compare_menu(&mut game, name));
    }
    // A new part begins before each map.
    for part in wanted.chunk_by(|_, next| next.contains(',')) {
        compare(&mut game, &part[0], &part[1..])?;
    }
    Ok(())
}
