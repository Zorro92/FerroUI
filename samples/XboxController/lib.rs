//! The view of the Xbox sample, written with the builders of `ferroui-view`: a diagram of the
//! controller drawn with shapes, a 3 by 3 grid of nine buttons, and a status line
//! (docs/porting/uwp-xbox.md, section 5).
//!
//! The grid and last-input history use key events. The diagram also accepts raw gamepad
//! readings for stick positions, trigger pressure and buttons. The layout is for 1920 by
//! 1080 effective pixels with a TV-safe margin of 5 % on each side.

use ferroui_base::input::{
    follow_active_gamepad, GamepadButtons, GamepadState, KeyModifiers, NavigationMethod,
};
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::{FontWeight, TextAlignment};
use ferroui_controls::primitives::UniformGrid;
use ferroui_controls::Button;
use ferroui_view::prelude::*;
use ferroui_view::reactive::batch;

/// The width and height of the window the layout is made for, in effective pixels.
pub const DESIGN_WIDTH: f64 = 1920.0;
pub const DESIGN_HEIGHT: f64 = 1080.0;

/// The TV-safe margin on each side: 5 % of the width and of the height.
pub const SAFE_MARGIN_X: f64 = DESIGN_WIDTH * 0.05;
pub const SAFE_MARGIN_Y: f64 = DESIGN_HEIGHT * 0.05;

/// The virtual keys of the controller (`Windows.System.VirtualKey`), as the window reports them
/// (the same values as `ferroui_uwp::virtual_keys`, which this view, built on every host, does not
/// depend on).
pub mod virtual_keys {
    pub const GAMEPAD_A: i32 = 195;
    pub const GAMEPAD_B: i32 = 196;
    pub const GAMEPAD_X: i32 = 197;
    pub const GAMEPAD_Y: i32 = 198;
    pub const GAMEPAD_DPAD_UP: i32 = 203;
    pub const GAMEPAD_DPAD_DOWN: i32 = 204;
    pub const GAMEPAD_DPAD_LEFT: i32 = 205;
    pub const GAMEPAD_DPAD_RIGHT: i32 = 206;
    pub const GAMEPAD_MENU: i32 = 207;
    pub const GAMEPAD_VIEW: i32 = 208;
    pub const GAMEPAD_LEFT_THUMBSTICK_UP: i32 = 211;
    pub const GAMEPAD_LEFT_THUMBSTICK_DOWN: i32 = 212;
    pub const GAMEPAD_LEFT_THUMBSTICK_RIGHT: i32 = 213;
    pub const GAMEPAD_LEFT_THUMBSTICK_LEFT: i32 = 214;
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

    /// The virtual key of this part.
    pub const fn virtual_key(self) -> i32 {
        use virtual_keys::*;
        match self {
            ControllerButton::DPadUp => GAMEPAD_DPAD_UP,
            ControllerButton::DPadDown => GAMEPAD_DPAD_DOWN,
            ControllerButton::DPadLeft => GAMEPAD_DPAD_LEFT,
            ControllerButton::DPadRight => GAMEPAD_DPAD_RIGHT,
            ControllerButton::A => GAMEPAD_A,
            ControllerButton::B => GAMEPAD_B,
            ControllerButton::X => GAMEPAD_X,
            ControllerButton::Y => GAMEPAD_Y,
            ControllerButton::View => GAMEPAD_VIEW,
            ControllerButton::Menu => GAMEPAD_MENU,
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

    fn analog_flag(self) -> Option<GamepadButtons> {
        match self {
            Self::X => Some(GamepadButtons::X),
            Self::Y => Some(GamepadButtons::Y),
            Self::Menu => Some(GamepadButtons::MENU),
            Self::View => Some(GamepadButtons::VIEW),
            _ => None,
        }
    }
}

/// An input of the controller the line of the last input names: a part of the diagram, or a
/// direction of the left thumbstick (which moves the focus and has no part on the diagram).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ControllerInput {
    Button(ControllerButton),
    LeftStickUp,
    LeftStickDown,
    LeftStickLeft,
    LeftStickRight,
}

impl ControllerInput {
    /// The input of a virtual key of the controller; `None` for the other keys.
    pub fn from_virtual_key(virtual_key: i32) -> Option<ControllerInput> {
        use virtual_keys::*;
        Some(match virtual_key {
            GAMEPAD_LEFT_THUMBSTICK_UP => ControllerInput::LeftStickUp,
            GAMEPAD_LEFT_THUMBSTICK_DOWN => ControllerInput::LeftStickDown,
            GAMEPAD_LEFT_THUMBSTICK_LEFT => ControllerInput::LeftStickLeft,
            GAMEPAD_LEFT_THUMBSTICK_RIGHT => ControllerInput::LeftStickRight,
            _ => ControllerInput::Button(
                ControllerButton::ALL
                    .into_iter()
                    .find(|button| button.virtual_key() == virtual_key)?,
            ),
        })
    }

    /// What the line of the last input shows.
    pub fn label(self) -> &'static str {
        match self {
            ControllerInput::Button(button) => button.label(),
            ControllerInput::LeftStickUp => "Left stick up",
            ControllerInput::LeftStickDown => "Left stick down",
            ControllerInput::LeftStickLeft => "Left stick left",
            ControllerInput::LeftStickRight => "Left stick right",
        }
    }
}

const LEFT_DEAD_ZONE: f64 = 0.24;
const RIGHT_DEAD_ZONE: f64 = 0.27;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct StickPosition {
    raw: [f64; 2],
    /// The dot stays inside the circle even if both axes report full travel.
    dot: [f64; 2],
    outside_dead_zone: bool,
}

impl StickPosition {
    fn new(raw: [f64; 2], dead_zone: f64) -> Self {
        let [x, y] = raw;
        let radius = x.hypot(y);
        let scale = radius.max(1.0);
        Self {
            raw,
            // WinRT's positive Y points up; the canvas's points down.
            dot: [x / scale, -y / scale],
            outside_dead_zone: radius > dead_zone,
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
    pub reading_hz: Signal<u32>,
    gamepad_count: Signal<usize>,
    /// The index of the pad the diagram and the rumble test follow.
    followed_pad: Signal<Option<usize>>,
    /// The snapshot before the last, to see which pad changed.
    previous_readings: Signal<Vec<GamepadState>>,
    analog_buttons: Signal<GamepadButtons>,
    left_stick: Signal<StickPosition>,
    right_stick: Signal<StickPosition>,
    left_trigger: Signal<f64>,
    right_trigger: Signal<f64>,
    /// A button of the grid was clicked during the key event being handled: the framework has
    /// the key before [`on_key`](Self::on_key), so the key-down of A that clicked keeps
    /// `A → button N` rather than `A`. Every key event clears it.
    click_in_event: Signal<bool>,
    /// The button that takes the focus at start ([`focus_initial_button`](Self::focus_initial_button)).
    initial_button: NodeRef<Button>,
    /// The grid of the buttons.
    buttons: NodeRef<UniformGrid>,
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
            reading_hz: signal(0),
            gamepad_count: signal(0),
            followed_pad: signal(None),
            previous_readings: signal(Vec::new()),
            analog_buttons: signal(GamepadButtons::empty()),
            left_stick: signal(StickPosition::default()),
            right_stick: signal(StickPosition::default()),
            left_trigger: signal(0.0),
            right_trigger: signal(0.0),
            click_in_event: signal(false),
            initial_button: NodeRef::new(),
            buttons: NodeRef::new(),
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

    /// Sets the pressed state of a part, and on a press names it as the last input.
    pub fn set_pressed(&self, button: ControllerButton, pressed: bool) {
        self.pressed(button).set_if_changed(pressed);
        if pressed {
            self.last_input.set(Some(button.label().to_owned()));
        }
    }

    /// Records a click on grid button `number` (A or X on the focused button, or Enter). X sends
    /// Space, which clicks on its key-up while X is still marked down: the framework has the
    /// key before [`on_key`](Self::on_key).
    pub fn record_button_click(&self, number: usize) {
        self.click_in_event.set_if_changed(true);
        let key = if self.x.get_untracked() && !self.a.get_untracked() {
            "X"
        } else {
            "A"
        };
        self.last_input
            .set(Some(format!("{key} → button {number}")));
    }

    /// A key event of the window, after the framework has had it: `repeat` is a key-down of the
    /// system's auto-repeat. Sets the pressed state of the part of the diagram the key is, and
    /// the last input once per press; the key-down of A that clicked a button keeps the name of
    /// the button. Every other key leaves the parts of the diagram as they are.
    pub fn on_key(&self, virtual_key: i32, down: bool, repeat: bool) {
        let clicked = self.click_in_event.get_untracked();
        self.click_in_event.set_if_changed(false);
        let Some(input) = ControllerInput::from_virtual_key(virtual_key) else {
            return;
        };
        if let ControllerInput::Button(button) = input {
            self.pressed(button).set_if_changed(down);
        }
        let clicked_by_this_key = clicked && input == ControllerInput::Button(ControllerButton::A);
        if down && !repeat && !clicked_by_this_key {
            self.last_input.set(Some(input.label().to_owned()));
        }
    }

    /// Clears the key-driven pressed state when the window loses its input (deactivated, hidden or
    /// suspended), and a key that is down may never report its key-up.
    pub fn clear_pressed(&self) {
        self.click_in_event.set_if_changed(false);
        for button in ControllerButton::ALL {
            self.pressed(button).set_if_changed(false);
        }
    }

    /// Follows the controller whose input changed most recently
    /// ([`follow_active_gamepad`]) for the diagram, and the snapshot's count
    /// for the status line. Returns the followed reading, which the rumble
    /// test drives. An empty list clears the analog display.
    pub fn on_gamepad(&self, readings: &[GamepadState]) -> Option<GamepadState> {
        let followed = self.previous_readings.with_untracked(|previous| {
            follow_active_gamepad(
                self.followed_pad.get_untracked(),
                previous,
                readings,
                GAMEPAD_EPSILON,
            )
        });
        self.previous_readings.set(readings.to_vec());
        let reading = followed
            .and_then(|index| readings.get(index))
            .copied()
            .unwrap_or_default();
        batch(|| {
            self.followed_pad.set_if_changed(followed);
            self.gamepad_count.set_if_changed(readings.len());
            self.analog_buttons.set_if_changed(reading.buttons);
            self.left_stick
                .set_if_changed(StickPosition::new(reading.left_stick, LEFT_DEAD_ZONE));
            self.right_stick
                .set_if_changed(StickPosition::new(reading.right_stick, RIGHT_DEAD_ZONE));
            self.left_trigger.set_if_changed(reading.left_trigger);
            self.right_trigger.set_if_changed(reading.right_trigger);
            if readings.is_empty() {
                self.reading_hz.set_if_changed(0);
            }
        });
        followed.map(|_| reading)
    }

    fn diagram_pressed(self, button: ControllerButton) -> bool {
        if let Some(flag) = button.analog_flag() {
            if self.gamepad_count.get() != 0 {
                return self.analog_buttons.get().contains(flag);
            }
        }
        self.pressed(button).get()
    }

    /// Gives button 5 the focus as from the controller, so that its focus visual shows, unless
    /// a button of the grid has it already. The application calls it once the window has the
    /// input (docs/porting/uwp-xbox.md, section 3.6). Returns whether a button has the focus.
    pub fn focus_initial_button(&self) -> bool {
        if self
            .buttons
            .get_untracked()
            .is_some_and(|grid| grid.is_keyboard_focus_within())
        {
            return true;
        }
        self.initial_button.get_untracked().is_some_and(|button| {
            button.focus_with(NavigationMethod::Directional, KeyModifiers::NONE)
        })
    }
}

impl Default for ControllerState {
    fn default() -> Self {
        Self::new()
    }
}

/// The change of a stick or trigger that counts as input when choosing the
/// followed pad: the host's own epsilon for publishing a snapshot.
const GAMEPAD_EPSILON: f64 = 0.005;

/// The text of the status line. The followed pad is numbered from 1.
pub fn status_text(
    last_input: Option<&str>,
    memory_mib: Option<u64>,
    reading_hz: u32,
    gamepad_count: usize,
    followed_pad: Option<usize>,
) -> String {
    let memory = memory_mib.map_or_else(|| "…".to_owned(), |mib| mib.to_string());
    let followed =
        followed_pad.map_or_else(String::new, |index| format!(" (showing {})", index + 1));
    format!(
        "Last input: {} · Memory: {memory} MiB · Reading rate: {reading_hz} Hz · Gamepads: {gamepad_count}{followed}",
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
    pressed: impl Fn() -> bool + Copy + 'static,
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
                .stroke(move || if pressed() { colour } else { OUTLINE })
                .stroke_thickness(3.0)
                .fill(move || if pressed() { PRESSED } else { colour }),
        )
        .child(
            text_block()
                .width(2.0 * RADIUS)
                .canvas_top(RADIUS - 16.0)
                .text(letter)
                .font_size(24.0)
                .font_weight(FontWeight::Bold)
                .text_alignment(TextAlignment::Center)
                .foreground(move || if pressed() { colour } else { "#FFFFFF" }),
        )
        .into()
}

/// A labeled button on the controller body or above it.
fn small_button(
    pressed: impl Fn() -> bool + Copy + 'static,
    name: &'static str,
    left: f64,
    top: f64,
) -> Element {
    const WIDTH: f64 = 60.0;
    canvas()
        .canvas_left(left)
        .canvas_top(top)
        .width(WIDTH)
        .height(27.0)
        .child(
            rectangle()
                .name(name)
                .width(WIDTH)
                .height(27.0)
                .radius_x(12.0)
                .radius_y(12.0)
                .stroke(OUTLINE)
                .stroke_thickness(2.0)
                .fill(move || if pressed() { PRESSED } else { PART }),
        )
        .child(
            text_block()
                .width(WIDTH)
                .canvas_top(2.0)
                .text(name)
                .foreground(move || if pressed() { BODY } else { PRESSED })
                .text_alignment(TextAlignment::Center)
                .font_size(17.0),
        )
        .into()
}

/// Shows raw travel and the point at which it leaves the radial dead zone.
fn stick(
    state: Signal<StickPosition>,
    pressed: impl Fn() -> bool + 'static,
    label: &'static str,
    dead_zone: f64,
    cx: f64,
    cy: f64,
) -> Element {
    const RADIUS: f64 = 42.0;
    const DOT: f64 = 5.0;
    let dead_zone_radius = (RADIUS - DOT) * dead_zone;
    canvas()
        .canvas_left(cx - RADIUS)
        .canvas_top(cy - RADIUS)
        .width(2.0 * RADIUS)
        .height(2.0 * RADIUS + 24.0)
        .child(
            ellipse()
                .width(2.0 * RADIUS)
                .height(2.0 * RADIUS)
                .stroke(OUTLINE)
                .stroke_thickness(3.0)
                .fill("#1E1E1E"),
        )
        .child(
            ellipse()
                .width(2.0 * dead_zone_radius)
                .height(2.0 * dead_zone_radius)
                .canvas_left(RADIUS - dead_zone_radius)
                .canvas_top(RADIUS - dead_zone_radius)
                .stroke(OUTLINE)
                .stroke_thickness(1.0),
        )
        .child(
            ellipse()
                .width(DOT * 2.0)
                .height(DOT * 2.0)
                .canvas_left(move || (RADIUS - DOT) * (1.0 + state.get().dot[0]))
                .canvas_top(move || (RADIUS - DOT) * (1.0 + state.get().dot[1]))
                .fill(move || {
                    if pressed() {
                        "#70E075"
                    } else if state.get().outside_dead_zone {
                        PRESSED
                    } else {
                        OUTLINE
                    }
                }),
        )
        .child(
            text_block()
                .width(200.0)
                .canvas_left(RADIUS - 100.0)
                .canvas_top(2.0 * RADIUS + 4.0)
                .font_size(16.0)
                .text_alignment(TextAlignment::Center)
                .text(move || {
                    let [x, y] = state.get().raw;
                    format!("{label}  x {x:+.2}  y {y:+.2}")
                }),
        )
        .into()
}

fn trigger_bar(pressure: Signal<f64>, label: &'static str, x: f64) -> Element {
    const WIDTH: f64 = 148.0;
    canvas()
        .canvas_left(x)
        .width(WIDTH)
        .height(41.0)
        .child(
            text_block()
                .font_size(18.0)
                .text(move || format!("{label} {:.0}%", pressure.get() * 100.0)),
        )
        .child(
            rectangle()
                .width(WIDTH)
                .height(14.0)
                .canvas_top(27.0)
                .fill(PART),
        )
        .child(
            rectangle()
                .width(move || WIDTH * pressure.get())
                .height(14.0)
                .canvas_top(27.0)
                .fill(PRESSED),
        )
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
        .child(trigger_bar(state.left_trigger, "LT", 126.0))
        .child(trigger_bar(state.right_trigger, "RT", 486.0))
        .child(small_button(move || state.analog_buttons.get().contains(GamepadButtons::LEFT_SHOULDER), "LB", 126.0, 54.0))
        .child(small_button(move || state.analog_buttons.get().contains(GamepadButtons::RIGHT_SHOULDER), "RB", 574.0, 54.0))
        .child(stick(state.left_stick, move || state.analog_buttons.get().contains(GamepadButtons::LEFT_STICK), "LS", LEFT_DEAD_ZONE, 160.0, 193.0))
        .child(stick(state.right_stick, move || state.analog_buttons.get().contains(GamepadButtons::RIGHT_STICK), "RS", RIGHT_DEAD_ZONE, 467.0, 273.0))
        .child(text_block().width(DIAGRAM_WIDTH).canvas_top(506.0).font_size(18.0)
            .text_alignment(TextAlignment::Center).text("Squeeze LT or RT holding LB for the main motors, RB for the trigger motors"))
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
        .child(small_button(move || state.diagram_pressed(ControllerButton::View), "View", 310.0, 155.0))
        .child(small_button(move || state.diagram_pressed(ControllerButton::Menu), "Menu", 388.0, 155.0))
        // The face buttons, centred on (570, 200).
        .child(face_button(move || state.diagram_pressed(ControllerButton::Y), "Y", "Y", YELLOW, 570.0, 140.0))
        .child(face_button(move || state.diagram_pressed(ControllerButton::X), "X", "X", BLUE, 510.0, 200.0))
        .child(face_button(move || state.diagram_pressed(ControllerButton::B), "B", "B", RED, 630.0, 200.0))
        .child(face_button(move || state.diagram_pressed(ControllerButton::A), "A", "A", GREEN, 570.0, 260.0))
        .into()
}

/// The grid of the nine buttons, 1 to 9; button 5 is the one that takes the focus at start
/// ([`ControllerState::focus_initial_button`]).
pub fn button_grid(state: ControllerState) -> Element {
    uniform_grid()
        .name("Buttons")
        .node_ref(state.buttons)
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
                        button.node_ref(state.initial_button).into()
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
                            status_text(
                                state.last_input.get().as_deref(),
                                state.memory_mib.get(),
                                state.reading_hz.get(),
                                state.gamepad_count.get(),
                                state.followed_pad.get(),
                            )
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
            "Last input: <none> · Memory: … MiB · Reading rate: 0 Hz · Gamepads: 0",
            status_text(None, None, 0, 0, None)
        );
        assert_eq!(
            "Last input: A · Memory: 212 MiB · Reading rate: 12 Hz · Gamepads: 3 (showing 2)",
            status_text(Some("A"), Some(212), 12, 3, Some(1))
        );
    }

    #[test]
    fn the_diagram_follows_the_pad_that_changed_last() {
        let state = ControllerState::new();
        let rest: Vec<GamepadState> = (0..3)
            .map(|index| GamepadState {
                index,
                count: 3,
                ..Default::default()
            })
            .collect();
        assert_eq!(None, state.on_gamepad(&rest));
        let mut third = rest.clone();
        third[2].right_trigger = 0.5;
        let followed = state.on_gamepad(&third);
        assert_eq!(Some(2), followed.map(|pad| pad.index));
        assert_eq!(0.5, state.right_trigger.get_untracked());
        let mut first = third.clone();
        first[0].buttons = GamepadButtons::RIGHT_SHOULDER;
        assert_eq!(Some(0), state.on_gamepad(&first).map(|pad| pad.index));
        assert_eq!(0.0, state.right_trigger.get_untracked());
        assert_eq!(Some(0), state.followed_pad.get_untracked());
    }

    #[test]
    fn stick_dots_show_drift_and_remain_inside_the_circle() {
        let left = StickPosition::new([0.23, 0.0], LEFT_DEAD_ZONE);
        assert_eq!([0.23, 0.0], left.dot);
        assert!(!left.outside_dead_zone);
        assert!(StickPosition::new([0.25, 0.0], LEFT_DEAD_ZONE).outside_dead_zone);
        assert!(!StickPosition::new([0.25, 0.0], RIGHT_DEAD_ZONE).outside_dead_zone);
        let corner = StickPosition::new([1.0, 1.0], RIGHT_DEAD_ZONE);
        assert!((corner.dot[0].hypot(corner.dot[1]) - 1.0).abs() < 1e-12);
        assert!(corner.dot[0] > 0.0 && corner.dot[1] < 0.0);
    }

    #[test]
    fn the_analog_snapshot_updates_the_diagram_without_changing_last_input() {
        let state = ControllerState::new();
        state.on_key(virtual_keys::GAMEPAD_Y, true, false);
        let buttons = GamepadButtons::X
            | GamepadButtons::MENU
            | GamepadButtons::VIEW
            | GamepadButtons::LEFT_SHOULDER
            | GamepadButtons::RIGHT_SHOULDER
            | GamepadButtons::LEFT_STICK
            | GamepadButtons::RIGHT_STICK;
        state.on_gamepad(&[
            GamepadState {
                count: 2,
                buttons,
                left_stick: [0.5, 0.0],
                right_stick: [0.0, -1.0],
                left_trigger: 0.25,
                right_trigger: 0.75,
                ..Default::default()
            },
            GamepadState {
                index: 1,
                count: 2,
                ..Default::default()
            },
        ]);
        assert_eq!(2, state.gamepad_count.get_untracked());
        assert_eq!(Some(0), state.followed_pad.get_untracked());
        assert_eq!(buttons, state.analog_buttons.get_untracked());
        assert!(state.diagram_pressed(ControllerButton::X));
        assert!(state.diagram_pressed(ControllerButton::Menu));
        assert!(state.diagram_pressed(ControllerButton::View));
        assert!(!state.diagram_pressed(ControllerButton::Y));
        assert_eq!(Some("Y".to_owned()), state.last_input.get_untracked());
        assert_eq!([0.5, 0.0], state.left_stick.get_untracked().dot);
        assert_eq!([0.0, 1.0], state.right_stick.get_untracked().dot);
        assert_eq!(0.25, state.left_trigger.get_untracked());
        assert_eq!(0.75, state.right_trigger.get_untracked());
        assert_eq!(None, state.on_gamepad(&[]));
        assert_eq!(0, state.gamepad_count.get_untracked());
        assert_eq!(None, state.followed_pad.get_untracked());
        assert_eq!(StickPosition::default(), state.left_stick.get_untracked());
        assert!(state.diagram_pressed(ControllerButton::Y));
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
            Some(
                "Last input: <none> · Memory: … MiB · Reading rate: 0 Hz · Gamepads: 0".to_owned()
            ),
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
            Some(
                "Last input: D-pad up · Memory: 180 MiB · Reading rate: 0 Hz · Gamepads: 0"
                    .to_owned()
            ),
            status.text()
        );
    }

    #[test]
    fn every_key_of_the_controller_sets_its_part_and_the_last_input() {
        let state = ControllerState::new();
        for button in ControllerButton::ALL {
            state.on_key(button.virtual_key(), true, false);
            for other in ControllerButton::ALL {
                assert_eq!(
                    other == button,
                    state.pressed(other).get_untracked(),
                    "while {button:?} is down, {other:?} mismatch"
                );
            }
            assert_eq!(
                Some(button.label().to_owned()),
                state.last_input.get_untracked()
            );
            state.on_key(button.virtual_key(), false, false);
            assert!(!state.pressed(button).get_untracked());
        }

        // Two at once light up together; a repeat while held does not rename the last input.
        state.on_key(virtual_keys::GAMEPAD_X, true, false);
        state.on_key(virtual_keys::GAMEPAD_Y, true, false);
        assert!(state.x.get_untracked() && state.y.get_untracked());
        state.last_input.set(Some("sentinel".to_owned()));
        state.on_key(virtual_keys::GAMEPAD_X, true, true);
        assert_eq!(
            Some("sentinel".to_owned()),
            state.last_input.get_untracked()
        );

        // Losing the input clears every part without renaming the last input.
        state.clear_pressed();
        for button in ControllerButton::ALL {
            assert!(!state.pressed(button).get_untracked());
        }
        assert_eq!(
            Some("sentinel".to_owned()),
            state.last_input.get_untracked()
        );

        // The left stick has no part, but is an input; other keys are neither.
        state.on_key(virtual_keys::GAMEPAD_LEFT_THUMBSTICK_LEFT, true, false);
        assert_eq!(
            Some("Left stick left".to_owned()),
            state.last_input.get_untracked()
        );
        state.on_key(0x41, true, false);
        assert_eq!(
            Some("Left stick left".to_owned()),
            state.last_input.get_untracked()
        );
    }

    /// The clock of the theme's transitions: it never pulses, so a transition the pressed state
    /// of a button starts (X sends Space) stays at its start.
    #[derive(Default)]
    struct IdleClock {
        ticks: ferroui_base::reactive::LightweightSubject<ferroui_base::animation::SignedDuration>,
        state: std::cell::Cell<ferroui_base::animation::PlayState>,
    }

    impl ferroui_base::reactive::IObservable<ferroui_base::animation::SignedDuration> for IdleClock {
        fn subscribe(
            &self,
            observer: std::rc::Rc<
                dyn ferroui_base::reactive::IObserver<ferroui_base::animation::SignedDuration>,
            >,
        ) -> std::rc::Rc<dyn ferroui_base::reactive::IDisposable> {
            self.ticks.subscribe(observer)
        }
    }

    impl ferroui_base::animation::IClock for IdleClock {
        fn play_state(&self) -> ferroui_base::animation::PlayState {
            self.state.get()
        }

        fn set_play_state(&self, value: ferroui_base::animation::PlayState) {
            self.state.set(value);
        }
    }

    impl ferroui_base::animation::IGlobalClock for IdleClock {}

    /// The view mounted in a top-level over a mock window, under the WinUI theme in its dark
    /// variant (the application's), with the host's own key mapping.
    struct Mounted {
        _app: ferroui_controls::testing::UnitTestApplicationScope,
        owner: Owner,
        root: ferroui_base::Ref<ferroui_controls::Control>,
        state: ControllerState,
        platform_impl: std::rc::Rc<ferroui_controls::testing::MockWindowImpl>,
        top_level: ferroui_base::Ref<ferroui_controls::embedding::EmbeddableControlRoot>,
    }

    impl Mounted {
        fn new() -> Mounted {
            use ferroui_base::input::InputElement;
            use ferroui_base::styling::ThemeVariant;
            use ferroui_base::threading::Dispatcher;
            use ferroui_controls::embedding::EmbeddableControlRoot;
            use ferroui_controls::platform::ITopLevelImpl;
            use ferroui_controls::testing::{MockWindowImpl, TestServices, UnitTestApplication};
            use ferroui_controls::Control;
            use std::rc::Rc;

            let app = UnitTestApplication::start(
                TestServices::focusable_window()
                    .with_render_interface(
                        ferroui_base::rendering::testing::MockPlatformRenderInterface::new(
                            Default::default(),
                        ),
                    )
                    .with_font_manager_impl(
                        ferroui_base::media::fonts::testing::TestFontManagerImpl::headless(),
                    )
                    .with_text_shaper_impl(Rc::new(
                        ferroui_base::media::text_formatting::testing::TestTextShaperImpl::new(),
                    ))
                    .with_theme(|| ferroui_themes_winui::WinUITheme::new().as_style())
                    .with_global_clock(Rc::new(IdleClock::default())),
            );

            // As the host's lifetime makes its root (uwp_platform.rs, `ensure_top_level`).
            let platform_impl = MockWindowImpl::window(DESIGN_WIDTH, DESIGN_HEIGHT);
            let top_level_impl: Rc<dyn ITopLevelImpl> = platform_impl.clone();
            let top_level = EmbeddableControlRoot::with_impl(top_level_impl);
            top_level.set_requested_theme_variant(Some(ThemeVariant::dark()));
            top_level.prepare();
            top_level.start_rendering();
            let scope: ferroui_base::Ref<InputElement> = top_level.clone().upcast();
            top_level.focus_manager().set_focus_scope(&scope);

            let owner = Owner::new_root();
            let (root, state) = owner.with(|| {
                let state = ControllerState::new();
                (xbox_controller_view(state).mount(), state)
            });
            top_level.set_content(Some(Control::boxed(&root)));
            Dispatcher::ui_thread().run_jobs(None);
            Mounted {
                _app: app,
                owner,
                root,
                state,
                platform_impl,
                top_level,
            }
        }

        /// A key event of the window as the host handles it (`dispatch_key` of
        /// `ferroui-uwp`), then as the application gets it (`UwpLifetime::key_input`).
        fn key(&self, virtual_key: i32, down: bool, was_key_down: bool) {
            use ferroui_base::input::{IKeyboardDevice, RawInputModifiers};
            use ferroui_base::{FerroLocator, LocatorExtensions};
            use ferroui_controls::platform::ITopLevelImpl;
            let repeat = down && was_key_down;
            let action = ferroui_uwp::resolve_key_event(virtual_key, 0, false, repeat);
            let input = self.platform_impl.input().expect("the input callback");
            let input_root = self.platform_impl.input_root().expect("the input root");
            let keyboard = FerroLocator::current()
                .get_service::<dyn IKeyboardDevice>()
                .expect("the keyboard device");
            ferroui_uwp::send_framework_key(
                &*input,
                input_root,
                keyboard,
                down,
                action,
                RawInputModifiers::NONE,
            );
            self.state.on_key(virtual_key, down, repeat);
        }

        fn press(&self, virtual_key: i32) {
            self.key(virtual_key, true, false);
            self.key(virtual_key, false, true);
        }

        fn status(&self) -> Option<String> {
            find::<ferroui_controls::TextBlock>(&self.root, "Status").text()
        }
    }

    impl Drop for Mounted {
        fn drop(&mut self) {
            self.owner.dispose();
        }
    }

    #[test]
    fn the_initial_focus_shows_the_focus_visual_of_the_theme() {
        use ferroui_base::layout::ILayoutManager;
        use ferroui_controls::primitives::AdornerLayer;
        use ferroui_controls::Border;

        let view = Mounted::new();
        let button5 = find::<Button>(&view.root, "Button5");
        assert!(
            !button5.is_focused(),
            "the focus waits for the window's input"
        );
        assert!(view.state.focus_initial_button());
        view.top_level.layout_manager().execute_layout_pass();

        assert!(button5.is_focused(), "Button 5 should be focused at start");
        assert!(button5.classes().contains(":focus-visible"));
        let layer = AdornerLayer::get_adorner_layer(&button5).expect("adorner layer");
        assert_eq!(1, layer.children().count(), "the focus adorner of Button 5");
        let adorner = layer.children().get(0);
        // The theme's focus visual (Button.xaml, FocusVisualMargin -3) around the button, at
        // the button's place in the layer, in the dark variant's white.
        assert_eq!(button5.bounds().width + 6.0, adorner.bounds().width);
        let offset = adorner
            .render_transform()
            .map(|transform| transform.value())
            .expect("the adorner follows the button");
        let place = button5
            .translate_point(ferroui_base::Point::new(0.0, 0.0), &layer)
            .expect("the button is under the layer");
        assert_eq!((place.x, place.y), (offset.m31, offset.m32));
        // The ring lies outside the button, which clips to its bounds: the adorner is not
        // clipped by its adorned element (Button.xaml, `AdornerLayer.IsClipEnabled`).
        assert!(!AdornerLayer::get_is_clip_enabled(&adorner));
        assert!(adorner.clip().is_none());
        let border = adorner.cast::<Border>().expect("a border");
        assert_eq!(
            Some("IBrush(White)".to_owned()),
            border.border_brush().map(|brush| format!("{brush:?}"))
        );

        // Asking again leaves a focused button alone.
        view.key(virtual_keys::GAMEPAD_DPAD_RIGHT, true, false);
        assert!(view.state.focus_initial_button());
        assert!(find::<Button>(&view.root, "Button6").is_focused());
    }

    #[test]
    fn mixed_input_names_each_input_once() {
        let view = Mounted::new();
        assert!(view.state.focus_initial_button());

        // D-pad Right, then A while Right is held: A clicks button 6.
        view.key(virtual_keys::GAMEPAD_DPAD_RIGHT, true, false);
        assert_eq!(
            Some(
                "Last input: D-pad right · Memory: … MiB · Reading rate: 0 Hz · Gamepads: 0"
                    .to_owned()
            ),
            view.status()
        );
        assert!(view.state.dpad_right.get_untracked());
        view.key(virtual_keys::GAMEPAD_A, true, false);
        assert_eq!(
            Some(
                "Last input: A → button 6 · Memory: … MiB · Reading rate: 0 Hz · Gamepads: 0"
                    .to_owned()
            ),
            view.status()
        );
        assert!(view.state.a.get_untracked() && view.state.dpad_right.get_untracked());
        // Releasing Right keeps the name of the click.
        view.key(virtual_keys::GAMEPAD_DPAD_RIGHT, false, true);
        view.key(virtual_keys::GAMEPAD_A, false, true);
        assert_eq!(
            Some(
                "Last input: A → button 6 · Memory: … MiB · Reading rate: 0 Hz · Gamepads: 0"
                    .to_owned()
            ),
            view.status()
        );

        // A, then the D-pad while A is held: the D-pad is the last input.
        view.key(virtual_keys::GAMEPAD_A, true, false);
        view.key(virtual_keys::GAMEPAD_DPAD_DOWN, true, false);
        assert_eq!(
            Some(
                "Last input: D-pad down · Memory: … MiB · Reading rate: 0 Hz · Gamepads: 0"
                    .to_owned()
            ),
            view.status()
        );
        assert!(find::<Button>(&view.root, "Button9").is_focused());
        view.key(virtual_keys::GAMEPAD_A, false, true);
        view.key(virtual_keys::GAMEPAD_DPAD_DOWN, false, true);

        // The left stick moves the focus and is named.
        view.press(virtual_keys::GAMEPAD_LEFT_THUMBSTICK_LEFT);
        assert!(find::<Button>(&view.root, "Button8").is_focused());
        assert_eq!(
            Some(
                "Last input: Left stick left · Memory: … MiB · Reading rate: 0 Hz · Gamepads: 0"
                    .to_owned()
            ),
            view.status()
        );

        // X sends Space, as in the browser: the focused button is clicked on the key-up.
        view.key(virtual_keys::GAMEPAD_X, true, false);
        assert!(view.state.x.get_untracked());
        assert_eq!(
            Some("Last input: X · Memory: … MiB · Reading rate: 0 Hz · Gamepads: 0".to_owned()),
            view.status()
        );
        assert!(find::<Button>(&view.root, "Button8").is_focused());
        view.key(virtual_keys::GAMEPAD_X, false, true);
        assert!(!view.state.x.get_untracked());
        assert_eq!(
            Some(
                "Last input: X → button 8 · Memory: … MiB · Reading rate: 0 Hz · Gamepads: 0"
                    .to_owned()
            ),
            view.status()
        );
    }

    #[test]
    fn holding_a_clicks_once() {
        let view = Mounted::new();
        assert!(view.state.focus_initial_button());
        let clicks = std::rc::Rc::new(std::cell::Cell::new(0));
        {
            let clicks = clicks.clone();
            find::<Button>(&view.root, "Button5").click(move |_, _| clicks.set(clicks.get() + 1));
        }
        view.key(virtual_keys::GAMEPAD_A, true, false);
        view.key(virtual_keys::GAMEPAD_A, true, true);
        view.key(virtual_keys::GAMEPAD_A, true, true);
        view.key(virtual_keys::GAMEPAD_A, false, true);
        assert_eq!(1, clicks.get());
        assert_eq!(
            Some(
                "Last input: A → button 5 · Memory: … MiB · Reading rate: 0 Hz · Gamepads: 0"
                    .to_owned()
            ),
            view.status()
        );
        view.press(virtual_keys::GAMEPAD_A);
        assert_eq!(2, clicks.get());
    }
}
