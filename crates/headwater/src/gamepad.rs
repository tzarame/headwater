//! What a gamepad does in the game. Rules: `docs/behaviour/menu-saves.md`, 2.2. Its buttons have fixed
//! commands: those of the game, or others if it has no sticks.

use headwater_platform::{Event, Labels, Pad, PadKind};

use crate::keys::{Action, Command, Key};

/// How fast the view turns to the side and up or down if a stick is pushed to its end, and if a button
/// is held, in degrees for each second. Choices of the engine: the files of the game have only factors.
const BY_STICK: [f32; 2] = [220.0, 140.0];
const BY_BUTTON: [f32; 2] = [130.0, 90.0];

/// What a button does. Those that need another one held with Select have it in the description of
/// [`does`].
#[derive(Clone, Copy, Debug, PartialEq)]
enum Does {
    Hold(Key),
    /// Pressed again it ends.
    Toggle(Key),
    Once(Action),
    /// Turns the view to its side.
    Look,
    Menu,
    QuickLoad,
}

/// Those that can do something in the game.
const PADS: [Pad; 14] = [
    Pad::South,
    Pad::East,
    Pad::West,
    Pad::North,
    Pad::Up,
    Pad::Down,
    Pad::Left,
    Pad::Right,
    Pad::L1,
    Pad::R1,
    Pad::L2,
    Pad::R2,
    Pad::LeftStick,
    Pad::RightStick,
];

/// The letter of one of the four buttons at the right. Those with shapes count as they lie on others.
fn letter(pad: Pad, labels: Labels) -> Option<char> {
    let letters = match labels {
        Labels::Letters | Labels::Shapes => ['A', 'B', 'X', 'Y'],
        Labels::Swapped => ['B', 'A', 'Y', 'X'],
    };
    let place = [Pad::South, Pad::East, Pad::West, Pad::North]
        .iter()
        .position(|own| *own == pad)?;
    Some(letters[place])
}

/// The button with a letter.
pub fn lettered(letter: char, labels: Labels) -> Pad {
    let all = [Pad::South, Pad::East, Pad::West, Pad::North];
    let found = all
        .into_iter()
        .find(|pad| self::letter(*pad, labels) == Some(letter));
    found.unwrap_or(Pad::South)
}

/// Without sticks there are too few buttons. So some do something else while Select is held, which the
/// description leaves open: the cross chooses a weapon, R1 is the second use of the weapon, the lower
/// button crouches and the upper one runs, both until the next time, the left one switches the flashlight
/// and the right one looks through the glasses of the suit.
fn does(pad: Pad, kind: PadKind, with_select: bool) -> Option<Does> {
    use Does::{Hold, Look, Menu, Once, QuickLoad, Toggle};
    let weapon = match pad {
        Pad::Up => Some(Once(Action::Column(1))),
        Pad::Down => Some(Once(Action::Column(-1))),
        Pad::Left => Some(Once(Action::Scroll(-1))),
        Pad::Right => Some(Once(Action::Scroll(1))),
        _ => None,
    };
    Some(match pad {
        Pad::Start => Menu,
        Pad::L1 if with_select => QuickLoad,
        _ if kind.has_sticks => match pad {
            Pad::L1 => Hold(Key::Fast),
            Pad::L2 => Hold(Key::Other),
            Pad::R2 => Hold(Key::Hit),
            Pad::LeftStick => Toggle(Key::Down),
            Pad::RightStick => Hold(Key::Zoom),
            Pad::R1 => Once(Action::Swap),
            _ => match letter(pad, kind.labels) {
                Some('A') => Hold(Key::Up),
                Some('B') => Hold(Key::Reload),
                Some('X') => Hold(Key::Use),
                Some('Y') => Once(Action::Light),
                _ => return weapon,
            },
        },
        Pad::R1 if with_select => Hold(Key::Other),
        Pad::South if with_select => Toggle(Key::Down),
        Pad::North if with_select => Toggle(Key::Fast),
        Pad::West if with_select => Once(Action::Light),
        Pad::East if with_select => Hold(Key::Zoom),
        _ if with_select => return weapon,
        Pad::Up => Hold(Key::Forward),
        Pad::Down => Hold(Key::Back),
        Pad::Left => Hold(Key::Left),
        Pad::Right => Hold(Key::Right),
        Pad::South | Pad::East | Pad::West | Pad::North => Look,
        Pad::R1 => Hold(Key::Hit),
        Pad::L1 => Hold(Key::Up),
        Pad::L2 => Hold(Key::Use),
        Pad::R2 => Hold(Key::Reload),
        _ => return None,
    })
}

/// What stands on the button that does this. `say` gives the words of the game for the sticks.
pub fn name_of(
    name: &str,
    does_it: Option<Command>,
    kind: PadKind,
    say: impl Fn(&str) -> String,
) -> Option<String> {
    let stick = match name {
        "xmove" => Some("GameUI_KeyNames_LSTICK"),
        "xlook" => Some("GameUI_KeyNames_RSTICK"),
        _ => None,
    };
    if let Some(stick) = stick.filter(|_| kind.has_sticks) {
        return Some(say(stick));
    }
    let pad = PADS.into_iter().find(|pad| match does(*pad, kind, false) {
        Some(Does::Hold(key) | Does::Toggle(key)) => does_it == Some(Command::Hold(key)),
        Some(Does::Once(action)) => does_it == Some(Command::Once(action)),
        _ => false,
    })?;
    let shape = match (pad, kind.labels) {
        (Pad::South, Labels::Shapes) => "Headwater_Cross",
        (Pad::East, Labels::Shapes) => "Headwater_Circle",
        (Pad::North, Labels::Shapes) => "Headwater_Triangle",
        _ => return Some(letter(pad, kind.labels).map_or(format!("{pad:?}"), String::from)),
    };
    Some(say(shape))
}

#[derive(Default)]
pub struct Gamepad {
    down: Vec<Pad>,
    /// What each of these holds.
    held: Vec<(Pad, Key)>,
    toggled: Vec<Key>,
    /// Those that turn the view.
    looks: Vec<Pad>,
    /// Select has already done something together with another button.
    is_select_used: bool,
}

impl Gamepad {
    /// `None` if nothing happens. `speed` is what the user has chosen, 1 for the usual one.
    pub fn take(&mut self, event: Event, kind: PadKind, speed: f32) -> Option<Command> {
        let once = |action| Some(Command::Once(action));
        let rate = |to: [f32; 2], most: [f32; 2]| [0, 1].map(|n| to[n] * most[n] * speed);
        match event {
            Event::Stick { is_left: true, to } => once(Action::Walk([-to[1], -to[0]])),
            Event::Stick { to, .. } => {
                // Near its middle it aims slowly.
                let far = to[0].hypot(to[1]);
                let rate = rate(to.map(|side| side * far), BY_STICK);
                once(Action::Look {
                    rate,
                    is_button: false,
                })
            }
            Event::Press(headwater_platform::Button::Pad(pad)) => {
                self.down.push(pad);
                if pad == Pad::Select {
                    self.is_select_used = self.down.contains(&Pad::L1);
                    return self.is_select_used.then_some(Command::QuickLoad);
                }
                let with_select = self.down.contains(&Pad::Select);
                let does = does(pad, kind, with_select)?;
                self.is_select_used |= with_select;
                match does {
                    Does::Hold(key) => {
                        self.held.push((pad, key));
                        once(Action::Press(key))
                    }
                    Does::Toggle(key) => {
                        let place = self.toggled.iter().position(|own| *own == key);
                        match place.map(|place| self.toggled.remove(place)) {
                            Some(key) => once(Action::Release(key)),
                            None => {
                                self.toggled.push(key);
                                once(Action::Press(key))
                            }
                        }
                    }
                    Does::Once(action) => once(action),
                    Does::Look => {
                        self.looks.push(pad);
                        self.look(rate)
                    }
                    Does::Menu => Some(Command::Menu),
                    Does::QuickLoad => Some(Command::QuickLoad),
                }
            }
            Event::Release(headwater_platform::Button::Pad(pad)) => {
                // One that was pressed in the menu does nothing here.
                let place = self.down.iter().position(|own| *own == pad)?;
                self.down.remove(place);
                if pad == Pad::Select {
                    return (!self.is_select_used).then_some(Command::QuickSave);
                }
                let before = self.looks.len();
                self.looks.retain(|own| *own != pad);
                if self.looks.len() < before {
                    return self.look(rate);
                }
                // Whatever it would do now, it ends what it has begun.
                let place = self.held.iter().position(|(own, _)| *own == pad)?;
                let (_, key) = self.held.remove(place);
                let is_held = self.held.iter().any(|(_, own)| *own == key);
                once(Action::Release(key)).filter(|_| !is_held)
            }
            _ => None,
        }
    }

    fn look(&self, rate: impl Fn([f32; 2], [f32; 2]) -> [f32; 2]) -> Option<Command> {
        let is_on = |pad: Pad| f32::from(u8::from(self.looks.contains(&pad)));
        let to = [
            is_on(Pad::East) - is_on(Pad::West),
            is_on(Pad::South) - is_on(Pad::North),
        ];
        Some(Command::Once(Action::Look {
            rate: rate(to, BY_BUTTON),
            is_button: true,
        }))
    }
}

#[cfg(test)]
mod tests {
    use headwater_platform::Button;

    use super::*;

    struct Try(Gamepad, PadKind);

    impl Try {
        fn new(labels: Labels, has_sticks: bool) -> Self {
            Self(Gamepad::default(), PadKind { labels, has_sticks })
        }

        fn press(&mut self, pad: Pad) -> Option<Command> {
            self.0.take(Event::Press(Button::Pad(pad)), self.1, 1.0)
        }

        fn release(&mut self, pad: Pad) -> Option<Command> {
            self.0.take(Event::Release(Button::Pad(pad)), self.1, 1.0)
        }
    }

    fn on(key: Key) -> Option<Command> {
        Some(Command::Once(Action::Press(key)))
    }

    fn off(key: Key) -> Option<Command> {
        Some(Command::Once(Action::Release(key)))
    }

    #[test]
    fn a_hint_calls_a_button_what_stands_on_it() {
        let name = |command: &str, labels: Labels, has_sticks: bool| {
            let kind = PadKind { labels, has_sticks };
            let say = |key: &str| {
                key.replace("GameUI_KeyNames_", "")
                    .replace("Headwater_", "")
            };
            name_of(command, crate::keys::does(command), kind, say)
        };
        for (command, labels, own) in [
            ("+use", Labels::Letters, "X"),
            ("+jump", Labels::Letters, "A"),
            ("+jump", Labels::Swapped, "A"),
            ("+jump", Labels::Shapes, "Cross"),
            ("+speed", Labels::Letters, "L1"),
            ("+duck", Labels::Letters, "LeftStick"),
            ("phys_swap", Labels::Letters, "R1"),
            ("xmove", Labels::Letters, "LSTICK"),
        ] {
            assert_eq!(
                name(command, labels, true).as_deref(),
                Some(own),
                "{command}"
            );
        }
        assert_eq!(
            name("+forward", Labels::Letters, false).as_deref(),
            Some("Up")
        );
        assert_eq!(name("xmove", Labels::Letters, false), None);
        assert_eq!(name("no such", Labels::Letters, true), None);
    }

    #[test]
    fn letters_count_and_not_places() {
        for (labels, jump, reload, open) in [
            (Labels::Letters, Pad::South, Pad::East, Pad::West),
            (Labels::Shapes, Pad::South, Pad::East, Pad::West),
            (Labels::Swapped, Pad::East, Pad::South, Pad::North),
        ] {
            let mut test = Try::new(labels, true);
            assert_eq!(test.press(jump), on(Key::Up));
            assert_eq!(test.press(reload), on(Key::Reload));
            assert_eq!(test.press(open), on(Key::Use));
            assert_eq!(test.release(jump), off(Key::Up));
            assert_eq!(test.press(Pad::R1), Some(Command::Once(Action::Swap)));
            let light = test.press(lettered('Y', labels));
            assert_eq!(light, Some(Command::Once(Action::Light)));
            assert_eq!(test.press(Pad::RightStick), on(Key::Zoom));
            assert_eq!(test.release(Pad::RightStick), off(Key::Zoom));
            assert_eq!([lettered('A', labels), lettered('X', labels)], [jump, open]);
        }
    }

    #[test]
    fn select_saves_and_loads() {
        for has_sticks in [true, false] {
            let mut test = Try::new(Labels::Letters, has_sticks);
            assert_eq!(test.press(Pad::Select), None);
            assert_eq!(test.release(Pad::Select), Some(Command::QuickSave));
            // Whichever of the two comes first.
            test.press(Pad::Select);
            assert_eq!(test.press(Pad::L1), Some(Command::QuickLoad));
            test.release(Pad::L1);
            assert_eq!(test.release(Pad::Select), None);
            let held = test.press(Pad::L1);
            assert!(held.is_some());
            assert_eq!(test.press(Pad::Select), Some(Command::QuickLoad));
            assert_eq!(test.release(Pad::Select), None);
            assert_eq!(test.press(Pad::Start), Some(Command::Menu));
            // Pressed while the menu was open.
            assert_eq!(
                Try::new(Labels::Letters, has_sticks).release(Pad::Select),
                None
            );
        }
    }

    /// The console: nothing of the game needs more than its buttons.
    #[test]
    fn without_sticks_the_buttons_do_everything() {
        let mut test = Try::new(Labels::Swapped, false);
        assert_eq!(test.press(Pad::Up), on(Key::Forward));
        assert_eq!(test.press(Pad::Left), on(Key::Left));
        assert_eq!(test.release(Pad::Up), off(Key::Forward));
        let look = |command: Option<Command>| match command {
            Some(Command::Once(Action::Look { rate, .. })) => rate.map(f32::signum),
            other => panic!("{other:?}"),
        };
        // By place, whatever is written there.
        assert_eq!(look(test.press(Pad::East)), [1.0, 1.0]);
        assert_eq!(look(test.press(Pad::North)), [1.0, -1.0]);
        let still = Action::Look {
            rate: [0.0; 2],
            is_button: true,
        };
        test.release(Pad::East);
        assert_eq!(test.release(Pad::North), Some(Command::Once(still)));
        for (pad, key) in [
            (Pad::R1, Key::Hit),
            (Pad::L1, Key::Up),
            (Pad::L2, Key::Use),
            (Pad::R2, Key::Reload),
        ] {
            assert_eq!(test.press(pad), on(key));
            assert_eq!(test.release(pad), off(key));
        }
        // The rest together with Select, which does not save then.
        test.press(Pad::Select);
        assert_eq!(test.press(Pad::R1), on(Key::Other));
        assert_eq!(test.press(Pad::South), on(Key::Down));
        assert_eq!(test.press(Pad::North), on(Key::Fast));
        assert_eq!(test.press(Pad::West), Some(Command::Once(Action::Light)));
        assert_eq!(test.press(Pad::East), on(Key::Zoom));
        assert_eq!(test.press(Pad::Up), Some(Command::Once(Action::Column(1))));
        assert_eq!(
            test.press(Pad::Right),
            Some(Command::Once(Action::Scroll(1)))
        );
        assert_eq!(test.release(Pad::Select), None);
        // They end what they have begun, also without it.
        assert_eq!(test.release(Pad::R1), off(Key::Other));
        assert_eq!(test.release(Pad::East), off(Key::Zoom));
        assert_eq!(test.release(Pad::South), None);
        test.press(Pad::Select);
        assert_eq!(test.press(Pad::South), off(Key::Down));
    }

    #[test]
    fn sticks_walk_and_look() {
        let mut test = Try::new(Labels::Letters, true);
        let mut push = |is_left, to| test.0.take(Event::Stick { is_left, to }, test.1, 2.0);
        // Forwards and to the right.
        let walk = Some(Command::Once(Action::Walk([0.8, -0.6])));
        assert_eq!(push(true, [0.6, -0.8]), walk);
        let mut rate = |x: f32| match push(false, [x, 0.0]) {
            Some(Command::Once(Action::Look { rate, .. })) => rate[0],
            other => panic!("{other:?}"),
        };
        assert_eq!([rate(1.0), rate(0.5), rate(0.0)], [440.0, 110.0, 0.0]);
    }
}
