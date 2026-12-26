//! Finds a game for whoever does not name one: the last one, or one in a library of Steam.

use std::fs;
use std::path::{Path, PathBuf};

use headwater_files::{Installed, installed};
use headwater_formats::keyvalues::{self, Pair, Value};
use headwater_platform::steam_folders;

const LARGEST_FILE: u64 = 1 << 20;
/// No library has so many games.
const MOST_FOLDERS: usize = 10_000;
/// Of several games this one comes first.
const FIRST: &str = "hl2";

/// A game and the folder that holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub root: PathBuf,
    pub game: Installed,
}

/// All games in a folder that somebody names: the one with the games, or that of one of them.
pub fn games_in(folder: &Path) -> Vec<Place> {
    let of = |root: &Path| {
        let games = installed(root).into_iter();
        let place = |game| Place {
            root: root.to_owned(),
            game,
        };
        games.map(place).collect::<Vec<_>>()
    };
    let mut found = of(folder);
    if let (true, Some(root)) = (found.is_empty(), folder.parent()) {
        let name = folder.file_name().unwrap_or_default();
        found = of(root);
        found.retain(|place| name == place.game.name.as_str());
    }
    // The order of the names stays among the others.
    found.sort_by_key(|place| place.game.name != FIRST);
    found
}

/// All games: those of the last folder first, then those of Steam, the best one first.
pub fn find(last: Option<&(PathBuf, String)>) -> Vec<Place> {
    find_in(last, &steam_folders())
}

fn find_in(last: Option<&(PathBuf, String)>, steam: &[PathBuf]) -> Vec<Place> {
    let mut found: Vec<Place> = Vec::new();
    if let Some((root, name)) = last {
        found = games_in(root);
        found.sort_by_key(|place| place.game.name != *name);
    }
    let mut roots: Vec<_> = found.iter().map(|place| known(&place.root)).collect();
    let mut others = Vec::new();
    for library in libraries(steam) {
        let games = fs::read_dir(library.join("steamapps/common"));
        for folder in games.into_iter().flatten().flatten().take(MOST_FOLDERS) {
            let root = known(&folder.path());
            if !roots.contains(&root) {
                roots.push(root);
                let games = installed(&folder.path()).into_iter();
                others.extend(games.map(|game| Place {
                    root: folder.path(),
                    game,
                }));
            }
        }
    }
    // Games of one folder stay together.
    others.sort_by(|a, b| (&a.root, &a.game.name).cmp(&(&b.root, &b.game.name)));
    others.sort_by_key(|place| place.game.name != FIRST);
    found.extend(others);
    found
}

/// The same folder can have several names.
fn known(folder: &Path) -> PathBuf {
    folder.canonicalize().unwrap_or(folder.to_owned())
}

/// Every folder that Steam keeps games in.
fn libraries(steam: &[PathBuf]) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    let mut add = |folder: PathBuf| {
        let folder = known(&folder);
        if folder.is_dir() && !found.contains(&folder) {
            found.push(folder);
        }
    };
    for folder in steam {
        add(folder.clone());
        let list = folder.join("steamapps/libraryfolders.vdf");
        let data = fs::metadata(&list).ok();
        let data = data.filter(|data| data.len() <= LARGEST_FILE);
        let data = data.and_then(|_| fs::read(&list).ok());
        let pairs = data.and_then(|data| keyvalues::parse(&data).ok());
        for path in paths(&pairs.map(|list| list.pairs).unwrap_or_default()) {
            add(path);
        }
    }
    found
}

/// The absolute paths in the list of libraries: with the key `path` in the block of a library, or
/// right in the list with its number.
fn paths(pairs: &[Pair]) -> Vec<PathBuf> {
    let path = |pair: &Pair| match &pair.value {
        Value::Block(pairs) => paths(pairs),
        Value::Text(text) => {
            let is_path = pair.key == "path" || pair.key.parse::<u32>().is_ok();
            // Windows writes every backslash twice.
            let path = PathBuf::from(text.replace(r"\\", r"\"));
            let is_path = is_path && path.is_absolute();
            is_path.then_some(path).into_iter().collect()
        }
    };
    pairs.iter().flat_map(path).collect()
}

#[cfg(test)]
mod tests {
    use headwater_test_game::{GAME, TempDir, write, write_file};

    use super::*;

    fn names(found: &[Place]) -> Vec<&str> {
        found.iter().map(|place| &place.game.name[..]).collect()
    }

    fn add(root: &Path, name: &str) {
        write_file(&root.join(name).join("gameinfo.txt"), "GameInfo { game x }");
        write_file(&root.join(name).join("maps/a.bsp"), "");
    }

    #[test]
    fn games_are_found_in_all_libraries_of_steam_and_the_last_one_comes_first() {
        let dir = TempDir::new();
        let [steam, second, own] = ["steam", "second disk", "own"].map(|n| dir.path().join(n));
        let list = format!(
            "\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" \"apps\" {{ \"220\" \"5\" }} }}\n\
             \"1\" {{ \"path\" \"{}\" }} \"2\" \"/no/such/disk\" \"3\" {{ \"path\" \"relative\" }} }}",
            steam.display(),
            second.display(),
        );
        write_file(&steam.join("steamapps/libraryfolders.vdf"), list);
        write_file(&steam.join("steamapps/common/No Game/readme.txt"), "");
        let half = second.join("steamapps/common/Half");
        for name in ["ep2", "hl2", "episodic"] {
            add(&half, name);
        }
        let steam = [dir.path().join("absent"), steam];
        assert_eq!(names(&find_in(None, &steam)), ["hl2", "ep2", "episodic"]);
        assert!(find_in(None, &steam[..1]).is_empty());

        // The last one was among them, or somewhere else, or is gone.
        let last = (half.clone(), "episodic".to_owned());
        let found = find_in(Some(&last), &steam);
        assert_eq!(names(&found), ["episodic", "hl2", "ep2"]);
        write(&own);
        let last = (own, GAME.to_owned());
        let found = find_in(Some(&last), &steam);
        assert_eq!(names(&found), [GAME, "hl2", "ep2", "episodic"]);
        let last = (dir.path().join("gone"), "hl2".to_owned());
        assert_eq!(
            names(&find_in(Some(&last), &steam)),
            ["hl2", "ep2", "episodic"]
        );

        // Whoever names the folder of one game means that one.
        assert_eq!(names(&games_in(&half)), ["hl2", "ep2", "episodic"]);
        assert_eq!(names(&games_in(&half.join("ep2"))), ["ep2"]);
        assert_eq!(games_in(&half.join("ep2"))[0].root, half);
        assert!(games_in(Path::new("/")).is_empty());
    }

    #[test]
    fn a_damaged_list_of_libraries_is_no_problem() {
        let dir = TempDir::new();
        let file = dir.path().join("steamapps/libraryfolders.vdf");
        for text in [&b"\"libraryfolders\" { \"0\" {"[..], &[0xff; 999], b""] {
            write_file(&file, text);
            assert_eq!(libraries(&[dir.path().to_owned()]).len(), 1);
        }
    }
}
