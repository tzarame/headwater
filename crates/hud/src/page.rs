//! How a window of the menu looks: a list, what belongs to the chosen line beside it, and what the
//! buttons do below. All windows are made of the same parts. `docs/behaviour/menu-saves.md`, 1.5.

use std::rc::Rc;

use headwater_files::Game;
use headwater_world::overlay::{Image, Overlay, Picture};

use crate::Canvas;
use crate::glyphs::{Faces, Glyphs};
use crate::scheme::{Color, Face, Font, HEIGHT};

/// Everything is given for a screen of this size. A wider or higher one has more room, a smaller one
/// makes everything smaller.
const WIDTH: f32 = 640.0;

// In units.
const LEFT: f32 = 40.0;
const TOP: f32 = 36.0;
/// Where lists begin: in the main menu, and in other windows without a text above.
const MAIN_LIST: f32 = 132.0;
const LIST: f32 = 68.0;
/// Between the lower edge of the screen and the list, the note and the hints.
const BELOW_LIST: f32 = 48.0;
const NOTE: f32 = 46.0;
const HINTS: f32 = 26.0;
/// Size of the picture beside a list.
const PICTURE: [f32; 2] = [240.0, 135.0];
const INSET: f32 = 14.0;
const BAR: f32 = 4.0;
/// Of a slider and of the number beside it.
const SLIDER: f32 = 110.0;
const NUMBER: f32 = 44.0;

// Sizes of letters. Nothing smaller can be read on a small screen.
const TITLE: f32 = 34.0;
const LARGE: f32 = 22.0;
const USUAL: f32 = 16.0;
const SMALL: f32 = 14.0;

const PLAIN: Color = [227.0, 224.0, 224.0, 255.0];
const CHOSEN: Color = [255.0, 134.0, 44.0, 255.0];
const BEHIND_CHOSEN: Color = [25.0, 13.0, 5.0, 120.0];
const FAINT: f32 = 90.0;
const SHADE: Color = [0.0, 0.0, 0.0, 130.0];
/// The game behind the menu keeps 40% of its light, and so does a picture behind a long list.
const OVER_GAME: Color = [0.0, 0.0, 0.0, 153.0];
const BEHIND_LIST: f32 = 0.4;
const BLACK: Color = [0.0, 0.0, 0.0, 255.0];

/// Shares of white that are hard to tell from black if the screen is too dark.
const GREYS: [f32; 3] = [0.05, 0.1, 0.2];

/// If more letters were asked for since the window has its size, those of old pages are forgotten.
const MOST_LETTERS: usize = 3000;

#[derive(Clone, Debug, Default)]
pub struct Page {
    /// The name of the game, in one or two lines.
    pub logo: Vec<String>,
    pub heading: String,
    /// Above the list, as many lines as it needs.
    pub text: String,
    pub rows: Vec<Row>,
    pub chosen: usize,
    /// The first line of the list that is seen.
    pub first: usize,
    /// Few large lines and not a long list.
    pub is_main: bool,
    pub side: Option<Side>,
    /// Below the list.
    pub note: String,
    /// Dark squares to choose the brightness by, with the power of the finish.
    pub greys: Option<f32>,
    /// How much of something is done, from 0 to 1.
    pub progress: Option<f32>,
    pub hints: String,
    pub behind: Behind,
}

#[derive(Clone, Debug)]
pub enum Behind {
    /// The last picture of the game, darkened.
    Game,
    /// A map where something goes on, darkened only behind long lists.
    Map,
    /// `None`: black.
    Picture(Option<Rc<Image>>),
}

impl Default for Behind {
    fn default() -> Self {
        Self::Picture(None)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Side {
    pub picture: Option<Rc<Image>>,
    /// The first one is larger.
    pub lines: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub name: String,
    pub value: String,
    /// Where a slider stands, from 0 to 1.
    pub share: Option<f32>,
    /// It cannot be used.
    pub is_off: bool,
}

/// Something written: font, text, left upper corner in units and color.
#[derive(Debug)]
struct Line {
    font: Font,
    text: String,
    place: [f32; 2],
    color: Color,
}

/// Where the parts of a page are on a screen, in units.
struct Plan {
    /// Pixels in a unit.
    scale: f32,
    /// Of the screen.
    size: [f32; 2],
    text: Vec<String>,
    /// Left, top and width of the list, and the height of a line.
    list: [f32; 3],
    step: f32,
    /// How many lines of it there is room for.
    room: usize,
}

/// Draws pages. Keeps the letters that were drawn once.
pub struct Pages {
    faces: Faces,
    /// For a screen of this size.
    size: [u32; 2],
    letters: Vec<(Font, String)>,
    glyphs: Glyphs,
}

impl Pages {
    /// The game may have letters of its own for its name.
    pub fn new(game: &Game) -> Self {
        Self {
            faces: Faces::for_menu(game),
            size: [0; 2],
            letters: Vec::new(),
            glyphs: Glyphs::default(),
        }
    }

    /// Whether the engine has all letters of a text.
    pub fn can_show(&self, text: &str) -> bool {
        self.faces.can_show(Face::Letters, text)
    }

    /// How many lines of the list are seen at once.
    pub fn room(&self, page: &Page, size: [u32; 2]) -> usize {
        self.plan(page, size).room
    }

    /// The line of the list at a place in pixels, and how far along its slider that is.
    pub fn at(&self, page: &Page, size: [u32; 2], place: [f32; 2]) -> Option<(usize, Option<f32>)> {
        let plan = self.plan(page, size);
        let [x, y] = place.map(|place| place / plan.scale);
        let [left, top, width] = plan.list;
        let number = ((y - top) / plan.step).floor();
        let is_inside = (left..left + width).contains(&x) && number >= 0.0;
        let number = number as usize;
        if !is_inside || number >= plan.room || page.first + number >= page.rows.len() {
            return None;
        }
        let along = (x - slider(&plan)) / SLIDER;
        let row = &page.rows[page.first + number];
        // A little beside the slider still means one of its ends.
        let is_on_slider = row.share.is_some() && (-0.1..1.1).contains(&along);
        let share = is_on_slider.then_some(along.clamp(0.0, 1.0));
        Some((page.first + number, share))
    }

    /// How far along the sliders of the list a place is, from 0 to 1, whatever its height.
    pub fn along(&self, page: &Page, size: [u32; 2], x: f32) -> f32 {
        let plan = self.plan(page, size);
        ((x / plan.scale - slider(&plan)) / SLIDER).clamp(0.0, 1.0)
    }

    fn plan(&self, page: &Page, size: [u32; 2]) -> Plan {
        let size = size.map(|side| side.max(1) as f32);
        let scale = (size[1] / HEIGHT).min(size[0] / WIDTH);
        let size = size.map(|side| side / scale);
        let free = size[0] - 2.0 * LEFT;
        let width = if page.is_main {
            free.min(380.0)
        } else if page.side.is_some() {
            (free - PICTURE[0] - 16.0).min(420.0)
        } else {
            free.min(560.0)
        };
        let text = self
            .faces
            .wrapped(&page.text, &letters(USUAL, scale), free.min(560.0) * scale);
        let mut top = if page.is_main { MAIN_LIST } else { LIST };
        if !text.is_empty() {
            top += (text.len() as f32) * USUAL * 1.3 + 12.0;
        }
        let step = if page.is_main { 36.0 } else { 28.0 };
        let room = ((size[1] - BELOW_LIST - top) / step).floor().max(1.0);
        Plan {
            scale,
            size,
            text,
            list: [LEFT, top, width],
            step,
            room: room as usize,
        }
    }

    /// The text in letters of this size, or in smaller ones or cut off, so that it is no wider than
    /// `room`. In units.
    fn fitted(&self, text: &str, size: f32, room: f32, scale: f32) -> (Font, String) {
        let mut font = letters(size, scale);
        let room = room * scale;
        let width = self.faces.width(&font, text);
        if width <= room {
            return (font, text.to_owned());
        }
        // Whole quarters of a pixel, so that not every text needs letters of its own.
        let smaller = (font.size * room / width * 4.0).floor() / 4.0;
        font.size = smaller.max((SMALL * scale).min(font.size));
        let mut text = text.to_owned();
        if self.faces.width(&font, &text) > room {
            while self.faces.width(&font, &format!("{text}…")) > room && text.pop().is_some() {}
            text.truncate(text.trim_end().len());
            text.push('…');
        }
        (font, text)
    }

    /// A screen of this size with the page on it.
    pub fn draw(&mut self, page: &Page, size: [u32; 2]) -> Overlay {
        let plan = self.plan(page, size);
        let lines = self.lines(page, &plan);
        self.know(&lines, size);
        let mut canvas = Canvas {
            glyphs: &self.glyphs,
            faces: &self.faces,
            scale: plan.scale,
            size: size.map(|side| side as f32),
            radius: 0.0,
            is_added: false,
            corners: Vec::new(),
        };
        let mut pictures = Vec::new();
        let [wide, high] = plan.size;
        let whole = [0.0, 0.0, wide, high];
        match &page.behind {
            Behind::Map if page.is_main => {}
            Behind::Game | Behind::Map => canvas.bar(whole, OVER_GAME),
            Behind::Picture(None) => canvas.bar(whole, BLACK),
            Behind::Picture(Some(image)) => pictures.push(Picture {
                image: image.clone(),
                area: [0.0, 0.0, canvas.size[0], canvas.size[1]],
                shade: if page.is_main { 1.0 } else { BEHIND_LIST },
                after: 0,
            }),
        }
        let [left, top, width] = plan.list;
        if page.is_main && matches!(page.behind, Behind::Map | Behind::Picture(Some(_))) {
            // Letters have to be read over a bright picture too.
            canvas.bar([0.0, 0.0, left + width / 2.0, high], SHADE);
            let first = canvas.corners.len();
            canvas.bar([left + width / 2.0, 0.0, width / 2.0 + LEFT, high], SHADE);
            // It ends softly.
            let edge = (left + width / 2.0 + 1.0) * plan.scale;
            for corner in &mut canvas.corners[first..] {
                if corner.place[0] > edge {
                    corner.color = [0.0; 4];
                }
            }
        }
        let picture_left = wide - LEFT - PICTURE[0];
        if let Some(image) = page.side.as_ref().and_then(|side| side.picture.as_ref()) {
            let area = [picture_left, LIST, PICTURE[0], PICTURE[1]];
            pictures.push(Picture {
                image: image.clone(),
                area: area.map(|value| (value * plan.scale).round()),
                shade: 1.0,
                after: canvas.corners.len(),
            });
        }
        let rows = page.rows.iter().enumerate();
        for (place, (number, row)) in rows.skip(page.first).take(plan.room).enumerate() {
            let y = top + plan.step * place as f32;
            let color = color(page, number);
            if number == page.chosen {
                canvas.bar([left, y, width, plan.step], BEHIND_CHOSEN);
                canvas.bar([left, y, BAR, plan.step], CHOSEN);
            }
            if let Some(share) = row.share {
                let [r, g, b, a] = color;
                let (x, middle) = (slider(&plan), y + plan.step / 2.0);
                canvas.bar([x, middle - 2.0, SLIDER, 4.0], [r, g, b, a * 0.35]);
                let done = SLIDER * share.clamp(0.0, 1.0);
                canvas.bar([x, middle - 2.0, done, 4.0], color);
                canvas.bar([x + done - 3.0, middle - 7.0, 6.0, 14.0], color);
            }
        }
        // There is more of the list above or below: in the margin, where no text ever is.
        let last = page.first + plan.room;
        let end = top + plan.step * plan.room as f32;
        for (is_there, y, down) in [
            (page.first > 0, top + plan.step / 2.0, -1.0),
            (last < page.rows.len(), end - plan.step / 2.0, 1.0),
        ] {
            if is_there {
                let x = left - 20.0;
                let corners = [[x, y - 3.0 * down], [x + 12.0, y - 3.0 * down]];
                let tip = [x + 6.0, y + 3.0 * down];
                let triangle = [corners[0], corners[1], tip, tip];
                let triangle = triangle.map(|place| place.map(|value| value * plan.scale));
                canvas.shape(triangle, PLAIN, false);
            }
        }
        if let Some(power) = page.greys {
            for (number, share) in (0..).zip(GREYS) {
                let grey = share.powf(power) * 255.0;
                let x = left + width - 44.0 * (3 - number) as f32;
                let area = [x, high - NOTE - 6.0, 44.0, 22.0];
                canvas.bar(area, [grey, grey, grey, 255.0]);
            }
        }
        if let Some(progress) = page.progress {
            let y = high - HINTS;
            let [r, g, b, _] = PLAIN;
            canvas.bar([left, y, 200.0, 4.0], [r, g, b, FAINT]);
            canvas.bar([left, y, 200.0 * progress.clamp(0.0, 1.0), 4.0], CHOSEN);
        }
        for line in &lines {
            canvas.text(&line.font, &line.text, line.place, line.color);
        }
        Overlay {
            corners: canvas.corners,
            sheet: self.glyphs.sheet.clone(),
            pictures,
        }
    }

    /// Everything that is written on a page.
    fn lines(&self, page: &Page, plan: &Plan) -> Vec<Line> {
        let scale = plan.scale;
        let [wide, high] = plan.size;
        let mut lines = Vec::new();
        let mut add = |(font, text): (Font, String), place, color| {
            lines.push(Line {
                font,
                text,
                place,
                color,
            });
        };
        // The game does not mind if single signs are missing in its letters.
        let is_own = |line: &String| {
            let letters = line.chars().filter(|letter| !letter.is_whitespace());
            let known = |letter: char| {
                self.faces
                    .can_show(Face::Title, letter.encode_utf8(&mut [0; 4]))
            };
            let [known, all] = [
                letters.clone().filter(|l| known(*l)).count(),
                letters.count(),
            ];
            known * 2 > all
        };
        let face = if page.logo.iter().all(is_own) {
            Face::Title
        } else {
            Face::Letters
        };
        for (number, text) in page.logo.iter().enumerate() {
            let (mut font, text) = self.fitted(text, TITLE, wide - 2.0 * LEFT, scale);
            font.face = face;
            let place = [LEFT, TOP + number as f32 * TITLE];
            let shadow = place.map(|value| value + 1.5);
            add((font.clone(), text.clone()), shadow, BLACK);
            add((font, text), place, PLAIN);
        }
        let heading = self.fitted(&page.heading, LARGE, wide - 2.0 * LEFT, scale);
        add(heading, [LEFT, TOP - 6.0], PLAIN);
        for (number, text) in plan.text.iter().enumerate() {
            let line = self.fitted(text, USUAL, wide - 2.0 * LEFT, scale);
            let top = if page.is_main { MAIN_LIST } else { LIST };
            add(line, [LEFT, top + number as f32 * USUAL * 1.3], PLAIN);
        }

        let [left, top, width] = plan.list;
        let size = if page.is_main { LARGE } else { USUAL };
        let rows = page.rows.iter().enumerate();
        for (place, (number, row)) in rows.skip(page.first).take(plan.room).enumerate() {
            let color = color(page, number);
            let y = top + plan.step * place as f32 + (plan.step - size * 1.3) / 2.0;
            let whole = width - 2.0 * INSET;
            let mut taken = 0.0;
            if !row.value.is_empty() {
                let (font, text) = self.fitted(&row.value, size, whole * 0.5, scale);
                let own = self.faces.width(&font, &text) / scale;
                add((font, text), [left + width - INSET - own, y], color);
                taken = own + 8.0;
            }
            if row.share.is_some() {
                taken = SLIDER + NUMBER + 16.0;
            }
            let name = self.fitted(&row.name, size, whole - taken, scale);
            add(name, [left + INSET, y], color);
        }

        if let Some(side) = &page.side {
            let x = wide - LEFT - PICTURE[0];
            let mut y = LIST;
            if side.picture.is_some() {
                y += PICTURE[1] + 10.0;
            }
            for (number, text) in side.lines.iter().enumerate() {
                let size = if number == 0 { USUAL } else { SMALL };
                let font = letters(size, scale);
                for text in self.faces.wrapped(text, &font, PICTURE[0] * scale) {
                    add(self.fitted(&text, size, PICTURE[0], scale), [x, y], PLAIN);
                    y += size * 1.3;
                }
            }
        }
        let greys = if page.greys.is_some() {
            3.0 * 44.0 + 8.0
        } else {
            0.0
        };
        let note = self.fitted(&page.note, SMALL, wide - 2.0 * LEFT - greys, scale);
        add(note, [LEFT, high - NOTE], PLAIN);
        let hints = self.fitted(&page.hints, SMALL, wide - 2.0 * LEFT, scale);
        let [r, g, b, _] = PLAIN;
        add(hints, [LEFT, high - HINTS], [r, g, b, 170.0]);
        lines
    }

    /// Draws the letters that no page had before.
    fn know(&mut self, lines: &[Line], size: [u32; 2]) {
        let count: usize = self
            .letters
            .iter()
            .map(|(_, own)| own.chars().count())
            .sum();
        if self.size != size || count > MOST_LETTERS {
            self.size = size;
            self.letters.clear();
        }
        // Something has to be there for the areas of one color.
        let mut is_new = self.letters.is_empty();
        for line in lines {
            let known = self.letters.iter_mut().find(|(font, _)| *font == line.font);
            let own = match known {
                Some((_, own)) => own,
                None => {
                    self.letters.push((line.font.clone(), String::new()));
                    &mut self.letters.last_mut().expect("it was just added").1
                }
            };
            for letter in line.text.chars() {
                if !own.contains(letter) {
                    own.push(letter);
                    is_new = true;
                }
            }
        }
        if is_new {
            self.glyphs = Glyphs::new(&self.faces, &self.letters, &[]);
        }
    }
}

fn letters(size: f32, scale: f32) -> Font {
    Font {
        face: Face::Letters,
        size: size * scale,
        is_bold: false,
        blur: 0.0,
        rows: 0.0,
        range: None,
    }
}

/// Where the sliders of a list begin.
fn slider(plan: &Plan) -> f32 {
    let [left, _, width] = plan.list;
    left + width - INSET - NUMBER - SLIDER
}

fn color(page: &Page, number: usize) -> Color {
    let [r, g, b, a] = if number == page.chosen { CHOSEN } else { PLAIN };
    [r, g, b, if page.rows[number].is_off { FAINT } else { a }]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As long as the longest chapter of the game, and much longer.
    const LONG: &str = "«НИКТО НЕ ЗНАЕТ ЭТОЙ ДОРОГИ!»";
    const ENDLESS: &str =
        "Donaudampfschifffahrtsgesellschaftskapitänsmütze und noch viel mehr davon";

    fn page(name: &str, value: &str, has_side: bool) -> Page {
        let row = Row {
            name: name.to_owned(),
            value: value.to_owned(),
            ..Row::default()
        };
        Page {
            heading: name.to_owned(),
            text: name.to_owned(),
            rows: vec![row; 20],
            side: has_side.then(|| Side {
                picture: None,
                lines: vec![name.to_owned(); 3],
            }),
            note: name.to_owned(),
            hints: name.to_owned(),
            ..Page::default()
        }
    }

    #[test]
    fn long_texts_get_smaller_and_then_shorter_but_never_too_small() {
        let pages = Pages::new(&Game::default());
        for size in [[640, 480], [853, 480], [3840, 2160], [1000, 2000]] {
            for (name, value) in [(LONG, ""), (ENDLESS, ""), (ENDLESS, ENDLESS)] {
                for has_side in [false, true] {
                    let page = page(name, value, has_side);
                    let plan = pages.plan(&page, size);
                    let lines = pages.lines(&page, &plan);
                    let ends = lines.iter().map(|line| {
                        let width = pages.faces.width(&line.font, &line.text) / plan.scale;
                        assert!(line.font.size / plan.scale > SMALL - 0.3, "{size:?}");
                        assert!(line.place[1] + SMALL < plan.size[1], "{size:?}");
                        [line.place[0], line.place[0] + width]
                    });
                    let ends: Vec<_> = ends.collect();
                    let inside = |[from, to]: [f32; 2]| from >= LEFT && to <= plan.size[0] - LEFT;
                    assert!(ends.iter().all(|line| inside(*line)), "{size:?} {ends:?}");
                    // Of a line of the list the value ends before the name begins.
                    let list = plan.list[0] + plan.list[2];
                    let rows = lines.iter().zip(&ends);
                    let is_row = |line: &Line| {
                        line.place[0] < list
                            && line.place[1] > plan.list[1]
                            && line.place[1] < 420.0
                    };
                    let rows: Vec<_> = rows.filter(|(line, _)| is_row(line)).collect();
                    assert!(rows.len() >= 10);
                    for (line, [from, to]) in &rows {
                        assert!(*to <= list);
                        let others = rows.iter().filter(|(l, _)| l.place[1] == line.place[1]);
                        let mut others = others.filter(|(_, other)| other != &&[*from, *to]);
                        let is_apart = |other: &[f32; 2]| other[1] <= *from || other[0] >= *to;
                        assert!(others.all(|(_, other)| is_apart(other)), "{line:?}");
                    }
                }
            }
        }
        // The longest chapter needs no help.
        let page = page(LONG, "", true);
        let plan = pages.plan(&page, [640, 480]);
        let (font, text) = pages.fitted(LONG, USUAL, plan.list[2] - 2.0 * INSET, plan.scale);
        assert_eq!(text, LONG);
        assert!(font.size >= SMALL);
    }

    #[test]
    fn letters_are_drawn_once_for_each_size_of_the_screen() {
        let mut pages = Pages::new(&Game::default());
        let first = pages.draw(&page("one", "2", false), [640, 480]).sheet;
        let same = pages.draw(&page("eno", "2", false), [640, 480]).sheet;
        assert!(Rc::ptr_eq(&first, &same));
        let more = pages.draw(&page("others", "2", false), [640, 480]).sheet;
        assert!(!Rc::ptr_eq(&first, &more));
        let again = pages.draw(&page("one", "2", false), [640, 480]).sheet;
        assert!(Rc::ptr_eq(&more, &again));
    }
}
