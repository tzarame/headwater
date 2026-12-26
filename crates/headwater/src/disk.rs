//! Writing files of the user so that nothing that was there gets lost.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

/// Writes a whole file or leaves the old one as it was, whatever happens in between. What an
/// interrupted attempt leaves behind ends in `.tmp`.
pub fn replace(path: &Path, parts: &[&[u8]]) -> io::Result<()> {
    // Somebody may keep the file elsewhere and only have a link here.
    let path = &path.canonicalize().unwrap_or(path.to_owned());
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let new = path.with_extension("tmp");
    let write = || {
        // Whatever has this name, a link too, was left behind and is not written into.
        let _ = fs::remove_file(&new);
        let mut file = File::create_new(&new)?;
        parts.iter().try_for_each(|part| file.write_all(part))?;
        // The new name must not come to the disk before the content.
        file.sync_all()?;
        fs::rename(&new, path)
    };
    let result = write();
    if result.is_err() {
        let _ = fs::remove_file(&new);
    }
    // Only so that a power failure does not bring the old name back. Not every system can do it.
    if let Some(folder) = path.parent().and_then(|folder| File::open(folder).ok()) {
        let _ = folder.sync_all();
    }
    result
}

#[cfg(test)]
mod tests {
    use headwater_test_game::TempDir;

    use super::*;

    #[test]
    fn a_failed_write_leaves_the_old_file_and_nothing_else() {
        let dir = TempDir::new();
        let path = dir.path().join("new folder/a.txt");
        replace(&path, &[b"one", b" two"]).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"one two");
        replace(&path, &[b"three"]).unwrap();
        // Something is in the way of the new file.
        let new = path.with_extension("tmp");
        fs::create_dir(&new).unwrap();
        assert!(replace(&path, &[b"four"]).is_err());
        fs::remove_dir(&new).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"three");
        let names = fs::read_dir(path.parent().unwrap()).unwrap();
        assert_eq!(names.count(), 1);
    }

    #[test]
    #[cfg(unix)]
    fn a_link_stays_a_link() {
        let dir = TempDir::new();
        let [link, file] = ["link.txt", "elsewhere.txt"].map(|name| dir.path().join(name));
        fs::write(&file, "old").unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        replace(&link, &[b"new"]).unwrap();
        assert!(link.is_symlink());
        assert_eq!(fs::read(&file).unwrap(), b"new");
        // But nobody has asked for one in the place of the temporary file.
        let path = dir.path().join("save.txt");
        std::os::unix::fs::symlink(&file, path.with_extension("tmp")).unwrap();
        replace(&path, &[b"save"]).unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"new");
        assert_eq!(fs::read(&path).unwrap(), b"save");
    }
}
