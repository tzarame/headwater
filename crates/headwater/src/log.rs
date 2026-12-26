//! The log of one run: a file in a folder of the user. Nothing sends it anywhere.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

/// How many logs are kept, the newest included.
const KEPT: usize = 5;

/// The last line of a run that ended as it should, and the beginnings of others that say how it ended.
pub const FINISHED: &str = "finished";
pub const FAILED: &str = "error: ";
/// The last line of a crash that a window has told of, once the user has answered.
pub const ANSWERED: &str = "the user knows of the crash";
/// After this one nothing more is said, but by the line above.
pub const CRASHED: &str = "error: the engine has crashed";
/// Whoever has locked this file still runs.
const RUNNING: &str = "running";

pub struct Log {
    path: Option<PathBuf>,
    /// `None` if the log cannot be written: that must not stop the engine.
    file: Option<File>,
    warnings: HashSet<String>,
    /// The log of the run before, if that has crashed and nobody has been asked about it.
    pub crashed: Option<PathBuf>,
    /// Locked as long as this program runs.
    _running: Option<File>,
}

impl Log {
    /// Starts `headwater.log`. The logs of earlier runs become `headwater.1.log`,
    /// `headwater.2.log` and so on.
    pub fn start(folder: Option<PathBuf>) -> Self {
        let created = folder
            .ok_or_else(|| "the system names no folder for it outside of the game".to_owned())
            .and_then(|folder| {
                create(&folder).map_err(|error| format!("{}: {error}", folder.display()))
            });
        let mut path_of = None;
        let (mut crashed, mut running) = (None, None);
        let file = match created {
            Ok(Files {
                path,
                file,
                crashed: own,
                running: lock,
            }) => {
                println!("log: {}", path.display());
                path_of = Some(path);
                (crashed, running) = (own, lock);
                Some(file)
            }
            Err(reason) => {
                eprintln!("warning: there is no log of this run: {reason}");
                None
            }
        };
        Self {
            path: path_of,
            file,
            warnings: HashSet::new(),
            crashed,
            _running: running,
        }
    }

    /// Where the log is, and another handle for it.
    pub fn file(&self) -> Option<(&Path, File)> {
        Some((self.path.as_deref()?, self.file.as_ref()?.try_clone().ok()?))
    }

    /// Only for the log. Every line is on the disk at once, so a crash does not lose it.
    pub fn write(&mut self, line: &str) {
        if let Some(file) = &mut self.file
            && let Err(error) = file.write_all(format!("{line}\n").as_bytes())
        {
            eprintln!("warning: the log of this run is incomplete: {error}");
            self.file = None;
        }
    }

    /// For the log and the user.
    pub fn say(&mut self, line: &str) {
        println!("{line}");
        self.write(line);
    }

    /// For the log and the user, each warning once.
    pub fn warn(&mut self, warnings: &[String]) {
        for warning in warnings {
            if self.warnings.insert(warning.clone()) {
                let line = format!("warning: {warning}");
                eprintln!("{line}");
                self.write(&line);
            }
        }
    }
}

struct Files {
    path: PathBuf,
    file: File,
    /// See [`Log`].
    crashed: Option<PathBuf>,
    running: Option<File>,
}

/// Whether a log ends as only that of a crash does, or of a program that was killed.
fn is_cut_off(path: &Path) -> bool {
    let text = fs::read(path).unwrap_or_default();
    let last = text.trim_ascii_end().rsplit(|byte| *byte == b'\n').next();
    let last = String::from_utf8_lossy(last.unwrap_or_default());
    let is_known = last == FINISHED || last == ANSWERED;
    !text.is_empty() && !is_known && (last == CRASHED || !last.starts_with(FAILED))
}

fn create(folder: &Path) -> io::Result<Files> {
    fs::create_dir_all(folder)?;
    let running = File::create(folder.join(RUNNING)).ok();
    // Another program that runs has not ended its log either.
    let running = running.filter(|file| file.try_lock().is_ok());
    let path = |age: usize| match age {
        0 => folder.join("headwater.log"),
        _ => folder.join(format!("headwater.{age}.log")),
    };
    let has_crashed = running.is_some() && is_cut_off(&path(0));
    for age in (1..KEPT).rev() {
        match fs::rename(path(age - 1), path(age)) {
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    // Two programs started at once may share the file, but do not erase each other's lines.
    let file = File::options().append(true).create(true).open(path(0))?;
    Ok(Files {
        path: path(0),
        file,
        crashed: has_crashed.then(|| path(1)),
        running,
    })
}

#[cfg(test)]
mod tests {
    use headwater_test_game::TempDir;

    use super::*;

    #[test]
    fn a_fixed_number_of_logs_is_kept_and_the_newest_has_the_plain_name() {
        let dir = TempDir::new();
        let folder = dir.path().join("not/there yet");
        for run in 0..KEPT + 3 {
            Log::start(Some(folder.clone())).write(&format!("run {run}"));
        }
        let mut logs: Vec<_> = fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| !path.ends_with(RUNNING))
            .map(|path| {
                let name = path.file_name().unwrap().to_str().unwrap().to_owned();
                (name, fs::read_to_string(path).unwrap())
            })
            .collect();
        logs.sort();
        let expected = [
            ("headwater.1.log", "run 6\n"),
            ("headwater.2.log", "run 5\n"),
            ("headwater.3.log", "run 4\n"),
            ("headwater.4.log", "run 3\n"),
            ("headwater.log", "run 7\n"),
        ];
        assert_eq!(logs, expected.map(|(a, b)| (a.to_owned(), b.to_owned())));
    }

    /// Scenarios "Программу убил драйвер" and "Обычный выход" of
    /// `openspec/changes/bug-reports/specs/bug-reports/spec.md`.
    #[test]
    fn a_run_that_has_crashed_is_known_to_the_next_one_only() {
        let dir = TempDir::new();
        let start = || Log::start(Some(dir.path().to_owned()));
        assert_eq!(start().crashed, None);
        let previous = dir.path().join("headwater.1.log");
        for (last, has_crashed) in [
            ("map: d1_town_01", true),
            (FINISHED, false),
            ("error: there is no display", false),
            (CRASHED, true),
            (ANSWERED, false),
            ("stack\n\n", true),
            (FINISHED, false),
        ] {
            let mut log = start();
            log.write("something");
            log.write(last);
            drop(log);
            let crashed = start();
            assert_eq!(crashed.crashed.is_some(), has_crashed, "{last}");
            if has_crashed {
                assert_eq!(crashed.crashed.as_ref(), Some(&previous));
                assert!(fs::read_to_string(&previous).unwrap().contains(last));
            }
            // Another program at the same time knows that this one still runs.
            let mut crashed = crashed;
            crashed.write("still here");
            assert_eq!(start().crashed, None);
            crashed.write(FINISHED);
        }
    }

    #[test]
    fn each_warning_is_written_once() {
        let dir = TempDir::new();
        let mut log = Log::start(Some(dir.path().to_owned()));
        let [a, b] = ["a", "b"].map(str::to_owned);
        log.warn(&[a.clone(), b.clone(), a.clone()]);
        log.warn(&[b, a]);
        let text = fs::read_to_string(dir.path().join("headwater.log")).unwrap();
        assert_eq!(text, "warning: a\nwarning: b\n");
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn a_full_disk_ends_the_log_but_not_the_run() {
        let mut log = Log {
            path: None,
            file: Some(File::options().write(true).open("/dev/full").unwrap()),
            warnings: HashSet::new(),
            crashed: None,
            _running: None,
        };
        log.write("lost");
        assert!(log.file.is_none());
        log.warn(&["still shown".to_owned()]);
    }
}
