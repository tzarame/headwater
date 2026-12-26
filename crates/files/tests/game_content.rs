//! Scenarios of `openspec/changes/open-first-map/specs/game-content/spec.md`.

use std::fs;
use std::path::Path;

use headwater_files::{Game, installed};
use headwater_formats::{GamePath, keyvalues};
use headwater_test_game::{
    Archive, GAME, PackedFile, SHARED_NAME, SHARED_ORDER, TITLE, TempDir, pak, temporary,
    write_file,
};

fn open(dir: &TempDir) -> Game {
    Game::open(dir.path(), GAME).unwrap()
}

fn read(game: &Game, name: &str) -> Result<String, String> {
    let found = game
        .find(&GamePath::new(name).unwrap())
        .ok_or_else(|| format!("{name} is not found"))?;
    Ok(String::from_utf8(game.read(&found)?).unwrap())
}

fn read_all(game: &Game, name: &str) -> Vec<String> {
    game.find_all(&GamePath::new(name).unwrap())
        .map(|found| String::from_utf8(game.read(&found).unwrap()).unwrap())
        .collect()
}

/// A game with one loose file `loose.txt` and the given `SearchPaths`.
fn with_search_paths(entries: &str) -> TempDir {
    let dir = TempDir::new();
    let text = format!("GameInfo {{ FileSystem {{ SearchPaths {{\n{entries}\n}} }} }}");
    write_file(&dir.path().join(GAME).join("gameinfo.txt"), text);
    write_file(&dir.path().join(GAME).join("loose.txt"), "loose");
    dir
}

// Requirement: mounting the game folder.

#[test]
fn another_game_is_mounted_by_its_own_gameinfo() {
    let dir = temporary();
    let game = open(&dir);
    assert_eq!(game.title(), TITLE);
    assert_eq!(read(&game, "only_common.txt").unwrap(), "last place");
    for name in ["binary.txt", "only_platform.txt", "readme.txt"] {
        assert!(read(&game, name).is_err(), "{name} is not game content");
    }
    let warnings = game.take_warnings();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("common/absent.vpk"));
}

/// Installed games have such files, for example models of weapons.
#[test]
fn an_empty_file_does_not_hide_a_whole_one() {
    let dir = temporary();
    let custom = dir.path().join(GAME).join("custom");
    let archive = Archive {
        version: 2,
        files: vec![PackedFile::new("only_common.txt", "")],
    };
    archive.write(&custom, "aaa");
    for name in ["only_common.txt", "nothing.txt"] {
        write_file(&custom.join("alpha").join(name), "");
    }
    let game = open(&dir);
    assert_eq!(read_all(&game, "only_common.txt"), ["", "", "last place"]);
    assert_eq!(read(&game, "only_common.txt").unwrap(), "last place");
    assert_eq!(game.load("only_common.txt", 100).unwrap(), b"last place");
    // Without another one it is there, but nobody can load anything from it.
    assert_eq!(read(&game, "nothing.txt").unwrap(), "");
    let reason = game.load("nothing.txt", 100).unwrap_err();
    assert_eq!(reason, "the file is not found");
}

#[test]
fn every_kind_of_packed_file_is_read_whole() {
    let game_dir = temporary();
    let game = open(&game_dir);
    for file in pak().files.iter().filter(|file| file.name != SHARED_NAME) {
        assert_eq!(
            read(&game, &file.name).unwrap().as_bytes(),
            file.data,
            "{}",
            file.name
        );
    }
    assert_eq!(read(&game, "sound/hum.txt").unwrap(), "hum");
    // No checksum was wrong.
    assert_eq!(game.take_warnings().len(), 1);
}

#[test]
fn a_folder_without_a_game_names_the_missing_file() {
    let dir = TempDir::new();
    fs::create_dir(dir.path().join("folder")).unwrap();
    for name in ["folder", "absent"] {
        let error = Game::open(dir.path(), name).err().unwrap();
        let expected = dir.path().join(name).join("gameinfo.txt");
        assert!(error.contains(expected.to_str().unwrap()), "{error}");
    }
}

#[test]
fn a_bad_gameinfo_is_an_error_with_its_name() {
    for (text, reason) in [
        ("GameInfo {".to_owned(), "line 1"),
        ("Other { }".to_owned(), "GameInfo"),
        ("GameInfo { game x }".to_owned(), "SearchPaths"),
        (
            "GameInfo{FileSystem{SearchPaths{game absent}}}".to_owned(),
            "folder absent does not exist",
        ),
        (
            format!("GameInfo {{ }} //{}", "x".repeat(1 << 20)),
            "larger",
        ),
    ] {
        let dir = TempDir::new();
        let path = dir.path().join(GAME).join("gameinfo.txt");
        write_file(&path, text);
        let error = Game::open(dir.path(), GAME).err().unwrap();
        assert!(error.contains(path.to_str().unwrap()), "{error}");
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn unusable_entries_are_reported_and_skipped() {
    let dir = with_search_paths(
        "game |unknown|x\ngame |broken\ngame { a b }\ngame |gameinfo_path|.\ngame |gameinfo_path|",
    );
    let game = open(&dir);
    assert_eq!(read_all(&game, "loose.txt"), ["loose"], "no place twice");
    let warnings = game.take_warnings();
    assert_eq!(warnings.len(), 3, "{warnings:?}");
    for (warning, line) in warnings.iter().zip(["line 2", "line 3", "line 4"]) {
        assert!(warning.contains(line), "{warning}");
    }
}

#[test]
fn places_may_lie_outside_the_game_and_variables_may_not_become_absolute() {
    let dir = with_search_paths("game ../Shared\ngame |gameinfo_path|/sub");
    let outer = TempDir::new();
    let root = outer.path().join("root");
    fs::create_dir(&root).unwrap();
    fs::rename(dir.path().join(GAME), root.join(GAME)).unwrap();
    write_file(&outer.path().join("shared/outside.txt"), "outside");
    write_file(&root.join(GAME).join("sub/inside.txt"), "inside");

    let game = Game::open(&root, GAME).unwrap();
    assert_eq!(read(&game, "outside.txt").unwrap(), "outside");
    assert_eq!(read(&game, "inside.txt").unwrap(), "inside");
}

// Requirement: search order.

#[test]
fn the_place_listed_first_wins() {
    let dir = temporary();
    let game = open(&dir);
    assert_eq!(read(&game, SHARED_NAME).unwrap(), SHARED_ORDER[0]);
    assert_eq!(read_all(&game, SHARED_NAME), SHARED_ORDER);
}

#[test]
fn order_comes_from_the_file_only() {
    for (entries, expected) in [
        (
            "game lantern/a.vpk\ngame |gameinfo_path|.",
            ["packed", "loose"],
        ),
        (
            "game |gameinfo_path|.\ngame lantern/a.vpk",
            ["loose", "packed"],
        ),
    ] {
        let dir = with_search_paths(entries);
        let archive = Archive {
            version: 2,
            files: vec![PackedFile::new("loose.txt", "packed")],
        };
        archive.write(&dir.path().join(GAME), "a");
        assert_eq!(read_all(&open(&dir), "loose.txt"), expected);
    }
}

// Requirement: names without regard to case.

#[test]
fn case_and_separators_do_not_matter() {
    let dir = temporary();
    let game = open(&dir);
    for name in [
        r"materials\brick\wall01.TXT",
        "MATERIALS/Brick/Wall01.txt",
        "./materials//brick/wall01.txt",
    ] {
        assert_eq!(read(&game, name).unwrap(), "loose wall", "{name}");
    }
    let packed = read(&game, r"Materials\METAL/Plate.txt").unwrap();
    assert_eq!(packed, "plate in part one");
}

/// Needs a file system that can hold both names.
#[cfg(target_os = "linux")]
#[test]
fn an_exact_name_is_preferred_and_the_choice_is_reported_once() {
    let dir = with_search_paths("game |gameinfo_path|.");
    let folder = dir.path().join(GAME);
    write_file(&folder.join("A/x.txt"), "upper");
    write_file(&folder.join("a/x.txt"), "lower");
    write_file(&folder.join("a/only.txt"), "only");
    let game = open(&dir);
    assert_eq!(read(&game, "a/x.txt").unwrap(), "lower");
    assert_eq!(read(&game, "A/x.txt").unwrap(), "upper");
    // The first folder in byte order lacks this file, but the game still has it.
    assert_eq!(read(&game, "A/only.txt").unwrap(), "only");
    assert_eq!(game.take_warnings().len(), 1);
}

// Requirement: the game folder does not change.

#[test]
fn the_game_stays_the_same_and_may_be_read_only() {
    // The writable copy catches writes whose failure would go unnoticed in the other one.
    for read_only in [false, true] {
        let dir = temporary();
        if read_only {
            dir.make_read_only();
        }
        let before = dir.snapshot();
        let game = open(&dir);
        assert_eq!(read_all(&game, SHARED_NAME), SHARED_ORDER);
        assert!(read(&game, "materials/metal/mixed.txt").is_ok());
        assert!(read(&game, "absent.txt").is_err());
        assert_eq!(dir.snapshot(), before);
    }
}

// Requirement: damaged archives.

#[test]
fn an_archive_cut_anywhere_is_named_and_the_rest_works() {
    let dir = temporary();
    let path = dir.path().join(GAME).join("pak_dir.vpk");
    let whole = fs::read(&path).unwrap();
    let mut others = SHARED_ORDER.to_vec();
    others.retain(|place| *place != "lantern/pak");
    for length in 0..whole.len() {
        fs::write(&path, &whole[..length]).unwrap();
        let game = open(&dir);
        let warnings = game.take_warnings().join("\n");
        assert!(warnings.contains(path.to_str().unwrap()), "{warnings}");
        assert!(warnings.contains("truncated"), "{warnings}");
        assert!(read(&game, "license").is_err(), "cut to {length} bytes");
        assert_eq!(read_all(&game, SHARED_NAME), others);
    }
}

#[test]
fn a_cut_or_missing_part_is_named_and_the_rest_works() {
    let dir = temporary();
    let path = dir.path().join(GAME).join("pak_001.vpk");
    let whole = fs::read(&path).unwrap();
    let check = |reason: &str| {
        let game = open(&dir);
        let error = read(&game, "materials/metal/mixed.txt").unwrap_err();
        assert!(error.contains("pak_001.vpk"), "{error}");
        assert!(error.contains(reason), "{error}");
        assert!(read(&game, "license").is_ok());
        assert!(read(&game, "materials/metal/small.txt").is_ok());
    };
    // `mixed.txt` is the last file of the part, so each cut damages it.
    for length in 0..whole.len() {
        fs::write(&path, &whole[..length]).unwrap();
        check("truncated");
    }
    fs::remove_file(&path).unwrap();
    check("missing");
}

#[test]
fn changed_content_is_reported() {
    let dir = temporary();
    let path = dir.path().join(GAME).join("pak_001.vpk");
    let mut data = fs::read(&path).unwrap();
    data[0] ^= 1;
    fs::write(&path, data).unwrap();
    let game = open(&dir);
    game.take_warnings();
    assert!(read(&game, "materials/metal/plate.txt").is_ok());
    let warnings = game.take_warnings();
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("pak_dir.vpk") && warnings[0].contains("plate.txt"));
}

#[test]
fn wildcard_mounts_one_archive_per_set() {
    let dir = with_search_paths("game |gameinfo_path|.\ngame |gameinfo_path|custom/*");
    let custom = dir.path().join(GAME).join("custom");
    let archive = |text: &str, part| Archive {
        version: 1,
        files: vec![PackedFile::new("x.txt", text).part(part)],
    };
    archive("set", 0).write(&custom, "a");
    archive("single", headwater_test_game::DIRECTORY).write(&custom, "a");
    archive("orphan", 0).write(&custom, "b");
    fs::remove_file(custom.join("b_dir.vpk")).unwrap();
    let game = open(&dir);
    assert_eq!(read_all(&game, "x.txt"), ["set"]);
    let warnings = game.take_warnings();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("b_000.vpk"));
}

// Random damage. The seed is fixed, so a failure repeats.

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }

    fn damage(&mut self, data: &mut [u8]) {
        for _ in 0..=self.below(4) {
            let at = self.below(data.len());
            data[at] = [0, 1, 0x7f, 0xff, self.below(256) as u8][self.below(5)];
        }
    }
}

#[test]
fn random_damage_never_panics_or_returns_too_much() {
    // Only the damaged archive: mounting the other places every time would take most of the time.
    let dir = with_search_paths("game lantern/pak.vpk\ngame |gameinfo_path|.");
    pak().write(&dir.path().join(GAME), "pak");
    let gameinfo = fs::read(temporary().path().join(GAME).join("gameinfo.txt")).unwrap();
    let path = dir.path().join(GAME).join("pak_dir.vpk");
    let whole = fs::read(&path).unwrap();
    let parts: usize = ["pak_000.vpk", "pak_001.vpk"]
        .iter()
        .map(|name| file_size(&dir.path().join(GAME).join(name)))
        .sum();
    let mut random = Random(0x4865_6164_7761_7465);
    let (mut mounted, mut rejected) = (0, 0);
    for _ in 0..3000 {
        let mut data = whole.clone();
        random.damage(&mut data);
        fs::write(&path, &data).unwrap();
        let game = open(&dir);
        if game.take_warnings().join("\n").contains("is not used") {
            rejected += 1;
        } else {
            mounted += 1;
        }
        for file in pak().files {
            for found in game.find_all(&GamePath::new(&file.name).unwrap()) {
                if let Ok(content) = game.read(&found) {
                    assert!(content.len() <= whole.len() + parts);
                }
            }
        }
    }
    assert!(mounted > 100 && rejected > 100, "{mounted} {rejected}");

    for _ in 0..20_000 {
        let mut data = gameinfo.clone();
        random.damage(&mut data);
        let _ = keyvalues::parse(&data);
    }
}

fn file_size(path: &Path) -> usize {
    fs::metadata(path).unwrap().len() as usize
}

/// Lists for the menu: `docs/behaviour/menu-saves.md`, 1.7.
#[test]
fn files_of_a_folder_are_listed_with_and_without_those_of_other_games() {
    let dir = temporary();
    let write = |name: &str| write_file(&dir.path().join(name), "x");
    write(&format!("{GAME}/Cfg/Chapter1.CFG"));
    write(&format!("{GAME}/Cfg/more/chapter2.cfg"));
    write("common/cfg/chapter1.cfg");
    write("common/cfg/chapter9.cfg");
    let game = open(&dir);
    let names = |folder: &str, is_own| {
        let names = game.names(&GamePath::new(folder).unwrap(), is_own);
        names.into_iter().collect::<Vec<_>>()
    };
    assert_eq!(names("cfg", true), ["chapter1.cfg"]);
    assert_eq!(names("CFG", false), ["chapter1.cfg", "chapter9.cfg"]);
    // Packed ones too, and no folders.
    let own = names("materials/metal", true);
    assert_eq!(own, ["inside.txt", "mixed.txt", "plate.txt", "small.txt"]);
    assert!(names("sound", true).is_empty());
    assert_eq!(names("sound", false), ["hum.txt"]);
    assert!(names("absent", false).is_empty());

    let find = |name: &str| game.find_own(&GamePath::new(name).unwrap());
    let found = find("cfg/chapter1.cfg").unwrap();
    assert!(found.path().ends_with("Cfg/Chapter1.CFG"));
    assert!(find("cfg/chapter9.cfg").is_none());
    assert_eq!(game.folder(), dir.path().canonicalize().unwrap().join(GAME));
    assert_eq!((game.app(), game.logo()), (0, &[][..]));
}

#[test]
fn games_with_maps_are_found_in_a_folder() {
    let dir = temporary();
    let write = |name: &str, text: &str| write_file(&dir.path().join(name), text);
    let info = |more: &str| format!("GameInfo {{ {more} }}");
    write(
        "second/GameInfo.txt",
        &info("game \"Lantern Test\" title2 \"== part two ==\""),
    );
    write("second/Maps/a.bsp", "");
    write(
        "third/gameinfo.txt",
        &info("game \"Lantern: Lost\" title2 \"losT\""),
    );
    write("third/maps/a.bsp", "");
    // Without maps, without a description, and with a damaged one.
    write("tools/gameinfo.txt", &info("game Tools"));
    std::fs::create_dir(dir.path().join("tools/maps")).unwrap();
    write("other/maps/a.bsp", "");
    write("damaged/gameinfo.txt", "GameInfo {");
    write("damaged/maps/a.bsp", "");
    let found = installed(dir.path());
    let found: Vec<_> = found
        .iter()
        .map(|own| (&own.name[..], &own.title[..]))
        .collect();
    let expected = [
        (GAME, TITLE),
        ("second", "Lantern Test: PART TWO"),
        ("third", "Lantern: Lost"),
    ];
    assert_eq!(found, expected);
    assert!(installed(&dir.path().join("absent")).is_empty());
}

/// `docs/formats/game-content.md`, 1.4.
#[test]
fn a_text_can_stand_on_others() {
    let dir = with_search_paths("game |gameinfo_path|.\ngame other");
    let write = |name: &str, text: &str| write_file(&dir.path().join(name), text);
    let own = "a 1 b { c 2 }";
    let bases = "#base \"Base.res\" #base more\\third.res #base absent.res";
    write(
        &format!("{GAME}/resource/own.res"),
        &format!("{bases} {own}"),
    );
    // In another place, but in the same folder. It names the first one and itself again.
    let text = "a 3 d 4 #base OWN.res #base base.res #base more/third.res";
    write("other/resource/base.res", text);
    write(
        &format!("{GAME}/resource/more/third.res"),
        "a 5 e 6 #include x",
    );
    let game = open(&dir);
    let document = game.load_pairs("resource/own.res", 1000).unwrap();
    let keys: Vec<_> = document.pairs.iter().map(|pair| &pair.key[..]).collect();
    assert_eq!(keys, ["a", "b", "a", "d", "a", "e"]);
    assert_eq!(keyvalues::find_text(&document.pairs, "a"), Some("1"));
    let warnings = document.warnings.join("; ");
    assert_eq!(document.warnings.len(), 2, "{warnings}");
    assert!(warnings.contains("absent.res: the file is not found"));
    assert!(warnings.contains("#include"));
    assert!(game.load_pairs("resource/absent.res", 1000).is_err());

    // In a row, each naming the next one.
    for n in 0..12 {
        let text = format!("k{n} v #base {}.res", n + 1);
        write(&format!("{GAME}/{n}.res"), &text);
    }
    let document = game.load_pairs("0.res", 1000).unwrap();
    assert_eq!((document.pairs.len(), document.warnings.len()), (9, 1));
}
