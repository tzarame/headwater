//! Finds and reads the files of an installed game.
//!
//! Rules: `docs/formats/game-content.md`, sections 2 and 4. Nothing here writes to the disk.

mod archive;
mod disk;
mod installed;
mod search_paths;
mod warnings;

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use headwater_formats::GamePath;
use headwater_formats::bsp::Map;
use headwater_formats::keyvalues::{self, Document, find_block, find_text};
use headwater_formats::pakfile::Pakfile;
use headwater_formats::vpk::Entry;

pub use installed::{Installed, installed};
use search_paths::{Content, Place};
use warnings::Warnings;

const MAX_GAMEINFO: u64 = 1 << 20;
const MAX_MAP: u64 = 1 << 30;
/// So many texts in a row may name each other by `#base`.
const MOST_BASES: usize = 8;

/// Files of maps, materials and models are looked up in places with this path id.
const CONTENT: &str = "game";

/// A mounted game. The default one has no file at all: there is a menu before any game is found.
#[derive(Default)]
pub struct Game {
    title: String,
    root: PathBuf,
    name: String,
    /// The folder with `gameinfo.txt`.
    folder: PathBuf,
    /// What the main menu calls it, in one or two lines. Often in letters of its own font.
    logo: Vec<String>,
    app: u32,
    places: Vec<Place>,
    /// The open map and the files embedded in it. They come before every other place.
    map: Option<(PathBuf, Pakfile)>,
    warnings: Warnings,
}

/// A file in one of the mounted places.
pub struct Found<'a> {
    location: Location<'a>,
}

enum Location<'a> {
    /// Already unpacked, because a damaged file must not hide the next place.
    Embedded {
        map: &'a Path,
        content: Vec<u8>,
    },
    Loose(PathBuf),
    Packed {
        archive: &'a archive::Archive,
        entry: Entry,
        name: GamePath,
    },
}

impl Game {
    /// Mounts the game whose `gameinfo.txt` lies in the folder `name` of the installed game `root`.
    pub fn open(root: &Path, name: &str) -> Result<Self, String> {
        let root = std::path::absolute(root)
            .map_err(|error| format!("bad game folder {}: {error}", root.display()))?;
        let warnings = Warnings::default();

        let folder = disk::resolve(&root, name, fs::Metadata::is_dir, &warnings);
        let gameinfo = folder.as_ref().and_then(|folder| {
            disk::find(folder, &[b"gameinfo.txt"], fs::Metadata::is_file, &warnings)
        });
        let (Some(folder), Some(gameinfo)) = (folder, gameinfo) else {
            let expected = root.join(name).join("gameinfo.txt");
            return Err(format!("no game found: there is no {}", expected.display()));
        };

        let fail = |reason: String| format!("{}: {reason}", gameinfo.display());
        let data = disk::read_limited(&gameinfo, MAX_GAMEINFO).map_err(fail)?;
        let document = keyvalues::parse(&data).map_err(fail)?;
        for warning in document.warnings {
            warnings.add(fail(warning));
        }
        let info = find_block(&document.pairs, "GameInfo")
            .ok_or_else(|| fail("no block GameInfo".to_owned()))?;
        let system = find_block(info, "FileSystem").unwrap_or_default();
        let entries = find_block(system, "SearchPaths")
            .ok_or_else(|| fail("no block FileSystem / SearchPaths".to_owned()))?;

        let places = search_paths::mount(entries, &root, &folder, &gameinfo, &warnings);
        let game = Self {
            title: find_text(info, "game").unwrap_or(name).to_owned(),
            logo: ["title", "title2"]
                .iter()
                .filter_map(|key| find_text(info, key))
                .map(str::to_owned)
                .collect(),
            app: find_text(system, "SteamAppId")
                .and_then(|app| app.parse().ok())
                .unwrap_or_default(),
            folder: fs::canonicalize(&folder).unwrap_or(folder),
            root,
            name: name.to_owned(),
            places,
            map: None,
            warnings,
        };
        if game.content_places().next().is_none() {
            let mut reason = format!("no place with path id `{CONTENT}` could be mounted");
            for warning in game.take_warnings() {
                reason.push_str("\n  ");
                reason.push_str(&warning);
            }
            return Err(fail(reason));
        }
        Ok(game)
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn logo(&self) -> &[String] {
        &self.logo
    }

    /// The folder of the installed game, which may hold several games.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The folder with `gameinfo.txt`, as the system knows it.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// What [`Self::open`] was told.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The number of the program in Steam, 0 if the game has none.
    pub fn app(&self) -> u32 {
        self.app
    }

    /// Names of the files that lie right in a folder of the game, in lower case. With `is_own` only
    /// those that no other game shares with this one: they are in the folder of the game itself.
    pub fn names(&self, folder: &GamePath, is_own: bool) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        let mut add = |name: &[u8]| {
            names.insert(String::from_utf8_lossy(name).to_ascii_lowercase());
        };
        for place in self.content_places() {
            if is_own && !self.is_own(place.content.path()) {
                continue;
            }
            match &place.content {
                Content::Folder(base) => {
                    let parts = folder.parts();
                    let found = disk::find(base, &parts, fs::Metadata::is_dir, &self.warnings);
                    let Some(found) = found else {
                        continue;
                    };
                    for name in disk::list(&found, &self.warnings) {
                        if fs::metadata(found.join(&name)).is_ok_and(|data| data.is_file()) {
                            add(name.as_encoded_bytes());
                        }
                    }
                }
                Content::Archive(archive) => {
                    for name in archive.vpk.names() {
                        let rest = name.strip_prefix(folder.lowercase());
                        let rest = rest.and_then(|rest| rest.strip_prefix(b"/"));
                        if let Some(name) = rest.filter(|rest| !rest.contains(&b'/')) {
                            add(name);
                        }
                    }
                }
            }
        }
        names
    }

    /// The file that the folder of the game itself has.
    pub fn find_own(&self, name: &GamePath) -> Option<Found<'_>> {
        self.find_all(name).find(|found| self.is_own(found.path()))
    }

    fn is_own(&self, path: &Path) -> bool {
        fs::canonicalize(path).is_ok_and(|path| path.starts_with(&self.folder))
    }

    /// Opens a map by its name without folder and extension, or by the full path to its file, which
    /// may lie outside the game. Until the next map is opened, the files embedded in this one are
    /// used before those of the game; `embedded` in the returned map is empty. After an error the
    /// previous map is still the open one.
    pub fn open_map(&mut self, name: &OsStr) -> Result<Map, String> {
        // Files embedded in the previous map must not take part in the search for this one.
        let previous = self.map.take();
        let read = self.read_map(name).and_then(|(path, data)| {
            let map = Map::read(&data)
                .map_err(|reason| format!("cannot open {}: {reason}", path.display()))?;
            Ok((path, map))
        });
        let (path, mut map) = match read {
            Ok(read) => read,
            Err(reason) => {
                self.map = previous;
                return Err(reason);
            }
        };
        for warning in map.warnings.drain(..) {
            self.warnings
                .add(format!("map {}: {warning}", path.display()));
        }
        // The path is that of the archive, if the map lies in one.
        let name = if Path::new(name).is_absolute() {
            path.file_stem().unwrap_or_default()
        } else {
            name
        };
        map.name = name.to_string_lossy().to_ascii_lowercase();
        self.map = Some((path, std::mem::take(&mut map.embedded)));
        Ok(map)
    }

    /// The file of the open map.
    pub fn map_path(&self) -> Option<&Path> {
        self.map.as_ref().map(|(path, _)| path.as_path())
    }

    /// How many usable files are embedded in the open map.
    pub fn embedded_files(&self) -> usize {
        self.map.as_ref().map_or(0, |(_, files)| files.len())
    }

    fn read_map(&self, map: &OsStr) -> Result<(PathBuf, Vec<u8>), String> {
        let path = Path::new(map);
        if path.is_absolute() {
            let data = disk::read_limited(path, MAX_MAP)
                .map_err(|reason| format!("map {}: {reason}", path.display()))?;
            return Ok((path.to_owned(), data));
        }
        let name = map.as_encoded_bytes();
        let shown = path.display();
        if name.contains(&b'/')
            || name.contains(&b'\\')
            || archive::strip_suffix(name, b".bsp").is_some()
        {
            return Err(format!(
                "{shown}: give the name of a map without folder and extension, or the full path to its file"
            ));
        }
        let file = GamePath::new([b"maps/", name, b".bsp"].concat())?;
        let found = self
            .find(&file)
            .ok_or_else(|| format!("map {shown} is not found in {}", self.title))?;
        let data = self
            .read_limited(&found, MAX_MAP)
            .map_err(|reason| format!("map {shown}: {reason}"))?;
        Ok((found.path().to_owned(), data))
    }

    /// The file the game would use. Installed games have empty files, which mean nothing: one of them is
    /// only found if there is no other.
    pub fn find(&self, name: &GamePath) -> Option<Found<'_>> {
        let mut all = self.find_all(name);
        let first = all.next()?;
        if first.is_empty() {
            return Some(all.find(|other| !other.is_empty()).unwrap_or(first));
        }
        Some(first)
    }

    /// The same file in every place that has it, in search order: the first one wins.
    pub fn find_all(&self, name: &GamePath) -> impl Iterator<Item = Found<'_>> {
        let embedded = self.find_embedded(name).into_iter();
        embedded.chain(self.content_places().filter_map(move |place| {
            let location = match &place.content {
                Content::Folder(folder) => Location::Loose(disk::find(
                    folder,
                    &name.parts(),
                    fs::Metadata::is_file,
                    &self.warnings,
                )?),
                Content::Archive(archive) => Location::Packed {
                    archive,
                    entry: *archive.vpk.get(name)?,
                    name: name.clone(),
                },
            };
            Some(Found { location })
        }))
    }

    fn find_embedded(&self, name: &GamePath) -> Option<Found<'_>> {
        let (map, files) = self.map.as_ref()?;
        match files.get(name)? {
            Ok(content) => Some(Found {
                location: Location::Embedded { map, content },
            }),
            Err(reason) => {
                let map = map.display();
                self.warnings
                    .add(format!("map {map}: embedded {name} is not used: {reason}"));
                None
            }
        }
    }

    /// Reads a whole file. An error names the file or the damaged archive.
    pub fn read(&self, found: &Found) -> Result<Vec<u8>, String> {
        match &found.location {
            Location::Embedded { content, .. } => Ok(content.clone()),
            Location::Loose(path) => {
                fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))
            }
            Location::Packed {
                archive,
                entry,
                name,
            } => archive.read(entry, name, &self.warnings),
        }
    }

    /// The same, but a file larger than `limit` bytes is an error and is not read.
    pub fn read_limited(&self, found: &Found, limit: u64) -> Result<Vec<u8>, String> {
        let size = match &found.location {
            Location::Embedded { content, .. } => content.len() as u64,
            Location::Loose(path) => {
                return disk::read_limited(path, limit)
                    .map_err(|reason| format!("{}: {reason}", path.display()));
            }
            Location::Packed { entry, .. } => {
                u64::from(entry.preload_length) + u64::from(entry.length)
            }
        };
        if size > limit {
            let path = found.path().display();
            return Err(format!(
                "{path}: the file in it is larger than {limit} bytes"
            ));
        }
        self.read(found)
    }

    /// Finds a file by its name and reads it, if it is no larger than `limit` bytes.
    pub fn load(&self, name: &str, limit: u64) -> Result<Vec<u8>, String> {
        let found = self.find(&GamePath::new(name)?);
        let found = found.filter(|found| !found.is_empty());
        self.read_limited(&found.ok_or("the file is not found")?, limit)
    }

    /// The pairs of a text, and behind them those of the files that it names by `#base`: of pairs with
    /// the same name the first one counts. `docs/formats/game-content.md`, 1.4.
    pub fn load_pairs(&self, name: &str, limit: u64) -> Result<Document, String> {
        self.load_with_bases(&GamePath::new(name)?, limit, &mut Vec::new(), 0)
    }

    /// `known` are the files that were read before, in lower case.
    fn load_with_bases(
        &self,
        name: &GamePath,
        limit: u64,
        known: &mut Vec<Vec<u8>>,
        depth: usize,
    ) -> Result<Document, String> {
        known.push(name.lowercase().to_vec());
        let found = self.find(name).ok_or("the file is not found")?;
        let mut document = keyvalues::parse(&self.read_limited(&found, limit)?)?;
        let parts = name.parts();
        let folder = &parts[..parts.len() - 1];
        for base in std::mem::take(&mut document.bases) {
            // It counts from the folder of the file that names it.
            let path = [folder, &[base.as_bytes()]].concat().join(&b'/');
            let added = GamePath::new(path).and_then(|path| {
                if known.iter().any(|known| known == path.lowercase()) {
                    return Ok(None);
                }
                if depth == MOST_BASES {
                    return Err("too many files name each other".to_owned());
                }
                self.load_with_bases(&path, limit, known, depth + 1)
                    .map(Some)
            });
            match added {
                Ok(Some(added)) => {
                    document.pairs.extend(added.pairs);
                    let warnings = added.warnings.into_iter();
                    let warnings = warnings.map(|warning| format!("{base}: {warning}"));
                    document.warnings.extend(warnings);
                }
                Ok(None) => {}
                Err(reason) => document.warnings.push(format!("#base {base}: {reason}")),
            }
        }
        Ok(document)
    }

    /// Problems noticed since the last call that did not stop the work. Each is reported once.
    pub fn take_warnings(&self) -> Vec<String> {
        self.warnings.take()
    }

    fn content_places(&self) -> impl Iterator<Item = &Place> {
        self.places
            .iter()
            .filter(|place| place.path_ids.iter().any(|id| id == CONTENT))
    }
}

impl Found<'_> {
    /// The loose file itself, or the archive or map that holds the file.
    pub fn path(&self) -> &Path {
        match &self.location {
            Location::Embedded { map, .. } => map,
            Location::Loose(path) => path,
            Location::Packed { archive, .. } => &archive.path,
        }
    }

    pub fn is_empty(&self) -> bool {
        match &self.location {
            Location::Embedded { content, .. } => content.is_empty(),
            // What cannot be asked is told when it is read.
            Location::Loose(path) => fs::metadata(path).is_ok_and(|data| data.len() == 0),
            Location::Packed { entry, .. } => entry.length == 0 && entry.preload_length == 0,
        }
    }

    pub fn is_packed(&self) -> bool {
        !matches!(self.location, Location::Loose(_))
    }
}
