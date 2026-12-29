//! Ends the process when a case makes no progress, so that the next start can skip the case.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

/// Longer than any single step should take: the first pipelines of ProGPU compile many shaders.
const LIMIT_SECONDS: u32 = 90;

/// Counted in ticks of a thread, which stand still while the system has the process suspended.
static SECONDS_WITHOUT_PROGRESS: AtomicU32 = AtomicU32::new(0);
static PAUSED: AtomicBool = AtomicBool::new(false);

pub fn start() {
    std::thread::spawn(|| loop {
        std::thread::sleep(Duration::from_secs(1));
        if PAUSED.load(Ordering::Relaxed) {
            continue;
        }
        if SECONDS_WITHOUT_PROGRESS.fetch_add(1, Ordering::Relaxed) >= LIMIT_SECONDS {
            ferroui_uwp::log_info(&format!(
                "No progress for {LIMIT_SECONDS} seconds: the probe ends itself"
            ));
            std::process::abort();
        }
    });
}

pub fn progress() {
    SECONDS_WITHOUT_PROGRESS.store(0, Ordering::Relaxed);
}

/// Runs `wait`, which may last as long as the application is hidden.
pub fn paused<T>(wait: impl FnOnce() -> T) -> T {
    PAUSED.store(true, Ordering::Relaxed);
    let result = wait();
    progress();
    PAUSED.store(false, Ordering::Relaxed);
    result
}
