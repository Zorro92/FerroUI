//! ferroui-uwp
//!
//! FerroUI as a UWP application on `CoreWindow`, without XAML: the view of
//! `CoreApplication`, a dispatcher on the `CoreDispatcher` of the window,
//! and the content drawn by the renderer of the application (Skia) through
//! ANGLE into a flip-model DXGI swap chain of the window. It is the host of
//! the Xbox proof of concept (`samples/XboxController`): a pure Rust UWP
//! application for an Xbox Series X|S in Developer Mode.
//!
//! The design, the decisions, the limits of the console the host is sized
//! for and what is reused from the Windows backend are in
//! `docs/porting/uwp-xbox.md`. The crate compiles on every host; what calls
//! the system is compiled for Windows only (`cfg(windows)`), and the logic
//! that maps values (the keys, the size of the swap chain, the log) is
//! compiled, and tested, everywhere.
//!
//! An application calls [`run_app`] from `main` with a function that
//! configures its builder:
//!
//! ```ignore
//! fn main() {
//!     ferroui_uwp::run_app(|| AppBuilder::configure::<App>().use_skia().use_harfbuzz());
//! }
//! ```
//!
//! and sets its main view from `on_framework_initialization_completed`
//! through the single-view lifetime (`ISingleViewApplicationLifetime`).

#![cfg_attr(not(windows), allow(dead_code))]

#[macro_use]
mod interop;

mod app_data;
mod core_window_surface;
#[cfg(all(windows, feature = "debug-server"))]
pub mod debug_server;
mod framework_view;
mod process_end;
mod uwp_dispatcher_impl;
#[cfg(windows)]
mod uwp_gamepad;
mod uwp_input;
mod uwp_log;
mod uwp_platform;

#[cfg(windows)]
pub use app_data::{app_memory_usage, app_memory_usage_limit, log_app_memory};
pub use app_data::{mebibytes, suggested_gpu_cache_bytes};
pub use ferroui_base::input::{GamepadButtons, GamepadMotors, GamepadState};
#[cfg(windows)]
pub use core_window_surface::trim_graphics_device;
#[cfg(windows)]
pub use framework_view::{run_app, run_raw_app, RawWindow};
#[cfg(windows)]
pub mod hdmi;

/// The package's persistent LocalState directory.
#[cfg(windows)]
pub fn local_state() -> Option<std::path::PathBuf> {
    app_data::local_folder()
}

/// Writes an application message to the host's diagnostics log.
#[cfg(windows)]
pub fn log_info(message: &str) {
    uwp_log::info(message);
}
#[cfg(windows)]
pub use process_end::end_process;
pub use uwp_input::{
    gamepad_key, is_gamepad_virtual_key, keyboard_modifiers, resolve_key_event, send_framework_key,
    virtual_keys, KeyAction, KeyInput,
};
#[cfg(windows)]
pub use uwp_platform::UwpLifetime;
