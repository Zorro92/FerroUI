//! The Xbox sample as a UWP application on the host `ferroui-uwp` (docs/porting/uwp-xbox.md): the
//! application with the WinUI theme in its dark variant, rendered by Skia on ANGLE, whose main view
//! is the view of `lib.rs`. Packaged by .github/workflows/xbox-uwp.yml; on another target than
//! Windows the program only says so.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {
    eprintln!("xbox-controller is a UWP application: build it for x86_64-pc-windows-msvc and package it (docs/porting/uwp-xbox.md)");
}

#[cfg(windows)]
fn main() {
    ferroui_uwp::run_app(app::create_app_builder)
}

#[cfg(windows)]
mod app {
    use ferroui_base::media::FontManagerOptions;
    use ferroui_base::reactive::{IDisposable, Subscription};
    use ferroui_base::styling::ThemeVariant;
    use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
    use ferroui_base::{ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Ref};
    use ferroui_controls::application_lifetimes::IApplicationLifetime;
    use ferroui_controls::{
        AppBuilder, Application, ApplicationImpl, ApplicationImplExt, NewApplication,
    };
    use ferroui_fonts_inter::AppBuilderExtension;
    use ferroui_harfbuzz::HarfBuzzApplicationExtensions;
    use ferroui_skia::{SkiaApplicationExtensions, SkiaOptions};
    use ferroui_uwp::{GamepadButtons, GamepadMotors, KeyInput, UwpLifetime};
    use ferroui_view::Owner;
    use std::cell::{Cell, RefCell};
    use std::rc::{Rc, Weak};
    use std::time::Duration;
    use xbox_controller::{xbox_controller_view, ControllerState};

    use markup::THEME_PARTS;

    /// `compiled_markup`: the table of the compiled markup the build wrote (`build.rs`). The
    /// application reads the units of its theme alone; the rest of the generated table is unused.
    #[allow(dead_code)]
    mod markup {
        ferroui_markup_xaml::include_compiled_xaml!();
        pub(super) use compiled_markup::THEME_PARTS_FERROUI_THEMES_WINUI_WINUITHEME as THEME_PARTS;
    }

    /// Use the same one-second status timer for memory usage and sampling rate.
    const STATUS_INTERVAL: Duration = Duration::from_secs(1);

    /// The builder of the application, which the host completes on the thread of the view.
    pub(crate) fn create_app_builder() -> AppBuilder {
        let mut skia = SkiaOptions::default();
        if let Some(bytes) =
            ferroui_uwp::suggested_gpu_cache_bytes(ferroui_uwp::app_memory_usage_limit())
        {
            skia.max_gpu_resource_size_bytes = Some(bytes);
        }
        AppBuilder::configure::<App>()
            .use_skia()
            .use_harfbuzz()
            .with(Rc::new(skia))
            // Inter is built in: the theme asks for Segoe UI and falls back to the default family
            // where the system has no such font.
            .with_inter_font()
            .with(Rc::new(FontManagerOptions {
                default_family_name: Some("fonts:Inter#Inter".to_owned()),
                ..Default::default()
            }))
    }

    #[repr(C)]
    pub struct App {
        base: Application,
    }

    ferro_class!(App: Application);
    ferro_impl_classes!(App: FerroObjectImpl);

    impl NewApplication for App {
        fn new_application() -> Ref<Self> {
            instantiate(Self {
                base: Application::construct(),
            })
        }
    }

    impl ApplicationImpl for App {
        fn initialize(this: &Self) {
            Self::parent_initialize(this);
            this.styles()
                .add(ferroui_themes_winui::WinUITheme::with_parts(None, THEME_PARTS).as_style());
            this.set_requested_theme_variant(Some(ThemeVariant::dark()));
        }

        fn on_framework_initialization_completed(this: &Self) {
            let lifetime = this.application_lifetime();
            if let Some(single_view) = lifetime
                .as_ref()
                .and_then(|lifetime| lifetime.as_single_view_application_lifetime())
            {
                let owner = Owner::new_root();
                let (root, state) = owner.with(|| {
                    let state = ControllerState::new();
                    (xbox_controller_view(state).mount(), state)
                });
                single_view.set_main_view(Some(root));

                let session = lifetime
                    .as_ref()
                    .and_then(|lifetime| ControllerSession::start(state, lifetime));
                if let Some(controlled) = lifetime
                    .as_ref()
                    .and_then(|l| l.as_controlled_application_lifetime())
                {
                    let _ = controlled.exit(Rc::new(move |_| {
                        // The session lets go of the lifetime's events first: none of them
                        // reaches the signals once the owner has disposed them.
                        if let Some(session) = &session {
                            session.stop();
                        }
                        owner.dispose();
                    }));
                }
            }
            Self::parent_on_framework_initialization_completed(this);
        }
    }

    /// Connects the diagram to analog input and vibration, keeps the key-driven history and
    /// initial focus, and refreshes diagnostics once a second while the window is visible.
    struct ControllerSession {
        state: ControllerState,
        lifetime: Weak<dyn IApplicationLifetime>,
        /// Set by [`stop`](Self::stop): nothing touches the state afterwards.
        stopped: Cell<bool>,
        /// Whether the grid has had its first focus.
        focused: Cell<bool>,
        status_timer: RefCell<Option<Subscription>>,
        subscriptions: RefCell<Vec<Rc<dyn IDisposable>>>,
    }

    impl ControllerSession {
        fn start(
            state: ControllerState,
            lifetime: &Rc<dyn IApplicationLifetime>,
        ) -> Option<Rc<Self>> {
            let uwp = lifetime.as_any().downcast_ref::<UwpLifetime>()?;
            let session = Rc::new(Self {
                state,
                lifetime: Rc::downgrade(lifetime),
                stopped: Cell::new(false),
                focused: Cell::new(false),
                status_timer: RefCell::new(None),
                subscriptions: RefCell::new(Vec::new()),
            });
            let weak = Rc::downgrade(&session);
            let active = uwp.active_changed(Rc::new(move |active| {
                if let Some(session) = weak.upgrade() {
                    session.set_visible(active);
                }
            }));
            let weak = Rc::downgrade(&session);
            let input_active = uwp.input_active_changed(Rc::new(move |input_active| {
                if let Some(session) = weak.upgrade() {
                    session.set_input_active(input_active);
                }
            }));
            let weak = Rc::downgrade(&session);
            let keys = uwp.key_input(Rc::new(move |input: &KeyInput| {
                if let Some(session) = weak.upgrade() {
                    if !session.stopped.get() {
                        session
                            .state
                            .on_key(input.virtual_key, input.down, input.repeat);
                    }
                }
            }));
            let weak = Rc::downgrade(&session);
            let gamepads = uwp.gamepad_reading(Rc::new(move |lifetime, readings| {
                let Some(session) = weak.upgrade() else {
                    return;
                };
                if session.stopped.get() {
                    return;
                }
                let followed = session.state.on_gamepad(readings);
                // The rumble test drives the pad the diagram follows: LB maps
                // the triggers to the main motors, RB to the impulse
                // triggers. Releasing a shoulder stops its motors. The host
                // logs a failure; the sample has nothing to add.
                if let Some(pad) = followed.filter(|_| lifetime.is_input_active()) {
                    let mut motors = GamepadMotors::default();
                    if pad.buttons.contains(GamepadButtons::LEFT_SHOULDER) {
                        motors.left_motor = pad.left_trigger;
                        motors.right_motor = pad.right_trigger;
                    }
                    if pad.buttons.contains(GamepadButtons::RIGHT_SHOULDER) {
                        motors.left_trigger = pad.left_trigger;
                        motors.right_trigger = pad.right_trigger;
                    }
                    let _ = lifetime.set_vibration(pad.index, motors);
                }
            }));
            session
                .subscriptions
                .borrow_mut()
                .extend([active, input_active, keys, gamepads]);
            if let Err(error) = uwp.enable_gamepad_input() {
                ferroui_uwp::log_info(&format!("Analog gamepad input unavailable: {error}"));
            }
            session.set_visible(uwp.is_active());
            session.set_input_active(uwp.is_input_active());
            Some(session)
        }

        /// The window is visible (and the application not suspended) or not: the memory is read
        /// only while it is.
        fn set_visible(self: &Rc<Self>, visible: bool) {
            if self.stopped.get() {
                return;
            }
            if visible {
                self.start_status_timer();
            } else {
                self.status_timer.borrow_mut().take();
                self.state.clear_pressed();
                self.state.on_gamepad(&[]);
            }
        }

        /// The window has the input or lost it (deactivated, hidden or suspended).
        fn set_input_active(self: &Rc<Self>, input_active: bool) {
            if self.stopped.get() {
                return;
            }
            if !input_active {
                self.state.clear_pressed();
                return;
            }
            if self.focused.replace(true) {
                return;
            }
            // After the layout and the `Loaded` of the view that are already queued.
            let weak = Rc::downgrade(self);
            Dispatcher::ui_thread().post_local(
                move || {
                    if let Some(session) = weak.upgrade() {
                        if !session.stopped.get() {
                            session.state.focus_initial_button();
                        }
                    }
                },
                DispatcherPriority::LOADED,
            );
        }

        /// The end of the session, before the owner of the view disposes its signals.
        fn stop(&self) {
            self.stopped.set(true);
            for subscription in self.subscriptions.borrow_mut().drain(..) {
                subscription.dispose();
            }
            self.status_timer.borrow_mut().take();
        }

        fn refresh_status(&self) {
            let mib = ferroui_uwp::app_memory_usage().map(ferroui_uwp::mebibytes);
            let rate = self
                .lifetime
                .upgrade()
                .and_then(|lifetime| {
                    lifetime
                        .as_any()
                        .downcast_ref::<UwpLifetime>()
                        .map(UwpLifetime::gamepad_reading_rate)
                })
                .unwrap_or_default();
            self.state.memory_mib.set_if_changed(mib);
            // An idle 12.5 Hz cadence lands near a rounding boundary.
            // Show whole samples per second without flipping between 12 and 13.
            self.state.reading_hz.set_if_changed(rate as u32);
        }

        fn start_status_timer(self: &Rc<Self>) {
            self.refresh_status();
            if self.status_timer.borrow().is_some() {
                return;
            }
            let weak = Rc::downgrade(self);
            let sub = DispatcherTimer::run(
                move || {
                    let Some(session) = weak.upgrade() else {
                        return false;
                    };
                    if session.stopped.get() {
                        return false;
                    }
                    session.refresh_status();
                    true
                },
                STATUS_INTERVAL,
                DispatcherPriority::BACKGROUND,
            );
            *self.status_timer.borrow_mut() = Some(sub);
        }
    }
}
