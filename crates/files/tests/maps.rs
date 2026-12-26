//! Scenarios of `openspec/changes/open-first-map/specs/map-loading/spec.md`, except the starting
//! place of the player and those that need the bought game or the editor.

use std::ffi::OsStr;
use std::fs;

use headwater_files::Game;
use headwater_formats::GamePath;
use headwater_test_game::{
    Archive, EMBEDDED_MATERIAL, EMBEDDED_TEXT, GAME, MAP, PackedFile, REPLACED_MATERIAL, TITLE,
    TempDir, WALL_IN_GAME, WALL_IN_MAP, map, temporary, write_file, zip,
};

fn open(dir: &TempDir) -> Game {
    let game = Game::open(dir.path(), GAME).unwrap();
    game.take_warnings();
    game
}

fn read_all(game: &Game, name: &str) -> Vec<String> {
    game.find_all(&GamePath::new(name).unwrap())
        .map(|found| String::from_utf8(game.read(&found).unwrap()).unwrap())
        .collect()
}

#[test]
fn a_map_is_opened_by_name_from_a_folder_or_an_archive() {
    let dir = temporary();
    let mut game = open(&dir);
    let map = game.open_map(OsStr::new("CELLAR")).unwrap();
    assert_eq!(map.models.len(), 4);
    assert_eq!(game.take_warnings(), [""; 0]);
    let path = dir.path().join(GAME).join("maps/cellar.bsp");
    assert_eq!(game.map_path(), Some(path.as_path()));

    let name = "maps/packed.v2.bsp";
    let archive = Archive {
        version: 2,
        files: vec![PackedFile::new(name, headwater_test_game::map().encode()).part(0)],
    };
    archive.write(&dir.path().join(GAME).join("custom"), "maps");
    let mut game = open(&dir);
    let map = game.open_map(OsStr::new("Packed.v2")).unwrap();
    assert_eq!(map.name, "packed.v2");
}

#[test]
fn a_map_outside_the_game_is_opened_by_its_full_path() {
    let dir = temporary();
    let outside = TempDir::new();
    let path = outside.path().join("any name.map");
    write_file(&path, map().encode());
    let mut game = open(&dir);
    let opened = game.open_map(path.as_os_str()).unwrap();
    assert_eq!(opened.name, "any name");
    assert_eq!(game.map_path(), Some(path.as_path()));
    // The content of the game is still there.
    assert_eq!(read_all(&game, "only_common.txt"), ["last place"]);

    fs::remove_file(&path).unwrap();
    let error = game.open_map(path.as_os_str()).unwrap_err();
    assert!(error.contains(path.to_str().unwrap()), "{error}");
}

#[test]
fn a_map_that_cannot_be_opened_leaves_the_open_one_alone() {
    let dir = temporary();
    write_file(&dir.path().join(GAME).join("maps/bad.bsp"), "no map");
    let mut game = open(&dir);
    game.open_map(OsStr::new(MAP)).unwrap();
    let path = game.map_path().unwrap().to_owned();
    for name in ["absent", "bad"] {
        assert!(game.open_map(OsStr::new(name)).is_err());
        assert_eq!(game.map_path(), Some(path.as_path()));
        assert_eq!(read_all(&game, EMBEDDED_MATERIAL), [EMBEDDED_TEXT]);
    }
}

#[test]
fn a_missing_map_is_named() {
    let dir = temporary();
    let mut game = open(&dir);
    let error = game.open_map(OsStr::new("absent")).unwrap_err();
    assert_eq!(error, format!("map absent is not found in {TITLE}"));
    for name in ["cellar.BSP", "maps/cellar", r"maps\cellar", "../cellar"] {
        let error = game.open_map(OsStr::new(name)).unwrap_err();
        assert!(error.contains("without folder and extension"), "{error}");
    }
    assert!(game.open_map(OsStr::new("")).is_err());
}

#[test]
fn embedded_files_come_before_the_game_while_the_map_is_open() {
    let dir = temporary();
    let plain = dir.path().join(GAME).join("maps/plain.bsp");
    let mut without = map();
    without.embedded.clear();
    write_file(&plain, without.encode());
    write_file(
        &dir.path().join(GAME).join("maps/packed.bsp"),
        map().encode_packed(),
    );

    let mut game = open(&dir);
    assert_eq!(read_all(&game, REPLACED_MATERIAL), [WALL_IN_GAME]);
    for name in [MAP, "packed"] {
        let map = game.open_map(OsStr::new(name)).unwrap();
        assert_eq!(
            read_all(&game, r"Materials\LANTERN\Wall.vmt"),
            [WALL_IN_MAP, WALL_IN_GAME]
        );
        // The way a surface finds its material.
        let mut names = map
            .texture_data
            .iter()
            .filter_map(|data| map.material(data));
        let name = names.find(|name| name.lowercase() == EMBEDDED_MATERIAL.as_bytes());
        let found = game.find(&name.unwrap()).unwrap();
        assert!(found.is_packed());
        assert_eq!(found.path(), game.map_path().unwrap());
        assert_eq!(game.read(&found).unwrap(), EMBEDDED_TEXT.as_bytes());
    }
    game.open_map(OsStr::new("plain")).unwrap();
    assert_eq!(read_all(&game, REPLACED_MATERIAL), [WALL_IN_GAME]);
    assert!(read_all(&game, EMBEDDED_MATERIAL).is_empty());
    assert_eq!(game.take_warnings(), [""; 0]);
}

#[test]
fn a_damaged_embedded_file_gives_way_to_the_game() {
    let dir = temporary();
    let mut changed = map();
    let mut archive = zip(&changed.embedded, false);
    let content = WALL_IN_MAP.as_bytes();
    let at = archive
        .windows(content.len())
        .position(|bytes| bytes == content);
    archive[at.unwrap()] ^= 1;
    changed.lumps[40] = archive;
    write_file(
        &dir.path().join(GAME).join("maps/changed.bsp"),
        changed.encode(),
    );
    let mut game = open(&dir);
    game.open_map(OsStr::new("changed")).unwrap();
    assert_eq!(read_all(&game, REPLACED_MATERIAL), [WALL_IN_GAME]);
    let warnings = game.take_warnings();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("changed.bsp") && warnings[0].contains("wrong checksum"));
}

#[test]
fn bad_maps_are_named_with_the_reason() {
    let dir = temporary();
    let path = dir.path().join(GAME).join("maps/bad.bsp");
    let whole = map().encode();
    let mut old = map();
    old.version = 18;
    for (data, reasons) in [
        (whole[..2000].to_vec(), ["damaged", "truncated"]),
        (old.encode(), ["version 18", "supported versions: 19, 20"]),
        (Vec::new(), ["cannot open", "the file is empty"]),
        (vec![b'x'; 5000], ["not a map", "signature"]),
    ] {
        write_file(&path, data);
        let mut game = open(&dir);
        let error = game.open_map(OsStr::new("bad")).unwrap_err();
        assert!(error.contains(path.to_str().unwrap()), "{error}");
        assert!(reasons.iter().all(|part| error.contains(part)), "{error}");
    }
}

#[test]
fn a_limit_on_the_size_holds_wherever_the_file_lies() {
    let dir = temporary();
    let mut game = open(&dir);
    game.open_map(OsStr::new(MAP)).unwrap();
    for (name, is_packed) in [
        ("scripts/order.txt", false),
        ("materials/metal/mixed.txt", true),
        (EMBEDDED_MATERIAL, true),
    ] {
        let found = game.find(&GamePath::new(name).unwrap()).unwrap();
        assert_eq!(found.is_packed(), is_packed);
        let content = game.read(&found).unwrap();
        let size = content.len() as u64;
        assert_eq!(game.read_limited(&found, size), Ok(content));
        let error = game.read_limited(&found, size - 1).unwrap_err();
        assert!(error.contains("larger than"), "{error}");
        assert!(error.contains(found.path().to_str().unwrap()), "{error}");
    }
}
