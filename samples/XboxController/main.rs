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
    use ferroui_base::reactive::Subscription;
    use ferroui_base::styling::ThemeVariant;
    use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
    use ferroui_base::{ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Ref};
    use ferroui_controls::application_lifetimes::IControlledApplicationLifetime;
    use ferroui_controls::{
        AppBuilder, Application, ApplicationImpl, ApplicationImplExt, NewApplication,
    };
    use ferroui_fonts_inter::AppBuilderExtension;
    use ferroui_harfbuzz::HarfBuzzApplicationExtensions;
    use ferroui_skia::{SkiaApplicationExtensions, SkiaOptions};
    use ferroui_uwp::{GamepadPoller, UwpLifetime};
    use ferroui_view::Owner;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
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

    /// The GPU resource cache of Skia: 96 MiB of the 1024 MiB an application has on the console,
    /// CPU and GPU together (docs/porting/uwp-xbox.md, section 6).
    const SKIA_GPU_CACHE_BYTES: i64 = 96 * 1024 * 1024;

    /// How often the memory of the application is read for the status line.
    const MEMORY_INTERVAL: Duration = Duration::from_secs(1);

    /// How often connected gamepads are polled while the app is visible and active (~60 Hz).
    /// Redraws only happen when a button's pressed state actually changes.
    const GAMEPAD_POLL_INTERVAL: Duration = Duration::from_millis(16);

    /// The builder of the application, which the host completes on the thread of the view.
    pub(crate) fn create_app_builder() -> AppBuilder {
        AppBuilder::configure::<App>()
            .use_skia()
            .use_harfbuzz()
            .with(Rc::new(SkiaOptions {
                max_gpu_resource_size_bytes: Some(SKIA_GPU_CACHE_BYTES),
                ..Default::default()
            }))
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

                let uwp_lifetime = lifetime
                    .as_ref()
                    .and_then(|l| l.as_any().downcast_ref::<UwpLifetime>());
                let initial_active = uwp_lifetime.is_none_or(UwpLifetime::is_active);
                let controller = ControllerSession::start(state, initial_active);

                if let Some(uwp) = uwp_lifetime {
                    let active_controller = controller.clone();
                    let _ = uwp.active_changed(Rc::new(move |active| {
                        active_controller.set_active(active);
                    }));
                }
                if let Some(controlled) = lifetime
                    .as_ref()
                    .and_then(|l| l.as_controlled_application_lifetime())
                {
                    let exit_controller = controller.clone();
                    let _ = controlled.exit(Rc::new(move |_| {
                        exit_controller.stop();
                        owner.dispose();
                    }));
                }
            }
            Self::parent_on_framework_initialization_completed(this);
        }
    }

    ferroui_base::ferro_thread_local! {
        static SESSION: RefCell<Option<Rc<ControllerSession>>> = const { RefCell::new(None) };
    }

    fn with_session(action: impl FnOnce(&Rc<ControllerSession>)) {
        if let Ok(Some(session)) = SESSION.try_with(|slot| slot.borrow().clone()) {
            action(&session);
        }
    }

    /// Drives the controller diagram from `Windows.Gaming.Input.Gamepad` and updates the memory
    /// readout, pausing both timers on suspend or when the window is hidden.
    struct ControllerSession {
        state: ControllerState,
        poller: RefCell<Option<GamepadPoller>>,
        active: Cell<bool>,
        poll_timer: RefCell<Option<Subscription>>,
        memory_timer: RefCell<Option<Subscription>>,
    }

    impl ControllerSession {
        fn start(state: ControllerState, initial_active: bool) -> Rc<Self> {
            let ui_dispatcher = Dispatcher::ui_thread();
            let poller = GamepadPoller::with_change_callback(move || {
                ui_dispatcher.post(
                    || with_session(|session| session.sync_polling()),
                    DispatcherPriority::INPUT,
                );
            });
            let session = Rc::new(Self {
                state,
                poller: RefCell::new(Some(poller)),
                active: Cell::new(initial_active),
                poll_timer: RefCell::new(None),
                memory_timer: RefCell::new(None),
            });
            SESSION.with(|slot| *slot.borrow_mut() = Some(session.clone()));
            if initial_active {
                session.start_memory_timer();
                session.sync_polling();
            }
            session
        }

        fn set_active(self: &Rc<Self>, active: bool) {
            if self.active.replace(active) == active {
                return;
            }
            if active {
                self.start_memory_timer();
                self.sync_polling();
            } else {
                self.poll_timer.borrow_mut().take();
                self.memory_timer.borrow_mut().take();
                self.state.clear_pressed();
            }
        }

        fn stop(&self) {
            self.active.set(false);
            self.poll_timer.borrow_mut().take();
            self.memory_timer.borrow_mut().take();
            self.poller.borrow_mut().take();
            SESSION.with(|slot| {
                slot.borrow_mut().take();
            });
        }

        fn read_memory(&self) {
            let mib = ferroui_uwp::app_memory_usage().map(ferroui_uwp::mebibytes);
            self.state.memory_mib.set_if_changed(mib);
        }

        fn start_memory_timer(self: &Rc<Self>) {
            self.read_memory();
            if self.memory_timer.borrow().is_some() {
                return;
            }
            let weak = Rc::downgrade(self);
            let sub = DispatcherTimer::run(
                move || {
                    let Some(session) = weak.upgrade() else {
                        return false;
                    };
                    if !session.active.get() {
                        return false;
                    }
                    session.read_memory();
                    // Gentle 1 Hz fallback in case a gamepad appeared before GamepadAdded fired.
                    if session.poll_timer.borrow().is_none() {
                        session.sync_polling();
                    }
                    true
                },
                MEMORY_INTERVAL,
                DispatcherPriority::BACKGROUND,
            );
            *self.memory_timer.borrow_mut() = Some(sub);
        }

        fn poll_once(&self) -> bool {
            let reading = self
                .poller
                .borrow()
                .as_ref()
                .and_then(GamepadPoller::poll);
            match reading {
                Some(reading) => {
                    self.state.apply_gamepad_buttons(reading.buttons);
                    true
                }
                None => {
                    self.state.clear_pressed();
                    false
                }
            }
        }

        fn sync_polling(self: &Rc<Self>) {
            if !self.active.get() {
                self.poll_timer.borrow_mut().take();
                return;
            }
            let has_gamepad = self
                .poller
                .borrow()
                .as_ref()
                .is_some_and(|poller| poller.count() > 0);
            if !has_gamepad {
                self.poll_timer.borrow_mut().take();
                self.state.clear_pressed();
                return;
            }
            self.poll_once();
            if self.poll_timer.borrow().is_some() {
                return;
            }
            let weak = Rc::downgrade(self);
            let sub = DispatcherTimer::run(
                move || {
                    let Some(session) = weak.upgrade() else {
                        return false;
                    };
                    if !session.active.get() {
                        return false;
                    }
                    if session.poll_once() {
                        true
                    } else {
                        session.poll_timer.borrow_mut().take();
                        false
                    }
                },
                GAMEPAD_POLL_INTERVAL,
                DispatcherPriority::INPUT,
            );
            *self.poll_timer.borrow_mut() = Some(sub);
        }
    }
}
