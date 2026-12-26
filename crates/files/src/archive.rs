use std::fs::{File, Metadata};
use std::io::BufReader;
use std::path::{Path, PathBuf};

use headwater_formats::vpk::{Entry, Vpk};
use headwater_formats::{GamePath, crc32};

use crate::disk;
use crate::warnings::Warnings;

/// A mounted archive. Its files are opened only while something is read from them.
pub struct Archive {
    /// The file that holds the directory.
    pub path: PathBuf,
    pub vpk: Vpk,
}

impl Archive {
    pub fn open(path: PathBuf) -> Result<Self, String> {
        let open = || {
            let file = File::open(&path)?;
            let size = file.metadata()?.len();
            Ok((file, size))
        };
        let vpk = open()
            .map_err(|error: std::io::Error| format!("cannot open: {error}"))
            .and_then(|(file, size)| Vpk::read(BufReader::new(file), size))
            .map_err(|reason| format!("archive {} is not used: {reason}", path.display()))?;
        Ok(Self { path, vpk })
    }

    pub fn read(
        &self,
        entry: &Entry,
        name: &GamePath,
        warnings: &Warnings,
    ) -> Result<Vec<u8>, String> {
        let fail = |reason| format!("cannot read {name} from archive {reason}");
        let mut data = Vec::new();
        let preload = u64::from(entry.preload_length);
        disk::read_piece(&self.path, entry.preload_offset, preload, &mut data).map_err(fail)?;
        if entry.length > 0 {
            let part = match entry.part {
                None => self.path.clone(),
                Some(number) => self.part(number, warnings).map_err(fail)?,
            };
            disk::read_piece(&part, entry.offset, entry.length.into(), &mut data).map_err(fail)?;
        }
        if crc32(&data) != entry.crc32 {
            warnings.add(format!(
                "archive {}: wrong checksum of {name}",
                self.path.display()
            ));
        }
        Ok(data)
    }

    fn part(&self, number: u16, warnings: &Warnings) -> Result<PathBuf, String> {
        let folder = self.path.parent().unwrap_or(Path::new(""));
        let file_name = self.path.file_name().unwrap_or_default().as_encoded_bytes();
        let set = strip_suffix(file_name, b".vpk").unwrap_or(file_name);
        let set = strip_suffix(set, b"_dir").unwrap_or(set);
        let name = [set, format!("_{number:03}.vpk").as_bytes()].concat();
        disk::find(folder, &[&name], Metadata::is_file, warnings).ok_or_else(|| {
            let name = String::from_utf8_lossy(&name);
            format!("{}: part {name} is missing", self.path.display())
        })
    }
}

/// Removes an ending, ignoring case.
pub fn strip_suffix<'a>(name: &'a [u8], suffix: &[u8]) -> Option<&'a [u8]> {
    let (start, end) = name.split_at_checked(name.len().checked_sub(suffix.len())?)?;
    end.eq_ignore_ascii_case(suffix).then_some(start)
}
