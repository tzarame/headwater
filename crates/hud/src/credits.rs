//! Draws the name of the game and the names of those who made it: `docs/behaviour/opening.md`, 3.2, and
//! `docs/behaviour/way-citadel.md`, 4.

use headwater_game::Roll;
use headwater_world::credits::{Credits, Line, NAMES_AT_ONCE};

use crate::scheme::{Color, Font, HEIGHT};
use crate::{Canvas, Hud};

const LOGO: &str = "CreditsLogo";
/// From one line to the next, as a share of its size.
const LINE: f32 = 1.2;
/// Between the names and the lower edge, in units. Both are choices of the engine.
const MARGIN: f32 = 24.0;

/// How much is seen after so many seconds, from 0 to 1: it comes, stays and goes.
fn share([comes, stays, goes]: [f64; 3], time: f64) -> f32 {
    let share = |passed: f64, length: f64| {
        if passed >= length {
            1.0
        } else {
            (passed / length).max(0.0)
        }
    };
    let gone = if time < comes + stays {
        0.0
    } else {
        share(time - comes - stays, goes)
    };
    (share(time, comes) * (1.0 - gone)) as f32
}

impl Hud {
    /// The letters that all of it needs.
    pub(crate) fn letters_of_credits(
        &self,
        credits: &Credits,
        size: [u32; 2],
    ) -> Vec<(Font, String)> {
        let lines = credits.names.iter().chain(&credits.end);
        let lines = lines.map(|line| (self.font(&line.font, size), line.text.clone()));
        let logo = (self.font(LOGO, size), credits.logo.clone());
        lines.chain([logo]).collect()
    }

    pub(crate) fn draw_credits(
        &self,
        canvas: &mut Canvas,
        credits: &Credits,
        (roll, time): (Roll, f64),
        size: [u32; 2],
    ) {
        let [r, g, b, alpha] = credits.color;
        let color = |share: f32| [r, g, b, alpha * share];
        let scale = canvas.scale;
        let wide = canvas.size[0] / scale;
        // Units, not pixels.
        let high = |font: &Font| font.size / scale;
        let width = |font: &Font, text: &str| self.faces.width(font, text) / scale;
        match roll {
            Roll::Logo => {
                let font = self.font(LOGO, size);
                let place = [
                    (wide - width(&font, &credits.logo)) / 2.0,
                    (HEIGHT - high(&font)) / 2.0,
                ];
                let color = color(share(credits.logo_times, time));
                canvas.text(&font, &credits.logo, place, color);
            }
            Roll::Names => {
                let [comes, stays, goes, _] = credits.name_times;
                let period = credits.period().max(1e-3);
                let group = (time / period) as usize;
                let mut groups = credits.names.chunks(NAMES_AT_ONCE);
                let lines = self.lines_of(groups.nth(group).unwrap_or_default(), size);
                let [left, top] = credits.place;
                let all: f32 = lines.iter().map(|(font, _)| high(font) * LINE).sum();
                let mut top = top.min(HEIGHT - MARGIN - all);
                for (number, (font, text)) in lines.iter().enumerate() {
                    // One comes after the other, and all go together.
                    let later = number as f64 * credits.next_name;
                    let last = (NAMES_AT_ONCE - 1) as f64 * credits.next_name;
                    let times = [comes, stays + last - later, goes];
                    let color: Color = color(share(times, time % period - later));
                    canvas.text(font, text, [left, top], color);
                    top += high(font) * LINE;
                }
            }
            Roll::End => {
                let lines = self.lines_of(&credits.end, size);
                let step = |font: &Font| high(font) + credits.separation;
                let all: f32 = lines.iter().map(|(font, _)| step(font)).sum();
                let gone = (time / credits.scroll.max(1e-3)) as f32;
                // The first one begins at the lower edge, and the last one ends above the upper one.
                let mut top = HEIGHT - (HEIGHT + all) * gone;
                for (font, text) in &lines {
                    if top > -high(font) * LINE && top < HEIGHT {
                        let left = (wide - width(font, text)) / 2.0;
                        canvas.text(font, text, [left, top], color(1.0));
                    }
                    top += step(font);
                }
            }
        }
    }

    fn lines_of<'a>(&self, lines: &'a [Line], size: [u32; 2]) -> Vec<(Font, &'a str)> {
        let lines = lines.iter();
        lines
            .map(|line| (self.font(&line.font, size), &line.text[..]))
            .collect()
    }
}
