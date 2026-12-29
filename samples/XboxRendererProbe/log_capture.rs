//! Receives what the crates write to the `log` crate. wgpu reports the HRESULT of a failed call of
//! Direct3D 12 or DXGI there only.

use log::{Level, LevelFilter, Log, Metadata, Record};
use serde_json::{json, Value};
use std::sync::Mutex;

/// More messages than this of one case are counted, not kept.
const KEPT: usize = 40;

struct Capture(Mutex<(Vec<String>, usize)>);

static CAPTURE: Capture = Capture(Mutex::new((Vec::new(), 0)));

impl Log for Capture {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= Level::Warn
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let message = format!("{} {}: {}", record.level(), record.target(), record.args());
        ferroui_uwp::log_info(&message);
        let mut messages = self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if messages.0.len() < KEPT {
            messages.0.push(message);
        } else {
            messages.1 += 1;
        }
    }

    fn flush(&self) {}
}

pub fn install() {
    // It fails when the host has a logger already; its log then has the messages.
    if log::set_logger(&CAPTURE).is_ok() {
        log::set_max_level(LevelFilter::Warn);
    }
}

/// The warnings and errors since the last call.
pub fn take() -> Option<Value> {
    let mut messages = CAPTURE
        .0
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let (kept, dropped) = std::mem::take(&mut *messages);
    (!kept.is_empty()).then(|| json!({"messages": kept, "not_kept": dropped}))
}
