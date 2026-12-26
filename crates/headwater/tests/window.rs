//! The window of the real program on a display that exists only in memory (Xvfb), with every
//! Vulkan call checked. Scenarios "Окно", "Нет подходящей видеокарты" and "Журнал" of
//! `openspec/changes/open-first-map/specs/engine-launch/spec.md` and "Нет звуковой карты" of
//! `openspec/changes/living-map/specs/map-sound/spec.md`.
#![cfg(target_os = "linux")]

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::rc::Rc;
use std::thread::sleep;
use std::time::{Duration, Instant};

use headwater_test_game::rig::PUPPET;
use headwater_test_game::{
    CRATE, EmbeddedFile, GAME, MAP, TempDir, WavFile, keep_apart, map, menu, temporary, write_file,
};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ClientMessageEvent, ConfigureWindowAux,
    ConnectionExt, CreateWindowAux, EventMask, GrabMode, GrabStatus, ImageFormat, InputFocus,
    KEY_PRESS_EVENT, KEY_RELEASE_EVENT, MapState, PropMode, SELECTION_NOTIFY_EVENT,
    SelectionNotifyEvent, Window, WindowClass,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

/// Numbers of keys on an ordinary keyboard.
const ESCAPE: u8 = 9;
const W: u8 = 25;
const E: u8 = 26;
const ENTER: u8 = 36;
const S: u8 = 39;
const V: u8 = 55;
const F6: u8 = 72;
const F8: u8 = 74;
const F9: u8 = 75;
const F11: u8 = 95;
const UP: u8 = 111;
const DOWN: u8 = 116;

/// Not every card can draw into the window of a virtual screen, and pictures are only compared with
/// those of the same card.
const SOFTWARE: (&str, &str) = ("VK_LOADER_DRIVERS_SELECT", "*lvp*");

const SCREEN: [u32; 2] = [1024, 768];
/// The eyes of somebody who stands on a floor.
const IN_A_ROOM: &str = "460,262,64.1";
/// So close to the ceiling that the player does not fit: the fly mode is on and nothing moves.
const PLACE: [&str; 4] = ["--at", "100,60,253", "--look", "35,45"];
/// A software renderer on a busy machine is slow.
const PATIENCE: Duration = Duration::from_secs(120);

struct Display {
    server: Child,
    name: String,
    connection: RustConnection,
    root: Window,
}

impl Display {
    fn new() -> Self {
        Self::of_size(SCREEN)
    }

    fn of_size(size: [u32; 2]) -> Self {
        Self::with(size, 24)
    }

    /// `depth` is the number of bits of a pixel that count.
    fn with([width, height]: [u32; 2], depth: u32) -> Self {
        let mut server = Command::new("Xvfb")
            .args(["-displayfd", "1", "-nolisten", "tcp", "-screen", "0"])
            .arg(format!("{width}x{height}x{depth}"))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("Xvfb is installed, see docs/build.md");
        // The server chooses a free number and tells it when it is ready.
        let mut number = String::new();
        let output = server.stdout.take().unwrap();
        BufReader::new(output).read_line(&mut number).unwrap();
        let name = format!(":{}", number.trim());
        let (connection, screen) = x11rb::connect(Some(&name)).unwrap();
        let root = connection.setup().roots[screen].root;
        Self {
            server,
            name,
            connection,
            root,
        }
    }

    fn key(&self, kind: u8, key: u8) {
        let connection = &self.connection;
        connection
            .xtest_fake_input(kind, key, 0, self.root, 0, 0, 0)
            .unwrap();
        connection.sync().unwrap();
    }

    /// No faster than a finger: a key that is up for no time at all counts as one that is held.
    fn tap(&self, key: u8) {
        self.key(KEY_PRESS_EVENT, key);
        sleep(Duration::from_millis(20));
        self.key(KEY_RELEASE_EVENT, key);
        sleep(Duration::from_millis(40));
    }

    fn focus(&self, window: Window) {
        let connection = &self.connection;
        connection
            .set_input_focus(InputFocus::PARENT, window, x11rb::CURRENT_TIME)
            .unwrap();
        connection.sync().unwrap();
    }

    /// Sends a message about a window the way window managers and programs talk to each other.
    fn send(&self, target: Window, about: Window, kind: &str, data: u32) {
        let mask = if target == self.root {
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY
        } else {
            EventMask::NO_EVENT
        };
        let kind = self.atom(kind);
        let message = ClientMessageEvent::new(32, about, kind, [data, 0, 0, 0, 0]);
        let connection = &self.connection;
        connection.send_event(false, target, mask, message).unwrap();
        connection.sync().unwrap();
    }

    fn atom(&self, name: &str) -> u32 {
        let atom = self.connection.intern_atom(false, name.as_bytes()).unwrap();
        atom.reply().unwrap().atom
    }

    /// The visible window of the program once a map is in it.
    fn window(&self) -> Option<Window> {
        self.window_called(|name| name.ends_with(b" - Headwater"))
    }

    /// The same while there is only the menu.
    fn menu_window(&self) -> Option<Window> {
        self.window_called(|name| name == b"Headwater")
    }

    /// A window manager puts it into a window of its own.
    fn window_called(&self, is_right: impl Fn(&[u8]) -> bool) -> Option<Window> {
        let connection = &self.connection;
        let children = |window| {
            let tree = connection.query_tree(window).unwrap().reply();
            tree.map(|tree| tree.children).unwrap_or_default()
        };
        let outer = children(self.root);
        let inner = outer.iter().flat_map(|window| children(*window));
        let all: Vec<_> = outer.iter().copied().chain(inner).collect();
        all.into_iter().find(|window| {
            let attributes = connection.get_window_attributes(*window).unwrap().reply();
            let is_visible = attributes.is_ok_and(|a| a.map_state == MapState::VIEWABLE);
            let name = connection
                .get_property(false, *window, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 100)
                .unwrap()
                .reply();
            is_visible && name.is_ok_and(|name| is_right(&name.value))
        })
    }

    fn size(&self, window: Window) -> [u32; 2] {
        let geometry = self.connection.get_geometry(window).unwrap().reply();
        let geometry = geometry.unwrap();
        [geometry.width.into(), geometry.height.into()]
    }

    /// Closes a window as a window manager does when the user wants it.
    fn close(&self, window: Window) {
        let close = self.atom("WM_DELETE_WINDOW");
        self.send(window, window, "WM_PROTOCOLS", close);
    }

    /// Red, green and blue of each pixel, as in a picture file.
    fn pixels(&self, window: Window) -> Vec<u8> {
        self.seen(window).unwrap().1
    }

    /// The width of a window and its pixels. `None` if it was closed meanwhile.
    fn seen(&self, window: Window) -> Option<(usize, Vec<u8>)> {
        let connection = &self.connection;
        let geometry = connection.get_geometry(window).unwrap().reply().ok()?;
        let [width, height] = [geometry.width, geometry.height];
        let image = connection
            .get_image(ImageFormat::Z_PIXMAP, window, 0, 0, width, height, u32::MAX)
            .unwrap()
            .reply()
            .ok()?;
        let (pixels, _) = image.data.as_chunks::<4>();
        let pixels = pixels.iter().flat_map(|[b, g, r, _]| [*r, *g, *b]);
        Some((width.into(), pixels.collect()))
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

struct Program {
    child: Child,
    /// Holds everything that it writes.
    user: Rc<TempDir>,
}

impl Program {
    fn start(display: &Display, dir: &Path, options: &[&str]) -> Self {
        Self::start_with(display, dir, options, &[])
    }

    fn start_with(
        display: &Display,
        dir: &Path,
        options: &[&str],
        variables: &[(&str, &str)],
    ) -> Self {
        Self::start_as(TempDir::new(), display, dir, options, variables)
    }

    /// The user may have settings already.
    fn start_as(
        user: impl Into<Rc<TempDir>>,
        display: &Display,
        dir: &Path,
        options: &[&str],
        variables: &[(&str, &str)],
    ) -> Self {
        let mut args = vec!["open", dir.to_str().unwrap(), GAME, MAP];
        args.extend(PLACE);
        args.extend(options);
        Self::run(user, display, &args, variables)
    }

    /// With these arguments, and only the folders and games in the folder of this user.
    fn run(
        user: impl Into<Rc<TempDir>>,
        display: &Display,
        args: &[&str],
        variables: &[(&str, &str)],
    ) -> Self {
        let user = user.into();
        let mut command = Command::new(env!("CARGO_BIN_EXE_headwater"));
        keep_apart(&mut command, user.path());
        let child = command
            .args(args)
            .arg("--validate")
            .env("HOME", user.path())
            .env("LC_ALL", "C")
            .env("DISPLAY", &display.name)
            .env("SDL_VIDEO_DRIVER", "x11")
            .envs([SOFTWARE])
            // Nothing is heard on the machine that runs the tests.
            .env("SDL_AUDIO_DRIVER", "dummy")
            .env_remove("WAYLAND_DISPLAY")
            // The software driver needs many seconds for the shaders with rays, but only once.
            .env("MESA_SHADER_CACHE_DIR", env!("CARGO_TARGET_TMPDIR"))
            .envs(variables.iter().copied())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn();
        let child = child.unwrap();
        Self { child, user }
    }

    fn log(&self) -> String {
        let log = self.user.path().join("headwater/headwater.log");
        std::fs::read_to_string(log).unwrap_or_default()
    }

    /// What the program printed about problems is also in its log.
    fn finish(mut self) -> (ExitStatus, String) {
        let status = wait_for("the program ends", || self.child.try_wait().unwrap());
        let mut errors = String::new();
        let mut output = self.child.stderr.take().unwrap();
        output.read_to_string(&mut errors).unwrap();
        let log = self.log();
        let warnings = |text: &str| -> Vec<String> {
            let lines = text.lines().filter(|line| line.starts_with("warning: "));
            lines.map(str::to_owned).collect()
        };
        assert_eq!(warnings(&log), warnings(&errors));
        // Libraries of the system print errors of their own.
        let last = log.lines().last().unwrap();
        let is_explained = last.starts_with("error: ") && errors.lines().any(|line| line == last);
        assert_eq!(status.success(), last == "finished", "{log}{errors}");
        assert_eq!(!status.success(), is_explained, "{log}{errors}");
        assert_eq!(status.success(), log.contains("\ngraphics card: "), "{log}");
        (status, errors)
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn wait_for<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(result) = check() {
            return result;
        }
        assert!(start.elapsed() < PATIENCE, "too long until {what}");
        sleep(Duration::from_millis(30));
    }
}

/// The same view drawn without a window.
fn picture(dir: &TempDir, [width, height]: [u32; 2]) -> Vec<u8> {
    let file = dir.path().join(format!("{width}x{height}.png"));
    let mut command = Command::new(env!("CARGO_BIN_EXE_headwater"));
    keep_apart(&mut command, Path::new(env!("CARGO_TARGET_TMPDIR")));
    let status = command
        .arg("shot")
        .args([dir.path().to_str().unwrap(), GAME, MAP])
        .arg(&file)
        .args(PLACE)
        .args(["--size", &format!("{width}x{height}")])
        .envs([SOFTWARE])
        .output()
        .unwrap()
        .status;
    assert!(status.success());
    let file = BufReader::new(std::fs::File::open(file).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut pixels).unwrap();
    pixels
}

fn is_same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= 2)
}

fn wait_for_picture(display: &Display, window: Window, dir: &TempDir, size: [u32; 2]) {
    let expected = picture(dir, size);
    wait_for(&format!("the window shows the map in {size:?}"), || {
        (display.size(window) == size && is_same(&display.pixels(window), &expected)).then_some(())
    });
}

/// The menu before a map and the picture while it is loaded have few colors.
fn wait_for_map(display: &Display, window: Window) {
    wait_for("the map is seen", || {
        let pixels = display.pixels(window);
        let colors: BTreeSet<_> = pixels.as_chunks::<3>().0.iter().collect();
        (colors.len() > 500).then_some(())
    });
}

fn wait_for_rest(display: &Display, window: Window) -> Vec<u8> {
    wait_for("nothing moves", || {
        let before = display.pixels(window);
        sleep(Duration::from_millis(300));
        is_same(&display.pixels(window), &before).then_some(before)
    })
}

#[test]
fn the_window_keeps_showing_the_right_picture() {
    let dir = temporary();
    let display = Display::new();
    // Without any sound output everything else works.
    let no_sound = [("SDL_AUDIO_DRIVER", "none of them")];
    let program = Program::start_with(&display, dir.path(), &["--size", "320x240"], &no_sound);
    let window = wait_for("the window opens", || display.window());
    wait_for_picture(&display, window, &dir, [320, 240]);

    // Another shape: the picture must not be stretched.
    let connection = &display.connection;
    let resize = |width, height| {
        let size = ConfigureWindowAux::new().width(width).height(height);
        connection.configure_window(window, &size).unwrap();
        connection.sync().unwrap();
    };
    resize(500, 200);
    wait_for_picture(&display, window, &dir, [500, 200]);
    // Many sizes in a row, as while an edge is dragged.
    for step in 0..20 {
        resize(500 - step * 10, 200 + step * 5);
        sleep(Duration::from_millis(10));
    }
    wait_for_picture(&display, window, &dir, [310, 295]);

    // What a window manager does to minimize and to restore.
    connection.unmap_window(window).unwrap();
    connection.sync().unwrap();
    sleep(Duration::from_millis(500));
    connection.map_window(window).unwrap();
    connection.sync().unwrap();
    // It has lost the focus, so the menu is open.
    display.focus(window);
    sleep(Duration::from_millis(200));
    display.tap(ESCAPE);
    wait_for_picture(&display, window, &dir, [310, 295]);

    display.close(window);
    let (status, errors) = program.finish();
    assert!(status.success(), "{errors}");
    assert!(!errors.contains("Vulkan"), "{errors}");
    assert_eq!(
        errors.matches("there is no sound output").count(),
        1,
        "{errors}"
    );
}

/// Scenario "Повторяющаяся анимация" of `openspec/changes/living-map/specs/map-objects/spec.md`.
#[test]
fn what_the_map_moves_goes_on_moving_in_the_window_and_is_heard() {
    let dir = temporary();
    let mut file = map();
    file.lumps[0].pop();
    // In the middle of the picture.
    let entity = format!(
        "{{\n\"classname\" \"prop_dynamic\"\n\"model\" \"{PUPPET}\"\n\"origin\" \"170 130 160\"\n\
         \"DefaultAnim\" \"wave\"\n}}\n{{\n\"classname\" \"ambient_generic\"\n\"message\" \"hum.wav\"\n\
         \"spawnflags\" \"1\"\n}}\0"
    );
    let hum = WavFile {
        smpl: Some(0),
        ..WavFile::new(1, [16_000, -16_000].repeat(5000))
    };
    write_file(&dir.path().join(GAME).join("sound/hum.wav"), hum.encode());
    file.lumps[0].extend(entity.into_bytes());
    let path = format!("{GAME}/maps/{MAP}.bsp");
    write_file(&dir.path().join(path), file.encode());
    let display = Display::new();
    let output = dir.path().join("output.raw");
    let options = ["--size", "160x120", "--volume", "50"];
    let program = Program::start_with(&display, dir.path(), &options, &into_file(&output));
    let window = wait_for("the window opens", || display.window());
    // Longer than one round, so that the start again is among it. Nobody touches a key.
    let start = Instant::now();
    let mut before = display.pixels(window);
    let mut changes = 0;
    while start.elapsed() < Duration::from_secs(3) || changes < 5 {
        before = wait_for("the picture changes", || {
            let now = display.pixels(window);
            (now.len() == before.len() && !is_same(&now, &before)).then_some(now)
        });
        changes += 1;
    }
    // Two channels, so it had to begin again. A busy machine needs longer for it.
    wait_for("more than a second of sound", || {
        (heard(&output, 16_000) > 88_200).then_some(())
    });
    display.close(window);
    let (status, errors) = program.finish();
    assert!(status.success(), "{errors}");
    assert!(!errors.contains("no sound output"), "{errors}");
}

#[test]
fn the_player_moves_while_the_window_has_the_focus() {
    let dir = temporary();
    // Problems with collisions have to be reported too.
    let shape = Path::new(GAME).join(CRATE).with_extension("phy");
    std::fs::remove_file(dir.path().join(shape)).unwrap();
    let display = Display::new();
    let program = Program::start(&display, dir.path(), &["--size", "160x120"]);
    let window = wait_for("the window opens", || display.window());
    wait_for_picture(&display, window, &dir, [160, 120]);
    display.focus(window);
    sleep(Duration::from_millis(200));
    let is_mouse_held = || {
        // Whoever holds the mouse keeps others from taking it.
        let connection = &display.connection;
        let grab = connection.grab_pointer(
            false,
            display.root,
            EventMask::NO_EVENT,
            GrabMode::ASYNC,
            GrabMode::ASYNC,
            x11rb::NONE,
            x11rb::NONE,
            x11rb::CURRENT_TIME,
        );
        let is_free = grab.unwrap().reply().unwrap().status == GrabStatus::SUCCESS;
        connection.ungrab_pointer(x11rb::CURRENT_TIME).unwrap();
        connection.sync().unwrap();
        (!is_free).then_some(())
    };
    wait_for("the window holds the mouse", is_mouse_held);

    let start = display.pixels(window);
    let has_changed = |from: &[u8]| (!is_same(&display.pixels(window), from)).then_some(());
    // Down to the floor.
    display.tap(V);
    wait_for("the player falls", || has_changed(&start));
    let wait_for_rest = || wait_for_rest(&display, window);
    let landed = wait_for_rest();
    assert!(!is_same(&landed, &start));

    display.key(KEY_PRESS_EVENT, W);
    wait_for("the player walks", || has_changed(&landed));
    // The key is still held, but another window gets the focus: then the menu lies over the game.
    display.focus(display.root);
    let dark = wait_for_rest();
    assert!(is_mouse_held().is_none());
    display.key(KEY_RELEASE_EVENT, W);

    display.focus(window);
    sleep(Duration::from_millis(200));
    assert!(is_mouse_held().is_none());
    display.tap(ESCAPE);
    wait_for("the window holds the mouse", is_mouse_held);
    let stopped = wait_for_rest();
    let light = |picture: &[u8]| picture.iter().map(|value| u64::from(*value)).sum::<u64>();
    assert!(light(&dark) < light(&stopped) * 3 / 4);
    let connection = &display.connection;
    let motion = x11rb::protocol::xproto::MOTION_NOTIFY_EVENT;
    connection
        .xtest_fake_input(motion, 1, 0, x11rb::NONE, 40, 0, 0)
        .unwrap();
    connection.sync().unwrap();
    wait_for("the view turns", || has_changed(&stopped));

    display.close(window);
    let (status, errors) = program.finish();
    assert!(status.success(), "{errors}");
    assert!(!errors.contains("Vulkan"), "{errors}");
    let passable = errors
        .lines()
        .filter(|l| l.contains("without a shape for collisions"));
    assert_eq!(passable.count(), 1, "{errors}");
}

/// Scenarios of `openspec/changes/menu-saves/specs/settings/spec.md`: the keys of the game and those
/// of the user work, the settings are remembered, and the folder of the game stays as it was.
#[test]
fn the_window_obeys_the_settings_and_leaves_the_game_alone() {
    let dir = temporary();
    let keys = "bind \"e\" \"+back\"\nbind \"v\" \"+jump\"\nquit\n";
    let path = dir.path().join(GAME).join("cfg/config_default.cfg");
    write_file(&path, keys);
    dir.make_read_only();
    let before = dir.snapshot();
    let user = TempDir::new();
    let settings = user.path().join("config/headwater/settings.txt");
    write_file(
        &settings,
        "window_size 200x150\nkeys { +forward W }\nfullscreen 0\nfuture 1\nbrightness x",
    );
    let display = Display::new();
    let program = Program::start_as(user, &display, dir.path(), &[], &[]);
    let window = wait_for("the window opens", || display.window());
    assert_eq!(display.size(window), [200, 150]);
    wait_for("the window shows something", || {
        let pixels = display.pixels(window);
        pixels.iter().any(|value| *value != pixels[0]).then_some(())
    });
    display.focus(window);
    sleep(Duration::from_millis(200));
    // The fly mode is on. The first key is that of the user, the second that of the game.
    for key in [W, E] {
        let start = display.pixels(window);
        display.key(KEY_PRESS_EVENT, key);
        wait_for("the player flies", || {
            (!is_same(&display.pixels(window), &start)).then_some(())
        });
        display.key(KEY_RELEASE_EVENT, key);
        sleep(Duration::from_millis(300));
    }
    let size = ConfigureWindowAux::new().width(240).height(180);
    display.connection.configure_window(window, &size).unwrap();
    display.connection.sync().unwrap();
    wait_for("the window is larger", || {
        (display.size(window) == [240, 180]).then_some(())
    });
    // One that passes at once is not what the user wants.
    sleep(Duration::from_millis(900));
    display.close(window);
    let user = program.user.path().to_owned();
    let copy = wait_for("the settings are written", || {
        let text = std::fs::read_to_string(user.join("config/headwater/settings.txt")).ok()?;
        text.contains("\"240x180\"").then_some(text)
    });
    let root = dir.path().to_str().unwrap();
    for part in ["\"+forward\"\t\"W\"", "\"future\"\t\"1\"", root, GAME] {
        assert!(copy.contains(part), "{copy}");
    }
    let (status, errors) = program.finish();
    assert!(status.success(), "{errors}");
    assert!(errors.contains("brightness cannot be \"x\""), "{errors}");
    assert_eq!(dir.snapshot(), before);
}

/// Scenario "Зажатая клавиша" of `openspec/changes/menu-saves/specs/menu/spec.md`, and the game
/// stands still behind the menu.
#[test]
fn the_game_waits_behind_the_menu_and_forgets_what_was_held() {
    let dir = temporary();
    let mut file = map();
    file.lumps[0].pop();
    let entity = format!(
        "{{\n\"classname\" \"prop_dynamic\"\n\"model\" \"{PUPPET}\"\n\"origin\" \"170 130 160\"\n\
         \"DefaultAnim\" \"wave\"\n}}\n{{\n\"classname\" \"ambient_generic\"\n\"message\" \"hum.wav\"\n\
         \"spawnflags\" \"1\"\n}}\0"
    );
    file.lumps[0].extend(entity.into_bytes());
    let hum = WavFile {
        smpl: Some(0),
        ..WavFile::new(1, [16_000, -16_000].repeat(5000))
    };
    write_file(&dir.path().join(GAME).join("sound/hum.wav"), hum.encode());
    let path = format!("{GAME}/maps/{MAP}.bsp");
    write_file(&dir.path().join(path), file.encode());
    let display = Display::new();
    let output = dir.path().join("output.raw");
    let options = ["--size", "160x120", "--volume", "50"];
    let program = Program::start_with(&display, dir.path(), &options, &into_file(&output));
    let window = wait_for("the window opens", || display.window());
    display.focus(window);
    wait_for_map(&display, window);
    // Flies away from the puppet, so that every step is seen.
    display.key(KEY_PRESS_EVENT, S);
    sleep(Duration::from_millis(100));
    display.tap(ESCAPE);
    // A game that went on would never rest.
    let still = wait_for_rest(&display, window);
    // The card gets silence meanwhile.
    let length = || heard(&output, 16_000);
    let before = length();
    sleep(Duration::from_millis(400));
    assert_eq!(length(), before, "sounds go on");
    display.key(KEY_RELEASE_EVENT, S);
    display.tap(ESCAPE);
    wait_for("the menu is gone", || {
        (length() > before && !is_same(&display.pixels(window), &still)).then_some(())
    });
    // The eyes are where they were: behind the menu the same picture had 40% of its light. This part of
    // it has no text and no puppet.
    let part = |pixels: &[u8]| {
        let rows = pixels.chunks(160 * 3).skip(5).take(90);
        rows.flat_map(|row| row[130 * 3..].to_vec())
            .collect::<Vec<u8>>()
    };
    let dark = part(&still);
    // Long enough to fly out of the room.
    sleep(Duration::from_millis(400));
    let now = part(&display.pixels(window));
    let pairs = now.iter().zip(&dark);
    let differences = pairs.map(|(a, b)| (f32::from(*a) * 0.4 - f32::from(*b)).abs());
    let mean = differences.sum::<f32>() / dark.len() as f32;
    // The step that had begun still ends: that is 4 units.
    assert!(mean < 3.0, "the player has moved: {mean}");

    // The last line of the menu, with the keys only.
    display.tap(ESCAPE);
    for key in [UP, ENTER, ENTER] {
        sleep(Duration::from_millis(100));
        display.tap(key);
    }
    let (status, errors) = program.finish();
    assert!(status.success(), "{errors}");
    assert!(!errors.contains("Vulkan"), "{errors}");
}

/// The color in the middle of the picture, where the main menu has nothing.
fn middle(display: &Display, window: Window) -> [u8; 3] {
    middle_of(&display.seen(window).unwrap())
}

fn middle_of((width, pixels): &(usize, Vec<u8>)) -> [u8; 3] {
    let line = pixels.len() / 3 / width / 2;
    let place = (line * width + width * 9 / 10) * 3;
    pixels[place..place + 3].try_into().unwrap()
}

/// Scenario "Новая игра" of `openspec/changes/menu-saves/specs/menu/spec.md`: from the main menu into
/// the first chapter and back again, without the mouse.
#[test]
fn a_game_begins_in_the_main_menu_and_ends_there() {
    let dir = temporary();
    menu::write(dir.path());
    dir.make_read_only();
    let before = dir.snapshot();
    let display = Display::new();
    // As from a click on its icon: Steam has the game somewhere.
    let user = TempDir::new();
    let steam = user.path().join(".local/share/Steam/steamapps");
    write_file(
        &steam.join("libraryfolders.vdf"),
        format!(
            "libraryfolders {{ 0 {{ path \"{}\" }} }}",
            user.path().display()
        ),
    );
    let common = user.path().join("steamapps/common");
    std::fs::create_dir_all(&common).unwrap();
    std::os::unix::fs::symlink(dir.path(), common.join("Lantern")).unwrap();
    let program = Program::run(user, &display, &["--size", "320x240"], &[]);
    let window = wait_for("the window opens", || display.menu_window());
    display.focus(window);
    let is_near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 6);
    // The picture for 4:3, as bright as it is.
    let is_main = || is_near(middle(&display, window), menu::BEHIND[0]).then_some(());
    wait_for("the main menu is seen", is_main);
    // New game, the second chapter and up again, begin.
    for key in [ENTER, DOWN, UP] {
        display.tap(key);
    }
    wait_for("the picture of the chapter is seen", || {
        is_near(
            display.pixels(window)[(60 * 320 + 250) * 3..][..3]
                .try_into()
                .unwrap(),
            menu::CHAPTER_PICTURE,
        )
        .then_some(())
    });
    display.tap(ENTER);
    wait_for("the map is loaded", || {
        program
            .log()
            .contains(&format!("map: {MAP}, "))
            .then_some(())
    });
    // It begins where the map says, and as a new game.
    wait_for_map(&display, window);
    // Up from the first line are the last ones: quit, then back to the main menu.
    for key in [ESCAPE, UP, UP, ENTER, ENTER] {
        display.tap(key);
    }
    wait_for("the main menu is seen again", is_main);
    // Once more, then the way out.
    for key in [UP, ENTER, ENTER] {
        display.tap(key);
    }
    let settings = program.user.path().join("config/headwater/settings.txt");
    let settings = wait_for("the settings are written", || {
        std::fs::read_to_string(&settings).ok()
    });
    assert!(settings.contains("\"game\"\t\"lantern\""), "{settings}");
    let (status, errors) = program.finish();
    assert!(status.success(), "{errors}");
    assert!(!errors.contains("Vulkan"), "{errors}");
    assert_eq!(dir.snapshot(), before);
}

/// "Сначала картинка. Карта вместо неё потом, включается настройкой": `docs/behaviour/menu-saves.md`,
/// 1.2.
#[test]
fn a_map_goes_on_behind_the_main_menu() {
    let dir = temporary();
    menu::write(dir.path());
    let mut file = map();
    file.lumps[0].pop();
    let entities = [
        "\"point_viewcontrol\"\n\"origin\" \"460 262 60\"\n\"target\" \"there\"",
        "\"info_target\"\n\"origin\" \"460 300 60\"\n\"targetname\" \"there\"",
        "\"logic_auto\"\n\"OnMapSpawn\" \"there,signal_seen,,0.2,-1\"\n\"OnNewGame\" \"there,signal_wrong,,0,-1\"",
    ];
    for entity in entities {
        let entity = format!("{{\n\"classname\" {entity}\n}}\n");
        file.lumps[0].extend(entity.into_bytes());
    }
    file.lumps[0].push(0);
    let path = format!("{GAME}/maps/background01.bsp");
    write_file(&dir.path().join(path), file.encode());
    let display = Display::new();
    let args = [
        "open",
        dir.path().to_str().unwrap(),
        GAME,
        "--size",
        "320x240",
    ];
    let args = [&args[..], &["--signals"]].concat();
    let program = Program::run(TempDir::new(), &display, &args, &[]);
    let window = wait_for("the window opens", || display.menu_window());
    display.focus(window);
    let is_near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 6);
    let is_picture = || is_near(middle(&display, window), menu::BEHIND[0]);
    wait_for("the map goes on", || {
        program.log().contains("signal_seen").then_some(())
    });
    assert!(!program.log().contains("signal_wrong"), "{}", program.log());
    wait_for("the map is seen", || (!is_picture()).then_some(()));
    assert_eq!(display.menu_window(), Some(window));
    // The menu stays as it was: the third line from below leads to the settings.
    for key in [
        UP, UP, UP, ENTER, DOWN, DOWN, DOWN, DOWN, DOWN, DOWN, ENTER, ESCAPE,
    ] {
        display.tap(key);
    }
    wait_for("the picture is back", || is_picture().then_some(()));
    sleep(Duration::from_secs(1));
    assert!(is_picture());
    display.close(window);
    let (status, errors) = program.finish();
    assert!(status.success(), "{errors}");
    assert!(!errors.contains("Vulkan"), "{errors}");
}

/// Drops a folder on a window the way file managers do (XDND, version 5).
fn drop_on(display: &Display, window: Window, path: &Path) {
    let connection = &display.connection;
    let source = connection.generate_id().unwrap();
    connection
        .create_window(
            0,
            source,
            display.root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &CreateWindowAux::new(),
        )
        .unwrap();
    let [selection, list, copy] =
        ["XdndSelection", "text/uri-list", "XdndActionCopy"].map(|name| display.atom(name));
    connection
        .set_selection_owner(source, selection, x11rb::CURRENT_TIME)
        .unwrap();
    let send = |kind: &str, data: [u32; 5]| {
        let message = ClientMessageEvent::new(32, window, display.atom(kind), data);
        connection
            .send_event(false, window, EventMask::NO_EVENT, message)
            .unwrap();
        connection.sync().unwrap();
    };
    send("XdndEnter", [source, 5 << 24, list, 0, 0]);
    send("XdndPosition", [source, 0, (10 << 16) | 10, 0, copy]);
    send("XdndDrop", [source, 0, 0, 0, 0]);
    // The window asks what it is.
    let text = format!("file://{}\r\n", path.display());
    wait_for("the window takes the folder", || {
        let x11rb::protocol::Event::SelectionRequest(request) =
            connection.poll_for_event().unwrap()?
        else {
            return None;
        };
        connection
            .change_property8(
                PropMode::REPLACE,
                request.requestor,
                request.property,
                request.target,
                text.as_bytes(),
            )
            .unwrap();
        let answer = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: request.time,
            requestor: request.requestor,
            selection: request.selection,
            target: request.target,
            property: request.property,
        };
        connection
            .send_event(false, request.requestor, EventMask::NO_EVENT, answer)
            .unwrap();
        connection.sync().unwrap();
        Some(())
    });
}

/// Whoever has no game that can be found is told what to do, and can do that.
#[test]
fn a_folder_that_is_dropped_on_the_window_opens_its_game() {
    let dir = temporary();
    menu::write(dir.path());
    // Another game lies next to it.
    let info = std::fs::read_to_string(dir.path().join(GAME).join("gameinfo.txt")).unwrap();
    let info = info.replace("Lantern Test", "Second Test");
    write_file(&dir.path().join("second/gameinfo.txt"), info);
    write_file(&dir.path().join("second/maps/a.bsp"), map().encode());
    let display = Display::new();
    let program = Program::run(TempDir::new(), &display, &["--size", "320x240"], &[]);
    let window = wait_for("the window opens", || display.menu_window());
    display.focus(window);
    // White letters on black, and more of them than the lines of a menu have.
    wait_for("the window tells what to do", || {
        let pixels = display.pixels(window);
        let count = pixels.iter().filter(|value| **value > 120).count();
        (count > 5000 && middle(&display, window) == [0; 3]).then_some(())
    });
    // This is none, and the menu goes on.
    drop_on(&display, window, program.user.path());
    sleep(Duration::from_millis(300));
    assert_eq!(display.menu_window(), Some(window));
    drop_on(&display, window, &dir.path().join(GAME));
    let window = wait_for("the main menu of the game opens", || {
        let window = display.menu_window()?;
        let seen = display.seen(window)?;
        (seen.0 == 320 && middle_of(&seen)[0] > 190).then_some(window)
    });
    assert!(program.log().contains("\ngame: Lantern Test"));
    // The third line of its menu leads to the other one, which has no picture behind its menu.
    display.focus(window);
    sleep(Duration::from_millis(200));
    for key in [DOWN, DOWN, ENTER, ENTER] {
        display.tap(key);
    }
    let window = wait_for("the menu of the other game opens", || {
        let window = display.menu_window()?;
        let is_there = program.log().contains("\ngame: Second Test");
        (is_there && middle_of(&display.seen(window)?) == [0; 3]).then_some(window)
    });
    display.close(window);
    let (status, errors) = program.finish();
    assert!(status.success(), "{errors}");
    assert!(!errors.contains("Vulkan"), "{errors}");
}

/// Scenarios "Стрельба по стене" and "Начать заново" of `openspec/changes/combat/specs/` in the real
/// program: a weapon is found, shoots and is drawn, then the map kills the player.
#[test]
fn the_player_shoots_dies_and_begins_the_map_again() {
    let dir = temporary();
    headwater_test_game::arms::arm(dir.path());
    let mut file = map();
    file.lumps[0].pop();
    let entities = [
        "\"item_suit\"\n\"origin\" \"460 262 10\"",
        "\"weapon_pistol\"\n\"origin\" \"460 262 10\"",
        "\"trigger_hurt\"\n\"targetname\" \"end\"\n\"model\" \"*2\"\n\"spawnflags\" \"1\"\n\
         \"damage\" \"1000\"\n\"StartDisabled\" \"1\"",
        "\"logic_auto\"\n\"OnMapSpawn\" \"end,Enable,,1.8,-1\"",
    ];
    for entity in entities {
        let entity = format!("{{\n\"classname\" {entity}\n}}\n");
        file.lumps[0].extend(entity.into_bytes());
    }
    file.lumps[0].push(0);
    let path = format!("{GAME}/maps/{MAP}.bsp");
    write_file(&dir.path().join(path), file.encode());
    let display = Display::new();
    let options = ["--at", IN_A_ROOM, "--look", "0,90", "--size", "160x120"];
    let program = Program::start(&display, dir.path(), &options);
    let window = wait_for("the window opens", || display.window());
    display.focus(window);
    sleep(Duration::from_millis(200));
    // The hand of the test game is where no wall is so bright: the picture changes with every shot.
    let connection = &display.connection;
    let button = |kind| {
        let root = display.root;
        connection
            .xtest_fake_input(kind, 1, 0, root, 0, 0, 0)
            .unwrap();
        connection.sync().unwrap();
    };
    button(BUTTON_PRESS_EVENT);
    let mut seen: Vec<Vec<u8>> = Vec::new();
    wait_for("many pictures differ", || {
        let now = display.pixels(window);
        if !seen.iter().any(|before| is_same(before, &now)) {
            seen.push(now);
        }
        (seen.len() >= 5).then_some(())
    });
    button(BUTTON_RELEASE_EVENT);
    wait_for("the map begins again", || {
        display.tap(E);
        let log = program.log();
        let begins = log.find("the player begins the map again")?;
        log[begins..].contains("loaded in ").then_some(())
    });
    display.close(window);
    let (status, errors) = program.finish();
    assert!(status.success(), "{errors}");
    assert!(!errors.contains("Vulkan"), "{errors}");
}

/// The test map with a signal that leads into another one after 0.1 seconds. In its own file it has a
/// sound of this height, which begins after so many seconds.
fn write_map(dir: &TempDir, name: &str, next: &str, height: i16, begins: f64) {
    write_map_with(dir, name, next, height, [0.1, begins]);
}

/// The same with both times.
fn write_map_with(dir: &TempDir, name: &str, next: &str, height: i16, [leaves, begins]: [f64; 2]) {
    let mut file = map();
    file.lumps[0].pop();
    let entities = [
        "\"info_landmark\"\n\"targetname\" \"mark\"".to_owned(),
        format!(
            "\"trigger_changelevel\"\n\"targetname\" \"exit\"\n\"model\" \"*2\"\n\
             \"spawnflags\" \"2\"\n\"map\" \"{next}\"\n\"landmark\" \"mark\""
        ),
        "\"ambient_generic\"\n\"targetname\" \"hum\"\n\"message\" \"own/hum.wav\"\n\
         \"spawnflags\" \"17\""
            .to_owned(),
        format!(
            "\"logic_auto\"\n\"OnMapSpawn\" \"exit,ChangeLevel,,{leaves},-1\"\n\
             \"OnMapSpawn\" \"hum,PlaySound,,{begins},-1\""
        ),
    ];
    for entity in entities {
        let entity = format!("{{\n\"classname\" {entity}\n}}\n");
        file.lumps[0].extend(entity.into_bytes());
    }
    file.lumps[0].push(0);
    let hum = WavFile {
        smpl: Some(0),
        ..WavFile::new(1, [height, -height].repeat(5000))
    };
    file.embedded.push(EmbeddedFile {
        name: "sound/own/hum.wav".to_owned(),
        data: hum.encode(),
    });
    let path = format!("{GAME}/maps/{name}.bsp");
    write_file(&dir.path().join(path), file.encode());
}

/// What a sound card would get goes into this file.
fn into_file(output: &Path) -> [(&str, &str); 2] {
    [
        ("SDL_AUDIO_DRIVER", "disk"),
        ("SDL_AUDIO_DISK_OUTPUT_FILE", output.to_str().unwrap()),
    ]
}

/// How many samples in the file belong to a sound of this height that is heard everywhere, played
/// with half of the volume.
fn heard(output: &Path, height: i16) -> usize {
    let bytes = std::fs::read(output).unwrap_or_default();
    let samples = bytes.as_chunks().0.iter();
    let samples = samples.map(|bytes| f32::from_le_bytes(*bytes).abs());
    let gain = 0.72 * std::f32::consts::FRAC_1_SQRT_2 * 0.5;
    let expected = f32::from(height) / 32_768.0 * gain;
    samples
        .filter(|sample| (sample - expected).abs() < 1e-3)
        .count()
}

/// Scenario "Из вокзала на площадь" of `openspec/changes/living-map/specs/map-transition/spec.md`,
/// again and again.
#[test]
fn the_window_goes_from_map_to_map_without_growing() {
    let dir = temporary();
    let attic = format!("{MAP}_attic");
    write_map(&dir, MAP, &attic, 16_000, 0.0);
    write_map(&dir, &attic, MAP, 8000, 0.0);
    let display = Display::new();
    let output = dir.path().join("output.raw");
    let options = ["--size", "160x120", "--volume", "50"];
    let program = Program::start_with(&display, dir.path(), &options, &into_file(&output));
    let window = wait_for("the window opens", || display.window());
    // In KiB.
    let memory = || -> u64 {
        let status = std::fs::read_to_string(format!("/proc/{}/status", program.child.id()));
        let status = status.unwrap();
        let line = status.lines().find(|line| line.starts_with("VmRSS:"));
        let number = line.unwrap().split_whitespace().nth(1);
        number.unwrap().parse().unwrap()
    };
    let wait_for_maps = |count: usize| {
        wait_for("the next map is there", || {
            (program.log().matches("\nloaded in ").count() >= count).then(memory)
        })
    };
    let before = wait_for_maps(3);
    let after = wait_for_maps(13);
    assert!(after < before + 8 * 1024, "{before} KiB, then {after} KiB");
    assert_eq!(
        display.window(),
        Some(window),
        "it is still the same window"
    );

    display.close(window);
    let text = program.log();
    let (status, errors) = program.finish();
    assert!(status.success(), "{errors}");
    assert!(text.contains(&format!("\nthe player goes to {attic} by mark\n")));
    // Only the first time each of them begins.
    let [goes_on, loaded] = ["\nthe map goes on as it was after ", "\nloaded in "]
        .map(|line| text.matches(line).count());
    assert!(goes_on + 2 >= loaded, "{text}");
    // Each has its own sound, through the same output and with the same volume.
    assert_eq!(text.matches("\nsound output: ").count(), 1, "{text}");
    let heard = [16_000, 8000].map(|height| heard(&output, height));
    assert!(heard.iter().all(|count| *count > 10_000), "{heard:?}");
}

/// `docs/behaviour/menu-saves.md`, 3.2: whoever dies goes on from the last save, and after two deaths
/// right behind it from the one before. A save in a dangerous place is not kept for the dead.
#[test]
fn whoever_dies_goes_on_from_the_last_save() {
    let dir = temporary();
    let mut file = map();
    file.lumps[0].pop();
    let entities = [
        "\"logic_autosave\"\n\"targetname\" \"save\"",
        "\"trigger_hurt\"\n\"targetname\" \"end\"\n\"model\" \"*2\"\n\"spawnflags\" \"1\"\n\
         \"damage\" \"1000\"\n\"StartDisabled\" \"1\"",
        "\"logic_auto\"\n\"OnMapSpawn\" \"save,Save,,0.3,-1\"\n\
         \"OnMapSpawn\" \"save,Save,,2.4,-1\"\n\
         \"OnMapSpawn\" \"save,SaveDangerous,3,2.6,-1\"\n\
         \"OnMapSpawn\" \"end,Enable,,2.8,-1\"",
    ];
    for entity in entities {
        file.lumps[0].extend(format!("{{\n\"classname\" {entity}\n}}\n").into_bytes());
    }
    file.lumps[0].push(0);
    write_file(
        &dir.path().join(format!("{GAME}/maps/{MAP}.bsp")),
        file.encode(),
    );
    let user = Rc::new(TempDir::new());
    let folder = user.path().join(format!("data/headwater/saves/{GAME}-0"));
    let display = Display::new();
    let root = dir.path().to_str().unwrap();
    let args = [
        "open", root, GAME, MAP, "--at", IN_A_ROOM, "--size", "160x120",
    ];
    let program = Program::run(user.clone(), &display, &args, &[]);
    let window = wait_for("the window opens", || display.window());
    display.focus(window);
    let went_on = |name: &str, count: usize| {
        let line = format!("the player goes on from {}", folder.join(name).display());
        let line = format!("{line}\n");
        wait_for("a save is loaded", || {
            display.tap(E);
            sleep(Duration::from_millis(200));
            (program.log().matches(&line).count() == count).then_some(())
        });
    };
    went_on("2.hws", 1);
    went_on("2.hws", 2);
    went_on("1.hws", 1);
    let log = program.log();
    assert!(
        !log.contains("begins the map again") && !log.contains("anew"),
        "{log}"
    );
    display.close(window);
    let (status, errors) = program.finish();
    assert!(status.success(), "{errors}");
    // Nobody has survived the dangerous one. Whoever loads the first one asks for the second again.
    let saves: Vec<_> = std::fs::read_dir(&folder).unwrap().flatten().collect();
    assert!((2..=3).contains(&saves.len()), "{saves:?}");
}

/// A dangerous save is on the disk only after its time. If there is a newer one by then, that one counts.
#[test]
fn an_old_dangerous_save_does_not_come_before_a_newer_one() {
    let dir = temporary();
    let mut file = map();
    file.lumps[0].pop();
    let entities = [
        "\"logic_autosave\"\n\"targetname\" \"save\"",
        "\"player_loadsaved\"\n\"targetname\" \"defeat\"\n\"loadtime\" \"0.1\"",
        "\"logic_auto\"\n\"OnMapSpawn\" \"save,SaveDangerous,3.5,0.1,-1\"\n\
         \"OnMapSpawn\" \"save,Save,,3,-1\"\n\
         \"OnMapSpawn\" \"defeat,Reload,,4.2,-1\"",
    ];
    for entity in entities {
        file.lumps[0].extend(format!("{{\n\"classname\" {entity}\n}}\n").into_bytes());
    }
    file.lumps[0].push(0);
    write_file(
        &dir.path().join(format!("{GAME}/maps/{MAP}.bsp")),
        file.encode(),
    );
    let display = Display::new();
    let options = ["--size", "160x120"];
    let program = Program::start(&display, dir.path(), &options);
    let window = wait_for("the window opens", || display.window());
    display.focus(window);
    let time: f64 = wait_for("the last save is loaded", || {
        let log = program.log();
        let (_, after) = log.split_once("the map goes on as it was after ")?;
        Some(after.split(' ').next()?.parse().unwrap())
    });
    assert!((3.0..4.2).contains(&time), "{time}");
    display.close(window);
    let (status, errors) = program.finish();
    assert!(status.success(), "{errors}");
}

/// `docs/behaviour/menu-saves.md`, 3.2, point 9: a second dangerous save does not end the wait of the first one, and
/// one of the player in between stays the newest.
#[test]
fn a_dangerous_save_is_as_old_as_its_moment() {
    let went_on_after = |by_key: bool| {
        let dir = temporary();
        let mut file = map();
        file.lumps[0].pop();
        let entities = [
            "\"logic_autosave\"\n\"targetname\" \"save\"",
            "\"player_loadsaved\"\n\"targetname\" \"defeat\"\n\"loadtime\" \"0.1\"",
            "\"logic_auto\"\n\"OnMapSpawn\" \"save,SaveDangerous,3.5,1.5,-1\"\n\
             \"OnMapSpawn\" \"save,SaveDangerous,9,4,-1\"\n\
             \"OnMapSpawn\" \"defeat,Reload,,6,-1\"",
        ];
        for entity in entities {
            file.lumps[0].extend(format!("{{\n\"classname\" {entity}\n}}\n").into_bytes());
        }
        file.lumps[0].push(0);
        write_file(
            &dir.path().join(format!("{GAME}/maps/{MAP}.bsp")),
            file.encode(),
        );
        let display = Display::new();
        let program = Program::start(&display, dir.path(), &["--size", "160x120"]);
        let window = wait_for("the window opens", || display.window());
        display.focus(window);
        if by_key {
            wait_for("the first dangerous one is made", || {
                program.log().contains("saved in ").then_some(())
            });
            sleep(Duration::from_millis(300));
            display.tap(F6);
        }
        let time: f64 = wait_for("the last save is loaded", || {
            let log = program.log();
            let (_, after) = log.split_once("the map goes on as it was after ")?;
            Some(after.split(' ').next()?.parse().unwrap())
        });
        display.close(window);
        let (status, errors) = program.finish();
        assert!(status.success(), "{errors}");
        time
    };
    let [alone, with_key] = [false, true].map(went_on_after);
    assert!((1.5..1.7).contains(&alone), "{alone}");
    assert!((1.75..5.0).contains(&with_key), "{with_key}");
}

/// Scenario "Вышел и вернулся" of `openspec/changes/menu-saves/specs/saves/spec.md`: also after the
/// program was closed, and with the keys for quick saves.
#[test]
fn whoever_leaves_goes_on_where_the_map_began() {
    let dir = temporary();
    menu::write(dir.path());
    let attic = format!("{MAP}_attic");
    write_map(&dir, MAP, &attic, 16_000, 0.0);
    // One that leads to itself leads nowhere.
    write_map(&dir, &attic, &attic, 8000, 0.0);
    dir.make_read_only();
    let before = dir.snapshot();
    let user = Rc::new(TempDir::new());
    let folder = user.path().join(format!("data/headwater/saves/{GAME}-0"));
    let saves = || {
        let files = std::fs::read_dir(&folder).into_iter().flatten().flatten();
        let mut names: Vec<_> = files
            .map(|file| file.file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    };
    let display = Display::new();
    let root = dir.path().to_str().unwrap();
    let size = ["--size", "320x240"];
    let args = [&["open", root, GAME, MAP][..], &size].concat();
    let program = Program::run(user.clone(), &display, &args, &[]);
    let window = wait_for("the window opens", || display.window());
    // The first map was left too soon for a save.
    wait_for("the entrance is saved", || {
        (saves() == ["1.hws"]).then_some(())
    });
    display.focus(window);
    sleep(Duration::from_millis(200));
    display.tap(F6);
    wait_for("the quick save is there", || {
        (saves() == ["1.hws", "2.hws"]).then_some(())
    });
    for (name, kind) in [("1.hws", "automatic"), ("2.hws", "quick")] {
        let data = std::fs::read(folder.join(name)).unwrap();
        let text = String::from_utf8_lossy(&data[..1500]).into_owned();
        assert!(text.starts_with("HWSAVE") && text.contains("SMAL") && text.contains("PNG"));
        let has_state = data.windows(4).any(|part| part == b"FULL");
        assert!(has_state, "{name} has no state of the map");
        for part in [
            format!("\"kind\"\t\"{kind}\""),
            format!("\"map\"\t\"{attic}\""),
            "\"landmark\"\t\"mark\"".to_owned(),
        ] {
            assert!(text.contains(&part), "{text}");
        }
    }
    display.close(window);
    let (status, errors) = program.finish();
    assert!(status.success(), "{errors}");

    // Another day.
    let args = [&["open", root, GAME][..], &size].concat();
    let program = Program::run(user.clone(), &display, &args, &[]);
    let window = wait_for("the window opens", || display.menu_window());
    display.focus(window);
    sleep(Duration::from_millis(200));
    // The second line, the newest save, load.
    for key in [DOWN, ENTER, ENTER, ENTER] {
        display.tap(key);
    }
    let goes_on = |name: &str, count: usize| {
        wait_for("the game goes on", || {
            let log = program.log();
            let line = format!("the player goes on from {}", folder.join(name).display());
            let maps = log.matches(&format!("\nmap: {attic}, ")).count();
            (log.contains(&line) && maps == count).then_some(())
        });
    };
    goes_on("2.hws", 1);
    wait_for("the map is there", || display.window());
    wait_for_map(&display, window);
    // It goes on in the moment of the save, and later than the entrance was saved.
    let log = program.log();
    let (_, after) = log.split_once("the map goes on as it was after ").unwrap();
    let time: f64 = after.split(' ').next().unwrap().parse().unwrap();
    assert!((1.1..600.0).contains(&time), "{time}");
    assert!(!log.contains("begins anew"), "{log}");
    // Whoever saves now saves the same way in as before.
    display.tap(F6);
    // Not only half of it, under another name.
    wait_for("the third save is there", || {
        (saves() == ["1.hws", "2.hws", "3.hws"]).then_some(())
    });
    let entrance = |name: &str| {
        let data = std::fs::read(folder.join(name)).unwrap();
        let text = String::from_utf8_lossy(&data).into_owned();
        let begin = text.find("\"entrance\"").unwrap();
        text[begin..begin + text[begin..].find("PNG").unwrap()].to_owned()
    };
    assert_eq!(entrance("3.hws"), entrance("2.hws"));
    display.tap(F9);
    goes_on("3.hws", 2);
    // Nobody saves the same entrance once more by loading it.
    sleep(Duration::from_millis(1500));
    assert_eq!(saves(), ["1.hws", "2.hws", "3.hws"]);
    // Damaged ones are passed over.
    for name in ["2.hws", "3.hws"] {
        std::fs::write(folder.join(name), "damaged").unwrap();
    }
    display.tap(F9);
    goes_on("1.hws", 3);
    display.close(window);
    let (status, errors) = program.finish();
    assert!(status.success(), "{errors}");
    assert!(!errors.contains("Vulkan"), "{errors}");
    assert_eq!(dir.snapshot(), before);
}

/// `docs/behaviour/menu-saves.md`, section 5: a save knows the maps that the player can come back to.
#[test]
fn a_save_remembers_the_map_before() {
    let dir = temporary();
    menu::write(dir.path());
    let attic = format!("{MAP}_attic");
    write_map(&dir, MAP, &attic, 16_000, 0.0);
    write_map_with(&dir, &attic, MAP, 8000, [3.0, 0.0]);
    let user = Rc::new(TempDir::new());
    let save = user
        .path()
        .join(format!("data/headwater/saves/{GAME}-0/1.hws"));
    let display = Display::new();
    let root = dir.path().to_str().unwrap();
    let size = ["--size", "160x120"];
    let args = [&["open", root, GAME, MAP][..], &size].concat();
    let program = Program::run(user.clone(), &display, &args, &[]);
    let window = wait_for("the window opens", || display.window());
    wait_for("the entrance is saved", || save.is_file().then_some(()));
    display.close(window);
    let (status, errors) = program.finish();
    assert!(status.success(), "{errors}");

    let args = [&["open", root, GAME][..], &size].concat();
    let program = Program::run(user.clone(), &display, &args, &[]);
    let window = wait_for("the window opens", || display.menu_window());
    display.focus(window);
    sleep(Duration::from_millis(200));
    for key in [DOWN, ENTER, ENTER, ENTER] {
        display.tap(key);
    }
    let log = wait_for("the player comes back", || {
        let log = program.log();
        let (_, after) = log.split_once(&format!("the player goes to {MAP} by mark"))?;
        after.contains("loaded in ").then(|| after.to_owned())
    });
    assert!(log.contains("the map goes on as it was after 0.1"), "{log}");
    display.close(window);
    let (status, errors) = program.finish();
    assert!(status.success(), "{errors}");
}

/// `openspec/changes/bug-reports/specs/bug-reports/spec.md`: a report has the words, the picture and the moment,
/// and the program opens it there, or on the same place of the map if the moment does not fit.
#[test]
fn a_report_leads_back_to_its_moment() {
    let dir = temporary();
    let user = Rc::new(TempDir::new());
    let display = Display::new();
    let program = Program::start_as(
        user.clone(),
        &display,
        dir.path(),
        // Its picture has another size, and with rays everything is prepared for that too.
        &["--size", "320x240", "--rays"],
        &[],
    );
    let window = wait_for("the map is there", || display.window());
    display.focus(window);
    let black = |color: [u8; 3]| color.iter().all(|own| *own < 3);
    let seen = || Some(middle(&display, window)).filter(|color| !black(*color));
    let before = wait_for("the map is seen", seen);
    display.tap(F8);
    // It gets darker behind the menu.
    wait_for("the menu is there", || {
        (middle(&display, window) != before).then_some(())
    });
    // The letter W would go up in a menu.
    display.tap(W);
    display.tap(ENTER);
    let folder = user.path().join("data/headwater/reports");
    let report = wait_for("the report is there", || {
        let mut files = std::fs::read_dir(&folder).ok()?.flatten();
        let path = files.next()?.path();
        path.extension()
            .is_some_and(|end| end == "zip")
            .then_some(path)
    });
    wait_for("the log knows it", || {
        program.log().contains("\nreport: ").then_some(())
    });
    display.close(window);
    let (status, errors) = program.finish();
    assert!(status.success(), "{errors}");
    let whole = std::fs::read(&report).unwrap();
    let place = |name: &str, data: &[u8]| {
        let mut all = data.windows(name.len());
        all.position(|own| own == name.as_bytes())
    };
    for part in [
        "words.txtw",
        "picture.png\u{89}",
        "headwater.log",
        "settings.txt",
        "\"map\"\t",
    ] {
        let bytes: Vec<u8> = part.chars().map(|own| own as u8).collect();
        assert!(whole.windows(bytes.len()).any(|own| own == bytes), "{part}");
    }

    // Another file in which the save is from nobody knows where: its checksum is that of the content.
    let other = user.path().join("other.zip");
    let mut data = whole.clone();
    let start = place("HWSAVE", &data).unwrap();
    // The name of the part that has the state.
    let state = start + place("FULL", &data[start..]).unwrap();
    data[state..state + 4].copy_from_slice(b"NONE");
    for name in ["PK\u{3}\u{4}", "PK\u{1}\u{2}"] {
        let end = if name.ends_with('\u{4}') { 14 } else { 16 };
        let mut from = 0;
        while let Some(found) = place(name, &data[from..]) {
            let header = from + found;
            from = header + 4;
            let title = header + if end == 14 { 30 } else { 46 };
            if data[title..].starts_with(b"moment.hws") {
                let size = u32::from_le_bytes(data[header + end + 4..][..4].try_into().unwrap());
                let sum = headwater_formats::crc32(&data[start..start + size as usize]);
                data[header + end..][..4].copy_from_slice(&sum.to_le_bytes());
            }
        }
    }
    std::fs::write(&other, data).unwrap();
    for (file, is_same) in [(&report, true), (&other, false)] {
        let user = Rc::new(TempDir::new());
        let display = Display::new();
        let root = dir.path().to_str().unwrap();
        let args = [
            "report",
            file.to_str().unwrap(),
            root,
            GAME,
            "--size",
            "320x240",
        ];
        let program = Program::run(user.clone(), &display, &args, &[]);
        let window = wait_for("the moment is there", || display.window());
        let log = program.log();
        assert_eq!(
            !log.contains("at the place of the report"),
            is_same,
            "{log}"
        );
        assert!(!log.contains("cannot be opened"), "{log}");
        display.close(window);
        let (status, errors) = program.finish();
        assert!(status.success(), "{errors}");
        // Its saves are not among those of the user.
        assert!(!user.path().join("data/headwater/saves").exists());
    }
}

/// Whoever has no terminal reads in a window that the program has crashed, and can make a report of it. A save
/// that was being written then is whole.
#[test]
fn a_crash_is_told_in_a_window_and_in_the_log() {
    let dir = temporary();
    let root = dir.path().to_str().unwrap();
    let args = ["open", root, GAME, MAP, "--size", "160x120"];
    let reports = |user: &TempDir| -> Vec<_> {
        let folder = user.path().join("data/headwater/reports");
        let files = std::fs::read_dir(folder).into_iter().flatten();
        files.map(|file| file.unwrap().path()).collect()
    };
    // In the main thread, and in that of the sound.
    for place in ["while saving", "sound"] {
        let user = Rc::new(TempDir::new());
        let display = Display::new();
        // Without the programs of a desktop that could show it.
        let crash = [("HEADWATER_CRASH", place), ("PATH", "")];
        let mut program = Program::run(user.clone(), &display, &args, &crash);
        // The window of the game is gone then.
        wait_for("everything is closed", || {
            let log = program.log();
            log.ends_with("\nerror: the engine has crashed\n")
                .then_some(())
        });
        let window = wait_for("the crash is told", || display.menu_window());
        assert_eq!(display.window(), None);
        let log = program.log();
        let (_, crash) = log.split_once("\ncrash in the thread ").unwrap();
        assert!(crash.contains(&format!("on purpose: {place}\n")), "{crash}");
        // Functions with their files.
        assert!(
            crash.contains("headwater::") && crash.contains("app.rs:"),
            "{crash}"
        );
        // That is a no.
        display.close(window);
        let status = wait_for("the program ends", || program.child.try_wait().unwrap());
        assert_eq!(status.code(), Some(1));
        assert!(program.log().ends_with("\nthe user knows of the crash\n"));
        assert!(reports(&user).is_empty());
        let save = user
            .path()
            .join(format!("data/headwater/saves/{GAME}-0/1.hws"));
        assert_eq!(save.exists(), place == "while saving");
    }

    // A desktop has a program for that, which can show every language. This one says yes to everything.
    let user = Rc::new(TempDir::new());
    let path = with_zenity(&user);
    let display = Display::new();
    let variables = [
        ("HEADWATER_CRASH", "while saving"),
        ("PATH", &path),
        ("LC_ALL", "ru_RU.UTF-8"),
    ];
    let mut program = Program::run(user.clone(), &display, &args, &variables);
    let status = wait_for("the program ends", || program.child.try_wait().unwrap());
    assert_eq!(status.code(), Some(1));
    let told = std::fs::read_to_string(user.path().join("told")).unwrap();
    let [report] = &reports(&user)[..] else {
        panic!("no report: {told}");
    };
    for text in [
        "Собрать отчёт",
        "Закрыть",
        "Перешлите",
        report.to_str().unwrap(),
    ] {
        assert!(told.contains(text), "{told}");
    }
    let data = std::fs::read(report).unwrap();
    let has = |text: &str| data.windows(text.len()).any(|own| own == text.as_bytes());
    // The log, the last save, and no name of the user.
    assert!(has("on purpose: while saving") && has("HWSAVE") && has("previous.log"));
    assert!(!has(user.path().to_str().unwrap()));

    // A save that crashes ends nothing but itself.
    let display = Display::new();
    let program = Program::run(
        TempDir::new(),
        &display,
        &args,
        &[("HEADWATER_CRASH", "save")],
    );
    let warning = "\nwarning: the save was not written\n";
    wait_for("the save has crashed", || {
        program.log().contains(warning).then_some(())
    });
    assert!(program.log().contains("on purpose: save\n"));
    display.close(display.window().expect("the game goes on"));
    let (status, errors) = program.finish();
    assert!(status.success(), "{errors}");
}

/// The first picture fails, long before a map is saved by itself.
#[test]
fn a_card_that_fails_does_not_take_the_game_with_it() {
    let dir = temporary();
    let user = Rc::new(TempDir::new());
    let display = Display::new();
    let root = dir.path().to_str().unwrap();
    let args = ["open", root, GAME, MAP, "--size", "160x120"];
    let card = [("HEADWATER_CRASH", "card")];
    let mut program = Program::run(user.clone(), &display, &args, &card);
    let status = wait_for("the program ends", || program.child.try_wait().unwrap());
    assert_eq!(status.code(), Some(1));
    let log = program.log();
    assert!(log.ends_with("\nerror: on purpose: card\n"), "{log}");
    let saves = user.path().join(format!("data/headwater/saves/{GAME}-0"));
    assert!(saves.join("1.hws").exists(), "{log}");
}

/// A desktop that shows a message by writing it into the file `told`: the value of `PATH` for it.
fn with_zenity(user: &TempDir) -> String {
    let zenity = user.path().join("bin/zenity");
    write_file(&zenity, "#!/bin/sh\necho \"$@\" >> \"$HOME/told\"\n");
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(&zenity, mode).unwrap();
    zenity.parent().unwrap().to_str().unwrap().to_owned()
}

/// Scenario "Следующей карты нет".
#[test]
fn a_map_that_cannot_be_opened_is_told_in_the_window() {
    let dir = temporary();
    let broken = dir.path().join(GAME).join("maps/broken.bsp");
    write_file(&broken, "not a map");
    for (next, sound) in [("absent", "--volume=50"), ("broken", "--no-sound")] {
        // Only heard for the first time when the player had to stay.
        write_map(&dir, MAP, next, 16_000, 0.3);
        let display = Display::new();
        let output = dir.path().join(next);
        let options = [
            &["--size", "320x240"],
            &sound.split('=').collect::<Vec<_>>()[..],
        ]
        .concat();
        let program = Program::start_with(&display, dir.path(), &options, &into_file(&output));
        let window = wait_for("the window opens", || display.window());
        let expected = picture(&dir, [320, 240]);
        // White letters in a black box above the lower edge, and the map around it. The box is wider than
        // the one that tells of loading.
        wait_for("the message is seen", || {
            let pixels = display.pixels(window);
            if pixels.len() != expected.len() {
                return None;
            }
            let (rows, _) = pixels.as_chunks::<{ 320 * 3 }>();
            let middle = rows[188..198].iter().flat_map(|row| &row[126 * 3..194 * 3]);
            let middle: Vec<u8> = middle.copied().collect();
            let is_grey = middle
                .as_chunks::<3>()
                .0
                .iter()
                .all(|[r, g, b]| r == g && g == b);
            // Letters are so small here that few of their pixels are quite white.
            let is_text = is_grey && middle.contains(&0) && middle.iter().any(|value| *value > 160);
            let (top, _) = expected.split_at(320 * 3 * 90);
            (is_text && is_same(&pixels[..top.len()], top)).then_some(())
        });
        if sound == "--no-sound" {
            assert!(!output.exists());
        } else {
            wait_for("the sound is heard", || {
                (heard(&output, 16_000) > 10_000).then_some(())
            });
        }
        display.close(window);
        let (status, errors) = program.finish();
        assert!(status.success(), "{errors}");
        let lines = errors.lines().filter(|line| line.contains("cannot leave"));
        assert_eq!(lines.count(), 1, "{errors}");
    }
}

/// As people with a monitor for ten bits set up their desktop.
#[test]
fn a_desktop_with_ten_bits_for_each_color_shows_the_game() {
    let dir = temporary();
    let display = Display::with(SCREEN, 30);
    let root = dir.path().to_str().unwrap();
    let args = ["open", root, GAME, MAP, "--size", "160x120"];
    let program = Program::run(TempDir::new(), &display, &args, &[]);
    // Its picture is read from an image of the same kind.
    wait_for("the entrance is saved", || {
        program.log().contains("\nsaved in ").then_some(())
    });
    display.close(display.window().expect("the game goes on"));
    let (status, errors) = program.finish();
    assert!(status.success(), "{errors}");
}

#[test]
fn a_missing_driver_is_explained() {
    let dir = temporary();
    let display = Display::new();
    for variable in [
        ("VK_DRIVER_FILES", "/no/such/driver.json"),
        // The library that finds the drivers is missing too.
        ("SDL_VULKAN_LIBRARY", "/no/such/library.so"),
    ] {
        let program = Program::start_with(&display, dir.path(), &[], &[variable]);
        let (status, errors) = program.finish();
        assert_eq!(status.code(), Some(1), "{errors}");
        let last = errors.lines().last().unwrap();
        assert!(
            last.starts_with("error: ") && last.contains("Install the driver"),
            "{errors}"
        );
    }

    // Whoever starts it from the desktop reads that in a window, in the own language.
    let user = Rc::new(TempDir::new());
    let path = with_zenity(&user);
    let variables = [
        ("VK_DRIVER_FILES", "/no/such/driver.json"),
        ("PATH", &path),
        ("LC_ALL", "ru_RU.UTF-8"),
    ];
    let program = Program::run(user.clone(), &display, &[], &variables);
    assert_eq!(program.finish().0.code(), Some(1));
    let told = std::fs::read_to_string(user.path().join("told")).unwrap();
    let log = user.path().join("headwater/headwater.log");
    for part in ["новый драйвер", "Install the driver", log.to_str().unwrap()] {
        assert!(told.contains(part), "{told}");
    }
}

/// Pictures of the menu of a bought game, to look at. The folder with the games is in
/// `HEADWATER_GAME`, the folder for the pictures in `HEADWATER_PICTURES`. `HEADWATER_VIEWS` are games
/// and sizes such as `hl2:640x480,ep2:1920x1080`; in `hl2` a chapter is begun too.
#[test]
#[ignore = "needs the bought game"]
fn pictures_of_the_menu() {
    let folder = |name: &str| {
        std::env::var_os(name)
            .map(std::path::PathBuf::from)
            .unwrap()
    };
    let (root, pictures) = (folder("HEADWATER_GAME"), folder("HEADWATER_PICTURES"));
    std::fs::create_dir_all(&pictures).unwrap();
    let pictures = pictures.canonicalize().unwrap();
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2);
    let is_outside = !pictures.starts_with(repository.unwrap());
    assert!(is_outside, "the game must not get into the repository");
    let views = std::env::var("HEADWATER_VIEWS").unwrap();
    for (view, language) in views
        .split(',')
        .flat_map(|view| [(view, "en"), (view, "ru")])
    {
        let (game, size) = view.split_once(':').unwrap();
        let sides: Vec<u32> = size.split('x').map(|side| side.parse().unwrap()).collect();
        let display = Display::of_size([sides[0], sides[1]]);
        let args = ["open", root.to_str().unwrap(), game, "--size", size];
        let variables = [("LC_ALL", language)];
        // Nothing moves behind most of the pictures.
        let user = TempDir::new();
        let settings = user.path().join("config/headwater/settings.txt");
        write_file(&settings, "live_menu 0");
        let program = Program::run(user, &display, &args, &variables);
        let window = wait_for("the window opens", || display.menu_window());
        display.focus(window);
        wait_for_map(&display, window);
        // Without a card a large picture takes a second.
        let patience = Duration::from_millis(if sides[0] > 2000 { 2500 } else { 400 });
        let save = |name: &str| {
            sleep(patience);
            // In a map something may always move.
            let pixels = match name {
                "title" | "saved" | "live" | "quit" => display.pixels(window),
                _ => wait_for_rest(&display, window),
            };
            let file = pictures.join(format!("{game}-{name}-{language}-{size}.png"));
            let file = std::io::BufWriter::new(std::fs::File::create(file).unwrap());
            let mut encoder = png::Encoder::new(file, sides[0], sides[1]);
            encoder.set_color(png::ColorType::Rgb);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&pixels).unwrap();
        };
        let press = |keys: &[u8]| {
            for key in keys {
                display.tap(*key);
                sleep(Duration::from_millis(100));
            }
        };
        save("main");
        press(&[ENTER]);
        save("chapters");
        if game == "hl2" {
            press(&[DOWN, DOWN, DOWN, DOWN, DOWN]);
            save("chapter-6");
            press(&[UP, UP, ENTER]);
            wait_for("the map is there", || display.window());
            let loading = display.pixels(window);
            wait_for("the map is seen", || {
                (!is_same(&display.pixels(window), &loading)).then_some(())
            });
            save("title");
            // The entrance is saved after a moment, and the user hears of it.
            wait_for("the entrance is saved", || {
                let saves = program.user.path().join("data/headwater/saves/hl2-220");
                (std::fs::read_dir(saves).ok()?.count() == 1).then_some(())
            });
            press(&[F6]);
            save("saved");
            press(&[ESCAPE]);
            save("game");
            press(&[DOWN, DOWN, ENTER]);
            save("load");
            press(&[ENTER]);
            save("load-one");
            press(&[ESCAPE, ESCAPE, DOWN, ENTER, DOWN, DOWN, DOWN]);
            save("settings");
            press(&[UP, UP, UP, UP, ENTER]);
            save("keys");
            press(&[ESCAPE, UP, UP, UP, UP, UP, UP, UP, UP, ENTER, ESCAPE]);
            press(&[DOWN, ENTER, ENTER]);
            wait_for("the main menu is back", || display.menu_window());
            sleep(4 * patience + Duration::from_secs(5));
            save("live");
            press(&[UP, ENTER]);
            save("quit");
        }
        drop(program);
    }
}

/// Without a window manager nothing on X11 can fill the screen.
#[test]
#[ignore = "needs the window manager openbox"]
fn full_screen_and_minimizing_work_with_a_window_manager() {
    let dir = temporary();
    let display = Display::new();
    let manager = Command::new("openbox")
        .env("DISPLAY", &display.name)
        .stderr(Stdio::null())
        .spawn();
    let mut manager = manager.expect("openbox is installed");
    sleep(Duration::from_secs(1));
    let program = Program::start(&display, dir.path(), &["--size", "320x240"]);
    let window = wait_for("the window opens", || display.window());
    wait_for_picture(&display, window, &dir, [320, 240]);
    display.focus(window);
    sleep(Duration::from_millis(300));
    display.tap(F11);
    wait_for_picture(&display, window, &dir, SCREEN);
    display.tap(F11);
    wait_for_picture(&display, window, &dir, [320, 240]);

    const ICONIC: u32 = 3;
    display.send(display.root, window, "WM_CHANGE_STATE", ICONIC);
    wait_for("the window is minimized", || {
        display.window().is_none().then_some(())
    });
    sleep(Duration::from_millis(500));
    display.send(display.root, window, "_NET_ACTIVE_WINDOW", 1);
    wait_for("the window is back", || display.window());
    sleep(Duration::from_millis(300));
    display.tap(ESCAPE);
    wait_for_picture(&display, window, &dir, [320, 240]);

    display.close(window);
    let (status, errors) = program.finish();
    let _ = manager.kill();
    let _ = manager.wait();
    assert!(status.success(), "{errors}");
    assert!(!errors.contains("Vulkan"), "{errors}");
}
