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
    use ferroui_base::styling::ThemeVariant;
    use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
    use ferroui_base::{ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Ref};
    use ferroui_controls::{
        AppBuilder, Application, ApplicationImpl, ApplicationImplExt, NewApplication,
    };
    use ferroui_fonts_inter::AppBuilderExtension;
    use ferroui_harfbuzz::HarfBuzzApplicationExtensions;
    use ferroui_skia::{SkiaApplicationExtensions, SkiaOptions};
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
                let state = ControllerState::new();
                single_view.set_main_view(Some(xbox_controller_view(state).mount()));
                start_memory_readout(state);
            }
            Self::parent_on_framework_initialization_completed(this);
        }
    }

    /// Reads `MemoryManager.AppMemoryUsage` about once a second into the status line.
    fn start_memory_readout(state: ControllerState) {
        let read = move || {
            let mib = ferroui_uwp::app_memory_usage().map(ferroui_uwp::mebibytes);
            state.memory_mib.set_if_changed(mib);
        };
        read();
        DispatcherTimer::run(
            move || {
                read();
                true
            },
            MEMORY_INTERVAL,
            DispatcherPriority::BACKGROUND,
        )
        .detach();
    }
}
