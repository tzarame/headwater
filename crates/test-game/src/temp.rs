use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::SystemTime;

/// A new folder that is deleted when the value goes out of scope.
pub struct TempDir(PathBuf);

impl TempDir {
    #[expect(
        clippy::new_without_default,
        reason = "creating a folder is no default"
    )]
    pub fn new() -> Self {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        loop {
            let number = COUNTER.fetch_add(1, Ordering::Relaxed);
            let name = format!("headwater-test-{}-{number}", std::process::id());
            let path = std::env::temp_dir().join(name);
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                // Left over from a killed run with the same process number.
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("cannot create {}: {error}", path.display()),
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Takes away the right to write to everything inside.
    pub fn make_read_only(&self) {
        for path in walk(&self.0) {
            let mut permissions = fs::metadata(&path).expect("test file exists").permissions();
            permissions.set_readonly(true);
            fs::set_permissions(&path, permissions).expect("permissions change");
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        let entries = walk(&self.0).into_iter().map(|path| {
            let metadata = fs::metadata(&path).expect("test file exists");
            let content = metadata
                .is_file()
                .then(|| fs::read(&path).expect("test file is readable"));
            let modified = metadata.modified().expect("system keeps file times");
            (path, (modified, content))
        });
        Snapshot(entries.collect())
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        #[cfg(unix)]
        for path in walk(&self.0) {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Lets a program keep its logs, settings and saves in this folder and not among those of whoever runs
/// the tests.
pub fn keep_apart(command: &mut Command, folder: &Path) {
    // The loader of Vulkan looks for the validation layer among the data of the user.
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    let home = || Some(std::env::home_dir()?.join(".local/share"));
    if let Some(data) = data.or_else(home) {
        let layers = data.join("vulkan/explicit_layer.d");
        command.env("VK_ADD_LAYER_PATH", layers);
    }
    command
        .env("XDG_STATE_HOME", folder)
        .env("XDG_CONFIG_HOME", folder.join("config"))
        .env("XDG_DATA_HOME", folder.join("data"));
}

/// Every file and folder below a folder, with content and time of change.
#[derive(Debug, PartialEq)]
pub struct Snapshot(BTreeMap<PathBuf, (SystemTime, Option<Vec<u8>>)>);

fn walk(root: &Path) -> Vec<PathBuf> {
    let mut found = vec![root.to_owned()];
    let mut next = 0;
    while next < found.len() {
        if found[next].is_dir() {
            let entries = fs::read_dir(&found[next]).expect("test folder is readable");
            found.extend(entries.map(|entry| entry.expect("entry is readable").path()));
        }
        next += 1;
    }
    found
}
