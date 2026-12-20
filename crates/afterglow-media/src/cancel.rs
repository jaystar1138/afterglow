use std::{
    sync::{
        Arc,
        Condvar,
        Mutex,
        PoisonError,
    },
    time::Duration,
};

/// A cancellation flag shared between a request and its job.
///
/// Clones share the flag. Besides being polled, it can be waited on, so a
/// generator can sleep or wait for a child process without busy polling and
/// still wake the moment it is cancelled.
#[derive(Clone, Default)]
pub struct CancelToken {
    inner: Arc<(Mutex<bool>, Condvar)>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        let (flag, cond) = &*self.inner;
        *flag.lock().unwrap_or_else(PoisonError::into_inner) = true;
        cond.notify_all();
    }
    pub fn is_cancelled(&self) -> bool {
        *self.inner.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
    /// Sleep for at most `timeout`, waking early when cancelled.
    /// Returns whether the token is cancelled.
    pub fn wait_timeout(
        &self,
        timeout: Duration,
    ) -> bool {
        let (flag, cond) = &*self.inner;
        let guard = flag.lock().unwrap_or_else(PoisonError::into_inner);
        let (guard, _) = cond
            .wait_timeout_while(guard, timeout, |cancelled| !*cancelled)
            .unwrap_or_else(PoisonError::into_inner);
        *guard
    }
}
