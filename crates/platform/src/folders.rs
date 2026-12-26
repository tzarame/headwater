use std::path::{Path, PathBuf};

/// A folder of the user that belongs to the engine. It may not exist yet. `None` if the system names
/// no place for it.
fn folder(on_windows: &str, elsewhere: &str, usual: &str) -> Option<PathBuf> {
    // A relative path is not valid here and could lead into the game.
    let place = |path: PathBuf| path.is_absolute().then_some(path);
    let variable = |name| std::env::var_os(name).and_then(|path| place(path.into()));
    if cfg!(windows) {
        return Some(variable(on_windows)?.join("Headwater"));
    }
    let home = || Some(place(std::env::home_dir()?)?.join(usual));
    Some(variable(elsewhere).or_else(home)?.join("headwater"))
}

/// Where the logs of the user go.
pub fn log_folder() -> Option<PathBuf> {
    folder("LOCALAPPDATA", "XDG_STATE_HOME", ".local/state")
}

/// Where the settings of the user are.
pub fn settings_folder() -> Option<PathBuf> {
    folder("APPDATA", "XDG_CONFIG_HOME", ".config")
}

/// Where the saves of the user are.
pub fn saves_folder() -> Option<PathBuf> {
    Some(folder("APPDATA", "XDG_DATA_HOME", ".local/share")?.join("saves"))
}

/// Where Steam usually is. Each of these may be absent.
pub fn steam_folders() -> Vec<PathBuf> {
    let variable = |name| std::env::var_os(name).map(PathBuf::from);
    if cfg!(windows) {
        let programs = ["ProgramFiles(x86)", "ProgramFiles"].map(variable);
        let usual = programs.into_iter().flatten().map(|p| p.join("Steam"));
        return registered().into_iter().chain(usual).collect();
    }
    let mut found = Vec::new();
    found.extend(variable("XDG_DATA_HOME").map(|data| data.join("Steam")));
    if let Some(home) = std::env::home_dir() {
        for place in [
            ".local/share/Steam",
            ".steam/steam",
            // Installed as a flatpak, and as a snap.
            ".var/app/com.valvesoftware.Steam/.local/share/Steam",
            "snap/steam/common/.local/share/Steam",
        ] {
            found.push(home.join(place));
        }
    }
    found
}

/// The folder that Steam has written into the registry of Windows: often it is on another disk.
#[cfg(windows)]
fn registered() -> Option<PathBuf> {
    use std::ffi::{OsString, c_void};
    use std::os::windows::ffi::OsStringExt;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(
            key: *mut c_void,
            path: *const u16,
            name: *const u16,
            kinds: u32,
            kind: *mut u32,
            data: *mut c_void,
            size: *mut u32,
        ) -> i32;
    }
    /// `HKEY_CURRENT_USER` is this number, and its sign fills the rest of a pointer.
    const CURRENT_USER: *mut c_void = 0x8000_0001_u32 as i32 as isize as *mut c_void;
    /// `RRF_RT_REG_SZ`
    const ONLY_TEXT: u32 = 2;
    let [path, name] = [r"Software\Valve\Steam", "SteamPath"]
        .map(|text| text.encode_utf16().chain([0]).collect::<Vec<_>>());
    let mut text = [0_u16; 1024];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: both names end with 0, and `size` is that of `text`. The system closes what it opens.
    let result = unsafe {
        RegGetValueW(
            CURRENT_USER,
            path.as_ptr(),
            name.as_ptr(),
            ONLY_TEXT,
            std::ptr::null_mut(),
            text.as_mut_ptr().cast(),
            &mut size,
        )
    };
    let end = text.iter().position(|letter| *letter == 0)?;
    let folder = PathBuf::from(OsString::from_wide(&text[..end]));
    (result == 0 && folder.is_absolute()).then_some(folder)
}

#[cfg(not(windows))]
fn registered() -> Option<PathBuf> {
    None
}

/// Whether a path, of which the end may not exist yet, leads into a folder: links are followed.
pub fn is_inside(path: &Path, folder: &Path) -> bool {
    let known = path.ancestors().find_map(|part| {
        let whole = part.canonicalize().ok()?;
        Some(whole.join(path.strip_prefix(part).ok()?))
    });
    let folder = folder.canonicalize();
    let folder = folder.as_deref().unwrap_or(Path::new("/"));
    known.is_none_or(|known| known.starts_with(folder))
}

/// What the system calls the language of the user, for example `pt_BR`.
pub fn language() -> Option<String> {
    let names = ["LC_ALL", "LC_MESSAGES", "LANG"].iter();
    let mut own = names.filter_map(|name| std::env::var(name).ok());
    own.find(|own| !own.is_empty())
        .or_else(crate::window::system_language)
}
