//! How long the graphics card works on a picture, for the log. Reports bring it to us from cards that we do
//! not have.

use std::time::Duration;

use headwater_render::RayLevel;

/// Fewer pictures tell nothing about the slowest of a hundred. The first two may be from before a setting
/// was changed.
const FEWEST: usize = 300;
const EVERY: Duration = Duration::from_secs(60);

/// What the time depends on, as far as settings go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drawn {
    pub size: [u32; 2],
    /// So much of the size is drawn.
    pub percent: u32,
    pub rays: RayLevel,
    pub has_ray_lamps: bool,
}

#[derive(Default)]
pub struct Pace {
    kind: Option<Drawn>,
    since: Duration,
    /// In milliseconds.
    times: Vec<f32>,
}

impl Pace {
    /// One more picture. Gives a line for the log once a minute, and before pictures of another kind.
    pub fn add(&mut self, now: Duration, kind: Drawn, time: f32) -> Option<String> {
        let is_full = self.times.len() >= FEWEST && now.saturating_sub(self.since) >= EVERY;
        let is_other = self.kind != Some(kind);
        let line = (is_full || is_other).then(|| self.finish(now)).flatten();
        self.kind = Some(kind);
        self.times.push(time);
        line
    }

    /// What there is so far, if that is enough.
    pub fn finish(&mut self, now: Duration) -> Option<String> {
        self.since = now;
        let mut times = std::mem::take(&mut self.times);
        let kind = self.kind.filter(|_| times.len() >= FEWEST)?;
        times.sort_by(f32::total_cmp);
        let part = |percent: usize| times[times.len() * percent / 100];
        let rays = match kind.rays {
            RayLevel::Off => "no rays",
            RayLevel::Reflections => "rays: reflections",
            RayLevel::Shadows => "rays: reflections, shadows",
            RayLevel::All => "rays: all",
        };
        let lamps = if kind.has_ray_lamps {
            ", lamps on walls"
        } else {
            ""
        };
        let [width, height] = kind.size;
        Some(format!(
            "the card: {:.1} ms, 99% {:.1} ms, {} pictures, {width}x{height} at {}%, {rays}{lamps}",
            part(50),
            part(99),
            times.len(),
            kind.percent,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_comes_each_minute_and_for_each_kind() {
        let mut pace = Pace::default();
        let plain = Drawn {
            size: [1920, 1080],
            percent: 100,
            rays: RayLevel::Off,
            has_ray_lamps: false,
        };
        let traced = Drawn {
            rays: RayLevel::All,
            has_ray_lamps: true,
            ..plain
        };
        let at = |number: u64| Duration::from_millis(number * 100);
        // Ten pictures a second: 1 to 100 ms, again and again.
        let mut add = |numbers: std::ops::Range<u64>, kind| {
            let lines = numbers.filter_map(|n| pace.add(at(n), kind, (n % 100 + 1) as f32));
            lines.collect::<Vec<_>>()
        };
        let of = |count, rays| {
            format!("the card: 51.0 ms, 99% 100.0 ms, {count} pictures, 1920x1080 at 100%, {rays}")
        };
        assert_eq!(add(0..1000, plain), [of(600, "no rays")]);
        // What was there before the change, and nothing of a kind that was only passed by.
        assert_eq!(add(1000..1100, traced), [of(400, "no rays")]);
        assert_eq!(add(1100..1500, plain), [""; 0]);
        assert_eq!(add(1500..1900, traced), [of(400, "no rays")]);
        let last = pace.finish(at(1900));
        assert_eq!(last, Some(of(400, "rays: all, lamps on walls")));
        assert_eq!(pace.finish(at(1900)), None);
        // A slow card needs longer for enough pictures.
        let slow = (0..300).filter_map(|n| pace.add(at(1900 + n * 10), plain, 1000.0));
        assert_eq!(slow.count(), 0);
        assert!(pace.add(at(4900), plain, 1000.0).is_some());
    }
}
