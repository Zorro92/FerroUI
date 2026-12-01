//! The input of the window and the gamepads (docs/porting/uwp-xbox.md,
//! section 3.6).
//!
//! On an Xbox the controller arrives twice: as the keys of the window
//! (`CoreWindow.KeyDown` and `KeyUp`, with the gamepad's virtual keys,
//! `GamepadA`, `GamepadDPad*`, `GamepadLeftThumbstick*`, `GamepadView`, and
//! the others) and as the readings of `Windows.Gaming.Input.Gamepad`.
//!
//! * **Keys into FerroUI**: each mapped key becomes a `RawKeyEventArgs` with
//!   `KeyDeviceType::Gamepad`, sent to the input callback of the top-level
//!   (`SwapChainTopLevelImpl::input`) with its input root and the registered
//!   `KeyboardDevice`. XY focus navigation acts on gamepad keys by default
//!   (`XYFocus::navigation_modes_property`), so the D-pad and left thumbstick
//!   move focus through the UI, and A (`Key::Enter`) clicks the focused button.
//!   Handled keys are marked `Handled` on the `CoreWindow` event args; system
//!   key auto-repeat is preserved for navigation.
//! * **View button**: `GamepadView` is handled by the host to shut down the
//!   application cleanly through its lifetime.
//! * **Gamepad readings**: [`GamepadPoller`] reads `Windows.Gaming.Input.Gamepad`
//!   (all connected gamepads, ORing their button masks) and subscribes to
//!   `GamepadAdded` / `GamepadRemoved` so the sample can drive its controller
//!   diagram and pause polling when no controller is connected.
//!
//! | Gamepad | Virtual key | Framework key |
//! | --- | --- | --- |
//! | D-pad / Left stick | `GamepadDPad*` (203..=206), `GamepadLeftThumbstick*` (211..=214) | `Key::Up`, `Down`, `Left`, `Right` |
//! | A | `GamepadA` (195) | `Key::Enter` (clicks the focused button) |
//! | B | `GamepadB` (196) | `Key::Escape` |
//! | View | `GamepadView` (208) | none: the host closes the application |
//!
//! Keyboard keys go through the tables of the Windows backend without calling
//! user32's `MapVirtualKey` or `ToUnicodeEx`.

use ferroui_base::input::{Key, KeyDeviceType, PhysicalKey};

/// The virtual keys of the gamepad (`Windows.System.VirtualKey`).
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

/// What the host does with a `CoreWindow` key event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    /// Forward to FerroUI's input system.
    Framework {
        key: Key,
        physical_key: PhysicalKey,
        device_type: KeyDeviceType,
    },
    /// The View button: shut the application down cleanly.
    Shutdown,
    /// Not forwarded to FerroUI (e.g. X, Y, Menu, shoulders, triggers).
    Ignore,
}

/// The key of the framework a virtual key of the gamepad becomes (the
/// table of the module); `None` for the keys the framework does not get
/// (the View button closes the application) and for every other key.
pub fn gamepad_key(virtual_key: i32) -> Option<Key> {
    use virtual_keys::*;
    Some(match virtual_key {
        GAMEPAD_DPAD_UP | GAMEPAD_LEFT_THUMBSTICK_UP => Key::Up,
        GAMEPAD_DPAD_DOWN | GAMEPAD_LEFT_THUMBSTICK_DOWN => Key::Down,
        GAMEPAD_DPAD_LEFT | GAMEPAD_LEFT_THUMBSTICK_LEFT => Key::Left,
        GAMEPAD_DPAD_RIGHT | GAMEPAD_LEFT_THUMBSTICK_RIGHT => Key::Right,
        GAMEPAD_A => Key::Enter,
        GAMEPAD_B => Key::Escape,
        _ => return None,
    })
}

/// Whether the virtual key is one of the gamepad's (`GamepadA` to
/// `GamepadRightThumbstickLeft`).
pub fn is_gamepad_virtual_key(virtual_key: i32) -> bool {
    (195..=218).contains(&virtual_key)
}

/// The `lParam` of a key message the tables of the Windows backend read:
/// the scan code in bits 16 to 23 and the extended flag in bit 24, as the
/// WinUI panel packs the status of a key (`WinUIKeyInterop`).
pub(crate) fn encode_key_data(scan_code: u32, extended: bool) -> i32 {
    let mut data = ((scan_code & 0xFF) << 16) as i32;
    if extended {
        data |= 1 << 24;
    }
    data
}

/// The key of the framework of a virtual key of the keyboard, through the
/// tables of the Windows backend, without the mapping of user32: the scan
/// code alone does not make another virtual key.
pub(crate) fn keyboard_key(virtual_key: i32, scan_code: u32, extended: bool) -> Key {
    ferroui_win32::input::KeyInterop::key_from_virtual_key_with(
        virtual_key,
        encode_key_data(scan_code, extended),
        &|_, _| 0,
    )
}

/// The physical key of a virtual key of the keyboard, without calling user32's
/// `MapVirtualKey`.
pub(crate) fn keyboard_physical_key(
    virtual_key: i32,
    scan_code: u32,
    extended: bool,
) -> PhysicalKey {
    ferroui_win32::input::KeyInterop::physical_key_from_virtual_key_with(
        virtual_key,
        encode_key_data(scan_code, extended),
        &|_, _| 0,
    )
}

/// Resolves a `CoreWindow` key event into the action the host should take.
pub fn resolve_key_event(virtual_key: i32, scan_code: u32, extended: bool) -> KeyAction {
    if virtual_key == virtual_keys::GAMEPAD_VIEW {
        return KeyAction::Shutdown;
    }
    if is_gamepad_virtual_key(virtual_key) {
        return match gamepad_key(virtual_key) {
            Some(key) => KeyAction::Framework {
                key,
                physical_key: PhysicalKey::None,
                device_type: KeyDeviceType::Gamepad,
            },
            None => KeyAction::Ignore,
        };
    }
    let key = keyboard_key(virtual_key, scan_code, extended);
    let physical_key = keyboard_physical_key(virtual_key, scan_code, extended);
    if key == Key::None && physical_key == PhysicalKey::None {
        return KeyAction::Ignore;
    }
    KeyAction::Framework {
        key,
        physical_key,
        device_type: KeyDeviceType::Keyboard,
    }
}

/// The state of a gamepad: its buttons and its sticks and triggers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GamepadState {
    /// `Windows.Gaming.Input.GamepadButtons` bitmask.
    pub buttons: u32,
    pub left_trigger: f64,
    pub right_trigger: f64,
    pub left_thumbstick: (f64, f64),
    pub right_thumbstick: (f64, f64),
}

impl GamepadState {
    // Values of `Windows.Gaming.Input.GamepadButtons`.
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

    pub fn is_pressed(&self, button: u32) -> bool {
        button != 0 && (self.buttons & button == button)
    }

    /// Combines another gamepad's pressed buttons into this state.
    pub fn merge_buttons(&mut self, other: &GamepadState) {
        self.buttons |= other.buttons;
    }
}

#[cfg(windows)]
pub(crate) use imp::dispatch_key;
#[cfg(windows)]
pub use imp::GamepadPoller;

#[cfg(windows)]
mod imp {
    use super::{resolve_key_event, GamepadState, KeyAction};
    use crate::interop::delegates::gamepad_event_handler;
    use crate::interop::win_rt::{factory, to_abi};
    use crate::interop::{
        EventRegistrationToken, GamepadButtons, ICoreWindowEventArgs, IGamepadStatics,
        IKeyEventArgs,
    };
    use crate::uwp_log;
    use ferroui_base::input::raw::{RawKeyEventArgs, RawKeyEventType};
    use ferroui_base::input::{IInputDevice, IKeyboardDevice, RawInputModifiers};
    use ferroui_base::{FerroLocator, LocatorExtensions};
    use ferroui_controls::platform::ITopLevelImpl;
    use ferroui_microcom::ComPtr;
    use ferroui_win32::SwapChainTopLevelImpl;
    use std::rc::Rc;
    use std::sync::{Arc, OnceLock};
    use std::time::Instant;

    // Verify that the cross-platform bitmask constants match the generated WinRT enum.
    const _: () = {
        assert!(GamepadState::MENU == GamepadButtons::Menu.0 as u32);
        assert!(GamepadState::VIEW == GamepadButtons::View.0 as u32);
        assert!(GamepadState::A == GamepadButtons::A.0 as u32);
        assert!(GamepadState::B == GamepadButtons::B.0 as u32);
        assert!(GamepadState::X == GamepadButtons::X.0 as u32);
        assert!(GamepadState::Y == GamepadButtons::Y.0 as u32);
        assert!(GamepadState::DPAD_UP == GamepadButtons::DPadUp.0 as u32);
        assert!(GamepadState::DPAD_DOWN == GamepadButtons::DPadDown.0 as u32);
        assert!(GamepadState::DPAD_LEFT == GamepadButtons::DPadLeft.0 as u32);
        assert!(GamepadState::DPAD_RIGHT == GamepadButtons::DPadRight.0 as u32);
    };

    fn timestamp_ms() -> u64 {
        static START: OnceLock<Instant> = OnceLock::new();
        START.get_or_init(Instant::now).elapsed().as_millis() as u64
    }

    fn mark_handled(args: &IKeyEventArgs) {
        if let Ok(event_args) = ComPtr::from_ref(args).cast::<ICoreWindowEventArgs>() {
            let _ = event_args.set_handled(to_abi(true));
        }
    }

    /// Dispatches a `CoreWindow` `KeyDown` or `KeyUp` event into FerroUI.
    ///
    /// Returns `true` when the host should shut the application down
    /// (`GamepadView` on `KeyDown`).
    pub(crate) fn dispatch_key(
        down: bool,
        args: Option<&IKeyEventArgs>,
        top_level_impl: Option<&SwapChainTopLevelImpl>,
    ) -> bool {
        let Some(args) = args else {
            return false;
        };
        let Ok(virtual_key) = args.virtual_key() else {
            return false;
        };
        let status = args.key_status().ok();
        let (scan_code, extended) = status.map_or((0, false), |status| {
            (status.scan_code, status.is_extended_key != 0)
        });

        match resolve_key_event(virtual_key.0, scan_code, extended) {
            KeyAction::Shutdown => {
                mark_handled(args);
                if down {
                    uwp_log::info("GamepadView pressed: shutting down");
                    return true;
                }
                false
            }
            KeyAction::Ignore => false,
            KeyAction::Framework {
                key,
                physical_key,
                device_type,
            } => {
                let Some(top_level_impl) = top_level_impl else {
                    return false;
                };
                let (Some(input), Some(input_root)) =
                    (top_level_impl.input(), top_level_impl.input_root())
                else {
                    return false;
                };
                let Some(keyboard): Option<Rc<dyn IKeyboardDevice>> =
                    FerroLocator::current().get_service::<dyn IKeyboardDevice>()
                else {
                    return false;
                };
                let keyboard_device: Rc<dyn IInputDevice> = keyboard;
                let event_type = if down {
                    RawKeyEventType::KeyDown
                } else {
                    RawKeyEventType::KeyUp
                };
                let raw_args = Rc::new(RawKeyEventArgs::new(
                    keyboard_device,
                    timestamp_ms(),
                    input_root,
                    event_type,
                    key,
                    RawInputModifiers::NONE,
                    physical_key,
                    None,
                    device_type,
                ));
                input(raw_args.clone());
                if raw_args.handled() {
                    mark_handled(args);
                }
                false
            }
        }
    }

    /// Reads connected gamepads via `Windows.Gaming.Input.Gamepad` and
    /// optionally subscribes to `GamepadAdded` / `GamepadRemoved` so callers
    /// can start or stop polling as controllers connect and disconnect.
    ///
    /// `Gamepad.Gamepads` fills in a moment after launch; a poll before then
    /// answers `None`.
    pub struct GamepadPoller {
        statics: Option<ComPtr<IGamepadStatics>>,
        added_token: Option<EventRegistrationToken>,
        removed_token: Option<EventRegistrationToken>,
    }

    impl GamepadPoller {
        pub fn new() -> GamepadPoller {
            let statics = factory::<IGamepadStatics>("Windows.Gaming.Input.Gamepad")
                .map_err(|error| {
                    uwp_log::warn(&format!(
                        "Windows.Gaming.Input.Gamepad is not available: {error}"
                    ))
                })
                .ok();
            GamepadPoller {
                statics,
                added_token: None,
                removed_token: None,
            }
        }

        /// Creates a poller and invokes `on_changed` whenever a gamepad is
        /// added or removed. The callback may run on a system thread-pool
        /// thread; post to the UI dispatcher if updating UI state.
        pub fn with_change_callback(
            on_changed: impl Fn() + Send + Sync + 'static,
        ) -> GamepadPoller {
            let mut poller = Self::new();
            let Some(statics) = poller.statics.as_ref() else {
                return poller;
            };
            let on_changed = Arc::new(on_changed);
            let added_cb = on_changed.clone();
            match statics.add_gamepad_added(Some(&gamepad_event_handler(move |_, _| {
                added_cb();
            }))) {
                Ok(token) => poller.added_token = Some(token),
                Err(error) => {
                    uwp_log::warn(&format!("Gamepad.add_GamepadAdded failed: {error}"));
                }
            }
            match statics.add_gamepad_removed(Some(&gamepad_event_handler(move |_, _| {
                on_changed();
            }))) {
                Ok(token) => poller.removed_token = Some(token),
                Err(error) => {
                    uwp_log::warn(&format!("Gamepad.add_GamepadRemoved failed: {error}"));
                }
            }
            poller
        }

        /// The number of gamepads the system knows.
        pub fn count(&self) -> u32 {
            self.statics
                .as_ref()
                .and_then(|statics| statics.gamepads().ok().flatten())
                .and_then(|gamepads| gamepads.size().ok())
                .unwrap_or(0)
        }

        /// The combined current reading of all connected gamepads (`None` when
        /// no gamepad is connected or readable).
        pub fn poll(&self) -> Option<GamepadState> {
            let gamepads = self.statics.as_ref()?.gamepads().ok().flatten()?;
            let count = gamepads.size().ok()?;
            if count == 0 {
                return None;
            }
            let mut combined: Option<GamepadState> = None;
            for index in 0..count {
                let Ok(Some(gamepad)) = gamepads.get_at(index) else {
                    continue;
                };
                let Ok(reading) = gamepad.get_current_reading() else {
                    continue;
                };
                let state = GamepadState {
                    buttons: reading.buttons.0 as u32,
                    left_trigger: reading.left_trigger,
                    right_trigger: reading.right_trigger,
                    left_thumbstick: (reading.left_thumbstick_x, reading.left_thumbstick_y),
                    right_thumbstick: (reading.right_thumbstick_x, reading.right_thumbstick_y),
                };
                combined = Some(match combined {
                    None => state,
                    Some(mut existing) => {
                        existing.merge_buttons(&state);
                        existing
                    }
                });
            }
            combined
        }
    }

    impl Drop for GamepadPoller {
        fn drop(&mut self) {
            let Some(statics) = self.statics.as_ref() else {
                return;
            };
            if let Some(token) = self.added_token.take() {
                if let Err(error) = statics.remove_gamepad_added(token) {
                    uwp_log::warn(&format!("Gamepad.remove_GamepadAdded failed: {error}"));
                }
            }
            if let Some(token) = self.removed_token.take() {
                if let Err(error) = statics.remove_gamepad_removed(token) {
                    uwp_log::warn(&format!("Gamepad.remove_GamepadRemoved failed: {error}"));
                }
            }
        }
    }

    impl Default for GamepadPoller {
        fn default() -> Self {
            Self::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::virtual_keys::*;
    use super::*;

    #[test]
    fn the_d_pad_left_stick_a_and_b_become_the_keys_of_xy_focus() {
        assert_eq!(Some(Key::Up), gamepad_key(GAMEPAD_DPAD_UP));
        assert_eq!(Some(Key::Down), gamepad_key(GAMEPAD_DPAD_DOWN));
        assert_eq!(Some(Key::Left), gamepad_key(GAMEPAD_DPAD_LEFT));
        assert_eq!(Some(Key::Right), gamepad_key(GAMEPAD_DPAD_RIGHT));
        assert_eq!(Some(Key::Up), gamepad_key(GAMEPAD_LEFT_THUMBSTICK_UP));
        assert_eq!(Some(Key::Down), gamepad_key(GAMEPAD_LEFT_THUMBSTICK_DOWN));
        assert_eq!(Some(Key::Left), gamepad_key(GAMEPAD_LEFT_THUMBSTICK_LEFT));
        assert_eq!(Some(Key::Right), gamepad_key(GAMEPAD_LEFT_THUMBSTICK_RIGHT));
        assert_eq!(Some(Key::Enter), gamepad_key(GAMEPAD_A));
        assert_eq!(Some(Key::Escape), gamepad_key(GAMEPAD_B));
        // The View button closes the application; the others are not mapped.
        assert_eq!(None, gamepad_key(GAMEPAD_VIEW));
        assert_eq!(None, gamepad_key(GAMEPAD_MENU));
        assert_eq!(None, gamepad_key(GAMEPAD_X));
        assert_eq!(None, gamepad_key(GAMEPAD_Y));
        assert_eq!(None, gamepad_key(0x41));
    }

    #[test]
    fn resolve_key_event_classifies_gamepad_view_and_keyboard_keys() {
        assert_eq!(KeyAction::Shutdown, resolve_key_event(GAMEPAD_VIEW, 0, false));
        assert_eq!(
            KeyAction::Framework {
                key: Key::Up,
                physical_key: PhysicalKey::None,
                device_type: KeyDeviceType::Gamepad,
            },
            resolve_key_event(GAMEPAD_DPAD_UP, 0, false)
        );
        assert_eq!(
            KeyAction::Framework {
                key: Key::Right,
                physical_key: PhysicalKey::None,
                device_type: KeyDeviceType::Gamepad,
            },
            resolve_key_event(GAMEPAD_LEFT_THUMBSTICK_RIGHT, 0, false)
        );
        assert_eq!(
            KeyAction::Framework {
                key: Key::Enter,
                physical_key: PhysicalKey::None,
                device_type: KeyDeviceType::Gamepad,
            },
            resolve_key_event(GAMEPAD_A, 0, false)
        );
        assert_eq!(
            KeyAction::Framework {
                key: Key::Escape,
                physical_key: PhysicalKey::None,
                device_type: KeyDeviceType::Gamepad,
            },
            resolve_key_event(GAMEPAD_B, 0, false)
        );
        assert_eq!(KeyAction::Ignore, resolve_key_event(GAMEPAD_X, 0, false));
        assert_eq!(KeyAction::Ignore, resolve_key_event(GAMEPAD_Y, 0, false));
        assert_eq!(KeyAction::Ignore, resolve_key_event(GAMEPAD_MENU, 0, false));
        assert_eq!(KeyAction::Ignore, resolve_key_event(0, 0, false));

        match resolve_key_event(0x0D, 0x1C, false) {
            KeyAction::Framework {
                key,
                device_type,
                ..
            } => {
                assert_eq!(Key::Enter, key);
                assert_eq!(KeyDeviceType::Keyboard, device_type);
            }
            other => panic!("expected Framework for keyboard Enter, got {other:?}"),
        }
    }

    #[test]
    fn the_virtual_keys_of_the_gamepad() {
        assert!(is_gamepad_virtual_key(GAMEPAD_A));
        assert!(is_gamepad_virtual_key(GAMEPAD_LEFT_THUMBSTICK_UP));
        assert!(is_gamepad_virtual_key(218));
        assert!(!is_gamepad_virtual_key(194));
        assert!(!is_gamepad_virtual_key(0x0D));
    }

    #[test]
    fn the_key_data_is_the_l_param_of_a_key_message() {
        assert_eq!(0x001E_0000, encode_key_data(0x1E, false));
        assert_eq!(0x011C_0000, encode_key_data(0x1C, true));
        assert_eq!(0x0034_0000, encode_key_data(0xE034, false));
    }

    #[test]
    fn the_keys_of_the_keyboard_go_through_the_tables_of_the_windows_backend() {
        assert_eq!(Key::Enter, keyboard_key(0x0D, 0x1C, false));
        assert_eq!(Key::Escape, keyboard_key(0x1B, 0x01, false));
        assert_eq!(Key::Up, keyboard_key(0x26, 0x48, true));
        assert_eq!(Key::A, keyboard_key(0x41, 0x1E, false));
    }

    #[test]
    fn gamepad_state_checks_and_merges_buttons() {
        let mut first = GamepadState {
            buttons: GamepadState::A | GamepadState::DPAD_UP,
            ..Default::default()
        };
        assert!(first.is_pressed(GamepadState::A));
        assert!(first.is_pressed(GamepadState::DPAD_UP));
        assert!(!first.is_pressed(GamepadState::B));
        assert!(!first.is_pressed(0));

        let second = GamepadState {
            buttons: GamepadState::X | GamepadState::MENU,
            ..Default::default()
        };
        first.merge_buttons(&second);
        assert!(first.is_pressed(GamepadState::A));
        assert!(first.is_pressed(GamepadState::DPAD_UP));
        assert!(first.is_pressed(GamepadState::X));
        assert!(first.is_pressed(GamepadState::MENU));
        assert!(!first.is_pressed(GamepadState::Y));
    }
}
