//! Numbers that look random, but are the same ones each time that somebody asks: for pictures, which must
//! not jump from one to the next. The logic has its own ones, which go into saves.

/// Another one for each thousandth of `seed`, for example for each moment, and for each `salt`. It is below
/// 1 << 24.
pub(crate) fn chance(seed: f64, salt: u64) -> u64 {
    // The fraction of the golden ratio leaves neighbours far apart, but in even steps. Once more, with the
    // upper half mixed into the lower one, and the steps are gone.
    const GOLDEN: u64 = 0x9e37_79b9_7f4a_7c15;
    let thousandths = (seed * 1000.0).round() as i64;
    let once = thousandths
        .cast_unsigned()
        .wrapping_add(salt.wrapping_mul(GOLDEN));
    let once = once.wrapping_mul(GOLDEN);
    (once ^ (once >> 32)).wrapping_mul(GOLDEN) >> 40
}

/// The same from 0 to 1.
pub fn share(seed: f64, salt: u64) -> f32 {
    chance(seed, salt) as f32 / (1 << 24) as f32
}

#[cfg(test)]
mod tests {
    use super::share;

    #[test]
    fn neighbours_have_nothing_to_do_with_each_other() {
        for salt in 0..4 {
            // Moments, places on both sides of 0, and counted things.
            for step in [0.001, 0.01, 1.0] {
                let all: Vec<_> = (-500..500)
                    .map(|n| share(f64::from(n) * step, salt))
                    .collect();
                assert!(all.iter().all(|own| (0.0..1.0).contains(own)));
                assert!(all.windows(2).all(|pair| pair[0] != pair[1]));
                // As many in each tenth, more or less.
                let mut tenths = [0; 10];
                all.iter()
                    .for_each(|own| tenths[(own * 10.0) as usize] += 1);
                assert!(
                    tenths.iter().all(|count| (60..=140).contains(count)),
                    "{tenths:?}"
                );
                // The steps between them differ too: a third apart on average.
                let steps = all.windows(2).map(|pair| (pair[1] - pair[0]).abs());
                let mean = steps.sum::<f32>() / 999.0;
                assert!((0.28..0.38).contains(&mean), "{mean}");
            }
        }
        assert_ne!(share(1.0, 1), share(1.0, 2));
        assert_eq!(share(1.0, 1), share(1.0, 1));
    }
}
