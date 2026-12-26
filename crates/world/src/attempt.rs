//! Libraries that panic where the engine can go on.

use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};

thread_local! {
    static IS_EXPECTED: Cell<bool> = const { Cell::new(false) };
}

/// `None` if it panics. That is no crash, so nobody is told: see [`is_expected`]. What `run` changes
/// has to be good for nothing after that.
pub fn attempt<T>(run: impl FnOnce() -> T) -> Option<T> {
    let before = IS_EXPECTED.replace(true);
    let result = catch_unwind(AssertUnwindSafe(run));
    IS_EXPECTED.set(before);
    result.ok()
}

/// Whether a panic of this thread would end in an [`attempt`].
pub fn is_expected() -> bool {
    IS_EXPECTED.get()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_panic_in_an_attempt_is_expected() {
        assert_eq!(attempt(is_expected), Some(true));
        assert!(!is_expected());
        let inner = || (attempt(|| panic!("on purpose")), is_expected());
        assert_eq!(attempt(inner), Some((None::<()>, true)));
        assert!(!is_expected());
    }
}
