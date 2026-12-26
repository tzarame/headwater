//! Writes a small made-up game for tests, so they need no bought game.
//!
//! The writers of archives, maps and models deliberately share no code with the readers in
//! `headwater-formats`: a mistake in one of them then shows up as a failed test.

pub mod acting;
pub mod actor;
pub mod arms;
pub mod beasts;
pub mod face;
pub mod font;
pub mod limp;
mod map;
mod materials;
pub mod menu;
mod model;
pub mod particles;
pub mod rig;
pub mod scenes;
mod scripts;
mod sound;
mod temp;
mod texture;
mod vpk;

use std::fs;
use std::path::{Path, PathBuf};

pub use map::lamps::{self, LampFile, lamps};
pub use map::{
    AMBIENT, CROWD, CROWD_STEP, DIRECTED_LIGHT, EmbeddedFile, MAP, MapFile, PLAYER_START, Prop,
    SKY_CAMERA, Sticker, crowded_map, light, map, map_of_boxes, pack, static_props, stickers, zip,
};
pub use materials::{
    EMBEDDED_MATERIAL, EMBEDDED_TEXT, REPLACED_MATERIAL, WALL_IN_GAME, WALL_IN_MAP,
};
pub use model::{CRATE, CRATE_SIZE, EyeFile, GATE, MeshFile, ModelFile, crate_model, gate_model};
pub use sound::{WavFile, mp3};
pub use temp::{Snapshot, TempDir, keep_apart};
pub use texture::{Encoding, TextureFile};
pub use vpk::{Archive, DIRECTORY, EncodedArchive, PackedFile};

/// Name of the folder that holds `gameinfo.txt`.
pub const GAME: &str = "lantern";
pub const TITLE: &str = "Lantern Test";

/// A file present in every mounted place. Its content names the place it lies in.
pub const SHARED_NAME: &str = "scripts/order.txt";
/// Contents of `SHARED_NAME` in search order.
pub const SHARED_ORDER: &[&str] = &[
    "custom/alpha",
    "custom/beta",
    "custom/gamma",
    "lantern/pak",
    "lantern folder",
    "common/common",
    "common folder",
];

const GAMEINFO: &str = r#"// Made-up game for the Headwater tests.
"GameInfo"
{
	game	"Lantern Test"
	type	singleplayer_only
	FileSystem
	{
		SteamAppId	0
		SearchPaths
		{
			game+mod	|gameinfo_path|custom/*	// the slash and star are not a comment
			game	|all_source_engine_paths|lantern/pak.vpk
			Game+Mod	|GameInfo_Path|.
			gamebin	|gameinfo_path|bin
			game	common/common.vpk
			game	"|all_source_engine_paths|common"
			game	common/absent.vpk
			platform	platform
			game_write	|gameinfo_path|.
		}
	}
}
"#;

/// Writes the game below `root`, which becomes the folder of the installed game.
pub fn write(root: &Path) {
    let game = root.join(GAME);
    write_file(&game.join("gameinfo.txt"), GAMEINFO);

    let order = |index: usize| SHARED_ORDER[index];
    write_file(&game.join("custom/alpha").join(SHARED_NAME), order(0));
    // Capital letter on purpose: the alphabetical order must not depend on case.
    beta().write(&game.join("custom"), "Beta");
    write_file(&game.join("custom/gamma").join(SHARED_NAME), order(2));
    write_file(&game.join("custom/readme.txt"), "not a place");

    pak().write(&game, "pak");

    write_file(&game.join(SHARED_NAME), order(4));
    write_file(&game.join("Materials/Brick/Wall01.txt"), "loose wall");
    write_file(&game.join("bin/binary.txt"), "never mounted");
    for (name, content) in materials::files() {
        write_file(&game.join(name), content);
    }
    for (name, content) in scripts::FILES {
        write_file(&game.join(name), content);
    }
    write_file(&game.join(format!("maps/{MAP}.bsp")), map().encode());
    model::write(root);

    common().write(&root.join("common"), "common");
    write_file(&root.join("common").join(SHARED_NAME), order(6));
    write_file(&root.join("common/only_common.txt"), "last place");
    write_file(&root.join("platform/only_platform.txt"), "other path id");
}

fn beta() -> Archive {
    Archive {
        version: 2,
        files: vec![PackedFile::new(SHARED_NAME, SHARED_ORDER[1]).part(0)],
    }
}

/// The main archive: two numbered parts, data in the directory file, and all kinds of preload.
pub fn pak() -> Archive {
    Archive {
        version: 2,
        files: vec![
            PackedFile::new(SHARED_NAME, SHARED_ORDER[3]).part(0),
            PackedFile::new("materials/metal/plate.txt", "plate in part one").part(1),
            PackedFile::new("materials/metal/mixed.txt", "start|rest in part one")
                .part(1)
                .preload(6),
            PackedFile::new("materials/metal/small.txt", "only preload").preload(12),
            PackedFile::new("materials/metal/inside.txt", "head|in the directory file").preload(5),
            PackedFile::new("license", "no folder, no extension").part(0),
            PackedFile::new("empty.txt", ""),
        ],
    }
}

/// An archive that is one file: version 1, no numbered parts.
pub fn common() -> Archive {
    Archive {
        version: 1,
        files: vec![
            PackedFile::new(SHARED_NAME, SHARED_ORDER[5]),
            PackedFile::new("sound/hum.txt", "hum").preload(1),
        ],
    }
}

/// Writes a file and the folders above it.
pub fn write_file(path: &Path, content: impl AsRef<[u8]>) {
    fs::create_dir_all(parent(path)).expect("test folder is created");
    fs::write(path, content).expect("test file is written");
}

/// A temporary folder with the whole game in it.
pub fn temporary() -> TempDir {
    let dir = TempDir::new();
    write(dir.path());
    dir
}

fn parent(path: &Path) -> PathBuf {
    path.parent().expect("file path has a folder").to_owned()
}
