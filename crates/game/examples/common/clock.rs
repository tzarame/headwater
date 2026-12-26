//! What a step costs on a machine where others work as well.

use std::time::Instant;

/// For how many microseconds the processor did this work. Time that other programs take does not
/// count, if the system tells it.
pub fn cost(work: impl FnOnce()) -> u128 {
    // To look costs something too.
    let (first, second, begin) = (busy(), busy(), Instant::now());
    work();
    let all = [first, second, busy()];
    let all = all.into_iter().collect::<Option<Vec<_>>>();
    let own = all.map(|own| (own[2] - own[1]).saturating_sub(own[1] - own[0]));
    own.unwrap_or_else(|| begin.elapsed().as_nanos()) / 1000
}

/// For how many nanoseconds this program has had the processor. Only Linux tells.
fn busy() -> Option<u128> {
    // It counts anew whenever somebody else could have a turn.
    std::thread::yield_now();
    let text = std::fs::read_to_string("/proc/thread-self/schedstat").ok()?;
    text.split_whitespace().next()?.parse().ok()
}
