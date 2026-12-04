//! Raw gamepad snapshots and motor levels shared by hosts and views.

bitflags::bitflags! {
    /// Standard gamepad buttons. Triggers are reported separately as axes.
    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
    pub struct GamepadButtons: u32 {
        const MENU = 0x0001;
        const VIEW = 0x0002;
        const A = 0x0004;
        const B = 0x0008;
        const X = 0x0010;
        const Y = 0x0020;
        const DPAD_UP = 0x0040;
        const DPAD_DOWN = 0x0080;
        const DPAD_LEFT = 0x0100;
        const DPAD_RIGHT = 0x0200;
        const LEFT_SHOULDER = 0x0400;
        const RIGHT_SHOULDER = 0x0800;
        const LEFT_STICK = 0x1000;
        const RIGHT_STICK = 0x2000;
    }
}

/// The input of one connected controller, before application dead zones.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GamepadState {
    /// Index within the current controller list. Hotplug may reassign indices.
    pub index: usize,
    pub count: usize,
    /// Timestamp in the input source's clock.
    pub timestamp: u64,
    pub buttons: GamepadButtons,
    /// X rightwards, Y upwards, each from −1 to 1.
    pub left_stick: [f64; 2],
    pub right_stick: [f64; 2],
    /// Pressure from 0 to 1.
    pub left_trigger: f64,
    pub right_trigger: f64,
}

impl GamepadState {
    /// Compare input with a previous *published* reading so slow movement
    /// accumulates across polls. The hardware timestamp is metadata.
    pub fn changed_since(&self, previous: &Self, epsilon: f64) -> bool {
        self.index != previous.index
            || self.count != previous.count
            || self.buttons != previous.buttons
            || self
                .left_stick
                .iter()
                .chain(&self.right_stick)
                .chain([&self.left_trigger, &self.right_trigger])
                .zip(
                    previous
                        .left_stick
                        .iter()
                        .chain(&previous.right_stick)
                        .chain([&previous.left_trigger, &previous.right_trigger]),
                )
                .any(|(now, old)| (now - old).abs() > epsilon)
    }
}

/// Intensity from 0 to 1 for each motor. Zero on all motors stops vibration.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GamepadMotors {
    pub left_motor: f64,
    pub right_motor: f64,
    pub left_trigger: f64,
    pub right_trigger: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_input_and_topology_changes_but_ignores_noise_and_timestamp() {
        let published = GamepadState {
            count: 1,
            ..Default::default()
        };
        let mut reading = published;
        reading.timestamp += 1;
        reading.left_stick[0] = 0.004;
        assert!(!reading.changed_since(&published, 0.005));
        reading.left_stick[0] = 0.008;
        assert!(reading.changed_since(&published, 0.005));
        for changed in [
            GamepadState {
                right_stick: [0.0, -0.5],
                ..published
            },
            GamepadState {
                left_trigger: 0.5,
                ..published
            },
            GamepadState {
                right_trigger: 0.5,
                ..published
            },
            GamepadState {
                buttons: GamepadButtons::LEFT_SHOULDER,
                ..published
            },
            GamepadState {
                index: 1,
                ..published
            },
            GamepadState {
                count: 2,
                ..published
            },
        ] {
            assert!(changed.changed_since(&published, 0.005));
        }
    }
}
