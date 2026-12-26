use std::collections::HashSet;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Collects each distinct message once. Lookups borrow the game, hence the lock.
#[derive(Default)]
pub struct Warnings(Mutex<State>);

#[derive(Default)]
struct State {
    seen: HashSet<String>,
    pending: Vec<String>,
}

impl Warnings {
    pub fn add(&self, message: String) {
        let mut state = self.lock();
        if state.seen.insert(message.clone()) {
            state.pending.push(message);
        }
    }

    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.lock().pending)
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
