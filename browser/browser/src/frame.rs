//! Caps how often Servo starts a frame. Servo asks for a callback when something animates; this
//! driver runs those callbacks at most `fps` times a second. While nothing is waiting, its thread
//! sleeps on a condition variable, so an idle browser does no frame work at all.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use servo::RefreshDriver;

type Callback = Box<dyn Fn() + Send + 'static>;

struct Inner {
    pending: Mutex<Vec<Callback>>,
    wake: Condvar,
    /// Time between frames, in microseconds.
    interval_us: AtomicU64,
}

/// Lock that survives a panic elsewhere: the list of callbacks is still valid.
fn lock(mutex: &Mutex<Vec<Callback>>) -> MutexGuard<'_, Vec<Callback>> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Clone)]
pub struct FrameLimiter(Arc<Inner>);

impl FrameLimiter {
    pub fn new(fps: u32) -> Self {
        let inner = Arc::new(Inner {
            pending: Mutex::new(Vec::new()),
            wake: Condvar::new(),
            interval_us: AtomicU64::new(interval_us(fps)),
        });
        let thread = inner.clone();
        std::thread::spawn(move || run(thread));
        Self(inner)
    }

    /// Changes the rate, for example lower while a game is in front.
    pub fn set_fps(&self, fps: u32) {
        self.0.interval_us.store(interval_us(fps), Ordering::Relaxed);
    }
}

fn interval_us(fps: u32) -> u64 {
    1_000_000 / u64::from(fps.clamp(1, 240))
}

fn run(inner: Arc<Inner>) {
    loop {
        let callbacks = {
            let mut pending = lock(&inner.pending);
            while pending.is_empty() {
                pending = inner.wake.wait(pending).unwrap_or_else(|poisoned| poisoned.into_inner());
            }
            std::mem::take(&mut *pending)
        };
        std::thread::sleep(Duration::from_micros(inner.interval_us.load(Ordering::Relaxed)));
        for callback in callbacks {
            callback();
        }
    }
}

impl RefreshDriver for FrameLimiter {
    fn observe_next_frame(&self, start_frame_callback: Box<dyn Fn() + Send + 'static>) {
        lock(&self.0.pending).push(start_frame_callback);
        self.0.wake.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use super::*;

    #[test]
    fn callbacks_run_once_each_and_rate_is_clamped() {
        assert_eq!(interval_us(60), 16_666);
        assert_eq!(interval_us(0), 1_000_000);
        let limiter = FrameLimiter::new(240);
        let count = Arc::new(AtomicUsize::new(0));
        for _ in 0..3 {
            let count = count.clone();
            limiter.observe_next_frame(Box::new(move || {
                count.fetch_add(1, Ordering::SeqCst);
            }));
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while count.load(Ordering::SeqCst) < 3 && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(count.load(Ordering::SeqCst), 3);
    }
}
