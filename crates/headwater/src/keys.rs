//! What keys and the mouse do in the game, and how the user changes that. For gamepads see `gamepad`.
//! Rules: `docs/behaviour/menu-saves.md`, 2.2.

use headwater_files::Game;
use headwater_formats::keyvalues::{Pair, Value};
use headwater_platform::{Button, Event, PadKind, Scancode};

use crate::gamepad::Gamepad;

const DEFAULTS: &str = "cfg/config_default.cfg";
/// The order of commands for the user, and keys of their names.
const LIST: &str = "scripts/kb_act.lst";
const LARGEST_FILE: u64 = 64 << 10;
/// No game knows this command.
const REPORT: &str = "report";

/// No command has more keys than this.
const MOST_KEYS: usize = 2;
/// Opens the menu, whatever the user chooses.
const MENU: Button = Button::Key(Scancode::Escape);
/// For developers. Any command can take it away.
const FLY: Button = Button::Key(Scancode::V);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Press(Key),
    Release(Key),
    /// No key counts as held any more.
    ReleaseAll,
    /// The mouse moved: to the right, down.
    Turn([f32; 2]),
    /// So many columns along the list of weapons, from 0.
    Slot(u32),
    /// So many weapons further in the list, back below 0.
    Scroll(i32),
    /// To the gravity gun, or back from it.
    Swap,
    /// The flashlight, or the lamp of what the player drives.
    Light,
    /// To the squad.
    Command,
    /// The same for the columns that have a weapon.
    Column(i32),
    /// Forwards and to the left, no farther than 1. Added to the keys.
    Walk([f32; 2]),
    /// The view goes on turning to the right and down, in degrees for each second. A button cannot be
    /// pushed a little, so there it begins slowly.
    Look {
        rate: [f32; 2],
        is_button: bool,
    },
}

/// What somebody can hold down, named after what it does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Forward,
    Back,
    Left,
    Right,
    /// Jump, or fly up.
    Up,
    /// Crouch, or fly down.
    Down,
    Fast,
    /// Opens doors, presses buttons, lifts things and puts them down.
    Use,
    FlyMode,
    /// Throws what the hands hold, strikes and shoots.
    Hit,
    /// What else the weapon can do.
    Other,
    Reload,
    /// Looks through the glasses of the suit.
    Zoom,
}

/// Something that a button does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Hold(Key),
    Once(Action),
    Menu,
    QuickSave,
    QuickLoad,
    Report,
}

/// What the files of the game call a command, what it does, and for a game that does not tell its
/// usual key and the key of its name.
const COMMANDS: [(&str, Command, &str, &str); 27] = [
    (
        "+forward",
        Command::Hold(Key::Forward),
        "W",
        "Valve_Move_Forward",
    ),
    ("+back", Command::Hold(Key::Back), "S", "Valve_Move_Back"),
    (
        "+moveleft",
        Command::Hold(Key::Left),
        "A",
        "Valve_Move_Left",
    ),
    (
        "+moveright",
        Command::Hold(Key::Right),
        "D",
        "Valve_Move_Right",
    ),
    ("+speed", Command::Hold(Key::Fast), "SHIFT", "Valve_Sprint"),
    ("+jump", Command::Hold(Key::Up), "SPACE", "Valve_Jump"),
    ("+duck", Command::Hold(Key::Down), "CTRL", "Valve_Duck"),
    (
        "+attack",
        Command::Hold(Key::Hit),
        "MOUSE1",
        "Valve_Primary_Attack",
    ),
    (
        "+attack2",
        Command::Hold(Key::Other),
        "MOUSE2",
        "Valve_Secondary_Attack",
    ),
    (
        "+reload",
        Command::Hold(Key::Reload),
        "R",
        "Valve_Reload_Weapon",
    ),
    ("+use", Command::Hold(Key::Use), "E", "Valve_Use_Items"),
    (
        "slot1",
        Command::Once(Action::Slot(0)),
        "1",
        "Valve_Weapon_Category_1",
    ),
    (
        "slot2",
        Command::Once(Action::Slot(1)),
        "2",
        "Valve_Weapon_Category_2",
    ),
    (
        "slot3",
        Command::Once(Action::Slot(2)),
        "3",
        "Valve_Weapon_Category_3",
    ),
    (
        "slot4",
        Command::Once(Action::Slot(3)),
        "4",
        "Valve_Weapon_Category_4",
    ),
    (
        "slot5",
        Command::Once(Action::Slot(4)),
        "5",
        "Valve_Weapon_Category_5",
    ),
    (
        "slot6",
        Command::Once(Action::Slot(5)),
        "6",
        "Valve_Weapon_Category_6",
    ),
    (
        "invnext",
        Command::Once(Action::Scroll(1)),
        "MWHEELDOWN",
        "Valve_Next_Weapon",
    ),
    (
        "invprev",
        Command::Once(Action::Scroll(-1)),
        "MWHEELUP",
        "Valve_Previous_Weapon",
    ),
    (
        "phys_swap",
        Command::Once(Action::Swap),
        "G",
        "Valve_Gravity_Gun",
    ),
    (
        "impulse 100",
        Command::Once(Action::Light),
        "F",
        "Valve_Flashlight",
    ),
    (
        "impulse 50",
        Command::Once(Action::Command),
        "C",
        "Valve_Commander_Mode",
    ),
    ("+zoom", Command::Hold(Key::Zoom), "Z", "Valve_Suit_Zoom"),
    ("save quick", Command::QuickSave, "F6", "Valve_Quick_Save"),
    ("load quick", Command::QuickLoad, "F9", "Valve_Quick_Load"),
    ("pause", Command::Menu, "PAUSE", "Valve_Pause_Game"),
    (REPORT, Command::Report, "F8", "Headwater_ReportKey"),
];

/// Number of a command in the list above.
fn number(name: &str) -> Option<usize> {
    let mut names = COMMANDS.iter().map(|(name, ..)| *name);
    names.position(|own| own.eq_ignore_ascii_case(name.trim()))
}

/// What the command with this name does. `None` for one that the engine does not have.
pub fn does(name: &str) -> Option<Command> {
    number(name).map(|number| COMMANDS[number].1)
}

/// The commands in the order in which the game shows them, with keys of their names. Those that the
/// engine does not have are left out.
pub fn list(game: &Game) -> Vec<(usize, String)> {
    let text = game.load(LIST, LARGEST_FILE);
    let text = String::from_utf8_lossy(&text.unwrap_or_default()).into_owned();
    let mut list: Vec<(usize, String)> = Vec::new();
    for line in text.lines() {
        if let [command, title, ..] = &words(line)[..]
            && let Some(number) = number(command)
            && !list.iter().any(|(own, _)| *own == number)
        {
            list.push((number, title.clone()));
        }
    }
    for (number, (.., title)) in COMMANDS.iter().enumerate() {
        if !list.iter().any(|(own, _)| *own == number) {
            list.push((number, (*title).to_owned()));
        }
    }
    list
}

/// Which button does what: a button does only one thing.
#[derive(Clone, Debug, PartialEq)]
pub struct Bindings(Vec<(Button, usize)>);

impl Bindings {
    /// Those of the engine.
    pub fn usual() -> Self {
        let mut usual = Self(Vec::new());
        for (number, (_, _, key, _)) in COMMANDS.iter().enumerate() {
            let button = Button::named(key).expect("the engine knows its own keys");
            usual.give(button, number);
        }
        usual
    }

    /// Those that the game has before anybody changes them.
    pub fn of_the_game(game: &Game) -> Result<Self, String> {
        match game.load(DEFAULTS, LARGEST_FILE) {
            Ok(text) => Ok(Self::read_lines(&String::from_utf8_lossy(&text))),
            Err(reason) => Err(format!("{DEFAULTS}: {reason}; the usual keys are used")),
        }
    }

    /// Only lines `bind "key" "command"` count. Nothing in the file is ever run.
    fn read_lines(text: &str) -> Self {
        let mut own = Self(Vec::new());
        for line in text.lines() {
            let mut words = words(line).into_iter();
            if let (Some(first), Some(key), Some(command)) =
                (words.next(), words.next(), words.next())
                && first.eq_ignore_ascii_case("bind")
                && let (Some(button), Some(number)) = (Button::named(&key), number(&command))
            {
                own.give(button, number);
            }
        }
        if own.0.is_empty() {
            return Self::usual();
        }
        let number = number(REPORT).expect("it is in the list");
        let (_, _, key, _) = COMMANDS[number];
        let button = Button::named(key).expect("the engine knows its own keys");
        if own.command(button).is_none() && own.buttons(number).next().is_none() {
            own.give(button, number);
        }
        own
    }

    /// Those of the settings, a block of pairs `command`, `key`. A command that is not there keeps
    /// its key of `usual`, unless another one has it now.
    pub fn read(pairs: &[Pair], usual: &Self) -> Self {
        let mut own = Self(Vec::new());
        let mut named = Vec::new();
        for pair in pairs {
            let (Some(number), Value::Text(key)) = (number(&pair.key), &pair.value) else {
                continue;
            };
            named.push(number);
            if let Some(button) = Button::named(key) {
                own.give(button, number);
            }
        }
        for (button, number) in &usual.0 {
            if !named.contains(number) && !own.0.iter().any(|(taken, _)| taken == button) {
                own.give(*button, *number);
            }
        }
        own
    }

    /// What [`Self::read`] reads.
    pub fn write(&self) -> Vec<Pair> {
        let mut pairs = Vec::new();
        for (number, (name, ..)) in COMMANDS.iter().enumerate() {
            let before = pairs.len();
            let own = self.buttons(number);
            pairs.extend(own.map(|button| Pair::text(name, button.name())));
            if pairs.len() == before {
                pairs.push(Pair::text(name, ""));
            }
        }
        pairs
    }

    /// Whatever it did before, the button does this now. The oldest key of the command goes if it has
    /// too many.
    pub fn give(&mut self, button: Button, number: usize) {
        if button == MENU {
            return;
        }
        self.0.retain(|(own, _)| *own != button);
        if self.buttons(number).count() >= MOST_KEYS
            && let Some(oldest) = self.0.iter().position(|(_, own)| *own == number)
        {
            self.0.remove(oldest);
        }
        self.0.push((button, number));
    }

    /// The command has no key any more.
    pub fn clear(&mut self, number: usize) {
        self.0.retain(|(_, own)| *own != number);
    }

    /// The name of the key that has this command, the one that it got first.
    pub fn name_of(&self, command: &str) -> Option<String> {
        self.buttons(number(command)?).next().map(Button::name)
    }

    pub fn buttons(&self, number: usize) -> impl Iterator<Item = Button> {
        let own = self.0.iter().filter(move |(_, own)| *own == number);
        own.map(|(button, _)| *button)
    }

    pub fn command(&self, button: Button) -> Option<Command> {
        if button == MENU {
            return Some(Command::Menu);
        }
        let own = self.0.iter().find(|(own, _)| *own == button);
        let own = own.map(|(_, number)| COMMANDS[*number].1);
        own.or((button == FLY).then_some(Command::Hold(Key::FlyMode)))
    }
}

/// The words of a line of a settings file of the game, with or without quotes, up to a comment.
fn words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut rest = line.trim_start();
    while !rest.is_empty() && !rest.starts_with("//") {
        let (word, after) = match rest.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")),
            None => {
                let end = rest.find(|letter: char| letter.is_whitespace() || letter == '"');
                rest.split_at(end.unwrap_or(rest.len()))
            }
        };
        words.push(word.to_owned());
        rest = after.trim_start();
    }
    words
}

/// Turns what the user presses into what happens in the game.
#[derive(Default)]
pub struct Keyboard {
    held: Vec<Button>,
    pad: Gamepad,
}

/// What the user has chosen for the things in the hands.
#[derive(Clone, Copy, Debug)]
pub struct Feel {
    /// What a step of the mouse counts to the right and down.
    pub mouse: [f32; 2],
    pub pad: PadKind,
    /// How fast the view turns with a gamepad, 1 for the usual speed.
    pub stick: f32,
}

impl Keyboard {
    /// `None` if nothing happens.
    pub fn take(&mut self, event: Event, keys: &Bindings, feel: Feel) -> Option<Command> {
        let once = |action| Some(Command::Once(action));
        match event {
            Event::Press(Button::Pad(_)) | Event::Release(Button::Pad(_)) | Event::Stick { .. } => {
                self.pad.take(event, feel.pad, feel.stick)
            }
            Event::Press(button) => {
                let command = keys.command(button)?;
                let Command::Hold(key) = command else {
                    return Some(command);
                };
                self.held.push(button);
                once(Action::Press(key))
            }
            Event::Release(button) => {
                let command = keys.command(button);
                self.held.retain(|own| *own != button);
                // Another key may still do the same.
                let is_held = |own: &Button| keys.command(*own) == command;
                match command? {
                    Command::Hold(key) if !self.held.iter().any(is_held) => {
                        once(Action::Release(key))
                    }
                    _ => None,
                }
            }
            Event::Leave => {
                *self = Self::default();
                once(Action::ReleaseAll)
            }
            // Only the menu asks for letters.
            Event::Letter(_) => None,
            Event::Move { by, .. } => once(Action::Turn([0, 1].map(|n| by[n] * feel.mouse[n]))),
        }
    }
}

#[cfg(test)]
mod tests {
    use headwater_formats::keyvalues::{parse, write};
    use headwater_test_game::{GAME, temporary, write_file};

    use super::*;

    fn button(name: &str) -> Button {
        Button::named(name).unwrap()
    }

    fn does(keys: &Bindings, name: &str) -> Option<Command> {
        keys.command(button(name))
    }

    #[test]
    fn the_game_tells_its_keys_and_nothing_else_of_its_file_counts() {
        let dir = temporary();
        let game = Game::open(dir.path(), GAME).unwrap();
        assert!(Bindings::of_the_game(&game).is_err());
        let text = "// a comment\nunbindall\nbind \"UPARROW\" \"+forward\"\r\nBIND \"i\" \"+forward\" // x\n\
                    bind k +back\nbind \"SPACE\"\t\t\"+use\"\n// bind \"z\" \"+jump\"\n\
                    bind_mac \"F8\" \"+jump\"\nunbind \"k\"\nbind \"q\" \"quit\"\nbind \"o\"\n\
                    bind \"ESCAPE\" \"+attack\"\nexec other.cfg\nbind \"MWHEELUP\" \"slot3\"\nskill 2\nbind \"";
        write_file(&dir.path().join(GAME).join(DEFAULTS), text);
        let keys = Bindings::of_the_game(&game).unwrap();
        assert_eq!(does(&keys, "i"), Some(Command::Hold(Key::Forward)));
        assert_eq!(does(&keys, "k"), Some(Command::Hold(Key::Back)));
        assert_eq!(does(&keys, "Space"), Some(Command::Hold(Key::Use)));
        // The game does not know this command, and nothing else has its key.
        assert_eq!(does(&keys, "F8"), Some(Command::Report));
        let taken = Bindings::read_lines("bind F8 +use");
        assert_eq!(does(&taken, "F8"), Some(Command::Hold(Key::Use)));
        assert_eq!(
            does(&keys, "Wheel up"),
            Some(Command::Once(Action::Slot(2)))
        );
        assert_eq!(does(&keys, "Escape"), Some(Command::Menu));
        for name in ["z", "q", "o", "W"] {
            assert_eq!(does(&keys, name), None, "{name}");
        }
        // A file without any key does not leave the user without all of them.
        assert_eq!(Bindings::read_lines("bind \"x\"\n\0"), Bindings::usual());
    }

    #[test]
    fn a_hint_names_the_key_of_the_user() {
        let mut keys = Bindings::usual();
        assert_eq!(keys.name_of("+use").as_deref(), Some("E"));
        assert_eq!(keys.name_of("+ATTACK").as_deref(), Some("Mouse 1"));
        keys.give(button("Q"), number("+use").unwrap());
        assert_eq!(keys.name_of("+use").as_deref(), Some("E"));
        keys.clear(number("+use").unwrap());
        assert_eq!(keys.name_of("+use"), None);
        assert_eq!(keys.name_of("no such command"), None);
    }

    #[test]
    fn a_key_does_one_thing_and_a_command_has_two_keys_at_most() {
        let mut keys = Bindings::usual();
        let [jump, open] = ["+jump", "+use"].map(|name| number(name).unwrap());
        keys.give(button("E"), jump);
        assert_eq!(does(&keys, "E"), Some(Command::Hold(Key::Up)));
        assert_eq!(keys.buttons(open).count(), 0);
        keys.give(button("Mouse 3"), jump);
        let own: Vec<_> = keys.buttons(jump).collect();
        assert_eq!(own, [button("E"), button("Mouse 3")]);
        // Nobody can lose the way into the menu.
        keys.give(button("Escape"), jump);
        assert_eq!(does(&keys, "Escape"), Some(Command::Menu));

        // The settings keep all of it, also that a command has no key.
        let text = write(&keys.write());
        let pairs = parse(text.as_bytes()).unwrap().pairs;
        let again = Bindings::read(&pairs, &Bindings::usual());
        assert_eq!(write(&again.write()), text);
        assert_eq!(again.buttons(open).count(), 0);
        // What they do not name keeps its key, but does not take one away.
        let pairs = [Pair::text("+forward", "R"), Pair::text("+nonsense", "W")];
        let own = Bindings::read(&pairs, &Bindings::usual());
        assert_eq!(does(&own, "R"), Some(Command::Hold(Key::Forward)));
        assert_eq!(does(&own, "S"), Some(Command::Hold(Key::Back)));
        assert_eq!(does(&own, "W"), None);
    }

    #[test]
    fn two_keys_for_one_command_are_like_one() {
        let mut keys = Bindings::usual();
        keys.give(button("Up"), number("+forward").unwrap());
        let mut keyboard = Keyboard::default();
        let feel = Feel {
            mouse: [2.0, -1.0],
            pad: PadKind::default(),
            stick: 1.0,
        };
        let mut take = |event| keyboard.take(event, &keys, feel);
        let once = |action| Some(Command::Once(action));
        let [w, up] = ["W", "Up"].map(button);
        assert_eq!(take(Event::Press(w)), once(Action::Press(Key::Forward)));
        assert_eq!(take(Event::Press(up)), once(Action::Press(Key::Forward)));
        assert_eq!(take(Event::Release(w)), None);
        assert_eq!(
            take(Event::Release(up)),
            once(Action::Release(Key::Forward))
        );
        assert_eq!(take(Event::Press(button("F12"))), None);
        assert_eq!(take(Event::Press(MENU)), Some(Command::Menu));
        assert_eq!(take(Event::Release(MENU)), None);
        assert_eq!(take(Event::Leave), once(Action::ReleaseAll));
        let turn = Event::Move {
            by: [3.0, 5.0],
            to: [0.0; 2],
        };
        assert_eq!(take(turn), once(Action::Turn([6.0, -5.0])));
    }
}
