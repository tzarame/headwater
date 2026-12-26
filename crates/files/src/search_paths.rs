//! Turns the `SearchPaths` block of `gameinfo.txt` into a list of mounted places.

use std::collections::HashSet;
use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};

use headwater_formats::keyvalues::{Pair, Value};

use crate::archive::{Archive, strip_suffix};
use crate::disk;
use crate::warnings::Warnings;

/// Program libraries and places the game writes to. The engine uses neither.
const UNUSED_PATH_IDS: &[&str] = &["gamebin", "game_write", "mod_write", "default_write_path"];

/// The longest word the game itself accepts.
const MAX_PLACE: usize = 1024;

pub struct Place {
    pub path_ids: Vec<String>,
    pub content: Content,
}

pub enum Content {
    Folder(PathBuf),
    Archive(Archive),
}

impl Content {
    pub fn path(&self) -> &Path {
        match self {
            Self::Folder(path) => path,
            Self::Archive(archive) => &archive.path,
        }
    }
}

/// Mounts everything that works; each place that does not is reported and left out.
pub fn mount(
    entries: &[Pair],
    root: &Path,
    game: &Path,
    gameinfo: &Path,
    warnings: &Warnings,
) -> Vec<Place> {
    let mut places = Vec::new();
    for entry in entries {
        let warn = |reason: &str| {
            let (file, line) = (gameinfo.display(), entry.line);
            warnings.add(format!("{file}: line {line}: {reason}"));
        };
        let mut path_ids: Vec<_> = entry
            .key
            .split('+')
            .map(str::to_ascii_lowercase)
            .filter(|id| !id.is_empty() && !UNUSED_PATH_IDS.contains(&id.as_str()))
            .collect();
        path_ids.dedup();
        if path_ids.is_empty() {
            continue;
        }
        let Value::Text(text) = &entry.value else {
            warn("a block is not a place to search, skipped");
            continue;
        };
        if text.len() > MAX_PLACE {
            warn("path is too long, skipped");
            continue;
        }
        let text = text.replace('\\', "/");
        let Some((base, path)) = expand(&text, root, game) else {
            warn(&format!("unknown variable in {text}, skipped"));
            continue;
        };

        let contents = if let Some(folder) = path.strip_suffix("/*") {
            mount_children(base, folder, warnings)
        } else if let Some(name) = strip_suffix(path.as_bytes(), b".vpk") {
            // Cutting off ASCII text leaves valid UTF-8.
            let name = &path[..name.len()];
            let file = |name: &str| disk::resolve(base, name, Metadata::is_file, warnings);
            match file(&format!("{name}_dir.vpk")).or_else(|| file(path)) {
                Some(file) => open_archive(file, warnings).into_iter().collect(),
                None => {
                    warn(&format!("archive {text} does not exist"));
                    Vec::new()
                }
            }
        } else {
            match disk::resolve(base, path, Metadata::is_dir, warnings) {
                Some(folder) => vec![Content::Folder(folder)],
                None => {
                    warn(&format!("folder {text} does not exist"));
                    Vec::new()
                }
            }
        };
        places.extend(contents.into_iter().map(|content| Place {
            path_ids: path_ids.clone(),
            content,
        }));
    }
    remove_repeats(&mut places);

    // The game does the same with its first content place.
    let first = places
        .iter_mut()
        .find(|place| place.path_ids.iter().any(|id| id == "game"));
    if let Some(Place { path_ids, .. }) = first
        && !path_ids.iter().any(|id| id == "mod")
    {
        path_ids.push("mod".to_owned());
    }
    places
}

/// Replaces the variable at the start. Returns the folder the rest is relative to, and the rest.
fn expand<'a>(text: &'a str, root: &'a Path, game: &'a Path) -> Option<(&'a Path, &'a str)> {
    let Some(rest) = text.strip_prefix('|') else {
        return Some((root, text));
    };
    let (variable, rest) = rest.split_once('|')?;
    let base = match variable.to_ascii_lowercase().as_str() {
        "gameinfo_path" => game,
        "all_source_engine_paths" => root,
        _ => return None,
    };
    // A leading separator would turn the rest into an absolute path.
    Some((base, rest.trim_start_matches('/')))
}

/// Every folder and archive in a folder, in alphabetical order. The sources do not say how case
/// counts in that order; here it does not.
fn mount_children(base: &Path, folder: &str, warnings: &Warnings) -> Vec<Content> {
    // Having no such folder is normal.
    let Some(folder) = disk::resolve(base, folder, Metadata::is_dir, warnings) else {
        return Vec::new();
    };
    let mut names: Vec<_> = disk::list(&folder, warnings)
        .into_iter()
        .map(|name| (name.as_encoded_bytes().to_ascii_lowercase(), name))
        .collect();
    names.sort();
    let sets: HashSet<Vec<u8>> = names
        .iter()
        .filter_map(|(name, _)| name.strip_suffix(b"_dir.vpk"))
        .map(<[u8]>::to_owned)
        .collect();

    let mut contents = Vec::new();
    for (lowercase, name) in &names {
        let path = folder.join(name);
        let Ok(metadata) = fs::metadata(&path) else {
            warnings.add(format!("cannot access {}", path.display()));
            continue;
        };
        if metadata.is_dir() {
            contents.push(Content::Folder(path));
            continue;
        }
        let Some(stem) = lowercase.strip_suffix(b".vpk") else {
            continue;
        };
        if !metadata.is_file() || sets.contains(stem) {
            continue;
        }
        if let Some(set) = set_of_part(stem) {
            if !sets.contains(set) {
                let path = path.display();
                warnings.add(format!(
                    "archive {path} is not used: its _dir.vpk is missing"
                ));
            }
            continue;
        }
        contents.extend(open_archive(path, warnings));
    }
    contents
}

/// `name` for `name_000`, a numbered part of an archive.
fn set_of_part(stem: &[u8]) -> Option<&[u8]> {
    let underscore = stem.iter().rposition(|&byte| byte == b'_')?;
    let number = &stem[underscore + 1..];
    (number.len() >= 3 && number.iter().all(u8::is_ascii_digit)).then(|| &stem[..underscore])
}

fn open_archive(path: PathBuf, warnings: &Warnings) -> Option<Content> {
    match Archive::open(path) {
        Ok(archive) => {
            for warning in &archive.vpk.warnings {
                warnings.add(format!("archive {}: {warning}", archive.path.display()));
            }
            Some(Content::Archive(archive))
        }
        Err(message) => {
            warnings.add(message);
            None
        }
    }
}

/// Drops path ids that an earlier entry already gave to the same place: the earlier one wins.
fn remove_repeats(places: &mut Vec<Place>) {
    let mut seen = HashSet::new();
    places.retain_mut(|place| {
        let path = place.content.path();
        let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        place
            .path_ids
            .retain(|id| seen.insert((path.clone(), id.clone())));
        !place.path_ids.is_empty()
    });
}
