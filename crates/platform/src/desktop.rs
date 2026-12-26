//! Windows of the system itself, for when there is no window of the engine, and what the system tells
//! about itself.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use sdl3::messagebox::{
    ButtonData, ClickedButton, MessageBoxButtonFlag, MessageBoxFlag, show_message_box,
};

/// Numbers of the buttons. On X11 a window that is closed without any of them gives 0.
const YES: i32 = 1;
const NO: i32 = 0;

/// Shows a problem in a window of the system, for whoever has no terminal, and waits until it is read.
/// `plain` says the same without any letters that English does not have. Without a display nothing happens.
pub fn tell(title: &str, text: &str, plain: &str) {
    let close = ButtonData {
        flags: MessageBoxButtonFlag::RETURNKEY_DEFAULT | MessageBoxButtonFlag::ESCAPEKEY_DEFAULT,
        button_id: NO,
        text: "OK",
    };
    show(title, [text, plain], &[close]);
}

/// The same with a question. `answers` are the words for yes and no, in the language of `text` and in
/// that of `plain`. `None`: nobody could see it.
pub fn ask(title: &str, text: &str, plain: &str, answers: [[&str; 2]; 2]) -> Option<bool> {
    let is_plain = cfg!(target_os = "linux");
    let [yes, no] = answers[usize::from(is_plain)];
    // The system puts the first one at the right or at the left, as it always does.
    let buttons = [
        (MessageBoxButtonFlag::RETURNKEY_DEFAULT, yes),
        (MessageBoxButtonFlag::ESCAPEKEY_DEFAULT, no),
    ];
    let buttons = buttons.into_iter().zip([YES, NO]);
    let buttons = buttons.map(|((flags, text), button_id)| ButtonData {
        flags,
        button_id,
        text,
    });
    if is_plain && let Some(answer) = ask_desktop(title, text, Some(answers[0])) {
        return Some(answer);
    }
    show_box(
        title,
        if is_plain { plain } else { text },
        &buttons.collect::<Vec<_>>(),
    )
}

fn show(title: &str, [text, plain]: [&str; 2], buttons: &[ButtonData]) {
    let is_plain = cfg!(target_os = "linux");
    if !is_plain || ask_desktop(title, text, None).is_none() {
        show_box(title, if is_plain { plain } else { text }, buttons);
    }
}

/// On X11 the window of SDL has fonts of forty years ago, and leaves out what these cannot show. SDL is
/// not started for it: then it tries everything that can show a message. Otherwise it would only take
/// what belongs to Wayland, and that needs a program that many systems do not have.
fn show_box(title: &str, text: &str, buttons: &[ButtonData]) -> Option<bool> {
    let shown = show_message_box(MessageBoxFlag::ERROR, buttons, title, text, None, None);
    match shown.ok()? {
        ClickedButton::CustomButton(button) => Some(button.button_id == YES),
        ClickedButton::CloseButton => Some(false),
    }
}

/// The same with a program of the desktop: Gnome has the first one, as most who play with Steam do, and KDE
/// the other. `None` if there is none.
fn ask_desktop(title: &str, text: &str, answers: Option<[&str; 2]>) -> Option<bool> {
    let has_display = ["DISPLAY", "WAYLAND_DISPLAY"].map(std::env::var_os);
    has_display.iter().find(|own| own.is_some())?;
    let kinds = match answers {
        Some(_) => ["--question", "--yesno"],
        None => ["--error"; 2],
    };
    let mut zenity = vec![kinds[0], "--no-wrap", "--no-markup", "--title", title];
    zenity.extend(["--text", text]);
    let mut kdialog = vec!["--title", title, kinds[1], text];
    if let Some([yes, no]) = answers {
        zenity.extend(["--ok-label", yes, "--cancel-label", no]);
        kdialog.extend(["--yes-label", yes, "--no-label", no]);
    }
    let mut programs = [("zenity", zenity), ("kdialog", kdialog)].into_iter();
    programs.find_map(|(program, args)| {
        // Closed with a button or in another way. Else it did not understand us.
        match Command::new(program).args(args).status().ok()?.code()? {
            0 => Some(true),
            1 | 2 => Some(false),
            _ => None,
        }
    })
}

/// Opens the folder with a file in a window of the desktop, if there is one. Nobody waits for it.
pub fn show_file(path: &Path) {
    let mut command;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command = Command::new("explorer");
        // It has rules of its own for quotes.
        command.raw_arg(format!("/select,\"{}\"", path.display()));
    }
    #[cfg(not(windows))]
    {
        command = Command::new("xdg-open");
        command.arg(path.parent().unwrap_or(path));
    }
    let nothing = || Stdio::null();
    command.stdin(nothing()).stdout(nothing()).stderr(nothing());
    if let Ok(mut child) = command.spawn() {
        std::thread::spawn(move || child.wait());
    }
}

/// Where the user keeps documents, if the system knows.
pub fn documents_folder() -> Option<PathBuf> {
    use sdl3::sys::filesystem::{SDL_FOLDER_DOCUMENTS, SDL_GetUserFolder};
    // SAFETY: the text belongs to SDL and stays; it is copied.
    let text = unsafe {
        let text = SDL_GetUserFolder(SDL_FOLDER_DOCUMENTS);
        if text.is_null() {
            return None;
        }
        std::ffi::CStr::from_ptr(text).to_str().ok()?
    };
    let path = PathBuf::from(text);
    path.is_absolute().then_some(path)
}

/// The system and the computer, for whoever reads a log.
pub fn system() -> String {
    // SAFETY: both only read numbers.
    let (threads, memory) = unsafe {
        (
            sdl3::sys::cpuinfo::SDL_GetNumLogicalCPUCores(),
            sdl3::sys::cpuinfo::SDL_GetSystemRAM(),
        )
    };
    format!("{}, {threads} threads, {memory} MB", name_of_system())
}

#[cfg(windows)]
fn name_of_system() -> String {
    #[repr(C)]
    struct Version {
        size: u32,
        numbers: [u32; 4],
        text: [u16; 128],
    }
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn RtlGetVersion(version: *mut Version) -> i32;
    }
    let mut version = Version {
        size: size_of::<Version>() as u32,
        numbers: [0; 4],
        text: [0; 128],
    };
    // SAFETY: `size` is that of the structure, which the system only fills.
    unsafe { RtlGetVersion(&mut version) };
    let [major, minor, build, _] = version.numbers;
    format!("Windows {major}.{minor}.{build}")
}

#[cfg(not(windows))]
fn name_of_system() -> String {
    let read = |path| std::fs::read_to_string(path).unwrap_or_default();
    let release = read("/etc/os-release");
    let name = release
        .lines()
        .find_map(|line| line.strip_prefix("PRETTY_NAME="));
    let kernel = read("/proc/sys/kernel/osrelease");
    let desktop = ["XDG_SESSION_TYPE", "XDG_CURRENT_DESKTOP"].into_iter();
    let desktop = desktop.filter_map(|name| std::env::var(name).ok());
    let name = name.unwrap_or("unknown").trim_matches('"').to_owned();
    let all = [name, format!("Linux {}", kernel.trim())];
    all.into_iter()
        .chain(desktop)
        .collect::<Vec<_>>()
        .join(", ")
}
