//! The chapters of a game with their maps and pictures. `docs/behaviour/menu-saves.md`, 1.2, 1.3, 1.7.

use std::rc::Rc;

use glam::Vec3;
use headwater_files::Game;
use headwater_formats::GamePath;
use headwater_formats::bsp::{Entity, Map};
use headwater_formats::keyvalues::{self, Value};
use headwater_formats::vtf::Vtf;
use headwater_world::overlay::Image;
use headwater_world::placement::View;

const LARGEST_FILE: u64 = 64 << 10;
const LARGEST_PICTURE: u64 = 32 << 20;
const BACKGROUNDS: &str = "scripts/chapterbackgrounds.txt";
/// The picture of a chapter fills only the upper left part of a texture of this size (1.3).
const TEXTURE: [u32; 2] = [256, 128];
const PART: [u32; 2] = [152, 86];
/// Wider screens get the picture that is made for them.
const WIDE: f32 = 1.5;

pub struct Chapter {
    /// What the files call it, such as `9a`. Empty for a map of a game without chapters.
    pub name: String,
    pub map: String,
    /// The map can be opened.
    pub is_there: bool,
    pub picture: Option<Rc<Image>>,
}

/// All chapters of the game itself, or its maps if it has none.
pub fn chapters(game: &Game) -> Vec<Chapter> {
    let folder = |name: &str| GamePath::new(name).expect("a plain name");
    let mut found: Vec<_> = game
        .names(&folder("cfg"), true)
        .into_iter()
        .filter_map(|file| {
            let name = file.strip_prefix("chapter")?.strip_suffix(".cfg")?;
            let digits = name
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(name.len());
            let number: u32 = name[..digits].parse().ok()?;
            Some((number, name.to_owned()))
        })
        .collect();
    found.sort();
    let chapter = |(_, name): (u32, String)| {
        let file = GamePath::new(format!("cfg/chapter{name}.cfg")).ok()?;
        let text = game.read_limited(&game.find_own(&file)?, LARGEST_FILE);
        let map = map_of(&String::from_utf8_lossy(&text.unwrap_or_default()));
        let picture = picture(game, &format!("materials/vgui/chapters/chapter{name}.vtf"));
        let picture = picture.map(|picture| match picture.size {
            TEXTURE => part(&picture),
            _ => picture,
        });
        Some(Chapter {
            name,
            is_there: map.as_deref().is_some_and(|map| has_map(game, map)),
            map: map.unwrap_or_default(),
            picture,
        })
    };
    let chapters: Vec<_> = found.into_iter().filter_map(chapter).collect();
    if !chapters.is_empty() {
        return chapters;
    }
    let maps = game.names(&folder("maps"), true).into_iter();
    let maps = maps.filter_map(|file| Some(file.strip_suffix(".bsp")?.to_owned()));
    let maps = maps.filter(|map| !map.contains("background") && has_map(game, map));
    let of_map = |map| Chapter {
        name: String::new(),
        map,
        is_there: true,
        picture: None,
    };
    maps.map(of_map).collect()
}

/// The word after `map`, wherever that stands in a line. Nothing else in the file counts.
fn map_of(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let line = line.split("//").next()?;
        let mut words = line
            .split([' ', '\t', ';'])
            .map(|word| word.trim_matches(['"', '\r']))
            .filter(|word| !word.is_empty());
        words.find(|word| word.eq_ignore_ascii_case("map"))?;
        Some(words.next()?.to_ascii_lowercase())
    })
}

/// Whether the game has a map with this name, which may come from any file.
pub fn has_map(game: &Game, name: &str) -> bool {
    let is_plain = !name.contains(['/', '\\']);
    let file = GamePath::new(format!("maps/{name}.bsp"));
    let found = file.ok().filter(|_| is_plain);
    let found = found.and_then(|file| game.find(&file));
    // Some games have empty files instead of maps.
    found.is_some_and(|found| game.read_limited(&found, 0).is_err())
}

fn picture(game: &Game, name: &str) -> Option<Rc<Image>> {
    let vtf = Vtf::read(game.load(name, LARGEST_PICTURE).ok()?).ok()?;
    let image = vtf.image(vtf.levels.start, 0, 0, 0)?;
    let pixels = image.to_rgba().ok()?;
    let size = [image.width, image.height];
    Some(Rc::new(Image { size, pixels }))
}

fn part(image: &Image) -> Rc<Image> {
    let [width, _] = image.size.map(|side| side as usize * 4);
    let rows = image.pixels.chunks(width).take(PART[1] as usize);
    let pixels = rows.flat_map(|row| &row[..PART[0] as usize * 4]);
    Rc::new(Image {
        size: PART,
        pixels: pixels.copied().collect(),
    })
}

/// Where a map behind the main menu is seen from (1.2). A camera looks at its target; without one its
/// angles count. The pictures of the game are taken the same way.
pub fn camera(map: &Map) -> Option<View> {
    let is_camera = |entity: &&Entity| entity.class().eq_ignore_ascii_case(b"point_viewcontrol");
    let camera = map.entities.iter().find(is_camera)?;
    let position = Vec3::from(camera.numbers("origin")?);
    let target = camera.get("target").filter(|name| !name.is_empty());
    let target = target.and_then(|target| {
        let is_it = |entity: &&Entity| {
            let name = entity.get("targetname").unwrap_or_default();
            name.eq_ignore_ascii_case(target)
        };
        let target = map.entities.iter().find(is_it)?;
        Some(Vec3::from(target.numbers("origin")?) - position)
    });
    let angles = match target.filter(|way| *way != Vec3::ZERO) {
        Some(way) => {
            let pitch = -way.z.atan2(way.truncate().length()).to_degrees();
            [pitch, way.y.atan2(way.x).to_degrees(), 0.0]
        }
        None => camera.numbers("angles").unwrap_or_default(),
    };
    Some(View { position, angles })
}

/// The pictures behind the main menu.
pub struct Backgrounds {
    /// By the name of the chapter.
    names: Vec<(String, String)>,
    /// The last one, and what it was asked for.
    last: Option<(String, bool, Option<Rc<Image>>)>,
}

impl Backgrounds {
    pub fn new(game: &Game) -> Self {
        let read = || keyvalues::parse(&game.load(BACKGROUNDS, LARGEST_FILE).ok()?).ok();
        let pairs = read().map(|document| document.pairs).unwrap_or_default();
        let mut names = Vec::new();
        for pair in &pairs {
            if let Value::Block(list) = &pair.value {
                let own = list.iter().filter_map(|pair| match &pair.value {
                    Value::Text(name) => Some((pair.key.to_ascii_lowercase(), name.clone())),
                    Value::Block(_) => None,
                });
                names.extend(own);
            }
        }
        Self { names, last: None }
    }

    /// What the picture for a chapter is called, or that for the first one. A map has the same name.
    pub fn name(&self, chapter: &str) -> Option<&str> {
        let own = self.names.iter().find(|(name, _)| name == chapter);
        Some(&own.or(self.names.first())?.1)
    }

    /// The picture for a chapter on a screen of this size.
    pub fn picture(&mut self, game: &Game, chapter: &str, size: [u32; 2]) -> Option<Rc<Image>> {
        let name = self.name(chapter)?.to_owned();
        let is_wide = size[0] as f32 > size[1] as f32 * WIDE;
        if let Some((last, was_wide, image)) = &self.last
            && (last, *was_wide) == (&name, is_wide)
        {
            return image.clone();
        }
        let load = |end: &str| picture(game, &format!("materials/console/{name}{end}.vtf"));
        let image = if is_wide {
            load("_widescreen").or_else(|| load(""))
        } else {
            load("").or_else(|| load("_widescreen"))
        };
        self.last = Some((name, is_wide, image.clone()));
        image
    }
}

#[cfg(test)]
mod tests {
    use headwater_test_game::menu::{self, BEHIND, CHAPTER_PICTURE};
    use headwater_test_game::{Encoding, GAME, MAP, TextureFile, temporary, write_file};

    use super::*;

    /// "`chapter3.cfg` со строкой …" of `docs/behaviour/menu-saves.md`, section 7.
    #[test]
    fn a_chapter_file_names_a_map_and_can_do_nothing_else() {
        for (text, map) in [
            ("map d1_canals_01\r\n", Some("d1_canals_01")),
            ("playvideo_exitcommand intro map A;quit", Some("a")),
            ("// map b\n\"map\"\t\"c\"", Some("c")),
            ("changelevel x\nmap", None),
            ("mapx y", None),
            ("", None),
        ] {
            assert_eq!(map_of(text).as_deref(), map, "{text}");
        }
        let dir = temporary();
        menu::write(dir.path());
        let own = |name: &str| dir.path().join(GAME).join(name);
        write_file(&own("cfg/chapter3.cfg"), "map cellar\n".repeat(100_000));
        write_file(&own("cfg/chapter4.cfg"), "map empty");
        write_file(&own("maps/empty.bsp"), "");
        // As large as those of the game, which leave the rest black.
        let texture = |n: u32| match (n % 256, n / 256) {
            (0..152, 0..86) => [9, 8, 7],
            _ => [0; 3],
        };
        let file = TextureFile {
            width: 256,
            height: 128,
            levels: 1,
            image: (0..256 * 128).flat_map(texture).collect(),
            ..TextureFile::paint(1, Encoding::Bgr888, |_, _| [0; 4])
        };
        let name = "materials/vgui/chapters/chapter9a.vtf";
        write_file(&own(name), file.encode());
        let game = Game::open(dir.path(), GAME).unwrap();
        let chapters = chapters(&game);
        let found: Vec<_> = chapters
            .iter()
            .map(|chapter| (&chapter.name[..], &chapter.map[..], chapter.is_there))
            .collect();
        let expected = [
            ("1", MAP, true),
            ("2", MAP, true),
            ("3", "", false),
            ("4", "empty", false),
            ("9", "../../secret", false),
            ("9a", MAP, true),
            ("10", "attic", false),
        ];
        assert_eq!(found, expected);
        let picture = chapters[0].picture.as_ref().unwrap();
        assert_eq!(picture.pixels[..3], CHAPTER_PICTURE);
        assert!(chapters[1].picture.is_none());
        let picture = chapters[5].picture.as_ref().unwrap();
        assert_eq!(picture.size, [152, 86]);
        let is_whole = |pixel: &[u8; 4]| pixel[..3] == [7, 8, 9];
        assert!(picture.pixels.as_chunks().0.iter().all(is_whole));

        let mut backgrounds = Backgrounds::new(&game);
        let mut color = |chapter: &str, size: [u32; 2]| {
            let image = backgrounds.picture(&game, chapter, size)?;
            Some([0, 1, 2].map(|n| image.pixels[n]))
        };
        assert_eq!(color("2", [640, 480]), Some(BEHIND[0]));
        assert_eq!(color("2", [1920, 1080]), Some(BEHIND[1]));
        // There is only one for this chapter, and none for another.
        assert_eq!(color("9a", [1920, 1080]), Some(BEHIND[2]));
        assert_eq!(color("", [640, 480]), Some(BEHIND[0]));
    }

    #[test]
    fn a_game_without_chapters_offers_its_own_maps() {
        let dir = temporary();
        let write = |name: &str| write_file(&dir.path().join(name), "not empty");
        write(&format!("{GAME}/maps/own_background01.bsp"));
        write(&format!("{GAME}/maps/attic.bsp"));
        write("common/maps/other.bsp");
        let game = Game::open(dir.path(), GAME).unwrap();
        let maps: Vec<_> = chapters(&game).into_iter().map(|c| c.map).collect();
        assert_eq!(maps, ["attic", MAP]);
        assert!(
            Backgrounds::new(&game)
                .picture(&game, "1", [640, 480])
                .is_none()
        );
        assert!(chapters(&Game::default()).is_empty());
    }
}
