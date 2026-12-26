//! What lies over the picture while the player looks through the glasses of the suit: dark edges, two circles and
//! a line of dashes. `docs/behaviour/flashlight-zoom.md`.

use headwater_files::Game as Files;
use headwater_formats::vtf::Vtf;

use crate::scheme::{Color, HEIGHT, Scheme};
use crate::{Canvas, read};

const PANEL: &str = "HudZoom";
const PICTURE: &str = "materials/vgui/zoom.vtf";
/// The picture is this many steps wide and high. It has no edges, so nobody sees that between them the
/// screen changes evenly.
const STEPS: usize = 16;
/// How thick all lines are, in units: the thinnest that 480 rows can show (section 2).
const LINE: f32 = 1.0;
const COLOR: Color = [255.0, 220.0, 0.0, 100.0];
/// Sides of what is shown as a circle.
const SIDES: usize = 96;

/// The colors of the dark picture at the corners of its steps, in rows from its top. It is the upper right quarter
/// of what lies over the screen.
pub struct Glass(Vec<Color>);

impl Glass {
    pub fn load(game: &Files) -> Result<Self, String> {
        let fail = |reason: String| format!("{PICTURE}: {reason}");
        let vtf = Vtf::read(read(game, PICTURE).map_err(fail)?);
        let vtf = vtf.map_err(|error| fail(error.to_string()))?;
        let image = vtf.image(vtf.levels.start, 0, 0, 0);
        let image = image.ok_or_else(|| fail("it has no picture".to_owned()))?;
        let pixels = image.to_rgba().map_err(fail)?;
        let pixels = pixels.as_chunks::<4>().0;
        let side = STEPS + 1;
        let colors = (0..side * side).map(|n| {
            let [x, y] = [(n % side, image.width), (n / side, image.height)]
                .map(|(step, side)| step * (side as usize - 1) / STEPS);
            pixels[y * image.width as usize + x].map(f32::from)
        });
        Ok(Self(colors.collect()))
    }

    /// `share` is how much of it is there, from 0 to 1.
    fn draw(&self, canvas: &mut Canvas, share: f32) {
        let half = canvas.size.map(|side| side / 2.0);
        // From the middle to the right and up, in steps.
        let color = |x: usize, y: usize| {
            let [r, g, b, a] = self.0[(STEPS - y) * (STEPS + 1) + x];
            [r, g, b, a * share]
        };
        for n in 0..STEPS * STEPS {
            let (x, y) = (n % STEPS, n / STEPS);
            let corners = [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)];
            for (right, up) in [(1.0, -1.0), (-1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let places = corners.map(|(x, y)| {
                    let [x, y] = [x, y].map(|step| step as f32 / STEPS as f32);
                    [half[0] * (1.0 + right * x), half[1] * (1.0 + up * y)]
                });
                canvas.blend(places, corners.map(|(x, y)| color(x, y)));
            }
        }
    }
}

/// `share` is how near the picture is, from 0 to 1. Without the files of the game the lines are still there.
pub fn draw(canvas: &mut Canvas, scheme: &Scheme, glass: Option<&Glass>, share: f32) {
    if let Some(glass) = glass {
        glass.draw(canvas, share);
    }
    let [r, g, b, a] = COLOR;
    let color = [r, g, b, a * share];
    let at = |key: &str, usual: f32| scheme.number(PANEL, key, usual);
    let middle = canvas.size.map(|side| side / 2.0);
    let line = (LINE * canvas.scale).max(1.0);
    for (key, usual) in [("Circle1Radius", 66.0), ("Circle2Radius", 74.0)] {
        let radius = at(key, usual) * canvas.scale;
        let place = |n: usize, radius: f32| {
            let (y, x) = (std::f32::consts::TAU * n as f32 / SIDES as f32).sin_cos();
            [middle[0] + x * radius, middle[1] + y * radius]
        };
        let (inner, outer) = (radius - line / 2.0, radius + line / 2.0);
        for n in 0..SIDES {
            let corners = [
                place(n, inner),
                place(n, outer),
                place(n + 1, outer),
                place(n + 1, inner),
            ];
            canvas.shape(corners, color, true);
        }
    }
    let high = at("DashHeight", 4.0);
    let gap = at("DashGap", 16.0).max(1.0);
    let half = canvas.size[0] / canvas.scale / 2.0;
    // The first dash is one gap away from the larger circle.
    let mut far = at("Circle2Radius", 74.0) + gap;
    while far < half {
        for x in [half - far, half + far] {
            let area = [x - LINE / 2.0, (HEIGHT - high) / 2.0, LINE, high];
            canvas.bar(area, color);
        }
        far += gap;
    }
}
