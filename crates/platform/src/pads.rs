//! Gamepads, as far as the system knows the names of their buttons.

use sdl3::gamepad::{Axis, Button as SdlButton, ButtonLabel, Gamepad};
use sdl3::joystick::JoystickId;
use sdl3::{GamepadSubsystem, Sdl};

use crate::window::Event;
use crate::{Button, Pad};

/// Pushed no farther than this, from 0 to 1, a stick rests: none returns to its exact middle.
const REST: f32 = 0.2;
/// A stick or trigger pushed so far counts as a pressed button, and back here it does not any more.
const PRESSED: [f32; 2] = [0.6, 0.4];

/// What is written on the four buttons at the right.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Labels {
    /// A below, B at the right.
    #[default]
    Letters,
    /// A at the right, B below.
    Swapped,
    /// A cross below, a circle at the right.
    Shapes,
}

/// What one has to know about a gamepad to use it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PadKind {
    pub labels: Labels,
    /// Two of them, to walk and to look.
    pub has_sticks: bool,
}

/// One that is plugged in.
struct Open {
    pad: Gamepad,
    kind: PadKind,
    /// Both sticks as they were told last.
    sticks: [[f32; 2]; 2],
    /// The side to which the left stick is pushed, and which triggers are pressed.
    pushed: Option<Pad>,
    triggers: [bool; 2],
}

pub struct Pads {
    /// `None` if the system has no way to them.
    system: Option<GamepadSubsystem>,
    open: Vec<(JoystickId, Open)>,
    /// The one that was used last.
    last: Option<JoystickId>,
}

fn place_of(button: SdlButton) -> Option<Pad> {
    Some(match button {
        SdlButton::South => Pad::South,
        SdlButton::East => Pad::East,
        SdlButton::West => Pad::West,
        SdlButton::North => Pad::North,
        SdlButton::DPadUp => Pad::Up,
        SdlButton::DPadDown => Pad::Down,
        SdlButton::DPadLeft => Pad::Left,
        SdlButton::DPadRight => Pad::Right,
        SdlButton::LeftShoulder => Pad::L1,
        SdlButton::RightShoulder => Pad::R1,
        SdlButton::LeftStick => Pad::LeftStick,
        SdlButton::RightStick => Pad::RightStick,
        SdlButton::Start => Pad::Start,
        SdlButton::Back => Pad::Select,
        _ => return None,
    })
}

/// Without the part in which it rests, and never longer than 1.
fn steady([x, y]: [f32; 2]) -> [f32; 2] {
    let length = x.hypot(y);
    if length <= REST {
        return [0.0; 2];
    }
    let share = ((length - REST) / (1.0 - REST)).min(1.0) / length;
    [x * share, y * share]
}

/// The button that a stick stands for, `before` until now.
fn side([x, y]: [f32; 2], before: Option<Pad>) -> Option<Pad> {
    let sides = [
        (Pad::StickUp, -y),
        (Pad::StickDown, y),
        (Pad::StickLeft, -x),
        (Pad::StickRight, x),
    ];
    let mut kept = sides.iter().filter(|(pad, _)| Some(*pad) == before);
    if kept.any(|(_, far)| *far > PRESSED[1]) {
        return before;
    }
    let farthest = sides.iter().max_by(|a, b| a.1.total_cmp(&b.1));
    farthest
        .filter(|(_, far)| *far > PRESSED[0])
        .map(|(pad, _)| *pad)
}

impl Pads {
    /// Gamepads that are there already are told as if they were plugged in now.
    pub fn new(sdl: &Sdl) -> (Self, Option<String>) {
        let system = sdl.gamepad();
        let reason = system.as_ref().err();
        let reason = reason.map(|error| format!("gamepads cannot be used: {error}"));
        let pads = Self {
            system: system.ok(),
            open: Vec::new(),
            last: None,
        };
        (pads, reason)
    }

    /// The gamepad that was used last, or any if none was used.
    pub fn kind(&self) -> Option<PadKind> {
        let last = self.open.iter().find(|(id, _)| Some(*id) == self.last);
        last.or(self.open.first()).map(|(_, open)| open.kind)
    }

    /// An error is a gamepad that cannot be used.
    pub fn add(&mut self, id: JoystickId) -> Result<(), String> {
        let Some(system) = &self.system else {
            return Ok(());
        };
        let pad = system.open(id);
        let pad = pad.map_err(|error| format!("a gamepad cannot be used: {error}"))?;
        let labels = match pad.button_label_for_gamepad_type(SdlButton::South) {
            ButtonLabel::B => Labels::Swapped,
            ButtonLabel::Cross => Labels::Shapes,
            _ => Labels::Letters,
        };
        let has_sticks = [Axis::LeftX, Axis::RightX]
            .iter()
            .all(|axis| pad.has_axis(*axis));
        let open = Open {
            kind: PadKind { labels, has_sticks },
            pad,
            sticks: [[0.0; 2]; 2],
            pushed: None,
            triggers: [false; 2],
        };
        self.open.retain(|(own, _)| *own != id);
        self.open.push((id, open));
        Ok(())
    }

    /// A controller whose buttons nobody knows, for the log.
    pub fn stranger(&self, id: JoystickId) -> Option<String> {
        let system = self.system.as_ref()?;
        if system.is_gamepad(id) {
            return None;
        }
        let name = system.name_for_id(id).unwrap_or_default();
        Some(format!(
            "the system does not know the buttons of the controller {name:?}, so it is not used. \
             SDL takes a description of them from the variable SDL_GAMECONTROLLERCONFIG"
        ))
    }

    /// Whether the user has lost the gamepad that was used.
    pub fn remove(&mut self, id: JoystickId) -> bool {
        self.open.retain(|(own, _)| *own != id);
        self.last.take_if(|last| *last == id).is_some()
    }

    pub fn press(&mut self, id: JoystickId, button: SdlButton, is_down: bool) -> Option<Event> {
        self.last = Some(id);
        let button = Button::Pad(place_of(button)?);
        Some(match is_down {
            true => Event::Press(button),
            false => Event::Release(button),
        })
    }

    /// What it means that a stick or trigger has moved.
    pub fn turn(&mut self, id: JoystickId, axis: Axis) -> Vec<Event> {
        let mut events = Vec::new();
        let Some((_, open)) = self.open.iter_mut().find(|(own, _)| *own == id) else {
            return events;
        };
        let at = |axis: Axis| f32::from(open.pad.axis(axis)) / f32::from(i16::MAX);
        let mut change = |button: Pad, is_down: bool| {
            let button = Button::Pad(button);
            events.push(match is_down {
                true => Event::Press(button),
                false => Event::Release(button),
            });
        };
        let number = match axis {
            Axis::TriggerLeft | Axis::TriggerRight => {
                let number = usize::from(axis == Axis::TriggerRight);
                let is_down = at(axis) > PRESSED[usize::from(open.triggers[number])];
                if std::mem::replace(&mut open.triggers[number], is_down) != is_down {
                    change([Pad::L2, Pad::R2][number], is_down);
                    self.last = Some(id);
                }
                return events;
            }
            Axis::LeftX | Axis::LeftY => 0,
            Axis::RightX | Axis::RightY => 1,
        };
        let axes = [[Axis::LeftX, Axis::LeftY], [Axis::RightX, Axis::RightY]][number];
        let to = steady(axes.map(at));
        if std::mem::replace(&mut open.sticks[number], to) == to {
            // It only trembles.
            return events;
        }
        self.last = Some(id);
        if number == 0 {
            let pushed = side(to, open.pushed);
            let before = std::mem::replace(&mut open.pushed, pushed);
            if before != pushed {
                before.into_iter().for_each(|pad| change(pad, false));
                pushed.into_iter().for_each(|pad| change(pad, true));
            }
        }
        events.push(Event::Stick {
            is_left: number == 0,
            to,
        });
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stick_rests_around_its_middle_and_reaches_its_end_everywhere() {
        assert_eq!(steady([0.1, -0.15]), [0.0; 2]);
        for angle in 0..8 {
            let (y, x) = (f32::to_radians(45.0) * angle as f32).sin_cos();
            // Many sticks do not reach the corners, others go beyond 1.
            for far in [1.0, 1.3] {
                let [a, b] = steady([x * far, y * far]);
                assert!((a.hypot(b) - 1.0).abs() < 1e-5);
                assert!((a - x).abs() < 1e-5 && (b - y).abs() < 1e-5);
            }
            // It begins softly.
            let [a, b] = steady([x * 0.21, y * 0.21]);
            assert!(a.hypot(b) < 0.02);
        }
    }

    #[test]
    fn a_stick_is_a_button_until_it_comes_well_back() {
        let mut now = None;
        let mut push = |x: f32, y: f32| {
            now = side([x, y], now);
            now
        };
        assert_eq!(push(0.0, 0.5), None);
        assert_eq!(push(0.1, 0.7), Some(Pad::StickDown));
        assert_eq!(push(0.7, 0.45), Some(Pad::StickDown));
        assert_eq!(push(0.7, 0.3), Some(Pad::StickRight));
        assert_eq!(push(0.3, 0.3), None);
        assert_eq!(push(0.0, -1.0), Some(Pad::StickUp));
    }
}
