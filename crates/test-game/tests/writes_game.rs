use headwater_test_game::{GAME, SHARED_NAME, TITLE, TempDir, write};

#[test]
fn writes_gameinfo_folders_and_archives_and_cleans_up() {
    let dir = TempDir::new();
    write(dir.path());

    let game = dir.path().join(GAME);
    let gameinfo = std::fs::read_to_string(game.join("gameinfo.txt")).unwrap();
    assert!(gameinfo.contains(TITLE));
    assert!(game.join("custom/alpha").join(SHARED_NAME).is_file());
    assert!(game.join(SHARED_NAME).is_file());
    for name in ["pak_dir.vpk", "pak_000.vpk", "pak_001.vpk"] {
        assert!(game.join(name).is_file(), "{name}");
    }
    let archive = std::fs::read(game.join("pak_dir.vpk")).unwrap();
    assert!(archive.starts_with(&[0x34, 0x12, 0xaa, 0x55, 2, 0, 0, 0]));

    let path = dir.path().to_owned();
    dir.make_read_only();
    drop(dir);
    assert!(!path.exists());
}
