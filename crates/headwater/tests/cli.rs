use std::io::BufReader;
use std::path::Path;
use std::process::{Command, Output};

use headwater_movement::PLACEHOLDERS;
use headwater_test_game::{
    CRATE, GAME, MAP, PLAYER_START, SHARED_NAME, TITLE, TempDir, keep_apart, map, temporary,
    write_file,
};

/// The program, with its files away from those of whoever runs the tests.
fn program() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_headwater"));
    keep_apart(&mut command, Path::new(env!("CARGO_TARGET_TMPDIR")));
    command
}

fn headwater(args: &[&str]) -> Output {
    program().args(args).output().expect("the program starts")
}

fn find(root: &Path, game: &str, file: &str) -> (Option<i32>, String, String) {
    run("where", root, game, file)
}

fn run(command: &str, root: &Path, game: &str, file: &str) -> (Option<i32>, String, String) {
    let output = headwater(&[command, root.to_str().unwrap(), game, file]);
    (
        output.status.code(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

#[test]
fn help_goes_to_stdout() {
    let output = headwater(&["--help"]);
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("Usage: headwater"));
}

#[test]
fn wrong_arguments_print_help_and_fail() {
    for args in [
        &["--unknown"][..],
        &["open"],
        &["open", "folder"],
        &["open", "folder", "game", "--unknown"],
        &["where"],
        &["where", "folder", "game"],
        &["where", "folder", "game", "file", "extra"],
        &["map", "folder", "game"],
        &["map", "folder", "game", "map", "--baseline"],
        &["open", "folder", "game", "map", "--unknown"],
        &["open", "folder", "game", "map", "--at", "1,2"],
        &["shot", "folder", "game", "map"],
        &["shot", "folder", "game", "map", "a.png", "--size", "0x0"],
    ] {
        let output = headwater(args);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        let help = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(help.contains("Usage: headwater") && help.contains("Examples: headwater open"));
    }
}

#[test]
fn where_lists_the_winner_first_and_leaves_the_game_alone() {
    let dir = temporary();
    dir.make_read_only();
    let before = dir.snapshot();
    let (code, stdout, stderr) = find(dir.path(), GAME, r"Scripts\ORDER.txt");
    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(dir.snapshot(), before);

    let lines: Vec<_> = stdout.lines().skip(1).collect();
    let expected = [
        ("used", "file", "lantern/custom/alpha/scripts/order.txt"),
        ("hidden", "archive", "lantern/custom/Beta_dir.vpk"),
        ("hidden", "file", "lantern/custom/gamma/scripts/order.txt"),
        ("hidden", "archive", "lantern/pak_dir.vpk"),
        ("hidden", "file", "lantern/scripts/order.txt"),
        ("hidden", "archive", "common/common.vpk"),
        ("hidden", "file", "common/scripts/order.txt"),
    ];
    assert_eq!(lines.len(), expected.len(), "{stdout}");
    for (line, (role, kind, path)) in lines.iter().zip(expected) {
        let path = dir.path().join(path);
        let words: Vec<_> = line.split_whitespace().collect();
        assert_eq!(words, [role, kind, path.to_str().unwrap()]);
    }
    assert!(stderr.contains("warning: ") && stderr.contains("common/absent.vpk"));
}

#[test]
fn where_fails_with_a_reason() {
    let dir = temporary();
    let empty = TempDir::new();
    let expected = empty.path().join("nothing").join("gameinfo.txt");
    for (root, game, file, reason) in [
        (dir.path(), GAME, "no/such.txt", "no/such.txt is not in"),
        (dir.path(), GAME, "../gameinfo.txt", "`..`"),
        (
            empty.path(),
            "nothing",
            SHARED_NAME,
            expected.to_str().unwrap(),
        ),
    ] {
        let (code, stdout, stderr) = find(root, game, file);
        assert_eq!(code, Some(1));
        assert!(stdout.is_empty());
        assert!(stderr.contains(reason), "{stderr}");
    }
}

#[test]
fn map_prints_a_summary_and_unsupported_classes() {
    let dir = temporary();
    dir.make_read_only();
    let before = dir.snapshot();
    let outside = TempDir::new();
    let path = outside.path().join("own.bsp");
    write_file(&path, map().encode_packed());
    let old = outside.path().join("old.bsp");
    write_file(&old, map().into_version_19().encode());
    for name in [MAP, path.to_str().unwrap(), old.to_str().unwrap()] {
        let (code, stdout, stderr) = run("map", dir.path(), GAME, name);
        assert_eq!(code, Some(0), "{stderr}");
        // Only the archive that the game itself lacks.
        assert_eq!(stderr.lines().count(), 1, "{stderr}");
        let lines: Vec<Vec<_>> = stdout
            .lines()
            .map(|line| line.split_whitespace().collect())
            .collect();
        for expected in [
            &["displacements", "1"][..],
            &["models", "4"],
            &["brushes", "42"],
            &["static", "props", "1"],
            &["entities", "8"],
            &["embedded", "files", "3"],
            &["models", "1", "0"],
            &["places", "1", "0", "0"],
            // Thirteen names in the map, one of its model and six sides of the sky; what is hidden
            // needs no texture.
            &["materials", "20", "0", "0"],
            &["textures", "20", "0", "0"],
            // DXT1 and DXT5 with 64 x 64 pixels and 7 levels, and one more in DXT1.
            &["normals", "in", "it:", "9", "KiB,", "unpacked", "43", "KiB"],
            &["detail", "in", "it:", "3", "KiB,", "unpacked", "22", "KiB"],
            &["6", "$ignorez"],
            &["1", "proxy", "waterlod"],
        ] {
            assert!(lines.contains(&expected.to_vec()), "{stdout}");
        }
        // Doors, triggers and people are no news.
        assert_eq!(lines.last(), Some(&vec!["2", "info_lantern"]), "{stdout}");
    }
    assert_eq!(dir.snapshot(), before);
}

#[test]
fn map_counts_what_became_of_things_that_can_move() {
    let dir = temporary();
    let mut file = map();
    file.lumps[0].pop();
    let entities = [
        format!("\"classname\" \"prop_physics\"\n\"model\" \"{CRATE}\""),
        format!("\"classname\" \"prop_physics\"\n\"model\" \"{CRATE}\"\n\"StartDisabled\" \"1\""),
        "\"classname\" \"npc_unheard_of\"".to_owned(),
    ];
    let text = entities
        .map(|entity| format!("{{\n{entity}\n}}\n"))
        .concat()
        + "\0";
    file.lumps[0].extend(text.into_bytes());
    let path = format!("{GAME}/maps/{MAP}.bsp");
    write_file(&dir.path().join(path), file.encode());
    let (code, stdout, stderr) = run("map", dir.path(), GAME, MAP);
    assert_eq!(code, Some(0), "{stderr}");
    let lines: Vec<Vec<_>> = stdout
        .lines()
        .map(|line| line.split_whitespace().collect())
        .collect();
    for expected in [
        ["1", "1", "0", "0", "prop_physics"],
        ["0", "0", "0", "1", "npc_unheard_of"],
    ] {
        assert!(lines.contains(&expected.to_vec()), "{stdout}");
    }
    // They are supported, so the list of the others does not have them.
    assert!(!lines.contains(&vec!["2", "prop_physics"]), "{stdout}");
    let is_line = |line: &&str| line.contains("npc_unheard_of is not shown");
    assert_eq!(stderr.lines().filter(is_line).count(), 1, "{stderr}");
}

#[test]
fn map_counts_missing_and_unknown_materials() {
    let dir = temporary();
    let folder = dir.path().join(GAME).join("Materials/lantern");
    std::fs::remove_file(folder.join("floor.vmt")).unwrap();
    std::fs::remove_file(folder.join("grate.vtf")).unwrap();
    write_file(
        &folder.join("glass.vmt"),
        "Marble { $basetexture lantern/glass }",
    );
    let (code, stdout, stderr) = run("map", dir.path(), GAME, MAP);
    assert_eq!(code, Some(0), "{stderr}");
    let lines: Vec<Vec<_>> = stdout
        .lines()
        .map(|line| line.split_whitespace().collect())
        .collect();
    assert!(
        lines.contains(&vec!["materials", "17", "2", "1"]),
        "{stdout}"
    );
    assert!(
        lines.contains(&vec!["textures", "17", "1", "0"]),
        "{stdout}"
    );
    for name in ["floor.vmt", "grate.vtf", "Marble"] {
        let count = stderr.lines().filter(|line| line.contains(name)).count();
        assert_eq!(count, 1, "{name}: {stderr}");
    }
}

#[test]
fn map_fails_with_a_reason() {
    let dir = temporary();
    let folder = dir.path().join(GAME).join("maps");
    let whole = map().encode();
    write_file(&folder.join("cut.bsp"), &whole[..whole.len() / 2]);
    let mut old = map();
    old.version = 18;
    write_file(&folder.join("old.bsp"), old.encode());
    write_file(&folder.join("empty.bsp"), "");
    for (name, reasons) in [
        ("absent", &["map absent is not found"][..]),
        ("cut", &["cut.bsp", "damaged", "truncated"]),
        (
            "old",
            &["old.bsp", "version 18", "supported versions: 19, 20"],
        ),
        ("empty", &["empty.bsp", "the file is empty"]),
    ] {
        let (code, stdout, stderr) = run("map", dir.path(), GAME, name);
        assert_eq!(code, Some(1));
        assert!(stdout.is_empty());
        for reason in reasons {
            assert!(stderr.contains(reason), "{stderr}");
        }
    }
}

/// Draws a map into a file without a display. Returns what the program printed and the picture.
fn shot(root: &Path, map: &str, options: &[&str]) -> (Output, Option<(png::OutputInfo, Vec<u8>)>) {
    shot_with_logs_in(Path::new(env!("CARGO_TARGET_TMPDIR")), root, map, options)
}

fn shot_with_logs_in(
    logs: &Path,
    root: &Path,
    map: &str,
    options: &[&str],
) -> (Output, Option<(png::OutputInfo, Vec<u8>)>) {
    let out = TempDir::new();
    let file = out.path().join("picture.png");
    let output = program()
        .env("XDG_STATE_HOME", logs)
        .args(["shot", root.to_str().unwrap(), GAME, map])
        .arg(&file)
        .args(["--validate", "--size", "90x60"])
        .args(options)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .unwrap();
    let picture = std::fs::File::open(file).ok().map(|file| {
        let mut reader = png::Decoder::new(BufReader::new(file)).read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut pixels).unwrap();
        (info, pixels)
    });
    (output, picture)
}

#[test]
fn shot_saves_the_chosen_view_without_a_display() {
    let dir = temporary();
    dir.make_read_only();
    let before = dir.snapshot();
    let outside = TempDir::new();
    let path = outside.path().join("own.bsp");
    write_file(&path, map().encode());

    let [x, y, z] = PLAYER_START;
    let eyes = format!("{x},{y},{}", f64::from(z) + PLACEHOLDERS.standing_eyes);
    let mut pictures = Vec::new();
    for (map, options) in [
        (MAP, &[][..]),
        (MAP, &["--at", &eyes, "--look", "0,270"]),
        (
            path.to_str().unwrap(),
            &["--at", "30,30,200", "--look", "25,45"],
        ),
        (MAP, &["--at", "30,30,200", "--look", "25,45", "--baseline"]),
    ] {
        let (output, picture) = shot(dir.path(), map, options);
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        assert_eq!(output.status.code(), Some(0), "{errors}");
        assert!(!errors.contains("Vulkan"), "{errors}");
        let printed = String::from_utf8_lossy(&output.stdout).into_owned();
        assert!(printed.contains("graphics card: "), "{printed}");
        let is_unpacked = printed.contains("textures unpacked");
        assert_eq!(is_unpacked, options.contains(&"--baseline"), "{printed}");
        let (info, pixels) = picture.unwrap();
        assert_eq!((info.width, info.height), (90, 60));
        assert_eq!(info.color_type, png::ColorType::Rgb);
        pictures.push(pixels);
    }
    // The start of the map, then the same place given by numbers.
    assert_eq!(pictures[0], pictures[1]);
    assert_ne!(pictures[0], pictures[2]);
    assert_eq!(dir.snapshot(), before);
}

#[test]
fn problems_with_the_card_the_display_and_the_file_are_explained() {
    let dir = temporary();
    let root = dir.path().to_str().unwrap();
    let nowhere = dir.path().join("no folder/a.png");
    let nowhere = nowhere.to_str().unwrap();
    let no_driver = ("VK_DRIVER_FILES", "/no/such/driver.json");
    // A display that does not exist, so that no real one is used.
    let no_display = ("DISPLAY", ":65000");
    for (args, (name, value), reason) in [
        (
            ["shot", root, GAME, MAP, nowhere],
            no_driver,
            "no driver for Vulkan",
        ),
        (
            ["shot", root, GAME, MAP, nowhere],
            no_display,
            "cannot write",
        ),
        (
            ["open", root, GAME, MAP, "--baseline"],
            no_display,
            "no display",
        ),
        (
            ["open", root, GAME, "absent", "--baseline"],
            no_display,
            "map absent is not found",
        ),
    ] {
        let output = program()
            .args(args)
            .env_remove("WAYLAND_DISPLAY")
            .env("SDL_VIDEO_DRIVER", "x11")
            .env(name, value)
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{errors}");
        let last = errors.lines().last().unwrap();
        assert!(
            last.starts_with("error: ") && last.contains(reason),
            "{errors}"
        );
    }
}

#[test]
fn whoever_names_no_game_is_told_what_is_wrong_too() {
    let home = TempDir::new();
    for args in [&[][..], &["--fullscreen"]] {
        let output = program()
            .args(args)
            .env("HOME", home.path())
            .env("DISPLAY", ":65000")
            .env_remove("WAYLAND_DISPLAY")
            .env("SDL_VIDEO_DRIVER", "x11")
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{errors}");
        assert!(errors.contains("error: there is no display"), "{errors}");
    }
}

fn lines_with<'a>(text: &'a str, start: &str) -> Vec<&'a str> {
    text.lines()
        .filter(|line| line.starts_with(start))
        .collect()
}

/// Scenario "Разбор проблемы", and "Нет текстуры" of `map-rendering`: the substitute is seen, and
/// the log names each missing file once.
#[test]
fn the_log_tells_what_ran_on_what_and_which_files_are_missing() {
    let dir = temporary();
    let folder = dir.path().join(GAME).join("Materials/lantern");
    std::fs::remove_file(folder.join("floor.vmt")).unwrap();
    std::fs::remove_file(folder.join("grate.vtf")).unwrap();
    dir.make_read_only();
    let before = dir.snapshot();
    let logs = TempDir::new();
    let (output, picture) = shot_with_logs_in(logs.path(), dir.path(), MAP, &["--baseline"]);
    assert!(output.status.success(), "{output:?}");
    // The floor lies in front of the start.
    let (_, pixels) = picture.unwrap();
    let is_magenta = |pixel: &&[u8; 3]| pixel[0] > 240 && pixel[1] < 15 && pixel[2] > 240;
    let magenta = pixels.as_chunks().0.iter().filter(is_magenta).count();
    assert!(magenta * 30 > pixels.len() / 3, "{magenta} pixels");
    assert_eq!(dir.snapshot(), before);

    let path = logs.path().join("headwater/headwater.log");
    let log = std::fs::read_to_string(&path).unwrap();
    let printed = String::from_utf8(output.stdout).unwrap();
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(printed.contains(path.to_str().unwrap()), "{printed}");
    let version = concat!("Headwater ", env!("CARGO_PKG_VERSION"), ", linux ");
    assert!(log.starts_with(version), "{log}");
    let [arguments] = lines_with(&log, "arguments: ")[..] else {
        panic!("{log}");
    };
    assert!(arguments.contains("--baseline"), "{log}");
    assert_eq!(lines_with(&log, "game: "), [format!("game: {TITLE}")]);
    let map = dir.path().join(GAME).join(format!("maps/{MAP}.bsp"));
    let map = format!("map: {MAP}, {}", map.display());
    assert_eq!(lines_with(&log, "map: "), [map]);
    let card = lines_with(&log, "graphics card: ");
    assert_eq!(card, lines_with(&printed, "graphics card: "));
    assert!(card.len() == 1 && card[0].contains(", driver "), "{log}");
    for name in ["floor.vmt", "grate.vtf", "common/absent.vpk"] {
        let count = log.lines().filter(|line| line.contains(name)).count();
        assert_eq!(count, 1, "{name}: {log}");
    }
    assert_eq!(
        lines_with(&log, "warning: "),
        lines_with(&errors, "warning: ")
    );
    assert_eq!(log.lines().last(), Some("finished"));
}

#[test]
fn a_failed_run_leaves_its_reason_in_the_home_folder() {
    let dir = temporary();
    let root = dir.path().to_str().unwrap();
    let home = TempDir::new();
    let elsewhere = TempDir::new();
    // The rules of the system forbid a relative folder; it would lead to where the user stands.
    for (state, map) in [(None, "first"), (Some("state"), "second")] {
        let mut command = program();
        match state {
            Some(state) => command.env("XDG_STATE_HOME", state),
            None => command.env_remove("XDG_STATE_HOME"),
        };
        let output = command
            .env("HOME", home.path())
            .args(["open", root, GAME, map])
            .current_dir(elsewhere.path())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{output:?}");
    }
    let folder = home.path().join(".local/state/headwater");
    for (name, map) in [("headwater.1.log", "first"), ("headwater.log", "second")] {
        let log = std::fs::read_to_string(folder.join(name)).unwrap();
        let last = log.lines().last().unwrap();
        let reason = format!("error: map {map} is not found");
        assert!(last.starts_with(&reason), "{log}");
    }
    assert_eq!(std::fs::read_dir(elsewhere.path()).unwrap().count(), 0);
}

#[test]
fn a_picture_is_saved_even_if_there_can_be_no_log() {
    let dir = temporary();
    let file = dir.path().join(GAME).join("gameinfo.txt");
    let (output, picture) = shot_with_logs_in(&file, dir.path(), MAP, &[]);
    assert!(output.status.success() && picture.is_some(), "{output:?}");
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(errors.matches("there is no log of this run").count(), 1);
}
