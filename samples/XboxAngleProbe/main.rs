//! Run the Phase A measurements in the UWP CoreWindow host.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod angle;
#[cfg(windows)]
mod d3d;
#[cfg(windows)]
mod external;
#[cfg(windows)]
mod presentation;
#[cfg(windows)]
mod probe;
#[cfg(any(windows, test))]
mod results;
#[cfg(windows)]
mod timer;
#[cfg(windows)]
mod upload;

#[cfg(windows)]
fn main() {
    ferroui_uwp::run_raw_app(probe::run);
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Xbox ANGLE Probe runs as a Windows UWP package.");
}
