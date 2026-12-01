//! The view of the Xbox sample, written with the builders of `ferroui-view`: a diagram of the
//! controller drawn with shapes, a 3 by 3 grid of nine buttons, and a line with the last input and
//! the memory of the application (docs/porting/uwp-xbox.md, section 4).
//!
//! Every part of the controller has a pressed state, a signal of [`ControllerState`]: milestone 2
//! sets them from the input of the gamepad. The layout is for a window of 1920 by 1080 effective
//! pixels with a TV-safe margin of 5 % on each side.

use ferroui_base::input::{KeyModifiers, NavigationMethod};
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::{FontWeight, TextAlignment};
use ferroui_controls::Button;
use ferroui_view::prelude::*;

/// The width and height of the window the layout is made for, in effective pixels.
pub const DESIGN_WIDTH: f64 = 1920.0;
pub const DESIGN_HEIGHT: f64 = 1080.0;

/// The TV-safe margin on each side: 5 % of the width and of the height.
pub const SAFE_MARGIN_X: f64 = DESIGN_WIDTH * 0.05;
pub const SAFE_MARGIN_Y: f64 = DESIGN_HEIGHT * 0.05;

/// `Windows.Gaming.Input.GamepadButtons` bit flags for the parts shown on the diagram.
pub mod gamepad_buttons {
    pub const MENU: u32 = 1;
    pub const VIEW: u32 = 2;
    pub const A: u32 = 4;
    pub const B: u32 = 8;
    pub const X: u32 = 16;
    pub const Y: u32 = 32;
    pub const DPAD_UP: u32 = 64;
    pub const DPAD_DOWN: u32 = 128;
    pub const DPAD_LEFT: u32 = 256;
    pub const DPAD_RIGHT: u32 = 512;
}

/// A part of the controller that the diagram shows pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ControllerButton {
    DPadUp,
    DPadDown,
    DPadLeft,
    DPadRight,
    A,
    B,
    X,
    Y,
    View,
    Menu,
}

impl ControllerButton {
    pub const ALL: [ControllerButton; 10] = [
        ControllerButton::DPadUp,
        ControllerButton::DPadDown,
        ControllerButton::DPadLeft,
        ControllerButton::DPadRight,
        ControllerButton::A,
        ControllerButton::B,
        ControllerButton::X,
        ControllerButton::Y,
        ControllerButton::View,
        ControllerButton::Menu,
    ];

    /// The `Windows.Gaming.Input.GamepadButtons` bit for this part.
    pub const fn gamepad_bit(self) -> u32 {
        match self {
            ControllerButton::DPadUp => gamepad_buttons::DPAD_UP,
            ControllerButton::DPadDown => gamepad_buttons::DPAD_DOWN,
            ControllerButton::DPadLeft => gamepad_buttons::DPAD_LEFT,
            ControllerButton::DPadRight => gamepad_buttons::DPAD_RIGHT,
            ControllerButton::A => gamepad_buttons::A,
            ControllerButton::B => gamepad_buttons::B,
            ControllerButton::X => gamepad_buttons::X,
            ControllerButton::Y => gamepad_buttons::Y,
            ControllerButton::View => gamepad_buttons::VIEW,
            ControllerButton::Menu => gamepad_buttons::MENU,
        }
    }

    /// The name of the part: what the line of the last input shows.
    pub fn label(self) -> &'static str {
        match self {
            ControllerButton::DPadUp => "D-pad up",
            ControllerButton::DPadDown => "D-pad down",
            ControllerButton::DPadLeft => "D-pad left",
            ControllerButton::DPadRight => "D-pad right",
            ControllerButton::A => "A",
            ControllerButton::B => "B",
            ControllerButton::X => "X",
            ControllerButton::Y => "Y",
            ControllerButton::View => "View",
            ControllerButton::Menu => "Menu",
        }
    }
}

/// The state the view shows: whether each part of the controller is pressed, the last input and
/// the memory of the application. The signals are handles: the state is `Copy`.
#[derive(Clone, Copy)]
pub struct ControllerState {
    pub dpad_up: Signal<bool>,
    pub dpad_down: Signal<bool>,
    pub dpad_left: Signal<bool>,
    pub dpad_right: Signal<bool>,
    pub a: Signal<bool>,
    pub b: Signal<bool>,
    pub x: Signal<bool>,
    pub y: Signal<bool>,
    pub view: Signal<bool>,
    pub menu: Signal<bool>,
    /// The last input, `None` before the first.
    pub last_input: Signal<Option<String>>,
    /// The memory the application uses, in mebibytes, once it has been read.
    pub memory_mib: Signal<Option<u64>>,
    /// Set when `on_click` (from `CoreWindow.KeyDown(GamepadA)`) runs before the
    /// next gamepad poll observes the A button transition, so the poll does not
    /// overwrite `"A → button N"` with `"A"`.
    a_click_pending: Signal<bool>,
}

impl ControllerState {
    pub fn new() -> ControllerState {
        ControllerState {
            dpad_up: signal(false),
            dpad_down: signal(false),
            dpad_left: signal(false),
            dpad_right: signal(false),
            a: signal(false),
            b: signal(false),
            x: signal(false),
            y: signal(false),
            view: signal(false),
            menu: signal(false),
            last_input: signal(None),
            memory_mib: signal(None),
            a_click_pending: signal(false),
        }
    }

    /// The signal of the pressed state of a part.
    pub fn pressed(&self, button: ControllerButton) -> Signal<bool> {
        match button {
            ControllerButton::DPadUp => self.dpad_up,
            ControllerButton::DPadDown => self.dpad_down,
            ControllerButton::DPadLeft => self.dpad_left,
            ControllerButton::DPadRight => self.dpad_right,
            ControllerButton::A => self.a,
            ControllerButton::B => self.b,
            ControllerButton::X => self.x,
            ControllerButton::Y => self.y,
            ControllerButton::View => self.view,
            ControllerButton::Menu => self.menu,
        }
    }

    /// Sets the pressed state of a part; a rising edge (release -> press) updates
    /// `last_input` without triggering extra updates while held.
    pub fn set_pressed(&self, button: ControllerButton, pressed: bool) {
        let was_pressed = self.pressed(button).get_untracked();
        self.pressed(button).set_if_changed(pressed);
        if pressed && !was_pressed {
            if button == ControllerButton::A && self.a_click_pending.get_untracked() {
                self.a_click_pending.set(false);
            } else {
                self.a_click_pending.set(false);
                self.last_input.set(Some(button.label().to_owned()));
            }
        } else if !pressed && button == ControllerButton::A {
            self.a_click_pending.set(false);
        }
    }

    /// Records a click on grid button `number` (triggered by A / Enter).
    pub fn record_button_click(&self, number: usize) {
        if !self.a.get_untracked() {
            self.a_click_pending.set(true);
        }
        self.last_input.set(Some(format!("A → button {number}")));
    }

    /// Updates every part's pressed state from a `Windows.Gaming.Input.GamepadButtons`
    /// bitmask. Only changed signals fire, avoiding unnecessary redraws.
    pub fn apply_gamepad_buttons(&self, buttons: u32) {
        for button in ControllerButton::ALL {
            let bit = button.gamepad_bit();
            self.set_pressed(button, (buttons & bit) == bit);
        }
    }

    /// Clears every part's pressed state (e.g. on controller disconnect or suspend).
    pub fn clear_pressed(&self) {
        self.a_click_pending.set(false);
        for button in ControllerButton::ALL {
            self.pressed(button).set_if_changed(false);
        }
    }
}

impl Default for ControllerState {
    fn default() -> Self {
        Self::new()
    }
}

/// The text of the status line.
pub fn status_text(last_input: Option<&str>, memory_mib: Option<u64>) -> String {
    let memory = memory_mib.map_or_else(|| "…".to_owned(), |mib| mib.to_string());
    format!(
        "Last input: {} · Memory: {memory} MiB",
        last_input.unwrap_or("<none>")
    )
}

// The colours of the face buttons of an Xbox controller, and of the diagram.
const GREEN: &str = "#107C10";
const RED: &str = "#D13438";
const BLUE: &str = "#0078D4";
const YELLOW: &str = "#FFB900";
const BODY: &str = "#2B2B2B";
const OUTLINE: &str = "#8A8A8A";
const PART: &str = "#5A5A5A";
const PRESSED: &str = "#FFFFFF";

/// The size of the canvas of the diagram.
const DIAGRAM_WIDTH: f64 = 760.0;
const DIAGRAM_HEIGHT: f64 = 520.0;

/// A part of the D-pad: a rectangle that turns white while pressed.
fn dpad_part(
    pressed: Signal<bool>,
    name: &'static str,
    left: f64,
    top: f64,
    width: f64,
    height: f64,
) -> Element {
    rectangle()
        .name(name)
        .width(width)
        .height(height)
        .canvas_left(left)
        .canvas_top(top)
        .radius_x(4.0)
        .radius_y(4.0)
        .stroke(OUTLINE)
        .stroke_thickness(2.0)
        .fill(move || if pressed.get() { PRESSED } else { PART })
        .into()
}

/// A face button: a circle of its colour with its letter, white while pressed.
fn face_button(
    pressed: Signal<bool>,
    name: &'static str,
    letter: &'static str,
    colour: &'static str,
    cx: f64,
    cy: f64,
) -> Element {
    const RADIUS: f64 = 28.0;
    canvas()
        .canvas_left(cx - RADIUS)
        .canvas_top(cy - RADIUS)
        .width(2.0 * RADIUS)
        .height(2.0 * RADIUS)
        .child(
            ellipse()
                .name(name)
                .width(2.0 * RADIUS)
                .height(2.0 * RADIUS)
                .stroke(move || if pressed.get() { colour } else { OUTLINE })
                .stroke_thickness(3.0)
                .fill(move || if pressed.get() { PRESSED } else { colour }),
        )
        .child(
            text_block()
                .width(2.0 * RADIUS)
                .canvas_top(RADIUS - 16.0)
                .text(letter)
                .font_size(24.0)
                .font_weight(FontWeight::Bold)
                .text_alignment(TextAlignment::Center)
                .foreground(move || if pressed.get() { colour } else { "#FFFFFF" }),
        )
        .into()
}

/// A small button of the middle of the controller (View, Menu).
fn small_button(pressed: Signal<bool>, name: &'static str, left: f64, top: f64) -> Element {
    rectangle()
        .name(name)
        .width(40.0)
        .height(24.0)
        .canvas_left(left)
        .canvas_top(top)
        .radius_x(12.0)
        .radius_y(12.0)
        .stroke(OUTLINE)
        .stroke_thickness(2.0)
        .fill(move || if pressed.get() { PRESSED } else { PART })
        .into()
}

/// A thumbstick: decoration, it has no pressed state.
fn stick(cx: f64, cy: f64) -> Element {
    ellipse()
        .width(84.0)
        .height(84.0)
        .canvas_left(cx - 42.0)
        .canvas_top(cy - 42.0)
        .stroke(OUTLINE)
        .stroke_thickness(3.0)
        .fill("#1E1E1E")
        .into()
}

/// The diagram of the controller, at its design size: its column of the layout for 1920 by 1080
/// is wider and taller than the canvas.
pub fn controller_diagram(state: ControllerState) -> Element {
    canvas()
        .name("Controller")
        .width(DIAGRAM_WIDTH)
        .height(DIAGRAM_HEIGHT)
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Center)
        .child(
            path()
                .name("Body")
                .data(path!(
                    "M150,110 C230,70 530,70 610,110 C700,150 760,380 720,450 C690,500 620,480 580,420 \
                         C550,380 520,360 480,360 L280,360 C240,360 210,380 180,420 C140,480 70,500 40,450 \
                         C0,380 60,150 150,110 Z"
                ))
                .fill(BODY)
                .stroke(OUTLINE)
                .stroke_thickness(4.0),
        )
        .child(stick(190.0, 190.0))
        .child(stick(480.0, 290.0))
        // The D-pad, centred on (280, 290), with its four parts.
        .child(
            rectangle()
                .width(36.0)
                .height(36.0)
                .canvas_left(262.0)
                .canvas_top(272.0)
                .fill(PART),
        )
        .child(dpad_part(state.dpad_up, "DPadUp", 262.0, 232.0, 36.0, 42.0))
        .child(dpad_part(state.dpad_down, "DPadDown", 262.0, 306.0, 36.0, 42.0))
        .child(dpad_part(state.dpad_left, "DPadLeft", 222.0, 272.0, 42.0, 36.0))
        .child(dpad_part(state.dpad_right, "DPadRight", 296.0, 272.0, 42.0, 36.0))
        .child(small_button(state.view, "View", 320.0, 168.0))
        .child(small_button(state.menu, "Menu", 400.0, 168.0))
        // The face buttons, centred on (570, 200).
        .child(face_button(state.y, "Y", "Y", YELLOW, 570.0, 140.0))
        .child(face_button(state.x, "X", "X", BLUE, 510.0, 200.0))
        .child(face_button(state.b, "B", "B", RED, 630.0, 200.0))
        .child(face_button(state.a, "A", "A", GREEN, 570.0, 260.0))
        .into()
}

/// The grid of the nine buttons, 1 to 9; button 5 takes the focus when it is loaded, as from the
/// keyboard, so that its focus rectangle shows.
pub fn button_grid(state: ControllerState) -> Element {
    let center = NodeRef::<Button>::new();
    uniform_grid()
        .name("Buttons")
        .rows(3)
        .columns(3)
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Center)
        .children(
            (1..=9)
                .map(move |number| -> Element {
                    let button = button()
                        .name(format!("Button{number}"))
                        .width(150.0)
                        .height(150.0)
                        .margin(10.0)
                        .horizontal_content_alignment(HorizontalAlignment::Center)
                        .vertical_content_alignment(VerticalAlignment::Center)
                        .font_size(48.0)
                        .content(number.to_string())
                        .on_click(move |_| state.record_button_click(number));
                    if number == 5 {
                        button
                            .node_ref(center)
                            .on_loaded(move |_| {
                                if let Some(button) = center.get_untracked() {
                                    button.focus_with(
                                        NavigationMethod::Directional,
                                        KeyModifiers::NONE,
                                    );
                                }
                            })
                            .into()
                    } else {
                        button.into()
                    }
                })
                .collect::<Vec<Element>>(),
        )
        .into()
}

/// The whole view: the diagram and the grid side by side, the status line under them, inside the
/// TV-safe margin.
pub fn xbox_controller_view(state: ControllerState) -> Element {
    grid()
        .name("Root")
        .background("#1B1B1B")
        .child(
            grid()
                .margin((SAFE_MARGIN_X, SAFE_MARGIN_Y, SAFE_MARGIN_X, SAFE_MARGIN_Y))
                .row_definitions([auto(), star(1.0), auto()])
                .column_definitions([star(1.0), star(1.0)])
                .child(
                    text_block()
                        .grid_column_span(2)
                        .text("FerroUI on Xbox")
                        .font_size(40.0)
                        .font_weight(FontWeight::SemiBold)
                        .margin((0.0, 0.0, 0.0, 24.0)),
                )
                .child(
                    border()
                        .grid_row(1)
                        .margin((0.0, 0.0, 48.0, 0.0))
                        .child(controller_diagram(state)),
                )
                .child(
                    border()
                        .grid_row(1)
                        .grid_column(1)
                        .child(button_grid(state)),
                )
                .child(
                    text_block()
                        .name("Status")
                        .grid_row(2)
                        .grid_column_span(2)
                        .margin((0.0, 24.0, 0.0, 0.0))
                        .font_size(28.0)
                        .text(move || {
                            status_text(state.last_input.get().as_deref(), state.memory_mib.get())
                        }),
                ),
        )
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_line() {
        assert_eq!(
            "Last input: <none> · Memory: … MiB",
            status_text(None, None)
        );
        assert_eq!(
            "Last input: A · Memory: 212 MiB",
            status_text(Some("A"), Some(212))
        );
    }

    #[test]
    fn the_safe_margin_is_five_percent() {
        assert_eq!(96.0, SAFE_MARGIN_X);
        assert_eq!(54.0, SAFE_MARGIN_Y);
    }

    #[test]
    fn every_part_has_its_own_signal() {
        let state = ControllerState::new();
        state.set_pressed(ControllerButton::B, true);
        for button in ControllerButton::ALL {
            assert_eq!(
                button == ControllerButton::B,
                state.pressed(button).get_untracked(),
                "{button:?}"
            );
        }
        assert_eq!(Some("B".to_owned()), state.last_input.get_untracked());
        state.set_pressed(ControllerButton::B, false);
        assert!(!state.b.get_untracked());
        assert_eq!(Some("B".to_owned()), state.last_input.get_untracked());
    }

    /// The control named `name` under `root`, of class `T`.
    fn find<T: ferroui_base::ObjectType>(
        root: &ferroui_base::Ref<ferroui_controls::Control>,
        name: &str,
    ) -> ferroui_base::Ref<T> {
        use ferroui_base::{Ref, StyledElement};
        fn search(element: &Ref<StyledElement>, name: &str) -> Option<Ref<StyledElement>> {
            if element.name().as_deref() == Some(name) {
                return Some(element.clone());
            }
            element
                .logical_children()
                .to_vec()
                .iter()
                .find_map(|child| search(child, name))
        }
        let root: Ref<StyledElement> = root.clone().upcast();
        search(&root, name)
            .and_then(|found| found.cast::<T>())
            .unwrap_or_else(|| panic!("no `{name}`"))
    }

    #[test]
    fn the_view_mounts_with_its_parts_and_follows_the_state() {
        use ferroui_controls::shapes::Shape;
        use ferroui_controls::testing::{TestServices, UnitTestApplication};
        use ferroui_controls::TextBlock;

        // The geometry of the body (`path!`) is made by the render interface: the mock of the tests.
        let renderer =
            ferroui_base::rendering::testing::MockPlatformRenderInterface::new(Default::default());
        let _app = UnitTestApplication::start(
            TestServices::mock_platform_render_interface().with_render_interface(renderer),
        );
        let owner = Owner::new_root();
        let (root, state) = owner.with(|| {
            let state = ControllerState::new();
            (xbox_controller_view(state).mount(), state)
        });

        for number in 1..=9 {
            find::<Button>(&root, &format!("Button{number}"));
        }
        for name in [
            "Body",
            "DPadUp",
            "DPadDown",
            "DPadLeft",
            "DPadRight",
            "A",
            "B",
            "X",
            "Y",
            "View",
            "Menu",
        ] {
            find::<Shape>(&root, name);
        }
        let status = find::<TextBlock>(&root, "Status");
        assert_eq!(
            Some("Last input: <none> · Memory: … MiB".to_owned()),
            status.text()
        );

        let fill = |name: &str| {
            format!(
                "{:?}",
                find::<Shape>(&root, name)
                    .fill()
                    .map(|brush| format!("{brush:?}"))
            )
        };
        let released = fill("DPadUp");
        state.set_pressed(ControllerButton::DPadUp, true);
        state.memory_mib.set(Some(180));
        assert_ne!(released, fill("DPadUp"));
        assert_eq!(released, fill("DPadDown"));
        assert_eq!(
            Some("Last input: D-pad up · Memory: 180 MiB".to_owned()),
            status.text()
        );
    }

    #[test]
    fn gamepad_reading_maps_every_button_and_clears_on_disconnect() {
        let state = ControllerState::new();
        for button in ControllerButton::ALL {
            state.apply_gamepad_buttons(button.gamepad_bit());
            for other in ControllerButton::ALL {
                assert_eq!(
                    other == button,
                    state.pressed(other).get_untracked(),
                    "while {button:?} is pressed, {other:?} mismatch"
                );
            }
            assert_eq!(
                Some(button.label().to_owned()),
                state.last_input.get_untracked()
            );
        }

        // Simultaneous buttons light up together; holding them does not overwrite last_input.
        state.apply_gamepad_buttons(gamepad_buttons::X | gamepad_buttons::Y);
        assert!(state.x.get_untracked());
        assert!(state.y.get_untracked());
        assert!(!state.a.get_untracked());
        state.last_input.set(Some("sentinel".to_owned()));
        state.apply_gamepad_buttons(gamepad_buttons::X | gamepad_buttons::Y);
        assert_eq!(Some("sentinel".to_owned()), state.last_input.get_untracked());

        // Disconnecting clears all pressed states without wiping last_input.
        state.clear_pressed();
        for button in ControllerButton::ALL {
            assert!(!state.pressed(button).get_untracked());
        }
        assert_eq!(Some("sentinel".to_owned()), state.last_input.get_untracked());
    }

    #[test]
    fn button_click_and_a_poll_preserve_clicked_button_in_either_order() {
        let state = ControllerState::new();

        // Ordering 1: KeyDown(GamepadA) clicks button before poller sees A.
        state.record_button_click(5);
        assert_eq!(
            Some("A → button 5".to_owned()),
            state.last_input.get_untracked()
        );
        state.apply_gamepad_buttons(gamepad_buttons::A);
        assert!(state.a.get_untracked());
        assert_eq!(
            Some("A → button 5".to_owned()),
            state.last_input.get_untracked()
        );
        state.apply_gamepad_buttons(0);
        assert!(!state.a.get_untracked());

        // Ordering 2: Poller sees A before KeyDown(GamepadA) clicks button.
        state.apply_gamepad_buttons(gamepad_buttons::A);
        assert_eq!(Some("A".to_owned()), state.last_input.get_untracked());
        state.record_button_click(6);
        assert_eq!(
            Some("A → button 6".to_owned()),
            state.last_input.get_untracked()
        );
        state.apply_gamepad_buttons(0);

        // A pressed with no click shows "A".
        state.apply_gamepad_buttons(gamepad_buttons::A);
        assert_eq!(Some("A".to_owned()), state.last_input.get_untracked());
    }

    #[test]
    fn initial_focus_shows_adorner_and_gamepad_dpad_and_a_navigate_and_click() {
        use ferroui_base::input::raw::{RawKeyEventArgs, RawKeyEventType};
        use ferroui_base::input::{
            IInputDevice, IKeyboardDevice, InputElement, Key, KeyDeviceType, PhysicalKey,
            RawInputModifiers,
        };
        use ferroui_base::layout::ILayoutManager;
        use ferroui_base::threading::Dispatcher;
        use ferroui_base::{FerroLocator, LocatorExtensions, Ref};
        use ferroui_controls::embedding::EmbeddableControlRoot;
        use ferroui_controls::platform::ITopLevelImpl;
        use ferroui_controls::primitives::AdornerLayer;
        use ferroui_controls::templates::{FuncTemplate, ITemplateOf};
        use ferroui_controls::testing::{MockWindowImpl, TestServices, UnitTestApplication};
        use ferroui_controls::{Border, Control, TextBlock};
        use std::rc::Rc;

        let renderer =
            ferroui_base::rendering::testing::MockPlatformRenderInterface::new(Default::default());
        let font_manager =
            ferroui_base::media::fonts::testing::TestFontManagerImpl::headless();
        let text_shaper = Rc::new(
            ferroui_base::media::text_formatting::testing::TestTextShaperImpl::new(),
        );
        let _app = UnitTestApplication::start(
            TestServices::focusable_window()
                .with_render_interface(renderer)
                .with_font_manager_impl(font_manager)
                .with_text_shaper_impl(text_shaper),
        );

        let platform_impl = MockWindowImpl::window(DESIGN_WIDTH, DESIGN_HEIGHT);
        let top_level_impl: Rc<dyn ITopLevelImpl> = platform_impl.clone();
        let top_level = EmbeddableControlRoot::with_impl(top_level_impl);
        top_level.prepare();
        let scope: Ref<InputElement> = top_level.clone().upcast();
        top_level.focus_manager().set_focus_scope(&scope);

        let owner = Owner::new_root();
        let (root, _state) = owner.with(|| {
            let state = ControllerState::new();
            (xbox_controller_view(state).mount(), state)
        });
        // Give Button5 a focus adorner template (WinUITheme's Button.xaml provides this at runtime),
        // without pre-creating AdornerLayer, matching the real UWP startup order.
        let button5 = find::<Button>(&root, "Button5");
        let template: Rc<dyn ITemplateOf<Option<Ref<Control>>>> =
            FuncTemplate::new(|| Some(Border::new().upcast()));
        button5.set_focus_adorner(Some(template));

        top_level.set_content(Some(Control::boxed(&root)));
        top_level.layout_manager().execute_layout_pass();
        Dispatcher::ui_thread().run_jobs(None);
        top_level.layout_manager().execute_layout_pass();

        assert!(button5.is_focused(), "Button 5 should be focused at start");
        assert!(
            button5.classes().contains(":focus-visible"),
            "Button 5 should have :focus-visible at start"
        );
        let adorner_layer = AdornerLayer::get_adorner_layer(&button5).expect("adorner layer");
        assert_eq!(
            1,
            adorner_layer.children().count(),
            "Button 5 should have a visible focus adorner at start"
        );
        let adorner = adorner_layer.children().get(0);
        assert_eq!(
            button5.bounds().size(),
            adorner.bounds().size(),
            "focus adorner should be arranged to Button 5's size"
        );

        let send_gamepad_key = |key: Key| {
            let input = platform_impl.input().expect("input callback");
            let input_root = platform_impl.input_root().expect("input root");
            let keyboard: Rc<dyn IKeyboardDevice> = FerroLocator::current()
                .get_service::<dyn IKeyboardDevice>()
                .expect("keyboard device");
            let device: Rc<dyn IInputDevice> = keyboard;
            let args = Rc::new(RawKeyEventArgs::new(
                device,
                0,
                input_root,
                RawKeyEventType::KeyDown,
                key,
                RawInputModifiers::NONE,
                PhysicalKey::None,
                None,
                KeyDeviceType::Gamepad,
            ));
            input(args);
        };

        // D-pad Right moves focus from Button 5 to Button 6.
        send_gamepad_key(Key::Right);
        let button6 = find::<Button>(&root, "Button6");
        assert!(button6.is_focused(), "D-pad Right should focus Button 6");
        assert!(button6.classes().contains(":focus-visible"));

        // A (Enter) clicks Button 6 and updates the status line.
        send_gamepad_key(Key::Enter);
        let status = find::<TextBlock>(&root, "Status");
        assert_eq!(
            Some("Last input: A → button 6 · Memory: … MiB".to_owned()),
            status.text()
        );

        owner.dispose();
    }
}
