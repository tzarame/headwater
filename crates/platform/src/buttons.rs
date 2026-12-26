use sdl3::keyboard::Scancode;

/// Something that one can press: a key by its place on the keyboard, so that it works in every
/// language, or a part of the mouse or of a gamepad.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Button {
    Key(Scancode),
    /// 1 left, 2 right, 3 middle, then those at the side.
    Mouse(u8),
    /// One step of the wheel. It is never held.
    WheelUp,
    WheelDown,
    Pad(Pad),
}

/// A button of a gamepad by its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pad {
    // The four at the right. What is written on them is another matter.
    South,
    East,
    West,
    North,
    // The cross at the left.
    Up,
    Down,
    Left,
    Right,
    // Those at the back: 1 above, 2 below.
    L1,
    R1,
    L2,
    R2,
    LeftStick,
    RightStick,
    Start,
    Select,
    // The left stick pushed to a side. In the game it does more than a button.
    StickUp,
    StickDown,
    StickLeft,
    StickRight,
}

const WHEEL: [(&str, Button); 2] = [
    ("Wheel up", Button::WheelUp),
    ("Wheel down", Button::WheelDown),
];
const MOUSE: &str = "Mouse ";

/// What the files of the game call keys, where the system has another name for them
/// (`docs/behaviour/menu-saves.md`, 2.2).
const OF_THE_GAME: [(&str, Button); 11] = [
    ("CTRL", Button::Key(Scancode::LCtrl)),
    ("SHIFT", Button::Key(Scancode::LShift)),
    ("ALT", Button::Key(Scancode::LAlt)),
    ("ENTER", Button::Key(Scancode::Return)),
    ("MOUSE1", Button::Mouse(1)),
    ("MOUSE2", Button::Mouse(2)),
    ("MOUSE3", Button::Mouse(3)),
    ("MOUSE4", Button::Mouse(4)),
    ("MOUSE5", Button::Mouse(5)),
    ("MWHEELUP", Button::WheelUp),
    ("MWHEELDOWN", Button::WheelDown),
];

impl Button {
    /// The name for the user and for the settings, as the system has it.
    pub fn name(self) -> String {
        match self {
            Self::Key(place) => place.name().to_owned(),
            Self::Mouse(number) => format!("{MOUSE}{number}"),
            Self::WheelUp => WHEEL[0].0.to_owned(),
            Self::WheelDown => WHEEL[1].0.to_owned(),
            // Nobody can give these another command yet, so the settings do not name them.
            Self::Pad(pad) => format!("{pad:?}"),
        }
    }

    /// The button with such a name, in any case of letters.
    pub fn named(name: &str) -> Option<Self> {
        let known = WHEEL.iter().chain(&OF_THE_GAME);
        let known = known
            .copied()
            .find(|(own, _)| own.eq_ignore_ascii_case(name));
        let mouse = || {
            let (start, number) = name.split_at_checked(MOUSE.len())?;
            let number = number.parse().ok()?;
            let is_mouse = start.eq_ignore_ascii_case(MOUSE) && (1..=5).contains(&number);
            is_mouse.then_some(Self::Mouse(number))
        };
        let key = || Scancode::from_name(name).map(Self::Key);
        known.map(|(_, button)| button).or_else(mouse).or_else(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_leads_back_to_its_button() {
        use Scancode::{E, F6, LCtrl, Space, Up};
        let keys = [E, F6, LCtrl, Space, Up, Scancode::Grave].map(Button::Key);
        let others = [1, 2, 3, 5].map(Button::Mouse);
        for button in keys.into_iter().chain(others).chain(WHEEL.map(|(_, b)| b)) {
            assert_eq!(Button::named(&button.name()), Some(button));
        }
        // As in `cfg/config_default.cfg`.
        for (name, button) in [
            ("w", Button::Key(Scancode::W)),
            ("SPACE", Button::Key(Space)),
            ("CTRL", Button::Key(LCtrl)),
            ("`", Button::Key(Scancode::Grave)),
            ("6", Button::Key(Scancode::_6)),
            ("PAUSE", Button::Key(Scancode::Pause)),
            ("ESCAPE", Button::Key(Scancode::Escape)),
            ("NUMLOCK", Button::Key(Scancode::NumLockClear)),
            ("MWHEELUP", Button::WheelUp),
            ("MOUSE2", Button::Mouse(2)),
        ] {
            assert_eq!(Button::named(name), Some(button), "{name}");
        }
        for name in ["", "Mouse 9", "Mouse", "no such key", "W\0"] {
            assert_eq!(Button::named(name), None, "{name}");
        }
    }
}
