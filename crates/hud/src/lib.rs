//! What lies over the picture: health, the charge of the suit, rounds, the crosshair, the list of
//! weapons, what was taken, and the colors of harm. Rules: `docs/behaviour/hud.md`; what they leave
//! open is in `headwater_world::decisions`.
//!
//! [`Hud::tick`] follows the steps of the game, so that the same steps give the same screen.
//! [`Hud::draw`] makes flat triangles of it for a picture of any size.

mod credits;
mod glyphs;
mod hint;
mod page;
mod scheme;
mod script;
mod squad;
mod texts;
mod title;
mod zoom;

use std::collections::VecDeque;

use glam::DVec3;
use headwater_files::Game as Files;
use headwater_game::{Blow, Event, Game, SquadStatus, harm};
use headwater_movement::{Player, TICK};
use headwater_world::decisions::{
    BLOW_ANGLES, CORNER, DAZZLED, FULL_HEALTH, HEAVY_BLOW, HISTORY_FADE, HISTORY_TIME, LITTLE,
};
use headwater_world::overlay::{Corner, Overlay};

use glyphs::{Faces, Glyph, Glyphs};
use scheme::{Color, Face, Font, HEIGHT, Scheme};
use script::{Animator, Script};
use zoom::Glass;

pub use page::{Behind, Page, Pages, Row, Side};
pub use texts::Texts;

/// Files with the texts of the screen.
const TEXTS: [&str; 2] = ["valve", "hl2"];
const ANIMATIONS: &str = "scripts/hudanimations.txt";
const LARGEST_FILE: u64 = 32 << 20;

// Panels.
const HEALTH: &str = "HudHealth";
const SUIT: &str = "HudSuit";
const AMMO: &str = "HudAmmo";
const OTHER_AMMO: &str = "HudAmmoSecondary";
const POWER: &str = "HudSuitPower";
/// Tells that a black headcrab has bitten: the panel, the key of its lines and those that it usually has
/// (`docs/behaviour/enemies.md`, 12.4).
const POISON: &str = "HudPoisonDamageIndicator";
const POISON_TEXT: (&str, &str) = (
    "Valve_HudPoisonDamage",
    "POISON IN THE BLOOD\nTHE SUIT IS CURING IT",
);
const HARM: &str = "HudDamageIndicator";
const HISTORY: &str = "HudHistoryResource";
const WEAPONS: &str = "HudWeaponSelection";

/// Keys of the labels in the texts of the game, and what stands there if it has none.
const LABELS: [(&str, &str); 8] = [
    ("Valve_Hud_HEALTH", "HEALTH"),
    ("Valve_Hud_SUIT", "SUIT"),
    ("Valve_Hud_AMMO", "AMMO"),
    ("Valve_Hud_AUX_POWER", "AUX POWER"),
    ("Valve_Hud_OXYGEN", "OXYGEN"),
    ("Valve_Hud_AMMO_ALT", "ALT"),
    ("Valve_Hud_FLASHLIGHT", "FLASHLIGHT"),
    ("Valve_Hud_SPRINT", "SPRINT"),
];

/// Signs for things that have no weapon (1.3).
const HEALTH_SIGN: char = '+';
const SUIT_SIGN: char = '*';
/// The crosshair, for whoever has no weapon.
const AIM: char = 'Q';
/// Its color where the gun of a boat does not get to.
const GREY: Color = [0.5, 0.5, 0.5, 0.5];
/// Around it: the outline, the full and the empty arc on the left side, then on the right one (2.3).
const ARCS: [[char; 3]; 2] = [['(', '[', '{'], [')', ']', '}']];

/// Shares of the health and of the air from which on they are little.
const QUARTER: f32 = 0.25;
/// How far one line is below the other, as a share of the size of the letters.
const LINE: f32 = 1.3;
/// Where people's words stand, in units: they are as large as the smallest letters of the menu, end above the
/// panels at the lower edge (`docs/behaviour/hud.md`, 1.2) and, with so many lines, begin below the crosshair.
/// The width leaves a margin on a screen of 640. Choices of the engine.
const SAID: f32 = 14.0;
const SAID_WIDTH: f32 = 480.0;
const SAID_END: f32 = 400.0;
const SAID_MARGIN: f32 = 5.0;
const MOST_SAID: usize = 6;
/// The font of the engine has no letters beyond this one.
const LAST_LETTER: char = '\u{25ff}';

/// No more lines of what was taken are shown.
const MOST_TAKEN: usize = 6;

fn read(game: &Files, name: &str) -> Result<Vec<u8>, String> {
    game.load(name, LARGEST_FILE)
}

/// The letters of the engine.
fn letters(size: f32) -> Font {
    Font {
        face: Face::Letters,
        size,
        is_bold: true,
        blur: 0.0,
        rows: 0.0,
        range: None,
    }
}

fn said_font(size: [u32; 2]) -> Font {
    letters(SAID * size[1] as f32 / HEIGHT)
}

/// What the numbers were in the last step.
#[derive(Clone, Debug, Default, PartialEq)]
struct Shown {
    health: u32,
    armor: u32,
    /// Class of the weapon and rounds in its magazine.
    weapon: Option<(String, Option<u32>)>,
    /// Rounds outside of it. `None`: it needs none.
    ammo: Option<u32>,
    /// What the weapon can shoot besides, the same way.
    other: Option<u32>,
    has_suit: bool,
    is_poisoned: bool,
    air: f32,
    is_dead: bool,
    is_choosing: bool,
    /// Eyes below water.
    is_below: bool,
    has_light: bool,
    is_running: bool,
    squad: SquadStatus,
}

/// A thing that was taken: font and letter of its sign, how much of it, and when.
struct Taken {
    font: String,
    sign: char,
    amount: Option<u32>,
    since: f64,
}

pub struct Hud {
    scheme: Scheme,
    faces: Faces,
    texts: Texts,
    glass: Option<Glass>,
    animator: Animator,
    shown: Shown,
    /// The figures of the squad.
    mates: Vec<squad::Icon>,
    /// The weapon that the list shows, also while it fades.
    chosen: Option<usize>,
    taken: VecDeque<Taken>,
    /// The title of a chapter that begins, and since when it is shown.
    title: Option<(String, f64)>,
    /// Whether [`Self::glyphs`] has the letters for the names of those who made the game.
    has_credits: bool,
    /// Which key does what. The script lets it come and go.
    hint: Vec<hint::Row>,
    /// What the files call it.
    language: String,
    /// In seconds.
    now: f64,
    /// When a flash has blinded the player.
    dazzled: Option<f64>,
    /// The signs for a height of the picture, and which weapons had theirs among them.
    glyphs: Option<([u32; 2], usize, Glyphs)>,
    /// What people say and what the user has to know, in the lower part of the picture.
    pub said: String,
    /// Nothing but that is shown: a game without weapons has no use for the rest.
    pub only_says: bool,
    /// The whole picture is black.
    pub is_dark: bool,
    pub warnings: Vec<String>,
}

/// Paints over the whole picture: red, green, blue and how opaque, up to 1.
fn cover(canvas: &mut Canvas, color: [f64; 4]) {
    let color = color.map(|part| part as f32 * 255.0);
    let [width, height] = canvas.size;
    canvas.fill([0.0, 0.0, width, height], color, false);
}

impl Hud {
    /// Reads the files of the game. `language` is what their names call it, for example `russian`.
    pub fn load(game: &Files, language: &str) -> Self {
        let mut warnings = Vec::new();
        let scheme = Scheme::load(game, &mut warnings);
        let script = match read(game, ANIMATIONS) {
            Ok(data) => {
                let (script, wrong) = Script::read(&String::from_utf8_lossy(&data), &scheme);
                if wrong > 0 {
                    warnings.push(format!(
                        "{ANIMATIONS}: lines that are not understood: {wrong}"
                    ));
                }
                script
            }
            Err(reason) => {
                warnings.push(format!("{ANIMATIONS}: {reason}"));
                Script::default()
            }
        };
        // What a language lacks is there in English.
        let texts = Texts::load(game, &TEXTS, &["english", language]);
        let faces = Faces::load(game, &mut warnings);
        let glass = Glass::load(game).map_err(|reason| warnings.push(reason));
        let glass = glass.ok();
        let mut hud = Self {
            scheme,
            faces,
            texts,
            glass,
            animator: Animator::new(script),
            shown: Shown::default(),
            mates: Vec::new(),
            chosen: None,
            taken: VecDeque::new(),
            title: None,
            has_credits: false,
            hint: Vec::new(),
            language: language.to_owned(),
            now: 0.0,
            dazzled: None,
            glyphs: None,
            said: String::new(),
            only_says: false,
            is_dark: false,
            warnings,
        };
        hud.reset();
        hud
    }

    /// Writes in another language from now on.
    pub fn speak(&mut self, game: &Files, language: &str) {
        self.texts = Texts::load(game, &TEXTS, &["english", language]);
        self.language = language.to_owned();
        self.glyphs = None;
    }

    /// Forgets what was shown, as at the beginning of a game.
    pub fn reset(&mut self) {
        self.animator.reset();
        self.taken.clear();
        self.title = None;
        self.hint.clear();
        self.mates.clear();
        self.shown = Shown::default();
        for panel in [
            HEALTH,
            SUIT,
            AMMO,
            OTHER_AMMO,
            POWER,
            WEAPONS,
            POISON,
            hint::PANEL,
            squad::PANEL,
        ] {
            for (property, color) in [
                ("FgColor", "FgColor"),
                ("TextColor", "FgColor"),
                ("Ammo2Color", "FgColor"),
                ("BgColor", "BgColor"),
            ] {
                let color = self.scheme.color(color).unwrap_or_default();
                self.animator.set(panel, property, color);
            }
        }
        let own = self.scheme.text(hint::PANEL, "TextColor");
        if let Some(color) = own.and_then(|color| self.scheme.color(color)) {
            self.animator.set(hint::PANEL, "TextColor", color);
        }
        for panel in [SUIT, WEAPONS, OTHER_AMMO, POISON, hint::PANEL] {
            self.animator.set(panel, "Alpha", [0.0; 4]);
        }
        for property in ["BgColor", "AuxPowerColor"] {
            self.animator.set(POWER, property, [0.0; 4]);
        }
        self.animator.set(WEAPONS, "SelectionAlpha", [0.0; 4]);
    }

    /// Shows the title of a chapter for some seconds. `name` is what the map calls it.
    pub fn show_title(&mut self, game: &Files, name: &str) {
        let text = title::read(game, &self.texts, name);
        self.title = text.map(|text| (text, self.now));
        self.glyphs = None;
    }

    /// Shows for some seconds which key does what, in place of the hint before. `name` is what the map calls
    /// it, and `key` gives the name of the key or button that has a command.
    pub fn show_hint(
        &mut self,
        game: &Files,
        name: &str,
        by_pad: bool,
        key: impl Fn(&str) -> Option<String>,
    ) {
        let of_pads =
            by_pad.then(|| hint::texts_of_pads(game, &TEXTS, &["english", &self.language]));
        let Some(text) = of_pads.as_ref().unwrap_or(&self.texts).get(name) else {
            return;
        };
        let text = text.to_owned();
        self.show_words(&text, key);
    }

    /// The same for words that are not in the files of the game.
    pub fn show_words(&mut self, text: &str, key: impl Fn(&str) -> Option<String>) {
        self.hint = hint::rows(text, key);
        self.animator.run(hint::COMES);
        self.glyphs = None;
    }

    /// Follows one step of the game. `yaw` in degrees: where the player looks.
    pub fn tick(&mut self, game: &Game, player: &Player, yaw: f32) {
        self.now += TICK.as_secs_f64();
        self.taken
            .retain(|taken| self.now - taken.since < HISTORY_TIME);
        for (_, event) in game.events() {
            match event {
                Event::Hurt(blow) => self.flash(blow, player.eyes(), yaw),
                Event::Dazzled => self.dazzled = Some(self.now),
                Event::Took {
                    class,
                    ammo,
                    amount,
                } => self.note(game, class, ammo.as_ref(), *amount),
                _ => {}
            }
        }
        let weapon = game.weapon();
        let [ammo, other] = [0, 1].map(|n| {
            let weapon = weapon.as_ref().map(|(weapon, _)| *weapon);
            let kind = weapon.and_then(|weapon| weapon.script.ammo[n].as_deref());
            kind.map(|kind| game.kit.ammo(kind))
        });
        let choice = game.choice();
        let next = Shown {
            // Nobody who is alive has 0.
            health: game.kit.health.ceil() as u32,
            armor: game.kit.armor.ceil() as u32,
            ammo,
            other,
            weapon: weapon.map(|(weapon, clip)| (weapon.class.clone(), clip)),
            has_suit: game.kit.has_suit,
            is_poisoned: game.kit.poisoned > 0.0,
            air: game.air() as f32,
            is_dead: game.is_dead(),
            is_choosing: choice.is_some(),
            is_below: game.is_below_water(),
            has_light: game.has_light(),
            is_running: game.is_running(),
            squad: game.squad(),
        };
        if let Some(choice) = choice
            && self.chosen.replace(choice.weapon) != Some(choice.weapon)
        {
            self.animator.run("WeaponHighlight");
        }
        let mut before = std::mem::replace(&mut self.shown, next.clone());
        let is_first = before == Shown::default();
        if is_first {
            // Panels start for somebody who is well and has no charge and no weapon.
            before = Shown {
                health: FULL_HEALTH as u32,
                armor: 0,
                air: 1.0,
                weapon: None,
                other: None,
                is_poisoned: false,
                is_below: false,
                has_light: false,
                is_running: false,
                squad: SquadStatus::default(),
                ..next.clone()
            };
        }
        self.follow_squad(&before.squad, &next.squad, is_first);
        for event in changes(&before, &next) {
            self.animator.run(event);
        }
        self.animator.tick(TICK.as_secs_f64());
        self.fade_squad();
    }

    fn note(&mut self, game: &Game, class: &str, ammo: Option<&String>, amount: u32) {
        let weapons = &game.arms.weapons;
        let glyph = |what: &str, wanted: &dyn Fn(&headwater_world::arms::Weapon) -> bool| {
            let weapon = weapons.iter().find(|weapon| wanted(weapon))?;
            weapon.script.glyphs.get(what).cloned()
        };
        let found = match class {
            "item_healthkit" | "item_healthvial" => {
                Some((("WeaponIcons".to_owned(), HEALTH_SIGN), None))
            }
            "item_battery" => Some((("WeaponIcons".to_owned(), SUIT_SIGN), None)),
            _ if ammo.is_some() => {
                let glyph = glyph("ammo", &|weapon| weapon.script.ammo[0].as_ref() == ammo);
                glyph.map(|glyph| (glyph, Some(amount)))
            }
            _ => glyph("weapon", &|weapon| weapon.class == class).map(|glyph| (glyph, None)),
        };
        if let Some(((font, sign), amount)) = found {
            self.taken.truncate(MOST_TAKEN - 1);
            self.taken.push_front(Taken {
                font,
                sign,
                amount,
                since: self.now,
            });
        }
    }

    /// Shows from where a blow came, or what kind of harm it was (3).
    fn flash(&mut self, blow: &Blow, eyes: DVec3, yaw: f32) {
        let is = |kind: u32| blow.kind & kind != 0;
        let event = if is(harm::RADIATION) {
            "HudTakeDamageRadiation"
        } else if is(harm::POISON) {
            "HudTakeDamagePoison"
        } else if is(harm::DROWNING) {
            "HudTakeDamageDrown"
        } else if is(harm::FIRE) {
            "HudTakeDamageBurn"
        } else {
            let way = blow.from.map_or(DVec3::ZERO, |from| from - eyes).truncate();
            let angle = way.to_angle().to_degrees() - f64::from(yaw);
            // To the left of the look above 0.
            let angle = (angle + 180.0).rem_euclid(360.0) - 180.0;
            let [ahead, behind] = BLOW_ANGLES;
            let is_heavy = blow.amount > HEAVY_BLOW;
            match angle.abs() {
                _ if is_heavy && way.length() < 1.0 => "HudTakeDamageHigh",
                _ if way.length() < 1.0 => "HudTakeDamageBehind",
                side if side < ahead => match is_heavy {
                    true => "HudTakeDamageHigh",
                    false => "HudTakeDamageFront",
                },
                side if side > behind => match is_heavy {
                    true => "HudTakeDamageHigh",
                    false => "HudTakeDamageBehind",
                },
                _ => match (angle > 0.0, is_heavy) {
                    (true, true) => "HudTakeDamageHighLeft",
                    (true, false) => "HudTakeDamageLeft",
                    (false, true) => "HudTakeDamageHighRight",
                    (false, false) => "HudTakeDamageRight",
                },
            }
        };
        self.animator.run(event);
    }

    fn label(&self, number: usize) -> &str {
        let (key, usual) = LABELS[number];
        self.texts.get(key).unwrap_or(usual)
    }

    /// The name of a weapon, by what its script says.
    fn name(&self, name: &str) -> String {
        self.texts.get(name).unwrap_or_default().to_owned()
    }

    fn font(&self, name: &str, size: [u32; 2]) -> Font {
        let font = self.scheme.font(name, size[1] as f32);
        // For a game without a scheme there is only the crosshair, and letters.
        font.unwrap_or_else(|| letters(size[1] as f32 / HEIGHT * 9.0))
    }

    /// Makes a font smaller until a text has room.
    fn fit(&self, font: &mut Font, text: &str, room: f32) {
        let width = self.faces.width(font, text);
        if width > room && width > 0.0 {
            font.size = (font.size * room / width * 4.0).floor() / 4.0;
        }
    }

    /// The label of a panel, as large as its font or as there is room for it.
    fn label_font(&self, name: &str, text: &str, room: f32, size: [u32; 2]) -> Font {
        let mut font = self.font(name, size);
        self.fit(&mut font, text, room);
        font
    }

    /// Everything that can be seen on a screen of this size, so that it is drawn only once.
    fn wanted(&self, game: &Game, size: [u32; 2]) -> Vec<(Font, String)> {
        let digits = "0123456789".to_owned();
        let mut wanted: Vec<_> = ["HudNumbers", "HudNumbersGlow", "HudNumbersSmall"]
            .map(|name| (self.font(name, size), digits.clone()))
            .into();
        wanted.push((self.font("HudSelectionNumbers", size), digits));
        wanted.push((
            self.font("WeaponIcons", size),
            [HEALTH_SIGN, SUIT_SIGN].iter().collect(),
        ));
        wanted.push((self.font("Crosshairs", size), AIM.to_string()));
        let arcs = ARCS.as_flattened().iter().collect();
        wanted.push((self.font("QuickInfo", size), arcs));
        for weapon in &game.arms.weapons {
            for (font, letter) in weapon.script.glyphs.values() {
                wanted.push((self.font(font, size), letter.to_string()));
            }
            let (font, lines) = self.weapon_title(&weapon.script.title, size);
            wanted.extend(lines.into_iter().map(|line| (font.clone(), line)));
        }
        for (font, text) in self.labels(size) {
            wanted.push((font, text.to_owned()));
        }
        wanted.extend(self.poison_lines(size));
        wanted.extend(self.squad_words(size));
        for (keys, [large, small], words) in self.hint_rows(size) {
            wanted.push((large, keys));
            wanted.extend(words.into_iter().map(|line| (small.clone(), line)));
        }
        wanted.extend(self.title(size).map(|(font, text)| (font, text.to_owned())));
        if let (Some(credits), true) = (&game.timing.credits, self.has_credits) {
            wanted.extend(self.letters_of_credits(credits, size));
        }
        // Nobody knows what will be said, so all letters are there from the start.
        let all = (' '..=LAST_LETTER).filter(|letter| {
            let letter = letter.encode_utf8(&mut [0; 4]).to_owned();
            self.faces.can_show(Face::Letters, &letter)
        });
        wanted.push((said_font(size), all.collect()));
        wanted
    }

    /// The title of the chapter, as large as it fits on the screen.
    fn title(&self, size: [u32; 2]) -> Option<(Font, &str)> {
        let (text, _) = self.title.as_ref()?;
        let mut font = letters(title::SIZE * size[1] as f32 / HEIGHT);
        self.fit(&mut font, text, size[0] as f32 * 0.9);
        Some((font, text))
    }

    fn poison_lines(&self, size: [u32; 2]) -> Vec<(Font, String)> {
        let (key, usual) = POISON_TEXT;
        let text = self.texts.get(key).unwrap_or(usual).replace("\\n", "\n");
        let [wide, left] = [("wide", 136.0), ("text_xpos", 8.0)]
            .map(|(key, usual)| self.scheme.number(POISON, key, usual));
        let room = (wide - 2.0 * left) * size[1] as f32 / HEIGHT;
        let lines = text.lines().map(|line| {
            let font = self.label_font("Default", line, room, size);
            (font, line.to_owned())
        });
        lines.collect()
    }

    /// For each row the name of the key, the fonts of both columns, and the lines of the words.
    fn hint_rows(&self, size: [u32; 2]) -> Vec<(String, [Font; 2], Vec<String>)> {
        let fonts = ["HudHintTextLarge", "HudHintTextSmall"].map(|name| self.font(name, size));
        let room = hint::WIDEST * size[1] as f32 / HEIGHT;
        let rows = self.hint.iter().map(|row| {
            let words = self.faces.wrapped(&row.words, &fonts[1], room);
            (row.key.clone(), fonts.clone(), words)
        });
        rows.collect()
    }

    /// The lines of a name. The files of every language have some with two.
    fn weapon_title(&self, name: &str, size: [u32; 2]) -> (Font, Vec<String>) {
        let title = self.name(name);
        let scale = size[1] as f32 / HEIGHT;
        let room = (self.scheme.number(WEAPONS, "LargeBoxWide", 112.0) - 8.0) * scale;
        let mut font = self.font("HudSelectionText", size);
        title
            .lines()
            .for_each(|line| self.fit(&mut font, line, room));
        (font, title.lines().map(str::to_owned).collect())
    }

    /// The labels in the order of [`LABELS`], as large as they fit in front of the numbers.
    fn labels(&self, size: [u32; 2]) -> [(Font, &str); 8] {
        let scale = size[1] as f32 / HEIGHT;
        std::array::from_fn(|number| {
            let panel = [HEALTH, SUIT, AMMO, POWER, POWER, OTHER_AMMO, POWER, POWER][number];
            let end = if panel == POWER {
                self.scheme.number(panel, "wide", 102.0)
            } else {
                self.scheme.number(panel, "digit_xpos", 50.0)
            };
            let start = self.scheme.number(panel, "text_xpos", 8.0);
            let text = self.label(number);
            let room = (end - start - 2.0) * scale;
            (self.label_font("Default", text, room, size), text)
        })
    }

    /// What lies over a picture of this size now.
    pub fn draw(&mut self, game: &Game, size: [u32; 2]) -> Overlay {
        let scale = size[1] as f32 / HEIGHT;
        let radius = (CORNER * scale).round().max(1.0) as u32;
        let weapons = game.arms.weapons.len();
        let has_credits = game.credits(1.0).is_some();
        if std::mem::replace(&mut self.has_credits, has_credits) != has_credits {
            self.glyphs = None;
        }
        let is_known = self
            .glyphs
            .as_ref()
            .is_some_and(|(own, count, _)| *own == size && *count == weapons);
        if !is_known {
            let wanted = self.wanted(game, size);
            let glyphs = Glyphs::new(&self.faces, &wanted, &[radius]);
            self.glyphs = Some((size, weapons, glyphs));
        }
        let (_, _, glyphs) = self.glyphs.as_ref().expect("they were just made");
        let mut canvas = Canvas {
            glyphs,
            faces: &self.faces,
            scale,
            size: size.map(|side| side as f32),
            radius: radius as f32,
            is_added: true,
            corners: Vec::new(),
        };
        for color in [game.paint_over(1.0), game.veil(1.0)].into_iter().flatten() {
            cover(&mut canvas, color);
        }
        if !self.only_says {
            self.draw_state(&mut canvas, game, size);
        }
        if self.is_dark {
            cover(&mut canvas, [0.0, 0.0, 0.0, 1.0]);
        }
        self.draw_said(&mut canvas, size);
        Overlay {
            corners: canvas.corners,
            sheet: glyphs.sheet.clone(),
            pictures: Vec::new(),
        }
    }

    /// What the game does to the player and what the player has.
    fn draw_state(&self, canvas: &mut Canvas, game: &Game, size: [u32; 2]) {
        self.draw_harm(canvas);
        if game.is_zooming() {
            let share = game.glasses(1.0) as f32;
            zoom::draw(canvas, &self.scheme, self.glass.as_ref(), share);
        } else if !self.shown.is_dead && game.gaze(1.0).is_none() {
            self.draw_aim(canvas, game, size);
        }
        // Their place is in the files of the suit, so to speak.
        if self.shown.has_suit && !self.shown.is_dead && self.faces.has(Face::Signs) {
            self.draw_numbers(canvas, size);
            self.draw_power(canvas, size);
            self.draw_poison(canvas, size);
            self.draw_squad(canvas, size);
        }
        if self.faces.has(Face::Signs) {
            self.draw_taken(canvas, size);
            self.draw_weapons(canvas, game, size);
        }
        if !self.shown.is_dead {
            self.draw_hint(canvas, size);
        }
        // The game is lost, and only what a text says about that lies above.
        if let Some(color) = game.darkness() {
            cover(canvas, color);
        }
        self.draw_title(canvas, size);
        if let Some((credits, now)) = game.timing.credits.as_ref().zip(game.credits(1.0)) {
            self.draw_credits(canvas, credits, now, size);
        }
    }

    /// White on black, the last lines if there are too many.
    fn draw_said(&self, canvas: &mut Canvas, size: [u32; 2]) {
        let font = said_font(size);
        let screen = canvas.size[0] / canvas.scale;
        let room = SAID_WIDTH.min(screen - 4.0 * SAID_MARGIN) * canvas.scale;
        let mut lines = self.faces.wrapped(&self.said, &font, room);
        lines.retain(|line| !line.is_empty());
        lines.drain(..lines.len().saturating_sub(MOST_SAID));
        if lines.is_empty() {
            return;
        }
        let widths: Vec<_> = lines
            .iter()
            .map(|line| canvas.length(&font, line))
            .collect();
        let widest = widths.iter().copied().fold(0.0, f32::max) + 2.0 * SAID_MARGIN;
        let height = SAID * LINE * lines.len() as f32 + 2.0 * SAID_MARGIN;
        let top = SAID_END - height;
        let area = [(screen - widest) / 2.0, top, widest, height];
        canvas.panel(area, [0.0, 0.0, 0.0, 255.0]);
        for (n, (line, width)) in lines.iter().zip(widths).enumerate() {
            let y = top + SAID_MARGIN + SAID * LINE * n as f32;
            canvas.text(&font, line, [(screen - width) / 2.0, y], [255.0; 4]);
        }
    }

    /// Letter after letter, each in the middle of the width where it stays.
    fn draw_title(&self, canvas: &mut Canvas, size: [u32; 2]) {
        let Some(((font, text), (_, since))) = self.title(size).zip(self.title.as_ref()) else {
            return;
        };
        let count = text.chars().count();
        let left = (canvas.size[0] - self.faces.width(&font, text)) / 2.0;
        let place = [left / canvas.scale, title::PLACE * HEIGHT];
        let color = |number| title::color(number, count, self.now - since);
        canvas.letters(&font, text, place, color);
    }

    fn color(&self, panel: &str, property: &str) -> Color {
        self.animator.state(panel, property).unwrap_or_default()
    }

    fn value(&self, panel: &str, property: &str, usual: f32) -> f32 {
        self.animator
            .state(panel, property)
            .map_or(usual, |state| state[0])
    }

    /// Upper left corner and size of a panel, in units. The script can move it.
    fn frame(&self, panel: &str, canvas: &Canvas) -> [f32; 4] {
        let wide = canvas.size[0] / canvas.scale;
        let [x, y] = ["xpos", "ypos"].map(|key| self.scheme.place(panel, key));
        let place = match self.animator.state(panel, "Position") {
            Some([share, shift, down, below]) => [share * wide + shift, down * HEIGHT + below],
            None => [x.on(wide), y.on(HEIGHT)],
        };
        let size = match self.animator.state(panel, "Size") {
            Some([width, height, ..]) => [width, height],
            None => ["wide", "tall"].map(|key| self.scheme.number(panel, key, 0.0)),
        };
        [place[0], place[1], size[0], size[1]]
    }

    fn draw_numbers(&self, canvas: &mut Canvas, size: [u32; 2]) {
        let shown = &self.shown;
        let labels = self.labels(size);
        let clip = shown.weapon.as_ref().and_then(|(_, clip)| *clip);
        let rounds = clip.or(shown.ammo);
        let small = shown.ammo.filter(|_| clip.is_some());
        for (panel, label, number, small) in [
            (HEALTH, &labels[0], Some(shown.health), None),
            (SUIT, &labels[1], Some(shown.armor), None),
            (AMMO, &labels[2], rounds, small),
            (OTHER_AMMO, &labels[5], shown.other, None),
        ] {
            let Some(number) = number.filter(|_| self.scheme.has(panel)) else {
                continue;
            };
            let alpha = self.value(panel, "Alpha", 255.0) / 255.0;
            if alpha <= 0.0 {
                continue;
            }
            let faded = |property: &str| {
                let [r, g, b, a] = self.color(panel, property);
                [r, g, b, a * alpha]
            };
            let [x, y, width, height] = self.frame(panel, canvas);
            let at = |key: &str| self.scheme.number(panel, key, 0.0);
            canvas.panel([x, y, width, height], faded("BgColor"));
            let (font, text) = label;
            let place = [x + at("text_xpos"), y + at("text_ypos")];
            canvas.text(font, text, place, faded("TextColor"));
            let place = [x + at("digit_xpos"), y + at("digit_ypos")];
            let text = number.to_string();
            let blur = self.value(panel, "Blur", 0.0);
            let glow = self.font("HudNumbersGlow", size);
            // Each whole step lays the shine over it once more, the rest of it a little.
            for step in 0..8 {
                let strength = (blur - step as f32).clamp(0.0, 1.0);
                if strength > 0.0 {
                    let [r, g, b, a] = faded("FgColor");
                    canvas.text(&glow, &text, place, [r, g, b, a * strength]);
                }
            }
            canvas.text(
                &self.font("HudNumbers", size),
                &text,
                place,
                faded("FgColor"),
            );
            if let Some(small) = small {
                let place = [x + at("digit2_xpos"), y + at("digit2_ypos")];
                let font = self.font("HudNumbersSmall", size);
                canvas.text(&font, &small.to_string(), place, faded("Ammo2Color"));
            }
        }
    }

    /// The bar of the energy of the suit, which is the air below water (3).
    fn draw_power(&self, canvas: &mut Canvas, size: [u32; 2]) {
        let color = self.color(POWER, "AuxPowerColor");
        if !self.scheme.has(POWER) || color[3] <= 0.0 {
            return;
        }
        let [x, y, width, height] = self.frame(POWER, canvas);
        let at = |key: &str, usual: f32| self.scheme.number(POWER, key, usual);
        canvas.panel([x, y, width, height], self.color(POWER, "BgColor"));
        let labels = self.labels(size);
        let (font, text) = &labels[3];
        canvas.text(
            font,
            text,
            [x + at("text_xpos", 8.0), y + at("text_ypos", 4.0)],
            color,
        );
        // What uses it, in the order in which it came into the game.
        let uses = [
            (self.shown.is_below, 4),
            (self.shown.has_light, 6),
            (self.shown.is_running, 7),
        ];
        let uses = uses.into_iter().filter(|(is_on, _)| *is_on);
        for (line, (_, label)) in uses.enumerate() {
            let (font, text) = &labels[label];
            let down = at("text2_ypos", 22.0) + at("text2_gap", 10.0) * line as f32;
            canvas.text(font, text, [x + at("text2_xpos", 8.0), y + down], color);
        }
        let (chunk, gap) = (at("BarChunkWidth", 6.0).max(1.0), at("BarChunkGap", 3.0));
        let count = ((at("BarWidth", 92.0) + gap) / (chunk + gap))
            .floor()
            .clamp(1.0, 100.0);
        let full = (self.shown.air * count).ceil();
        for number in 0..count as usize {
            let left = x + at("BarInsetX", 8.0) + number as f32 * (chunk + gap);
            let [r, g, b, a] = color;
            let a = if (number as f32) < full {
                a
            } else {
                a.min(at("AuxPowerDisabledAlpha", 70.0))
            };
            let top = y + at("BarInsetY", 15.0);
            canvas.bar([left, top, chunk, at("BarHeight", 4.0)], [r, g, b, a]);
        }
    }

    fn draw_poison(&self, canvas: &mut Canvas, size: [u32; 2]) {
        let alpha = self.value(POISON, "Alpha", 0.0) / 255.0;
        if !self.scheme.has(POISON) || alpha <= 0.0 {
            return;
        }
        let faded = |property: &str| {
            let [r, g, b, a] = self.color(POISON, property);
            [r, g, b, a * alpha]
        };
        let [x, y, width, height] = self.frame(POISON, canvas);
        canvas.panel([x, y, width, height], faded("BgColor"));
        let at = |key: &str, usual: f32| self.scheme.number(POISON, key, usual);
        let (left, top, gap) = (
            at("text_xpos", 8.0),
            at("text_ypos", 8.0),
            at("text_ygap", 14.0),
        );
        for (n, (font, line)) in self.poison_lines(size).iter().enumerate() {
            let place = [x + left, y + top + gap * n as f32];
            canvas.text(font, line, place, faded("TextColor"));
        }
    }

    /// Two columns, the keys and their words. What needs more room grows to the left and down.
    fn draw_hint(&self, canvas: &mut Canvas, size: [u32; 2]) {
        let alpha = self.value(hint::PANEL, "Alpha", 0.0) / 255.0;
        if self.hint.is_empty() || alpha <= 0.0 {
            return;
        }
        let faded = |property: &str| {
            let [r, g, b, a] = self.color(hint::PANEL, property);
            [r, g, b, a * alpha]
        };
        let at = |key: &str| self.scheme.number(hint::PANEL, key, 8.0);
        let [left, top] = ["text_xpos", "text_ypos"].map(at);
        let [gap, step] = ["text_xgap", "text_ygap"].map(at);
        let rows = self.hint_rows(size);
        let scale = canvas.scale;
        let width = |font: &Font, text: &str| canvas.length(font, text);
        let widest = |all: &mut dyn Iterator<Item = f32>| all.fold(0.0, f32::max);
        let keys = widest(&mut rows.iter().map(|(key, fonts, _)| width(&fonts[0], key)));
        let words = rows
            .iter()
            .flat_map(|(_, fonts, lines)| lines.iter().map(|line| width(&fonts[1], line)));
        let words = widest(&mut words.into_iter());
        let first = if keys > 0.0 { keys + gap } else { 0.0 };
        let tall = |[large, small]: &[Font; 2], lines: usize| {
            [
                large.size / scale * LINE,
                small.size / scale * LINE * lines as f32,
            ]
        };
        let heights = rows
            .iter()
            .map(|(_, fonts, lines)| tall(fonts, lines.len()));
        let height: f32 = heights.map(|[key, words]| key.max(words) + step).sum();
        let [x, y, wide, _] = self.frame(hint::PANEL, canvas);
        let own = (2.0 * left + first + words).max(wide);
        let x = x + wide - own;
        canvas.panel([x, y, own, 2.0 * top + height - step], faded("BgColor"));
        let mut y = y + top;
        for (key, fonts, lines) in &rows {
            let [large, small] = tall(fonts, 1);
            canvas.text(&fonts[0], key, [x + left, y], faded("FgColor"));
            // One line stands in the middle beside its key.
            let shift = if lines.len() == 1 {
                ((large - small) / 2.0).max(0.0)
            } else {
                0.0
            };
            for (n, line) in lines.iter().enumerate() {
                let place = [x + left + first, y + shift + small * n as f32];
                canvas.text(&fonts[1], line, place, faded("TextColor"));
            }
            let [key, words] = tall(fonts, lines.len());
            y += key.max(words) + step;
        }
    }

    fn draw_aim(&self, canvas: &mut Canvas, game: &Game, size: [u32; 2]) {
        // At the gun of a boat there is no other weapon, and it does not get all the way round.
        let gun = game.cannon_is_free();
        let color = match gun {
            Some(false) => GREY,
            _ => self.scheme.color("FgColor").unwrap_or_default(),
        };
        let middle = canvas.size.map(|side| side / 2.0);
        let weapon = || game.weapon().filter(|_| gun.is_none());
        let own = weapon().and_then(|(weapon, _)| weapon.script.glyphs.get("crosshair"));
        let (font, letter) = own.map_or(("Crosshairs", AIM), |(font, letter)| (font, *letter));
        let font = self.font(font, size);
        let sign = canvas
            .glyphs
            .get(&font, letter)
            .filter(|_| font.face == Face::Signs);
        let Some(sign) = sign.copied() else {
            // Without the font of the game five dots do.
            let step = (canvas.scale * 6.0).round();
            let dot = canvas.scale.round().max(1.0) * 2.0;
            for [x, y] in [[0.0, 0.0], [1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]] {
                let corner = [middle[0] + x * step, middle[1] + y * step];
                let corner = corner.map(|place| (place - dot / 2.0).round());
                canvas.fill([corner[0], corner[1], dot, dot], color, true);
            }
            return;
        };
        let corner = [0, 1].map(|n| (middle[n] - sign.size[n] / 2.0).round());
        canvas.sign(&sign, corner, 1.0, color);
        if !self.shown.has_suit || !self.faces.has(Face::Crosshairs) {
            return;
        }
        let clip = weapon().and_then(|(weapon, clip)| {
            let most = weapon.script.clip?;
            Some(clip? as f32 / most as f32)
        });
        let health = (self.shown.health as f32 / 100.0).min(1.0);
        let font = self.font("QuickInfo", size);
        for (side, [outline, full, empty]) in ARCS.into_iter().enumerate() {
            let Some(share) = [Some(health), clip][side] else {
                continue;
            };
            let color = if share < QUARTER {
                self.scheme.color("DamagedFg").unwrap_or(color)
            } else {
                color
            };
            // A part of the full one covers the empty one from below.
            for (letter, from) in [(outline, 0.0), (empty, 0.0), (full, 1.0 - share)] {
                let Some(arc) = canvas.glyphs.get(&font, letter).copied() else {
                    continue;
                };
                let gap = sign.size[0] / 2.0 + 4.0 * canvas.scale;
                let x = if side == 0 {
                    middle[0] - gap - arc.size[0]
                } else {
                    middle[0] + gap
                };
                let corner = [x.round(), (middle[1] - arc.size[1] / 2.0).round()];
                canvas.sign(&arc, corner, 1.0 - from, color);
            }
        }
    }

    /// Stripes at the sides, or the whole screen.
    fn draw_harm(&self, canvas: &mut Canvas) {
        let [width, height] = canvas.size;
        let scale = canvas.scale;
        let at = |key: &str, usual: f32| self.scheme.number(HARM, key, usual) * scale;
        let whole = self.color(HARM, "DmgFullscreenColor");
        canvas.fill([0.0, 0.0, width, height], whole, true);
        let since = self.dazzled.map_or(DAZZLED, |begin| self.now - begin);
        let white = (1.0 - since / DAZZLED).max(0.0) as f32;
        canvas.fill(
            [0.0, 0.0, width, height],
            [255.0, 255.0, 255.0, white * 255.0],
            false,
        );
        let [x, y] = [at("dmg_xpos", 30.0), at("dmg_ypos", 100.0)];
        let wide = at("dmg_wide", 36.0);
        let [outer, inner] = [at("dmg_tall1", 240.0), at("dmg_tall2", 200.0)];
        let step = (outer - inner) / 2.0;
        for (is_left, side) in [(true, "Left"), (false, "Right")] {
            let across = |x: f32| if is_left { x } else { width - x };
            let low = self.color(HARM, &format!("DmgColor{side}"));
            let stripe = [
                [across(x), y],
                [across(x + wide), y + step],
                [across(x + wide), y + step + inner],
                [across(x), y + outer],
            ];
            canvas.shape(stripe, low, true);
            // A heavy blow takes the whole side.
            let high = self.color(HARM, &format!("DmgHighColor{side}"));
            let edge = [
                [across(0.0), 0.0],
                [across(x + wide), step],
                [across(x + wide), height - step],
                [across(0.0), height],
            ];
            canvas.shape(edge, high, true);
        }
    }

    /// What was taken, the newest above (4).
    fn draw_taken(&self, canvas: &mut Canvas, size: [u32; 2]) {
        let [x, y, width, height] = self.frame(HISTORY, canvas);
        let at = |key: &str, usual: f32| self.scheme.number(HISTORY, key, usual);
        let [r, g, b, _] = self.scheme.color("BrightFg").unwrap_or_default();
        for (line, taken) in self.taken.iter().enumerate() {
            let left = HISTORY_TIME - (self.now - taken.since);
            let alpha = (left / HISTORY_FADE).clamp(0.0, 1.0) as f32;
            let color = [r, g, b, 255.0 * alpha];
            let step = at("history_gap", 56.0);
            let top = y + step * line as f32;
            if top + step > y + height {
                break;
            }
            let font = self.font(&taken.font, size);
            let Some(sign) = canvas.glyphs.get(&font, taken.sign).copied() else {
                continue;
            };
            let edge = (x + width - at("icon_inset", 38.0)) * canvas.scale;
            let middle = (top + step / 2.0) * canvas.scale;
            let corner = [edge - sign.size[0], middle - sign.size[1] / 2.0].map(f32::round);
            canvas.sign(&sign, corner, 1.0, color);
            if let Some(amount) = taken.amount {
                let font = self.font("HudNumbersSmall", size);
                let place = [
                    x + width - at("text_inset", 26.0),
                    top + (step - font.size / canvas.scale) / 2.0,
                ];
                canvas.text(&font, &amount.to_string(), place, color);
            }
        }
    }

    /// The columns of the list of weapons (4).
    fn draw_weapons(&self, canvas: &mut Canvas, game: &Game, size: [u32; 2]) {
        const COLUMNS: u32 = 6;
        let alpha = self.value(WEAPONS, "SelectionAlpha", 0.0) / 255.0;
        let Some(chosen) = self.chosen.filter(|_| alpha > 0.0) else {
            return;
        };
        let weapons = &game.arms.weapons;
        let own = game.own_weapons();
        let Some(slot) = weapons.get(chosen).map(|weapon| weapon.script.slot) else {
            return;
        };
        let at = |key: &str, usual: f32| self.scheme.number(WEAPONS, key, usual);
        let small = at("SmallBoxSize", 32.0);
        let large = [at("LargeBoxWide", 112.0), at("LargeBoxTall", 84.0)];
        let medium = [at("MediumBoxWide", 95.0), at("MediumBoxTall", 50.0)];
        let gap = at("BoxGap", 8.0);
        let count = COLUMNS as f32;
        let wide = small * (count - 1.0) + large[0] + gap * (count - 1.0);
        let mut x = (canvas.size[0] / canvas.scale - wide) / 2.0;
        let top = self.scheme.place(WEAPONS, "ypos").on(HEIGHT);
        let box_alpha = self.value(WEAPONS, "Alpha", 0.0) / 128.0;
        let shade = |[r, g, b, a]: Color| [r, g, b, a * box_alpha.min(1.0)];
        let background = shade(
            self.scheme
                .color("SelectionBoxBg")
                .unwrap_or([0.0, 0.0, 0.0, 80.0]),
        );
        let bright = self.scheme.color("BrightFg").unwrap_or_default();
        let fade = |[r, g, b, a]: Color| [r, g, b, a * alpha];
        let numbers = self.font("HudSelectionNumbers", size);
        for column in 0..COLUMNS {
            let inset = [
                at("SelectionNumberXPos", 4.0),
                at("SelectionNumberYPos", 4.0),
            ];
            let number = (column + 1).to_string();
            if column != slot[0] {
                canvas.panel([x, top, small, small], background);
                let place = [x + inset[0], top + inset[1]];
                canvas.text(&numbers, &number, place, fade(bright));
                x += small + gap;
                continue;
            }
            let mut y = top;
            for weapon in own.iter().map(|number| &weapons[*number]) {
                if weapon.script.slot[0] != column {
                    continue;
                }
                let is_chosen = weapon.script.slot == slot;
                let [width, height] = if is_chosen { large } else { medium };
                let own = self.color(WEAPONS, "SelectedBoxColor");
                let own = if is_chosen && own[3] > 0.0 {
                    shade(own)
                } else {
                    background
                };
                canvas.panel([x, y, width, height], own);
                if y == top {
                    let place = [x + inset[0], y + inset[1]];
                    canvas.text(&numbers, &number, place, fade(bright));
                }
                let rounds = weapon
                    .script
                    .clip
                    .map(|_| game.kit.weapons.get(&weapon.class));
                let kind = weapon.script.ammo[0].as_deref();
                let is_empty = rounds.flatten() == Some(&0)
                    && kind.is_some_and(|kind| game.kit.ammo(kind) == 0);
                let color = if is_empty { "DamagedFg" } else { "BrightFg" };
                let color = fade(self.scheme.color(color).unwrap_or(bright));
                // The sign of the chosen one shines through its blurred picture.
                let looks: &[&str] = if is_chosen {
                    &["weapon", "weapon_s"]
                } else {
                    &["weapon"]
                };
                for look in looks {
                    let Some((font, letter)) = weapon.script.glyphs.get(*look) else {
                        continue;
                    };
                    let sign = canvas.glyphs.get(&self.font(font, size), *letter).copied();
                    if let Some(sign) = sign {
                        let room = if is_chosen {
                            at("TextYPos", 64.0)
                        } else {
                            height
                        };
                        let middle = [x + width / 2.0, y + room / 2.0];
                        let corner =
                            [0, 1].map(|n| (middle[n] * canvas.scale - sign.size[n] / 2.0).round());
                        canvas.sign(&sign, corner, 1.0, color);
                    }
                }
                if is_chosen {
                    let (font, lines) = self.weapon_title(&weapon.script.title, size);
                    let tall = font.size / canvas.scale * LINE;
                    // All of them stay in the box.
                    let lowest = height - tall * lines.len() as f32;
                    let top = y + at("TextYPos", 64.0).min(lowest);
                    for (n, line) in lines.iter().enumerate() {
                        let length = canvas.length(&font, line);
                        let place = [x + (width - length) / 2.0, top + tall * n as f32];
                        canvas.text(&font, line, place, fade(bright));
                    }
                }
                y += height + gap;
            }
            x += large[0] + gap;
        }
    }
}

/// Names of the events for what is different now (2.2).
fn changes(before: &Shown, now: &Shown) -> Vec<&'static str> {
    let mut events = Vec::new();
    let is_little = |number: u32| f64::from(number) < LITTLE;
    if now.health > before.health {
        events.push(if is_little(now.health) {
            "HealthIncreasedBelow20"
        } else {
            "HealthIncreasedAbove20"
        });
    } else if now.health < before.health {
        events.push(if is_little(now.health) {
            "HealthLow"
        } else {
            "HealthDamageTaken"
        });
    }
    match (before.is_poisoned, now.is_poisoned) {
        (false, true) => events.push("PoisonDamageTaken"),
        (true, false) => events.push("PoisonDamageCured"),
        _ => {}
    }
    if now.armor > before.armor {
        events.push(if is_little(now.armor) {
            "SuitPowerIncreasedBelow20"
        } else {
            "SuitPowerIncreasedAbove20"
        });
    } else if now.armor < before.armor {
        events.push(match now.armor {
            0 => "SuitPowerZero",
            armor if is_little(armor) => "SuitArmorLow",
            _ => "SuitDamageTaken",
        });
    }
    let class = |shown: &Shown| shown.weapon.as_ref().map(|(class, _)| class.clone());
    if class(now) != class(before) {
        events.push("WeaponChanged");
        if now.weapon.as_ref().is_some_and(|(_, clip)| clip.is_some()) {
            events.push("WeaponUsesClips");
        }
        match (before.other, now.other) {
            (_, Some(_)) => events.push("WeaponUsesSecondaryAmmo"),
            (Some(_), None) => events.push("WeaponDoesNotUseSecondaryAmmo"),
            _ => {}
        }
    } else if let (Some((_, Some(old))), Some((_, Some(new)))) = (&before.weapon, &now.weapon) {
        match new.cmp(old) {
            _ if new < old && *new == 0 => events.push("AmmoEmpty"),
            std::cmp::Ordering::Less => events.push("AmmoDecreased"),
            std::cmp::Ordering::Greater => events.push("AmmoIncreased"),
            std::cmp::Ordering::Equal => {}
        }
        match (
            before.ammo.unwrap_or_default(),
            now.ammo.unwrap_or_default(),
        ) {
            (old, 0) if old > 0 => events.push("Ammo2Empty"),
            (old, new) if new < old => events.push("Ammo2Decreased"),
            (old, new) if new > old => events.push("Ammo2Increased"),
            _ => {}
        }
        match (
            before.other.unwrap_or_default(),
            now.other.unwrap_or_default(),
        ) {
            (old, 0) if old > 0 => events.push("AmmoSecondaryEmpty"),
            (old, new) if new < old => events.push("AmmoSecondaryDecreased"),
            (old, new) if new > old => events.push("AmmoSecondaryIncreased"),
            _ => {}
        }
    }
    let is_full = |shown: &Shown| shown.air >= 1.0;
    if is_full(now) != is_full(before) {
        events.push(if is_full(now) {
            "SuitAuxPowerMax"
        } else {
            "SuitAuxPowerNotMax"
        });
    }
    let uses = |shown: &Shown| {
        let all = [shown.is_below, shown.has_light, shown.is_running];
        all.into_iter().filter(|is_on| *is_on).count()
    };
    if uses(now) != uses(before) {
        const EVENTS: [&str; 4] = [
            "SuitAuxPowerNoItemsActive",
            "SuitAuxPowerOneItemActive",
            "SuitAuxPowerTwoItemsActive",
            "SuitAuxPowerThreeItemsActive",
        ];
        events.push(EVENTS[uses(now)]);
    }
    if (now.air < QUARTER) != (before.air < QUARTER) {
        events.push(if now.air < QUARTER {
            "SuitAuxPowerDecreasedBelow25"
        } else {
            "SuitAuxPowerIncreasedAbove25"
        });
    }
    if now.is_choosing != before.is_choosing {
        events.push(if now.is_choosing {
            "OpenWeaponSelectionMenu"
        } else if class(now) == class(before) {
            "FadeOutWeaponSelectionMenu"
        } else {
            "CloseWeaponSelectionMenu"
        });
    }
    if now.is_dead && !before.is_dead {
        events.push("HudPlayerDeath");
    }
    events
}

/// Collects triangles.
struct Canvas<'a> {
    glyphs: &'a Glyphs,
    faces: &'a Faces,
    /// Pixels in a unit.
    scale: f32,
    /// In pixels, like everything below that does not say otherwise.
    size: [f32; 2],
    radius: f32,
    /// Signs and bars are added to the picture, otherwise they cover it.
    is_added: bool,
    corners: Vec<Corner>,
}

impl Canvas<'_> {
    /// Covers a piece of the picture with a color for each corner.
    fn blend(&mut self, places: [[f32; 2]; 4], colors: [Color; 4]) {
        let on_sheet = self.glyphs.full();
        let corner = |n: usize| {
            let [r, g, b, a] = colors[n].map(|value| value / 255.0);
            Corner {
                place: places[n],
                on_sheet,
                color: [r * a, g * a, b * a, a],
            }
        };
        self.corners.extend([0, 1, 2, 0, 2, 3].map(corner));
    }

    /// Four corners in their order around, each with its place on the sheet.
    fn quad(&mut self, corners: [([f32; 2], [f32; 2]); 4], [r, g, b, a]: Color, is_added: bool) {
        let alpha = a / 255.0;
        if alpha <= 0.0 {
            return;
        }
        let cover = if is_added { 0.0 } else { alpha };
        let color = [
            r / 255.0 * alpha,
            g / 255.0 * alpha,
            b / 255.0 * alpha,
            cover,
        ];
        let corner = |n: usize| Corner {
            place: corners[n].0,
            on_sheet: corners[n].1,
            color,
        };
        self.corners.extend([0, 1, 2, 0, 2, 3].map(corner));
    }

    fn shape(&mut self, places: [[f32; 2]; 4], color: Color, is_added: bool) {
        let full = self.glyphs.full();
        self.quad(places.map(|place| (place, full)), color, is_added);
    }

    fn fill(&mut self, [x, y, width, height]: [f32; 4], color: Color, is_added: bool) {
        let (right, below) = (x + width, y + height);
        self.shape(
            [[x, y], [right, y], [right, below], [x, below]],
            color,
            is_added,
        );
    }

    /// In units.
    fn bar(&mut self, area: [f32; 4], color: Color) {
        let [x, y, width, height] = area.map(|value| value * self.scale);
        let (left, top) = (x.round(), y.round());
        let size = [(x + width).round() - left, (y + height).round() - top];
        let area = [left, top, size[0].max(1.0), size[1].max(1.0)];
        self.fill(area, color, self.is_added);
    }

    /// The background of a panel, with round corners. In units.
    fn panel(&mut self, area: [f32; 4], color: Color) {
        let [x, y, width, height] = area.map(|value| value * self.scale);
        let (left, top) = (x.round(), y.round());
        let (right, below) = ((x + width).round(), (y + height).round());
        let radius = self.radius;
        if right - left < 2.0 * radius || below - top < 2.0 * radius {
            self.fill([left, top, right - left, below - top], color, false);
            return;
        }
        let inside = below - top - 2.0 * radius;
        self.fill([left, top + radius, right - left, inside], color, false);
        for edge in [top, below - radius] {
            let wide = right - left - 2.0 * radius;
            self.fill([left + radius, edge, wide, radius], color, false);
        }
        let Some(quarter) = self.glyphs.corner(radius as u32).copied() else {
            return;
        };
        let [u, v] = quarter.corner;
        for (x, y) in [(left, top), (right, top), (right, below), (left, below)] {
            let inner_x = if x == left { x + radius } else { x - radius };
            let inner_y = if y == top { y + radius } else { y - radius };
            let corners = [
                ([x, y], [u, v]),
                ([inner_x, y], [u + radius, v]),
                ([inner_x, inner_y], [u + radius, v + radius]),
                ([x, inner_y], [u, v + radius]),
            ];
            self.quad(corners, color, false);
        }
    }

    /// The lower `share` of a sign.
    fn sign(&mut self, sign: &Glyph, [x, y]: [f32; 2], share: f32, color: Color) {
        let [u, v] = sign.corner;
        let [width, height] = sign.size;
        let hidden = (height * (1.0 - share)).round();
        let corners = [
            ([x, y + hidden], [u, v + hidden]),
            ([x + width, y + hidden], [u + width, v + hidden]),
            ([x + width, y + height], [u + width, v + height]),
            ([x, y + height], [u, v + height]),
        ];
        self.quad(corners, color, self.is_added);
    }

    /// How far the pen goes in [`Self::text`], in units.
    fn length(&self, font: &Font, text: &str) -> f32 {
        let step = |letter| {
            let sign = self.glyphs.get(font, letter);
            sign.map_or(font.size / 2.0, |sign| sign.step.round())
        };
        text.chars().map(step).sum::<f32>() / self.scale
    }

    /// `place` is the upper left corner of the line, in units.
    fn text(&mut self, font: &Font, text: &str, place: [f32; 2], color: Color) {
        self.letters(font, text, place, |_| color);
    }

    /// The same with a color for each letter, by its number.
    fn letters(
        &mut self,
        font: &Font,
        text: &str,
        place: [f32; 2],
        color: impl Fn(usize) -> Color,
    ) {
        let mut pen = (place[0] * self.scale).round();
        let line = (place[1] * self.scale + self.faces.ascent(font)).round();
        for (number, letter) in text.chars().enumerate() {
            let Some(sign) = self.glyphs.get(font, letter).copied() else {
                pen += font.size / 2.0;
                continue;
            };
            let corner = [pen + sign.offset[0], line - sign.offset[1]];
            self.sign(&sign, corner, 1.0, color(number));
            pen += sign.step.round();
        }
    }
}
