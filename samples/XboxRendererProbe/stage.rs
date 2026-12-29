//! What a case works with: the window, its size, the events of the host and the steps it reports.

use crate::results::Result;
use ferroui_microcom::{ComPtr, IUnknown};

pub enum Window {
    /// The `CoreWindow` of the application.
    Core(ComPtr<IUnknown>),
    /// A desktop window, with which the tests run the same cases.
    #[cfg(test)]
    Handle(isize),
}

pub struct Stage<'a> {
    pub window: Window,
    /// The size of the window in pixels.
    pub size: (u32, u32),
    pub pump: &'a dyn Fn() -> Result,
    pub step: &'a dyn Fn(&str),
}

impl Stage<'_> {
    /// Names the call that comes next, so the result file shows it after a crash.
    pub fn step(&self, call: &str) {
        (self.step)(call);
    }

    /// Dispatches the events of the window. Fails when the user leaves the application.
    pub fn pump(&self) -> Result {
        (self.pump)()
    }
}

/// How many frames a presentation case shows.
pub const FRAMES: u32 = 60;
