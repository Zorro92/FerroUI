//! B24 of the gamepad bug hunt (docs/porting/uwp-xbox-gamepad-bugs.md): a RepeatButton held with A
//! clicks once because the Xbox host drops the auto-repeat of `GamepadA`. The keyboard's Enter and
//! Space are not affected: their repeats reach the framework.

use ferroui_base::input::{Key, KeyDeviceType};
use ferroui_uwp::virtual_keys::GAMEPAD_A;
use ferroui_uwp::{resolve_key_event, KeyAction};

const VK_RETURN: i32 = 0x0D;
const VK_SPACE: i32 = 0x20;

#[test]
fn b24_keyboard_repeats_reach_the_framework() {
    for (virtual_key, scan_code, key) in [(VK_RETURN, 0x1C, Key::Enter), (VK_SPACE, 0x39, Key::Space)] {
        match resolve_key_event(virtual_key, scan_code, false, true) {
            KeyAction::Framework { key: resolved, device_type, .. } => {
                assert_eq!(key, resolved);
                assert_eq!(KeyDeviceType::Keyboard, device_type);
            }
            other => panic!("a held {key:?} is forwarded, not {other:?}"),
        }
    }
}

#[test]
#[ignore = "B24: the host drops every repeat of A, so a held A cannot repeat a RepeatButton"]
fn b24_gamepad_a_repeats_reach_the_framework() {
    assert!(matches!(resolve_key_event(GAMEPAD_A, 0, false, true), KeyAction::Framework { .. }));
}
