//! Not from upstream: what the gamepad tests share. A key of a gamepad reaches a window as the
//! platform sends it: a raw key event of the keyboard device with the device type `Gamepad`, given
//! to the input callback of the window (as the Android host does for a D-pad). A is `Enter`, B is
//! `Escape`.

use ferroui_base::input::raw::{RawKeyEventArgs, RawKeyEventType};
use ferroui_base::input::{IInputDevice, IKeyboardDevice, Key, KeyDeviceType, PhysicalKey, RawInputModifiers};
use ferroui_base::threading::Dispatcher;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroLocator, FerroObjectImpl, LocatorExtensions, Ref,
};
use ferroui_controls::{AppBuilder, Application, ApplicationImpl, Control, NewApplication, Window};
use ferroui_headless::{FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessUnitTestSession};
use ferroui_system::threading::CancellationToken;
use ferroui_themes_simple::SimpleTheme;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

#[repr(C)]
struct ThemedApplication {
    base: Application,
}

ferro_class!(ThemedApplication: Application);
ferro_impl_classes!(ThemedApplication: FerroObjectImpl);

impl NewApplication for ThemedApplication {
    fn new_application() -> Ref<Self> {
        let this = instantiate(Self { base: Application::construct() });
        this.styles().add(SimpleTheme::new().as_style());
        this
    }
}

impl ApplicationImpl for ThemedApplication {}

fn with_overlay_popups() -> AppBuilder {
    AppBuilder::configure::<ThemedApplication>().use_headless(FerroHeadlessPlatformOptions::default())
}

fn with_popup_windows() -> AppBuilder {
    AppBuilder::configure::<ThemedApplication>()
        .use_headless(FerroHeadlessPlatformOptions { overlay_popups: false, ..Default::default() })
}

/// Runs `test` on the thread of a headless session, with a new application, whose popups are in
/// the overlay layer of the window (`overlay_popups`) or in popup windows of their own.
pub fn run(overlay_popups: bool, test: impl FnOnce() + Send + 'static) {
    static OVERLAY: OnceLock<Arc<HeadlessUnitTestSession>> = OnceLock::new();
    static WINDOWS: OnceLock<Arc<HeadlessUnitTestSession>> = OnceLock::new();
    let session = if overlay_popups {
        OVERLAY.get_or_init(|| HeadlessUnitTestSession::start_new(with_overlay_popups))
    } else {
        WINDOWS.get_or_init(|| HeadlessUnitTestSession::start_new(with_popup_windows))
    };
    // A panic of the test is raised again here, on the thread of the test, with its message.
    let outcome = catch_unwind(AssertUnwindSafe(|| session.dispatch(test, CancellationToken::none()).wait()));
    if let Err(payload) = outcome {
        let message = payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned()))
            .unwrap_or_default();
        panic!("{message}");
    }
}

/// Shows a window of 640 by 240 with `content`.
pub fn show(content: &Ref<Control>) -> Ref<Window> {
    let window = Window::new();
    window.set_width(640.0);
    window.set_height(240.0);
    window.set_content(Some(Control::boxed(content.clone())));
    window.show();
    settle();
    window
}

/// Runs the jobs the dispatcher has queued.
pub fn settle() {
    Dispatcher::ui_thread().run_jobs(None);
}

/// Presses and releases `key` of a gamepad on `window`; returns whether the press was handled.
pub fn press(window: &Window, key: Key) -> bool {
    let send = |type_| {
        let keyboard = FerroLocator::current().get_required_service::<dyn IKeyboardDevice>();
        let device: Rc<dyn IInputDevice> = keyboard;
        let args = Rc::new(RawKeyEventArgs::new(
            device,
            0,
            window.input_root(),
            type_,
            key,
            RawInputModifiers::NONE,
            PhysicalKey::None,
            None,
            KeyDeviceType::Gamepad,
        ));
        let input = window.platform_impl().and_then(|platform| platform.input()).expect("an input callback");
        input(args.clone());
        settle();
        args.handled()
    };
    let handled = send(RawKeyEventType::KeyDown);
    send(RawKeyEventType::KeyUp);
    handled
}

/// The name of the focused element of `window`, or the name of its type when it has none.
pub fn focused_name(window: &Window) -> Option<String> {
    window
        .focus_manager()
        .get_focused_element()
        .map(|element| element.name().unwrap_or_else(|| element.get_type().name().to_owned()))
}
