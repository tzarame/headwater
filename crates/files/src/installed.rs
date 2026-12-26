//! Which games lie in a folder: `docs/behaviour/menu-saves.md`, 1.7.

use std::fs::{self, Metadata};
use std::path::Path;

use headwater_formats::keyvalues::{self, find_block, find_text};

use crate::warnings::Warnings;
use crate::{MAX_GAMEINFO, disk};

/// A game that can be opened, before that is done.
#[derive(Clone, Debug, PartialEq)]
pub struct Installed {
    /// The folder with `gameinfo.txt`.
    pub name: String,
    pub title: String,
}

/// All games in the folder of an installed game that have maps of their own, in the order of their
/// folders.
pub fn installed(root: &Path) -> Vec<Installed> {
    let warnings = Warnings::default();
    let mut names: Vec<_> = disk::list(root, &warnings)
        .into_iter()
        .filter_map(|name| name.into_string().ok())
        .collect();
    names.sort();
    let game = |name: String| {
        let folder = root.join(&name);
        let info = disk::find(&folder, &[b"gameinfo.txt"], Metadata::is_file, &warnings)?;
        let maps = disk::find(&folder, &[b"maps"], Metadata::is_dir, &warnings)?;
        // A folder that was only prepared for a game has none.
        fs::read_dir(maps).ok()?.next()?.ok()?;
        let data = disk::read_limited(&info, MAX_GAMEINFO).ok()?;
        let pairs = keyvalues::parse(&data).ok()?.pairs;
        let info = find_block(&pairs, "GameInfo")?;
        let title = find_text(info, "game").unwrap_or(&name).to_owned();
        // Games that belong together often have the same name and differ only in their second line.
        let second = find_text(info, "title2").unwrap_or_default();
        let second = second.trim_matches(['=', ' ']).to_uppercase();
        let is_more = !second.is_empty() && !title.to_uppercase().contains(&second);
        let title = if is_more {
            format!("{title}: {second}")
        } else {
            title
        };
        Some(Installed { name, title })
    };
    names.into_iter().filter_map(game).collect()
}
