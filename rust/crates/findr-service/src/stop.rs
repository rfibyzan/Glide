//! The wish to stop, passed from whoever asks to the thread that works.

use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

#[derive(Default)]
pub struct Stop {
    is_requested: Mutex<bool>,
    requested: Condvar,
}

impl Stop {
    pub const fn new() -> Self {
        Self { is_requested: Mutex::new(false), requested: Condvar::new() }
    }

    pub fn request(&self) {
        *self.is_requested.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.requested.notify_all();
    }

    pub fn is_requested(&self) -> bool {
        *self.is_requested.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits this long, or less when a stop is requested. True when it is.
    pub fn wait(&self, time: Duration) -> bool {
        let guard = self.is_requested.lock().unwrap_or_else(PoisonError::into_inner);
        let waited = self.requested.wait_timeout_while(guard, time, |is_requested| !*is_requested);
        *waited.unwrap_or_else(PoisonError::into_inner).0
    }
}
