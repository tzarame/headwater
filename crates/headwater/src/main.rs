//! The program the user runs.

// Started from the desktop of Windows, a program for the console opens a black window next to the game.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod captions;
mod chapters;
mod crash;
mod disk;
mod gamepad;
mod install;
mod keys;
mod log;
mod menu;
mod pace;
mod play;
mod preferences;
mod report;
mod saves;
mod show;
mod travel;
mod ukrainian;
mod words;

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::process::ExitCode;

use headwater_files::Game;
use headwater_formats::bsp::{Entity, Map};
use headwater_formats::{GamePath, printable};
use headwater_world::materials::{Counts, Material, Materials, Texture};
use headwater_world::models::{Model, Models};
use headwater_world::objects;
use headwater_world::placement::View;

use app::{Goal, Moment};
use log::Log;
use preferences::Store;
use report::Report;
use show::Settings;

const HELP: &str = "\
Headwater, an open engine for games made with Source.
This build shows maps with their props and people and plays their sounds. One can
walk, swim and fly in them, open doors, press buttons, climb ladders, ride, push
and carry things, take what lies there, strike, shoot, get hurt and go on to the
next map. In scenes people walk, look around, make gestures and speak, and the
first enemies attack.

Usage: headwater [OPTIONS]
       headwater open <GAME_FOLDER> <GAME> [MAP] [OPTIONS]
       headwater shot <GAME_FOLDER> <GAME> <MAP> <PICTURE> [OPTIONS]
       headwater map <GAME_FOLDER> <GAME> <MAP>
       headwater where <GAME_FOLDER> <GAME> <FILE>
       headwater report <REPORT.zip> [<GAME_FOLDER> <GAME>] [OPTIONS]
       headwater --help

Without a command the main menu opens with the game that was played last, or with
one that Steam has installed. If there is none, the window tells what to do.

GAME is the folder with gameinfo.txt inside GAME_FOLDER. MAP is a name without
folder and extension, or the full path to a file, which may lie outside the
game.

Commands:
  open   Play a map in a window, or show the main menu of the game without one.
  shot   Save one picture of a map as a PNG file. Needs no window or display.
  map    Read a whole map with its materials, textures and models and print
         what is in it.
  where  Show which mounted place a game file comes from, and which later
         places also have it.
  report Print what is in a report about a mistake and open the game in that very
         moment, or on the same place of its map if the report is from another
         version. Meanwhile nothing is saved among your own saves.

Options for `open` and `shot`:
  --at X,Y,Z        Place of the eyes instead of the start of the map. If the
                    player does not fit there, the fly mode is on. The map does
                    not begin its story then
  --look PITCH,YAW  Direction in degrees: 0,0 looks along X, 0,90 along Y,
                    90,0 down
  --size WxH        Size in pixels, 1280x720 if not given
  --fullscreen      Only for `open`, like the next two
  --volume PERCENT  Loudness from 0 to 100, 100 if not given
  --no-sound        The same as a volume of 0: sounds are not even read
  --captions LANGUAGE  Only for `open`: shows what people say as text, for
                    example in english or russian, if the game has it
  --baseline        Use only what the weakest supported graphics card has
  --rays            Trace rays for reflections, shadows and light. Needs a
                    graphics card that can do that
  --no-reflections  Show no reflections on walls, floors and things. Water keeps
                    them
  --validate        Check every Vulkan call, see docs/build.md
  --signals         Write every signal between things of the map into the log

Keys in the window: mouse to look, W A S D to walk, left Shift to run, Space to
jump, left Ctrl to crouch, E to open doors, press buttons, use chargers, lift
things and put them down, left mouse button to throw them, to strike and to shoot,
R to reload, 1 to 6 and the wheel to choose a weapon, left mouse button to take
it, F for the flashlight, Z to look closer while it is held, both with the suit,
V to fly through walls and to stop flying, F11 or Alt+Enter full screen, Escape
for the menu, F6 to save, F9 to load, F8 to report a problem. Walk at a ladder to climb it, looking
up or down. In the fly mode Space goes up, left Ctrl down and left Shift faster.
Two seconds after a death any key goes on from the last save. A gamepad works too,
see README.md.

The keys are those of cfg/config_default.cfg of the game. Other keys and more
choices go into settings.txt, in ~/.config/headwater on Linux and in
%APPDATA%\\Headwater on Windows. Options of the command line win over it.

The game is saved whenever the player comes into a map and where the map asks for
it; the last three such saves are kept, and two quick ones. Each leads to the very
moment, or to the beginning of its map if it is from another version. They are in
~/.local/share/headwater/saves on Linux and in %APPDATA%\\Headwater\\saves on
Windows.

The log of `open` and `shot` is headwater.log, in ~/.local/state/headwater on
Linux and in %LOCALAPPDATA%\\Headwater on Windows. Nothing is sent anywhere, and
nothing is ever written into the folder of the game.

Examples: headwater open \"/games/Half-Life 2\" hl2
          headwater open \"/games/Half-Life 2\" hl2 d1_trainstation_01
          headwater shot \"/games/Half-Life 2\" hl2 d1_trainstation_01 a.png
                    --at 0,0,64 --look 0,90 --size 1920x1080

Exit codes: 0 success, 1 failure or file not found, 2 wrong arguments
";

/// Entities the engine does not have to report: they are settings of the map, not things in it.
const KNOWN_CLASSES: &[&[u8]] = &[b"worldspawn", b"info_player_start", b"sky_camera"];

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    crash::watch();
    // Everything that was open is closed then, and nothing of it is used again.
    let Ok(result) = catch_unwind(AssertUnwindSafe(|| run(&args))) else {
        let is_quiet =
            |command: &OsString| ["shot", "map", "where"].iter().any(|own| command == own);
        crash::end(!args.first().is_some_and(is_quiet));
        return ExitCode::FAILURE;
    };
    match result {
        Some(Ok(())) => ExitCode::SUCCESS,
        Some(Err(message)) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
        None => {
            eprint!("{HELP}");
            ExitCode::from(2)
        }
    }
}

/// `None` if the arguments are not understood.
fn run(args: &[OsString]) -> Option<Result<(), String>> {
    if let [flag] = args
        && (flag == "--help" || flag == "-h")
    {
        print!("{HELP}");
        return Some(Ok(()));
    }
    let is_option = |arg: &OsString| arg.as_encoded_bytes().starts_with(b"--");
    if args.first().is_none_or(is_option) {
        return Some(start(args, &Settings::read(args)?));
    }
    if let [command, file, rest @ ..] = args
        && command == "report"
    {
        let (place, options) = match rest {
            [folder, game, options @ ..] if ![folder, game].into_iter().any(is_option) => {
                (Some((Path::new(folder), &**game)), options)
            }
            _ => (None, rest),
        };
        let settings = Settings::read(options)?;
        return Some(open_report(Path::new(file), place, args, &settings));
    }
    if let [command, folder, game, rest @ ..] = args
        && command == "open"
        && rest.first().is_none_or(is_option)
    {
        let settings = Settings::read(rest)?;
        return Some(logged(Path::new(folder), game, args, |game, log| {
            app::run(game, Goal::Menu, &settings, log)
        }));
    }
    let [command, folder, game, object, rest @ ..] = args else {
        return None;
    };
    let folder = Path::new(folder);
    match (command.to_str()?, rest) {
        ("where", []) => Some(show_places(folder, game, object)),
        ("map", []) => Some(show_map(folder, game, object)),
        ("open", settings) => {
            let settings = Settings::read(settings)?;
            Some(logged(folder, game, args, |game, log| {
                app::run(game, Goal::Map(object), &settings, log)
            }))
        }
        ("shot", [file, settings @ ..]) => {
            let settings = Settings::read(settings)?;
            let file = Path::new(file);
            Some(logged(folder, game, args, |game, log| {
                show::save_picture(&mut { game }, object, file, &settings, log)
            }))
        }
        _ => None,
    }
}

fn open_game(folder: &Path, game: &OsStr) -> Result<Game, String> {
    let game = game.to_str().ok_or("the game name is not valid text")?;
    Game::open(folder, game)
}

/// Opens a game and does something with it. The log tells on what and how that ended.
fn logged(
    folder: &Path,
    game: &OsStr,
    args: &[OsString],
    run: impl FnOnce(Game, &mut Log) -> Result<(), String>,
) -> Result<(), String> {
    in_log(folder, args, |log| {
        let game = open_game(folder, game)?;
        log.write(&format!("game: {}", printable(game.title().as_bytes())));
        run(game, log)
    })
}

/// Opens the main menu for somebody who names no game.
fn start(args: &[OsString], settings: &Settings) -> Result<(), String> {
    let (_, own, _) = Store::open(headwater_platform::settings_folder());
    let language = own.language();
    let place = install::find(own.game.as_ref()).into_iter().next();
    let folder = place.as_ref().map(|place| place.root.clone());
    let result = in_log(&folder.unwrap_or_default(), args, |log| {
        // One that cannot be opened is no reason to show nothing.
        let game = place.map(|place| Game::open(&place.root, &place.game.name));
        let game = game.unwrap_or_else(|| Ok(Game::default()));
        let game = game.unwrap_or_else(|reason| {
            log.warn(&[reason]);
            Game::default()
        });
        log.write(&format!("game: {}", printable(game.title().as_bytes())));
        app::run(game, Goal::Menu, settings, log)
    });
    if let Err(message) = &result {
        // Whoever has no terminal would never know.
        let log = crash::log().map(|path| path.display().to_string());
        let log = log.unwrap_or_default();
        let text = |language: &str| {
            let what = words::own("Headwater_CannotGoOn", language).unwrap_or_default();
            format!("{what}\n\n{log}\n\n{message}")
        };
        headwater_platform::tell("Headwater", &text(&language), &text("english"));
    }
    result
}

/// `folder` is that of the game. No log is written there.
fn in_log(
    folder: &Path,
    args: &[OsString],
    run: impl FnOnce(&mut Log) -> Result<(), String>,
) -> Result<(), String> {
    let logs = headwater_platform::log_folder();
    let is_apart = |logs: &std::path::PathBuf| {
        folder.as_os_str().is_empty() || !headwater_platform::is_inside(logs, folder)
    };
    let mut log = Log::start(logs.filter(is_apart));
    if let Some((path, file)) = log.file() {
        crash::write_into(path, file);
    }
    let version = version();
    let system = std::env::consts::OS;
    let processor = std::env::consts::ARCH;
    log.write(&format!("Headwater {version}, {system} {processor}"));
    log.write(&format!("system: {}", headwater_platform::system()));
    log.write(&format!("arguments: {args:?}"));
    let result = run(&mut log);
    // A log that ends without either line belongs to an engine that was killed or stopped by a driver.
    log.write(&match &result {
        Ok(()) => log::FINISHED.to_owned(),
        // In one line: the next run looks at the last one.
        Err(message) => format!("{}{}", log::FAILED, message.replace('\n', " ")),
    });
    result
}

/// Packages name the commit too: `packaging/build.sh`.
fn version() -> &'static str {
    option_env!("HEADWATER_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
}

/// Prints what is in a report and opens the game there. `place` is the folder of the games and the game.
fn open_report(
    file: &Path,
    place: Option<(&Path, &OsStr)>,
    args: &[OsString],
    settings: &Settings,
) -> Result<(), String> {
    let (own, warnings) = Report::open(file)?;
    for warning in &warnings {
        eprintln!("warning: {warning}");
    }
    print!("{}", own.describe());
    println!("This is Headwater {}.", version());
    let Some(map) = own.fact("map").filter(|map| !map.is_empty()) else {
        println!("The report is not from a map, so there is nothing to open.");
        return Ok(());
    };
    let wanted = own.fact("game").unwrap_or_default();
    let mut game = match place {
        Some((folder, name)) => open_game(folder, name)?,
        None => {
            let (_, settings, _) = Store::open(headwater_platform::settings_folder());
            let places = install::find(settings.game.as_ref()).into_iter();
            let mut games = places.filter_map(|own| Game::open(&own.root, &own.game.name).ok());
            let found = games.find(|game| saves::name_of(game) == wanted);
            found.ok_or_else(|| {
                let wanted = printable(wanted.as_bytes());
                format!("the game {wanted} is not found, name its folder after the report")
            })?
        }
    };
    // The name comes from somebody else: only maps of the game are opened.
    if !chapters::has_map(&game, map) {
        let map = printable(map.as_bytes());
        return Err(format!("{} has no map {map}", game.title()));
    }
    let folder = std::env::temp_dir().join(format!("headwater-report-{}", std::process::id()));
    let explain = |error| format!("{}: {error}", folder.display());
    // Not one that somebody else has put there.
    std::fs::create_dir(&folder).map_err(explain)?;
    let save = folder.join("moment.hws");
    let written = own
        .moment
        .as_ref()
        .map_or(Ok(()), |data| std::fs::write(&save, data));
    let start = own.numbers("place").map(|position: [f32; 3]| {
        let [pitch, yaw] = own.numbers("look").unwrap_or_default();
        play::Start {
            view: View {
                position: position.into(),
                angles: [pitch, yaw, 0.0],
            },
            is_exact: true,
            is_flying: false,
        }
    });
    let moment = Moment {
        map: map.to_owned(),
        start,
        save,
        folder: folder.clone(),
    };
    let root = game.root().to_owned();
    let result = written.map_err(explain).and_then(|()| {
        in_log(&root, args, |log| {
            log.warn(&game.take_warnings());
            app::run(
                std::mem::take(&mut game),
                Goal::Report(moment),
                settings,
                log,
            )
        })
    });
    let _ = std::fs::remove_dir_all(&folder);
    result
}

fn print_warnings(game: &Game) {
    for warning in game.take_warnings() {
        eprintln!("warning: {warning}");
    }
}

fn show_places(folder: &Path, game: &OsStr, file: &OsStr) -> Result<(), String> {
    let file = GamePath::new(file.as_encoded_bytes())?;
    let game = open_game(folder, game)?;
    let found: Vec<_> = game.find_all(&file).collect();
    print_warnings(&game);
    if found.is_empty() {
        return Err(format!("{file} is not in {}", game.title()));
    }

    println!("{file} in {}:", game.title());
    for (index, found) in found.iter().enumerate() {
        let role = if index == 0 { "used  " } else { "hidden" };
        let kind = if found.is_packed() {
            "archive"
        } else {
            "file   "
        };
        println!("  {role}  {kind}  {}", found.path().display());
    }
    Ok(())
}

fn show_map(folder: &Path, game: &OsStr, name: &OsStr) -> Result<(), String> {
    let mut game = open_game(folder, game)?;
    let map = game.open_map(name);
    print_warnings(&game);
    let map = map?;

    if let Some(path) = game.map_path() {
        println!("{} in {}:", path.display(), game.title());
    }
    println!("  {:<16} {}", "revision", map.revision);
    for (name, count) in contents(&map) {
        println!("  {name:<16} {count}");
    }
    println!("  {:<16} {}", "embedded files", game.embedded_files());
    println!(
        "  {:<16} {}",
        "light",
        if map.is_hdr { "HDR" } else { "ordinary" }
    );

    let models = Models::load(&game, &map);
    let materials = Materials::load(&game, &map, &models);
    print_warnings(&game);
    for warning in models.warnings.iter().chain(&materials.warnings) {
        eprintln!("warning: {warning}");
    }
    print_models(&map, &models);
    print_objects(&models);
    print_materials(&materials);
    let ignored = materials.ignored.into_iter().collect();
    print_counts("Material settings that have no effect yet:", ignored);
    print_counts(
        "Entities that are not supported yet:",
        unsupported_classes(&map.entities, &models),
    );
    Ok(())
}

fn print_models(map: &Map, models: &Models) {
    println!("Models that never move, and the places where they stand:");
    println!("             read  substituted  skipped");
    let is_box = |model: &&Model| model.is_substitute;
    let all = models.models.iter().flatten();
    let substituted = all.clone().filter(is_box).count();
    println!(
        "  models     {:>4}  {substituted:>11}",
        all.count() - substituted
    );
    let props = &map.static_props;
    let all = props.props.iter().map(|prop| models.of(prop));
    let substituted = all.clone().filter(is_box).count();
    println!(
        "  places     {:>4}  {substituted:>11}  {:>7}",
        all.count() - substituted,
        props.skipped
    );
}

/// Prints nothing if the map has none.
fn print_objects(models: &Models) {
    if models.object_counts.is_empty() {
        return;
    }
    println!("Props and people that can move:");
    println!("    shown  switched off  made later  without a model");
    for (class, counts) in &models.object_counts {
        let objects::Counts {
            shown,
            hidden,
            later,
            skipped,
        } = counts;
        println!("  {shown:>7}  {hidden:>12}  {later:>10}  {skipped:>15}  {class}");
    }
}

fn print_materials(materials: &Materials) {
    println!("Materials and textures, those of the sky included:");
    println!("             resolved  substituted  unsupported");
    for (name, counts) in [
        ("materials", materials.material_counts),
        ("textures", materials.texture_counts),
    ] {
        let Counts {
            resolved,
            substituted,
            unsupported,
        } = counts;
        println!("  {name:<9}  {resolved:>8}  {substituted:>11}  {unsupported:>11}");
    }
    let all = materials.materials.iter();
    let normals = |m: &Material| [m.normals, m.second_normals];
    let normals = all.clone().flat_map(normals).flatten().collect();
    let detail = all.filter_map(|material| material.detail).collect();
    for (name, numbers) in [
        ("texture memory", (0..materials.textures.len()).collect()),
        ("normals in it", normals),
        ("detail in it", detail),
    ] {
        // Many materials share a texture.
        let numbers: BTreeSet<usize> = numbers;
        let total = |size: fn(&Texture) -> u64| {
            let sizes = numbers.iter().map(|&n| size(&materials.textures[n]));
            sizes.sum::<u64>().div_ceil(1024)
        };
        println!(
            "  {name}: {} KiB, unpacked {} KiB",
            total(Texture::size),
            total(Texture::unpacked_size)
        );
    }
}

/// Prints nothing if there is nothing to count. The most frequent come first.
fn print_counts(title: &str, mut counts: Vec<(String, usize)>) {
    if counts.is_empty() {
        return;
    }
    counts.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    println!("{title}");
    for (name, count) in counts {
        println!("  {count:>5}  {name}");
    }
}

fn contents(map: &Map) -> [(&'static str, usize); 12] {
    [
        ("faces", map.faces.len()),
        ("displacements", map.displacements.iter().flatten().count()),
        ("materials", map.texture_data.len()),
        ("models", map.models.len()),
        ("brushes", map.brushes.len()),
        ("nodes", map.nodes.len()),
        ("leaves", map.leaves.len()),
        (
            "clusters",
            map.visibility.as_ref().map_or(0, |v| v.clusters()),
        ),
        ("static props", map.static_props.props.len()),
        ("overlays", map.overlays.len()),
        ("cubemaps", map.cubemaps.len()),
        ("entities", map.entities.len()),
    ]
}

fn unsupported_classes(entities: &[Entity], models: &Models) -> Vec<(String, usize)> {
    let mut counts = BTreeMap::new();
    for entity in entities {
        let class = printable(&entity.class().to_ascii_lowercase());
        let is_done =
            headwater_game::is_known(entity.class()) || models.object_counts.contains_key(&class);
        if !KNOWN_CLASSES.contains(&entity.class()) && !is_done {
            *counts.entry(entity.class()).or_default() += 1;
        }
    }
    counts
        .into_iter()
        .map(|(class, count)| (printable(class), count))
        .collect()
}
