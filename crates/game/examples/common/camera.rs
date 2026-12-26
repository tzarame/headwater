//! Pictures of a map at some moments, for examples with the option `picture=SECONDS:X,Y,Z:PITCH,YAW:FILE`,
//! or `picture=SECONDS:eyes:FILE` for what the player sees.

use std::rc::Rc;

use headwater_files::Game;
use headwater_formats::bsp::Map;
use headwater_game::{Event, Game as Logic};
use headwater_render::{Gpu, Options, PictureRenderer, pixel, sees};
use headwater_sound::Floors;
use headwater_world::figures::Figures;
use headwater_world::geometry::Geometry;
use headwater_world::materials::Materials;
use headwater_world::models::Models;
use headwater_world::particles::Source;
use headwater_world::placement::View;
use headwater_world::solid::Solids;

/// Pictures that are still to be made: time, view if it is not that of the player, file.
pub struct Camera {
    renderer: PictureRenderer,
    figures: Figures<'static>,
    floors: Floors,
    wanted: Vec<(f64, Option<View>, String)>,
}

const PICTURE: [u32; 2] = [1280, 720];

impl Camera {
    /// `None` if nobody wants a picture.
    pub fn new(game: &Game, map: &Rc<Map>, wanted: &[String]) -> Option<Self> {
        let wanted = wanted
            .iter()
            .filter_map(|text| text.strip_prefix("picture="));
        let wanted: Vec<_> = wanted
            .map(|text| {
                let fields: Vec<_> = text.split(':').collect();
                let numbers = |n: usize| -> Vec<f32> {
                    fields[n].split(',').map(|n| n.parse().unwrap()).collect()
                };
                let view = (fields[1] != "eyes").then(|| {
                    let [pitch, yaw] = numbers(2)[..] else {
                        panic!("PITCH,YAW");
                    };
                    View {
                        position: glam::Vec3::from_slice(&numbers(1)),
                        angles: [pitch, yaw, 0.0],
                    }
                });
                let file = fields.last().expect("there are some");
                (fields[0].parse().unwrap(), view, (*file).to_owned())
            })
            .collect();
        if wanted.is_empty() {
            return None;
        }
        let models = Models::load(game, map);
        let materials = Materials::load(game, map, &models);
        let geometry = Geometry::new(map, &models, &materials);
        let mut solids = Solids::new(map, &models);
        let floors = Floors::new(map, &models, &materials, &mut solids);
        let options = Options {
            validate: true,
            ..Options::default()
        };
        let gpu = Rc::new(Gpu::open(options, None).unwrap());
        // It lives as long as the program.
        let map: &'static Map = Box::leak(Box::new(map.clone()));
        Some(Self {
            renderer: PictureRenderer::new(&gpu, &geometry, &materials, PICTURE).unwrap(),
            figures: Figures::new(map, models, &geometry),
            floors,
            wanted,
        })
    }

    pub fn look(&mut self, logic: &Logic, time: f64, eyes: &View) {
        for (_, event) in logic.events() {
            if let Event::Dusts(dust) = event {
                // As the program does it.
                let floor = dust.floor.map(|floor| self.floors.shade(&floor) * 1.4);
                let floor = floor.map(|floor| floor.min(glam::Vec3::ONE));
                self.figures.particles.burst(Source {
                    size: dust.size,
                    tint: dust.color * floor.unwrap_or(glam::Vec3::ONE),
                    ..Source::new(dust.effect, dust.place, logic.time(0.0))
                });
            }
        }
        if !self.wanted.is_empty() {
            // What slows down gets elsewhere in one long step.
            let flames = logic.flames(1.0);
            (self.figures).move_particles(flames, eyes.position, logic.time(1.0));
        }
        let due = |(when, ..): &mut (f64, Option<View>, String)| *when <= time;
        for (_, view, file) in self.wanted.extract_if(.., due) {
            let view = view.unwrap_or(*eyes);
            let is_seen = |center, radius| sees(&view, PICTURE, center, radius);
            self.figures.switch(logic.lamps());
            let now = logic.time(1.0);
            let mut frame = self.figures.frame(logic.placed(1.0), now, is_seen);
            let flames = logic.flames(1.0);
            let figures = &mut self.figures;
            let hides = |eyes, lamp, near| logic.hides(eyes, lamp, near);
            figures.add_air(&mut frame, logic.fog(), &view, pixel(PICTURE), now, hides);
            figures.move_particles(flames, view.position, now);
            figures.add_particles(&mut frame, &view, is_seen);
            self.figures.add_wakes(&mut frame, logic.wakes(), now);
            let flashes = logic.cannon_flashes(1.0);
            (self.figures).add_cannons(&mut frame, flashes, logic.traces(), &view, now);
            frame.beam = logic.beam(&view, 1.0);
            println!(
                "{time:7.1} s  picture {file}: {} models",
                frame.figures.len()
            );
            let pixels = self.renderer.draw(&view, frame).unwrap();
            let output = std::fs::File::create(file).unwrap();
            let [width, height] = PICTURE;
            let mut encoder = png::Encoder::new(output, width, height);
            encoder.set_color(png::ColorType::Rgb);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&pixels).unwrap();
        }
        assert_eq!(headwater_render::validation_errors(), 0);
    }
}
