//! The gamepad bug hunt on the Xbox (docs/porting/uwp-xbox-gamepad-bugs.md, B01 to B27) replayed
//! headlessly, once with the keys the Xbox host makes of the controller's buttons and once with the
//! keys of a keyboard, to tell the bugs of the shared focus code from those of the gamepad routing.
//!
//! The shell is the catalog's main view as the Xbox host shows it: 1920x1080 DIPs, the 48 DIP margin
//! of the TV safe area, the dark theme, popups in the overlay layer (no popup windows), the first
//! pane item focused at start. A gamepad press is what `ferroui_uwp::resolve_key_event` makes of a
//! gamepad virtual key (D-pad as `Up`/`Down`/`Left`/`Right`, A as `Enter`, B as `Escape`, all with
//! `KeyDeviceType::Gamepad` and no physical key), and an unhandled B runs the host's gallery back
//! (`go_back` of `samples/ControlCatalog.Xbox/host.rs`, copied below). A keyboard press is the key
//! with its physical key and `KeyDeviceType::Keyboard`; the Xbox host has no back key for the
//! keyboard.
//!
//! A test that shows a bug asserts the correct behaviour and is ignored with the bug's number, so
//! that it fails when run with `--ignored` today and passes once the bug is fixed.

use super::support::*;
use crate::models::PageItem;
use crate::view_models::MainWindowViewModel;
use crate::{register_types, App, MainView};
use ferroui_base::animation::SignedDuration;
use ferroui_base::input::raw::{RawKeyEventArgs, RawKeyEventType};
use ferroui_base::input::{
    IInputDevice, IInputRoot, IKeyboardDevice, IKeyboardNavigationHandler, InputElement, Key, KeyDeviceType,
    KeyModifiers, KeyboardDevice, KeyboardNavigationHandler, NavigationMethod, PhysicalKey, RawInputModifiers,
};
use ferroui_base::metadata::from_markup_value;
use ferroui_base::rendering::composition::Compositor;
use ferroui_base::rendering::testing::ManualRenderLoop;
use ferroui_base::styling::{IThemeVariantHost, ThemeVariant};
use ferroui_base::threading::Dispatcher;
use ferroui_base::{BoxedValue, FerroLocator, Point, Rect, Ref, Thickness, Visual};
use ferroui_controls::presentation_source::IRendererFactory;
use ferroui_controls::primitives::{OverlayLayer, OverlayPopupHost, Popup, PopupOverlayLayer};
use ferroui_controls::testing::{
    CompositorTestServices, MockWindowImpl, MockWindowingPlatform, UnitTestApplication, UnitTestApplicationScope,
};
use ferroui_controls::{
    Application, ContentControl, ContentDialog, Control, NavigationViewItem, TextBlock, TextBox, Window,
};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

const WIDTH: f64 = 1920.0;
const HEIGHT: f64 = 1080.0;
const FRAME_TIME_MS: f64 = 100.0;
const SETTLE_FRAMES: usize = 8;

/// The input device of a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Input {
    Gamepad,
    Keyboard,
}

/// A logical press: the D-pad / arrows, A / Enter, B / Escape, and the keys only a keyboard has (Tab, Shift+Tab, Ctrl+Tab, Alt+Down).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Press {
    Up,
    Down,
    Left,
    Right,
    /// A on the gamepad, Enter on the keyboard.
    Activate,
    /// B on the gamepad, Escape on the keyboard.
    Back,
    Tab,
    ShiftTab,
    /// Ctrl+Tab (leaves a text editor that takes Tab on the desktop).
    CtrlTab,
    /// Alt+Down (opens a drop-down or a date picker on the desktop).
    AltDown,
}

/// The catalog's main view as the Xbox host shows it.
pub(super) struct Console {
    window: Ref<Window>,
    pub(super) view: Ref<MainView>,
    pub(super) view_model: Rc<MainWindowViewModel>,
    clock: Rc<TestGlobalClock>,
    time: Cell<f64>,
    window_impl: Rc<MockWindowImpl>,
    keyboard: Rc<KeyboardDevice>,
    timestamp: Cell<u64>,
    _compositor: Rc<Compositor>,
    render_loop: Arc<ManualRenderLoop>,
    pub(super) input: Input,
    _app: UnitTestApplicationScope,
}

impl Console {
    pub(super) fn start(input: Input) -> Console {
        register_types();
        let clock = Rc::new(TestGlobalClock::default());
        let keyboard = KeyboardDevice::new();
        let mut services = catalog_services_with_clock(clock.clone())
            .with_input_manager(Rc::new(ferroui_base::input::InputManager::new()))
            .with_keyboard_device({
                let keyboard = keyboard.clone();
                move || Some(keyboard.clone() as Rc<dyn IKeyboardDevice>)
            })
            .with_keyboard_navigation(|| Some(KeyboardNavigationHandler::new() as Rc<dyn IKeyboardNavigationHandler>));
        services.theme = None;
        let app = UnitTestApplication::start_with(services, || App::new().upcast());
        App::select_initial_theme_variant(ThemeVariant::dark());
        FerroLocator::current_mutable()
            .bind::<dyn IThemeVariantHost>()
            .to_constant(Application::current().expect("the application").as_theme_variant_host());
        FerroLocator::current_mutable().bind::<dyn IRendererFactory>().to_func(|| None);
        let render_loop = ManualRenderLoop::new();
        let compositor = CompositorTestServices::create_dummy_compositor(Some(render_loop.clone()));
        // No popup windows: popups open in the overlay layer, as on the Xbox host.
        let window_impl = MockWindowingPlatform::create_window_mock_with_size(WIDTH, HEIGHT);
        window_impl.setup_compositor(Some(compositor.clone()));
        window_impl.setup_create_popup(|_| None);
        let window = Window::with_impl(window_impl.clone());
        window.set_width(WIDTH);
        window.set_height(HEIGHT);
        let view_model = MainWindowViewModel::new();
        let view = MainView::new();
        view.set_data_context(Some(view_model.clone() as BoxedValue));
        window.set_content(Some(Control::boxed(&view)));
        window.show();
        let _ = view.content_frame().set_cache_size(0);
        let console = Console {
            window,
            view,
            view_model,
            clock,
            time: Cell::new(0.0),
            window_impl,
            keyboard,
            timestamp: Cell::new(0),
            _compositor: compositor,
            render_loop,
            input,
            _app: app,
        };
        console.settle();
        // The host sets the margin of the TV safe area once the view is loaded.
        console.view.set_margin(Thickness::uniform(48.0));
        console.settle();
        let home = console.view.entry_of(&console.view_model.home_item()).expect("the Home entry of the pane");
        console.focus(&home);
        console
    }

    fn frame(&self) {
        Dispatcher::ui_thread().run_jobs(None);
        let time = self.time.get() + FRAME_TIME_MS;
        self.time.set(time);
        self.clock.pulse(SignedDuration::from_milliseconds(time));
        Dispatcher::ui_thread().run_jobs(None);
        self.render_loop.tick();
        Dispatcher::ui_thread().run_jobs(None);
    }

    pub(super) fn settle(&self) {
        for _ in 0..SETTLE_FRAMES {
            self.frame();
        }
    }

    pub(super) fn item(&self, header: &str) -> Rc<PageItem> {
        crate::smoke::pages(&self.view_model)
            .into_iter()
            .find(|item| item.header() == header)
            .unwrap_or_else(|| panic!("no page {header}"))
    }

    /// Opens a page as A (Enter) on its pane item does: the page is shown and its pane item keeps
    /// the focus.
    pub(super) fn open(&self, header: &str) {
        let item = self.item(header);
        self.view_model.navigate_to_item(&item);
        self.settle();
        let entry = self.view.entry_of(&item).unwrap_or_else(|| panic!("the pane entry of {header}"));
        self.focus(&entry);
    }

    /// Focuses an element as arriving at it with the input of the run does.
    pub(super) fn focus(&self, element: &InputElement) {
        let method = match self.input {
            Input::Gamepad => NavigationMethod::Directional,
            Input::Keyboard => NavigationMethod::Tab,
        };
        assert!(element.focus_with(method, KeyModifiers::NONE), "{} takes the focus", describe(element));
        self.settle();
    }

    fn input_root(&self) -> Rc<dyn IInputRoot> {
        self.window_impl.input_root().expect("the input root of the window")
    }

    fn send(&self, down: bool, key: Key, physical_key: PhysicalKey, modifiers: RawInputModifiers, device: KeyDeviceType) -> bool {
        self.timestamp.set(self.timestamp.get() + 16);
        let input =
            ferroui_controls::platform::ITopLevelImpl::input(&*self.window_impl).expect("the window handles input");
        let args = Rc::new(RawKeyEventArgs::new(
            self.keyboard.clone() as Rc<dyn IInputDevice>,
            self.timestamp.get(),
            self.input_root(),
            if down { RawKeyEventType::KeyDown } else { RawKeyEventType::KeyUp },
            key,
            modifiers,
            physical_key,
            None,
            device,
        ));
        input(args.clone());
        args.handled()
    }

    /// One press and release with the input of the run, then the frames it started.
    pub(super) fn press(&self, press: Press) {
        let (key, physical_key, modifiers) = match press {
            Press::Up => (Key::Up, PhysicalKey::ArrowUp, RawInputModifiers::NONE),
            Press::Down => (Key::Down, PhysicalKey::ArrowDown, RawInputModifiers::NONE),
            Press::Left => (Key::Left, PhysicalKey::ArrowLeft, RawInputModifiers::NONE),
            Press::Right => (Key::Right, PhysicalKey::ArrowRight, RawInputModifiers::NONE),
            Press::Activate => (Key::Enter, PhysicalKey::Enter, RawInputModifiers::NONE),
            Press::Back => (Key::Escape, PhysicalKey::Escape, RawInputModifiers::NONE),
            Press::Tab => (Key::Tab, PhysicalKey::Tab, RawInputModifiers::NONE),
            Press::ShiftTab => (Key::Tab, PhysicalKey::Tab, RawInputModifiers::SHIFT),
            Press::CtrlTab => (Key::Tab, PhysicalKey::Tab, RawInputModifiers::CONTROL),
            Press::AltDown => (Key::Down, PhysicalKey::ArrowDown, RawInputModifiers::ALT),
        };
        let handled = match self.input {
            Input::Gamepad => {
                assert!(
                    !matches!(press, Press::Tab | Press::ShiftTab | Press::CtrlTab | Press::AltDown),
                    "{press:?} is not a button of the controller"
                );
                let handled = self.send(true, key, PhysicalKey::None, RawInputModifiers::NONE, KeyDeviceType::Gamepad);
                self.send(false, key, PhysicalKey::None, RawInputModifiers::NONE, KeyDeviceType::Gamepad);
                handled
            }
            Input::Keyboard => {
                let handled = self.send(true, key, physical_key, modifiers, KeyDeviceType::Keyboard);
                self.send(false, key, physical_key, modifiers, KeyDeviceType::Keyboard);
                handled
            }
        };
        if self.input == Input::Gamepad && press == Press::Back && !handled {
            self.settle();
            self.go_back();
        }
        self.settle();
    }

    pub(super) fn press_n(&self, press: Press, count: usize) {
        for _ in 0..count {
            self.press(press);
        }
    }

    /// The gallery back of the Xbox host for an unhandled B (`go_back` in
    /// `samples/ControlCatalog.Xbox/host.rs`).
    fn go_back(&self) {
        let view = &self.view;
        if let Some(popup) = PopupOverlayLayer::get_popup_overlay_layer(view).and_then(|layer| {
            layer
                .children()
                .snapshot()
                .iter()
                .rev()
                .find_map(|child| child.cast::<OverlayPopupHost>()?.parent()?.cast::<Popup>())
        }) {
            popup.close();
            return;
        }
        if let Some(page) = view.current_navigation_page() {
            if !page.modal_stack().is_empty() {
                drop(page.pop_modal_async());
                return;
            }
            if page.stack_depth() > 1 {
                drop(page.pop_async());
                return;
            }
        }
        let _ = view.content_frame().go_back();
    }

    pub(super) fn focused(&self) -> Option<Ref<InputElement>> {
        self.window.focus_manager().get_focused_element()
    }

    /// The focused element as the debug server's `/state` describes it.
    pub(super) fn state(&self) -> String {
        let focused = self.focused().map_or_else(|| "null".to_owned(), |element| describe(&element));
        format!(
            "page={} focused={focused} pop={} dlg={}",
            self.page_header(),
            self.popup_open(),
            self.dialog_open()
        )
    }

    pub(super) fn page_header(&self) -> String {
        self.view_model.current_page_item().map_or_else(|| "Home".to_owned(), |item| item.header())
    }

    pub(super) fn popup_open(&self) -> bool {
        PopupOverlayLayer::get_popup_overlay_layer(&self.view)
            .is_some_and(|layer| !layer.children().snapshot().is_empty())
    }

    pub(super) fn dialog_open(&self) -> bool {
        OverlayLayer::get_overlay_layer(&self.view).is_some_and(|layer| {
            layer
                .children()
                .snapshot()
                .iter()
                .any(|child| child.cast::<ContentDialog>().is_some_and(|dialog| dialog.is_open()))
        })
    }

    /// The page shown in the content frame (a pushed sample or modal page included).
    pub(super) fn page(&self) -> Ref<Visual> {
        let navigation = self.view.current_navigation_page().expect("a navigation page");
        navigation
            .modal_stack()
            .last()
            .cloned()
            .or_else(|| navigation.current_page())
            .expect("a page")
            .upcast()
    }

    /// The focusable, visible elements below `root`, in tree order.
    pub(super) fn focusables(&self, root: &Visual) -> Vec<Ref<InputElement>> {
        root.get_visual_descendants()
            .filter_map(|visual| visual.cast::<InputElement>())
            .filter(|element| element.focusable() && element.is_effectively_visible() && element.is_effectively_enabled())
            .collect()
    }

    /// The first focusable element of the page that `matches`.
    pub(super) fn find(&self, matches: impl Fn(&InputElement) -> bool) -> Ref<InputElement> {
        self.focusables(&self.page())
            .into_iter()
            .find(|element| matches(element))
            .unwrap_or_else(|| panic!("no such element on {}", self.page_header()))
    }

    pub(super) fn bounds_of(&self, element: &Visual) -> Rect {
        let origin = element.translate_point(Point::new(0.0, 0.0), &self.window).unwrap_or_default();
        let size = element.bounds().size();
        Rect::new(origin.x, origin.y, size.width, size.height)
    }

    /// Whether the focus is in the navigation pane (a `NavigationViewItem` or inside one).
    pub(super) fn focus_in_pane(&self) -> bool {
        self.focused().is_some_and(|element| {
            element.get_self_and_visual_ancestors().any(|visual| visual.cast::<NavigationViewItem>().is_some())
        })
    }

    /// Whether the focus is inside `root`.
    pub(super) fn focus_within(&self, root: &Visual) -> bool {
        self.focused()
            .is_some_and(|element| element.get_self_and_visual_ancestors().any(|visual| std::ptr::eq(&*visual, root)))
    }
}

impl Drop for Console {
    fn drop(&mut self) {
        self.window.close();
    }
}

pub(super) fn type_name(element: &InputElement) -> &'static str {
    element.get_type().name()
}

pub(super) fn is_focus_visible(element: &InputElement) -> bool {
    element.classes().contains(":focus-visible")
}

/// `type|name|text|vis|x,y wxh`, as the debug server's `/state` reads.
pub(super) fn describe(element: &InputElement) -> String {
    let text = text_of(element).unwrap_or_default();
    let bounds = TopLevelBounds::of(element);
    format!(
        "{}|{}|{}|vis={}|{bounds}",
        type_name(element),
        element.name().unwrap_or_default(),
        text,
        is_focus_visible(element)
    )
}

pub(super) fn text_of(element: &InputElement) -> Option<String> {
    let element = element.to_ref();
    if let Some(text_box) = element.cast::<TextBox>() {
        return text_box.text();
    }
    element.cast::<TextBlock>().and_then(|block| block.text()).or_else(|| {
        let content = element.cast::<ContentControl>()?.content();
        from_markup_value::<String>(&content).or_else(|| from_markup_value::<Ref<TextBlock>>(&content)?.text())
    })
}

/// The bounds of an element in its top-level, for the descriptions.
struct TopLevelBounds(Option<Rect>);

impl TopLevelBounds {
    fn of(element: &InputElement) -> TopLevelBounds {
        let root = ferroui_controls::TopLevel::get_top_level(Some(element));
        TopLevelBounds(root.and_then(|root| {
            let origin = element.translate_point(Point::new(0.0, 0.0), &root)?;
            let size = element.bounds().size();
            Some(Rect::new(origin.x, origin.y, size.width, size.height))
        }))
    }
}

impl std::fmt::Display for TopLevelBounds {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            Some(r) => write!(f, "{:.0},{:.0} {:.0}x{:.0}", r.x, r.y, r.width, r.height),
            None => write!(f, "-"),
        }
    }
}

/// Lists the focusable elements of the pages the bugs name (run with `--run-ignored only --no-capture`).
#[test]
#[ignore = "probe: prints the focusable elements of the pages of the bug hunt"]
fn probe_pages() {
    let console = Console::start(Input::Gamepad);
    println!("start: {}", console.state());
    println!("window {:?} client {:?} view {:?} margin {:?}", console.window.bounds(), console.window.client_size(),
        console.bounds_of(&console.view), console.view.margin());
    println!("pane {:?} home {:?}", console.bounds_of(&console.view.navigation_view()),
        console.bounds_of(&console.view.entry_of(&console.view_model.home_item()).unwrap()));
    for header in [
        "ContentDialog", "FerroEdit", "Calendar", "InkToolbar", "RichEditBox", "Home", "ColorPicker", "Menu",
        "CommandBar", "CheckBox", "ListBox", "NumberBox", "RatingControl", "ComboBox", "Slider", "NumericUpDown",
        "DatePicker", "CalendarDatePicker", "FerroBoard", "Settings", "TabView", "ScrollViewer", "Composition",
        "Flex Panel", "RepeatButton", "Buttons",
    ] {
        if !crate::smoke::pages(&console.view_model).iter().any(|item| item.header() == header) {
            println!("== {header}: no such page");
            continue;
        }
        console.open(header);
        let page = console.page();
        println!("== {header} ({}) title={:?}", type_name(&page.clone().cast::<InputElement>().unwrap()),
            page.cast::<ferroui_controls::Page>().and_then(|p| from_markup_value::<String>(&p.header())));
        for element in console.focusables(&page).iter().take(40) {
            println!("  {}", describe(element));
        }
    }
}
