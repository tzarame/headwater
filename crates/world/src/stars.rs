//! `env_starfield`: stars that fly out of the depth past the eyes, behind the face of the G-Man
//! (`docs/behaviour/opening.md`, 3). Nobody has described how they look, so all numbers here are choices of the
//! engine.

use glam::{Vec2, Vec3};
use headwater_formats::bsp::Map;

use crate::chance::share;
use crate::effects::{Eyes, Strip, Strips};

const CLASS: &[u8] = b"env_starfield";
/// A soft white dot of the game, which its lamps use as well.
pub(crate) const PICTURE: &str = "sprites/light_glow02_add";

/// So many at a density of 1. The game asks for 0.15 of it: sixty, which are seen but do not hide a thing.
const COUNT: f32 = 400.0;
/// They come from so far and are gone before they reach the face, which is up to 50 units away. The black room
/// at the end of the game has its walls behind that.
const FROM: f32 = 380.0;
const TO: f32 = 60.0;
/// So far to each side of where one looks.
const ASIDE: f32 = 200.0;
/// In units a second: four seconds for the whole way.
const SPEED: f32 = 80.0;
const LENGTH: f32 = 6.0;
const WIDTH: f32 = 1.2;
/// This share of the way they need to get bright.
const APPEARS: f32 = 0.25;

pub(crate) fn pictures(map: &Map) -> Option<&'static str> {
    let is_it = |class: &[u8]| class.eq_ignore_ascii_case(CLASS);
    let mut all = map.entities.iter();
    all.any(|own| is_it(own.class())).then_some(PICTURE)
}

/// The same star gets another number for each round and each of three uses.
fn chance(star: u32, round: u32, of: u64) -> f32 {
    share(star.into(), 3 * u64::from(round) + of)
}

/// `density` and the seconds since the start of the map tell where they are.
pub(crate) fn draw(strips: &mut Strips, material: usize, eyes: &Eyes, density: f32, now: f64) {
    let count = (COUNT * density.clamp(0.0, 1.0)) as u32;
    for star in 0..count {
        let way = now * f64::from(SPEED / (FROM - TO)) + f64::from(chance(star, 0, 0));
        let (round, gone) = (way as u32, way.fract() as f32);
        // Another place every time.
        let aside = [1, 2].map(|salt| (2.0 * chance(star, round, salt) - 1.0) * ASIDE);
        let far = FROM + (TO - FROM) * gone;
        let place = |far: f32| -> Vec3 {
            let Vec2 { x, y } = aside.into();
            eyes.place + eyes.ahead * far + eyes.right * x + eyes.up * y
        };
        let ends = [far, far + LENGTH].map(place);
        strips.line(eyes, ends, WIDTH, [0.0, 1.0]);
        strips.close(Strip {
            opacity: (gone / APPEARS).min(1.0),
            is_added: true,
            ..Strip::new(material, ends[0])
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stars_fly_past_the_eyes() {
        let eyes = Eyes {
            place: Vec3::new(100.0, 0.0, 0.0),
            ahead: Vec3::X,
            right: Vec3::NEG_Y,
            up: Vec3::Z,
        };
        let at = |density: f32, now: f64| {
            let mut strips = Strips::default();
            draw(&mut strips, 7, &eyes, density, now);
            strips.list
        };
        assert!(at(0.0, 5.0).is_empty());
        let (before, after) = (at(0.15, 5.0), at(0.15, 5.1));
        assert_eq!((before.len(), after.len()), (60, 60));
        let moved = before
            .iter()
            .zip(&after)
            .map(|(a, b)| (a, b.center.x - a.center.x));
        let (new, old): (Vec<_>, Vec<_>) = moved.partition(|(_, way)| *way > 0.0);
        // A few have begun again, far away.
        assert!(new.len() < 6);
        for (star, way) in old {
            assert!((way + 8.0).abs() < 0.1, "{way}");
            assert!((160.0..=480.0).contains(&star.center.x));
            assert!(star.is_added && (0.0..=1.0).contains(&star.opacity));
        }
    }
}
