//! Measures how long frames of a map take: from each place where the map has a picture of its
//! surroundings, once around. Everything lives as in the game. Each frame is also copied back from
//! the card, which a window does not do, so real frames are shorter. The time of the card alone,
//! without the copy, comes last: other programs that keep the processor busy change it the least.
//! Needs an installed game. `--rays` traces rays, `--rays=1` only for
//! reflections, `--rays=2` also for shadows, and `--lamps` also the shadows of lamps on walls.
//!
//! cargo run --release -p headwater-render --example speed -- "/games/Half-Life 2" hl2 1920x1080 \
//!     d1_trainstation_01 d1_canals_05
//!
//! With the word `lamp` among the maps the player carries a flashlight in those after it.

use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

use headwater_files::Game;
use headwater_game::{Game as Logic, Kit};
use headwater_movement::{Controls, PLACEHOLDERS, Player};
use headwater_render::{Gpu, Options, PictureRenderer, RayLevel, pixel, sees};
use headwater_world::direct::Direct;
use headwater_world::figures::{Beam, Figures};
use headwater_world::geometry::Geometry;
use headwater_world::materials::Materials;
use headwater_world::models::Models;
use headwater_world::placement::View;
use headwater_world::solid::Solids;
use headwater_world::timing::Timing;

/// Directions from each place.
const TURNS: usize = 12;
/// Frames that are measured at most, from places all over the map.
const MOST: usize = 240;

fn measure(
    game: &mut Game,
    name: &str,
    size: [u32; 2],
    (rays, lamps): (RayLevel, bool),
    has_lamp: bool,
) -> Result<(), String> {
    let begin = Instant::now();
    let map = Rc::new(game.open_map(name.as_ref())?);
    let models = Models::load(game, &map);
    let materials = Materials::load(game, &map, &models);
    let geometry = Geometry::new(&map, &models, &materials);
    let mut logic = Logic::new(map.clone(), Solids::new(&map, &models), true);
    logic.timing = Timing::load(game, &map, &models);
    logic.arms = models.arsenal.clone();
    let mut figures = Figures::new(&map, models, &geometry);
    let gpu = Rc::new(Gpu::open(Options::default(), None)?);
    let mut renderer = PictureRenderer::new(&gpu, &geometry, &materials, size)?;
    renderer.set_rays(rays)?;
    if lamps {
        let direct = Direct::new(&map, &geometry.light);
        renderer.set_direct(Some((&direct, geometry.light.size)))?;
    }
    figures.set_rays(rays >= RayLevel::Shadows);
    let loading = begin.elapsed().as_secs_f64();

    let places: Vec<_> = map.cubemaps.iter().map(|own| own.origin).collect();
    let frames = (places.len() * TURNS).min(MOST);
    // Of the logic, of what is to be drawn, of drawing and copying, of all, and of the card alone.
    let mut times: [Vec<f64>; 5] = Default::default();
    for number in 0..frames {
        let place = number * places.len() / frames;
        let position = glam::Vec3::from(places[place].map(|v| v as f32));
        let mut player = Player::new(PLACEHOLDERS, position.as_dvec3());
        logic.kit.health = Kit::default().health;
        let start = Instant::now();
        logic.tick(&mut player, &Controls::default(), false);
        logic.exit = None;
        let stepped = start.elapsed();
        let view = View {
            position,
            angles: [0.0, (number % TURNS * 360 / TURNS) as f32, 0.0],
        };
        let is_seen = |center, radius| sees(&view, size, center, radius);
        figures.eyes = position;
        figures.switch(logic.lamps());
        let now = logic.time(0.0);
        let mut frame = figures.frame(logic.placed(0.0), now, is_seen);
        let hides = |eyes, lamp, near| logic.hides(eyes, lamp, near);
        figures.add_air(&mut frame, logic.fog(), &view, pixel(size), now, hides);
        figures.move_particles(logic.flames(0.0), view.position, now);
        figures.add_particles(&mut frame, &view, is_seen);
        frame.beam = has_lamp.then(|| Beam::new(view));
        let prepared = start.elapsed();
        renderer.draw(&view, frame)?;
        let all = start.elapsed();
        let parts = [stepped, prepared - stepped, all - prepared, all];
        let [a, b, c, d] = parts.map(|part| part.as_secs_f64() * 1000.0);
        let parts = [a, b, c, d, renderer.time().map_or(0.0, f64::from)];
        times
            .iter_mut()
            .zip(parts)
            .for_each(|(all, own)| all.push(own));
    }
    print!(
        "{name}: loaded in {loading:.1} s, {frames} frames from {} places;",
        places.len()
    );
    for (what, mut own) in ["logic", "figures", "drawing", "all", "card"]
        .into_iter()
        .zip(times)
    {
        own.sort_by(f64::total_cmp);
        let at = |share: f64| own[((own.len() - 1) as f64 * share) as usize];
        print!("  {what} {:.1} / {:.1} / {:.1}", at(0.5), at(0.99), at(1.0));
    }
    if let Some(size) = renderer.size_of_rays() {
        print!("  rays take {:.1} MiB", size as f64 / f64::from(1 << 20));
    }
    println!();
    Ok(())
}

fn main() -> Result<(), String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let lamps = args.iter().any(|arg| arg == "--lamps");
    let levels = [RayLevel::Reflections, RayLevel::Shadows, RayLevel::All];
    let mut rays = RayLevel::Off;
    for (arg, level) in ["--rays=1", "--rays=2", "--rays"].iter().zip(levels) {
        if args.iter().any(|own| own == arg) {
            rays = level;
        }
    }
    args.retain(|arg| !arg.starts_with("--"));
    let [folder, game, size, maps @ ..] = &args[..] else {
        return Err("needed: folder of the game, its name, the size, maps".into());
    };
    let size = size
        .split_once('x')
        .and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]));
    let size = size.ok_or("the size looks like 1920x1080")?;
    let mut game = Game::open(Path::new(folder), game)?;
    println!("milliseconds: half of the frames are shorter / 99 of 100 / the longest");
    let mut has_lamp = false;
    for name in maps {
        if name == "lamp" {
            has_lamp = true;
        } else {
            measure(&mut game, name, size, (rays, lamps), has_lamp)?;
        }
    }
    Ok(())
}
