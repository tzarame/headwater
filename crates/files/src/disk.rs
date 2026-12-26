//! Reading the disk without regard to the case of names, the same way on every system.

use std::ffi::OsString;
use std::fs::{self, File, Metadata};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};

use crate::warnings::Warnings;

/// Finds `parts`, one name per folder level, below `base`.
///
/// Names are compared with the real content of each folder, so a name can only lead to something
/// that is there. An exact match is preferred, then the first in byte order.
pub fn find(
    base: &Path,
    parts: &[&[u8]],
    accept: fn(&Metadata) -> bool,
    warnings: &Warnings,
) -> Option<PathBuf> {
    let Some((&part, rest)) = parts.split_first() else {
        let metadata = fs::metadata(base).ok()?;
        return accept(&metadata).then(|| base.to_owned());
    };
    // Only `resolve` passes this; `GamePath` never contains it.
    if part == b".." {
        return find(&base.join(".."), rest, accept, warnings);
    }
    let mut names = list(base, warnings);
    names.retain(|name| name.as_encoded_bytes().eq_ignore_ascii_case(part));
    names.sort();
    if names.len() > 1 {
        warnings.add(format!(
            "{}: names differ only in case: {names:?}",
            base.display()
        ));
    }
    names.sort_by_key(|name| name.as_encoded_bytes() != part);
    names
        .iter()
        .find_map(|name| find(&base.join(name), rest, accept, warnings))
}

/// Finds a place written in `gameinfo.txt`. Unlike names of game files it may be absolute or
/// contain `..`: games share content that way.
pub fn resolve(
    base: &Path,
    place: &str,
    accept: fn(&Metadata) -> bool,
    warnings: &Warnings,
) -> Option<PathBuf> {
    let mut start = base.to_owned();
    let mut parts = Vec::new();
    for component in Path::new(place).components() {
        match component {
            Component::Prefix(_) | Component::RootDir => start.push(component),
            Component::CurDir => {}
            Component::ParentDir | Component::Normal(_) => {
                parts.push(component.as_os_str());
            }
        }
    }
    // Tried first because folders above the game may forbid listing.
    let mut exact = start.clone();
    exact.extend(&parts);
    if fs::metadata(&exact).is_ok_and(|metadata| accept(&metadata)) {
        return Some(exact);
    }
    let parts: Vec<_> = parts.iter().map(|part| part.as_encoded_bytes()).collect();
    find(&start, &parts, accept, warnings)
}

/// Names in a folder. Something that is not a folder has none.
pub fn list(folder: &Path, warnings: &Warnings) -> Vec<OsString> {
    let names = fs::read_dir(folder).and_then(|entries| {
        entries
            .map(|entry| entry.map(|entry| entry.file_name()))
            .collect()
    });
    names.unwrap_or_else(|error| {
        if !matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) {
            warnings.add(format!("cannot list {}: {error}", folder.display()));
        }
        Vec::new()
    })
}

pub fn read_limited(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let mut data = Vec::new();
    File::open(path)
        .and_then(|file| file.take(limit + 1).read_to_end(&mut data))
        .map_err(|error| format!("cannot read: {error}"))?;
    if data.len() as u64 > limit {
        return Err(format!("larger than {limit} bytes"));
    }
    Ok(data)
}

/// Appends a piece of a file to `data`.
pub fn read_piece(path: &Path, offset: u64, length: u64, data: &mut Vec<u8>) -> Result<(), String> {
    let mut read = || {
        let mut file = File::open(path)?;
        let size = file.metadata()?.len();
        let end = offset + length;
        if end > size {
            let reason = format!("truncated: data ends at {end}, the file at {size}");
            return Err(io::Error::other(reason));
        }
        file.seek(SeekFrom::Start(offset))?;
        if file.take(length).read_to_end(data)? as u64 != length {
            return Err(ErrorKind::UnexpectedEof.into());
        }
        Ok(())
    };
    read().map_err(|error| format!("{}: {error}", path.display()))
}
