use ferroui_base::input::{
    IKeyboardDevice, InputElement, KeyModifiers, NavigationMethod, RawInputModifiers,
};
use ferroui_base::threading::Dispatcher;
use ferroui_base::{
    FerroLocator, FerroObjectImpl, LocatorExtensions, Ref, Size, ferro_class, ferro_impl_classes,
    instantiate,
};
use ferroui_controls::embedding::EmbeddableControlRoot;
use ferroui_controls::platform::{ITopLevelImpl, PlatformManager};
use ferroui_controls::{
    AppBuilder, Application, ApplicationImpl, Control, NewApplication, WindowResizeReason,
};
use ferroui_headless::{FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions};
use std::rc::Rc;

#[repr(C)]
struct App {
    base: Application,
}

ferro_class!(App: Application);
ferro_impl_classes!(App: FerroObjectImpl);

impl NewApplication for App {
    fn new_application() -> Ref<Self> {
        let app = instantiate(Self {
            base: Application::construct(),
        });
        app.styles()
            .add(ferroui_themes_winui::WinUITheme::new().as_style());
        app
    }
}

impl ApplicationImpl for App {}

pub fn mount(content: &Ref<Control>) -> Ref<EmbeddableControlRoot> {
    AppBuilder::configure::<App>()
        .use_headless(FerroHeadlessPlatformOptions {
            overlay_popups: true,
            ..Default::default()
        })
        .setup_without_starting();

    let window = PlatformManager::create_window();
    window.resize(Size::new(640.0, 240.0), WindowResizeReason::Application);
    let platform: Rc<dyn ITopLevelImpl> = window;
    let root = EmbeddableControlRoot::with_impl(platform);
    root.prepare();
    root.start_rendering();
    root.focus_manager().set_focus_scope(&root.clone().upcast());
    root.set_content(Some(Control::boxed(content)));
    root.update_layout();
    settle();
    root
}

pub fn settle() {
    Dispatcher::ui_thread().run_jobs(None);
}

pub fn press(root: &EmbeddableControlRoot, virtual_key: i32) -> bool {
    let input = root.platform_impl().unwrap().input().unwrap();
    let keyboard = FerroLocator::current()
        .get_service::<dyn IKeyboardDevice>()
        .unwrap();
    let action = ferroui_uwp::resolve_key_event(virtual_key, 0, false, false);
    let handled = ferroui_uwp::send_framework_key(
        &*input,
        root.input_root(),
        keyboard.clone(),
        true,
        action,
        RawInputModifiers::NONE,
    );
    ferroui_uwp::send_framework_key(
        &*input,
        root.input_root(),
        keyboard,
        false,
        action,
        RawInputModifiers::NONE,
    );
    settle();
    handled
}

pub fn focus(element: &InputElement) {
    assert!(element.focus_with(NavigationMethod::Directional, KeyModifiers::NONE));
    settle();
}

pub fn focused_name(root: &EmbeddableControlRoot) -> Option<String> {
    root.focus_manager().get_focused_element().map(|element| {
        element
            .name()
            .unwrap_or_else(|| element.get_type().name().to_owned())
    })
}
