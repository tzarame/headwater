//! What is left of a crash: the place in the code in the log, and a window that offers a report.
//!
//! The log gets it at once, from whichever thread. The window comes only when `main` has ended everything
//! else, a save that is being written too: before that the picture of the game could cover it.
//!
//! A second panic on the way out ends the program at once, and so does a crash in a driver: then there is no
//! window, and the next run offers the report (`log`).

use std::backtrace::Backtrace;
use std::fs::File;
use std::io::Write;
use std::panic::{self, PanicHookInfo};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::thread;

use headwater_world::attempt::is_expected;

use crate::log::{ANSWERED, CRASHED};
use crate::preferences::Store;
use crate::report::{self, Report};
use crate::words::own;

static LOG: OnceLock<(PathBuf, File)> = OnceLock::new();
/// Of the first crash.
static REASON: OnceLock<String> = OnceLock::new();
/// The last save that was written or loaded.
static SAVE: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Writes down every crash from now on.
pub fn watch() {
    let usual = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        if !is_expected() {
            usual(info);
            write_down(info);
        }
    }));
}

/// Where that goes, once there is a log.
pub fn write_into(path: &Path, file: File) {
    let _ = LOG.set((path.to_owned(), file));
}

/// A report about a crash has this save in it, unless there is a newer one.
pub fn knows_save(path: &Path) {
    if let Ok(mut save) = SAVE.lock() {
        *save = Some(path.to_owned());
    }
}

/// The log, if there is one.
pub fn log() -> Option<&'static Path> {
    LOG.get().map(|(path, _)| path.as_path())
}

fn write(text: &str) {
    if let Some((_, file)) = LOG.get() {
        // Nobody could be told if that fails.
        let _ = (&*file).write_all(text.as_bytes());
    }
}

fn write_down(info: &PanicHookInfo) {
    let thread = thread::current();
    let thread = thread.name().unwrap_or("without a name");
    let stack = Backtrace::force_capture();
    write(&format!("crash in the thread {thread}: {info}\n{stack}"));
    let place = info.location().map(|place| {
        let file = Path::new(place.file()).file_name().unwrap_or_default();
        format!("{}:{}", file.display(), place.line())
    });
    let message = info.payload_as_str().unwrap_or_default();
    let _ = REASON.set(format!("{}: {message}", place.unwrap_or_default()));
}

/// The program is about to end after a crash. `has_window`: the user may have no terminal.
pub fn end(has_window: bool) {
    eprintln!("{CRASHED}");
    write(&format!("{CRASHED}\n"));
    if !has_window {
        return;
    }
    let (_, settings, _) = Store::open(headwater_platform::settings_folder());
    let language = settings.language();
    let languages = [language.as_str(), "english"];
    let reason = REASON.get().map_or("", String::as_str);
    let say = |key: &'static str| languages.map(|language| words(language, key));
    let [text, plain] = say("Headwater_Crashed").map(|text| format!("{text}\n\n{reason}"));
    let [yes, no] = ["Headwater_MakeReport", "Headwater_Close"].map(say);
    let answers = [0, 1].map(|n| [yes[n], no[n]]);
    // If nobody could see that, the next run asks.
    let Some(is_wanted) = headwater_platform::ask(TITLE, &text, &plain, answers) else {
        return;
    };
    write(&format!("{ANSWERED}\n"));
    if !is_wanted {
        return;
    }
    let save = SAVE.lock().ok().and_then(|save| save.clone());
    let mut own = Report::of_crash(log(), save.as_deref());
    own.know("crash", reason);
    let game = settings.game.map(|(root, _)| root).unwrap_or_default();
    let saved = report::folder(&game).and_then(|folder| own.save(&folder));
    let (key, shown) = match &saved {
        Ok(path) => ("Headwater_PassItOn", path.display().to_string()),
        Err(reason) => ("Headwater_NoReport", reason.clone()),
    };
    let [text, plain] = say(key).map(|text| format!("{text}\n\n{shown}"));
    if let Ok(path) = &saved {
        headwater_platform::show_file(path);
    }
    headwater_platform::tell(TITLE, &text, &plain);
}

const TITLE: &str = "Headwater";

fn words(language: &str, key: &'static str) -> &'static str {
    own(key, language).unwrap_or(key)
}

/// For tests: whether `HEADWATER_CRASH` names this place. Never in a release.
pub fn is_on_purpose(place: &str) -> bool {
    cfg!(debug_assertions) && std::env::var("HEADWATER_CRASH").is_ok_and(|own| own == place)
}

/// Crashes there then.
pub fn on_purpose(place: &str) {
    if is_on_purpose(place) {
        panic!("on purpose: {place}");
    }
}
