//! The input of the window: in this milestone the keys of the `CoreWindow`
//! are logged, and the gamepads can be read, but nothing reaches the
//! framework yet (docs/porting/uwp-xbox.md, section 3.6).
//!
//! **How milestone 2 feeds the framework.** On an Xbox the controller
//! arrives twice: as the keys of the window (`CoreWindow.KeyDown` and
//! `KeyUp`, with the gamepad's virtual keys, `GamepadA` and the others) and
//! as the readings of `Windows.Gaming.Input.Gamepad`. The keys are what the
//! framework takes: each becomes a `RawKeyEventArgs` with
//! `KeyDeviceType::Gamepad`, sent to the input of the top-level
//! (`SwapChainTopLevelImpl::input`) with its input root, as the WinUI panel
//! sends its keys. A key of the gamepad device is what XY focus navigation
//! acts on: its default modes are gamepad and remote
//! (`XYFocus::navigation_modes_property`), so the D-pad moves the focus
//! between the buttons with no code of the application. The keys:
//!
//! | Gamepad | Virtual key | Framework key |
//! | --- | --- | --- |
//! | D-pad up, down, left, right | `GamepadDPadUp` ... | `Key::Up`, `Down`, `Left`, `Right` |
//! | A | `GamepadA` | `Key::Enter` (presses the focused button) |
//! | B | `GamepadB` | `Key::Escape` |
//! | View | `GamepadView` | none: the host closes the application |
//!
//! [`gamepad_key`] is that table. A key of the keyboard goes through the
//! tables of the Windows backend as the WinUI panel's do
//! (`WinUIKeyInterop::resolve`): the virtual key and the scan code packed
//! as the `lParam` of a key message, read by `KeyInterop`, with no call of
//! `MapVirtualKey` or `ToUnicodeEx` of user32 (`keyboard_key`). B also
//! raises `SystemNavigationManager.BackRequested`, which the host marks as
//! handled, so that the system never navigates away on it.

use ferroui_base::input::Key;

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
}

/// The key of the framework a virtual key of the gamepad becomes (the
/// table of the module); `None` for the keys the framework does not get
/// (the View button closes the application) and for every other key.
pub fn gamepad_key(virtual_key: i32) -> Option<Key> {
    use virtual_keys::*;
    Some(match virtual_key {
        GAMEPAD_DPAD_UP => Key::Up,
        GAMEPAD_DPAD_DOWN => Key::Down,
        GAMEPAD_DPAD_LEFT => Key::Left,
        GAMEPAD_DPAD_RIGHT => Key::Right,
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

#[cfg(windows)]
pub(crate) use imp::log_key;
#[cfg(windows)]
pub use imp::{GamepadPoller, GamepadState};

#[cfg(windows)]
mod imp {
    use super::{gamepad_key, is_gamepad_virtual_key, keyboard_key};
    use crate::interop::win_rt::factory;
    use crate::interop::{GamepadButtons, IGamepadStatics, IKeyEventArgs};
    use crate::uwp_log;
    use ferroui_microcom::ComPtr;

    /// Logs a key of the window: its virtual key and the key of the
    /// framework it will become in milestone 2.
    pub(crate) fn log_key(down: bool, args: Option<&IKeyEventArgs>) {
        let Some(args) = args else {
            return;
        };
        let Ok(virtual_key) = args.virtual_key() else {
            return;
        };
        let status = args.key_status().ok();
        let (scan_code, extended, repeat) = status.map_or((0, false, 0), |status| {
            (
                status.scan_code,
                status.is_extended_key != 0,
                status.repeat_count,
            )
        });
        let mapped = if is_gamepad_virtual_key(virtual_key.0) {
            match gamepad_key(virtual_key.0) {
                Some(key) => format!("{key:?} (gamepad)"),
                None => "none (gamepad)".to_owned(),
            }
        } else {
            format!(
                "{:?} (keyboard)",
                keyboard_key(virtual_key.0, scan_code, extended)
            )
        };
        uwp_log::info(&format!(
            "{} {virtual_key:?} ({}) scan 0x{scan_code:02X} repeat {repeat}: {mapped}",
            if down { "KeyDown" } else { "KeyUp" },
            virtual_key.0
        ));
    }

    /// The state of a gamepad: its buttons and its sticks and triggers.
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct GamepadState {
        /// `Windows.Gaming.Input.GamepadButtons`.
        pub buttons: u32,
        pub left_trigger: f64,
        pub right_trigger: f64,
        pub left_thumbstick: (f64, f64),
        pub right_thumbstick: (f64, f64),
    }

    impl GamepadState {
        pub const A: u32 = GamepadButtons::A.0 as u32;
        pub const B: u32 = GamepadButtons::B.0 as u32;
        pub const X: u32 = GamepadButtons::X.0 as u32;
        pub const Y: u32 = GamepadButtons::Y.0 as u32;
        pub const VIEW: u32 = GamepadButtons::View.0 as u32;
        pub const MENU: u32 = GamepadButtons::Menu.0 as u32;
        pub const DPAD_UP: u32 = GamepadButtons::DPadUp.0 as u32;
        pub const DPAD_DOWN: u32 = GamepadButtons::DPadDown.0 as u32;
        pub const DPAD_LEFT: u32 = GamepadButtons::DPadLeft.0 as u32;
        pub const DPAD_RIGHT: u32 = GamepadButtons::DPadRight.0 as u32;

        pub fn is_pressed(&self, button: u32) -> bool {
            self.buttons & button == button
        }
    }

    /// Reads the first gamepad of `Windows.Gaming.Input` (the stub of
    /// milestone 2: nothing polls it yet). `Gamepad.Gamepads` fills in a
    /// moment after the start; a poll before then answers `None`.
    pub struct GamepadPoller {
        statics: Option<ComPtr<IGamepadStatics>>,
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
            GamepadPoller { statics }
        }

        /// The number of gamepads the system knows.
        pub fn count(&self) -> u32 {
            self.statics
                .as_ref()
                .and_then(|statics| statics.gamepads().ok().flatten())
                .and_then(|gamepads| gamepads.size().ok())
                .unwrap_or(0)
        }

        /// The current reading of the first gamepad.
        pub fn poll(&self) -> Option<GamepadState> {
            let gamepads = self.statics.as_ref()?.gamepads().ok().flatten()?;
            if gamepads.size().ok()? == 0 {
                return None;
            }
            let gamepad = gamepads.get_at(0).ok().flatten()?;
            let reading = gamepad.get_current_reading().ok()?;
            Some(GamepadState {
                buttons: reading.buttons.0 as u32,
                left_trigger: reading.left_trigger,
                right_trigger: reading.right_trigger,
                left_thumbstick: (reading.left_thumbstick_x, reading.left_thumbstick_y),
                right_thumbstick: (reading.right_thumbstick_x, reading.right_thumbstick_y),
            })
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
    fn the_d_pad_a_and_b_become_the_keys_of_xy_focus() {
        assert_eq!(Some(Key::Up), gamepad_key(GAMEPAD_DPAD_UP));
        assert_eq!(Some(Key::Down), gamepad_key(GAMEPAD_DPAD_DOWN));
        assert_eq!(Some(Key::Left), gamepad_key(GAMEPAD_DPAD_LEFT));
        assert_eq!(Some(Key::Right), gamepad_key(GAMEPAD_DPAD_RIGHT));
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
    fn the_virtual_keys_of_the_gamepad() {
        assert!(is_gamepad_virtual_key(GAMEPAD_A));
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
}
