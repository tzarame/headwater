//! Keeps files of real games out of the repository.

use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::Path;
use std::process::Command;

/// Data and program files that Source games ship. Generic types such as .wav and .txt are left out.
const EXTENSIONS: &[&str] = &[
    "ain", "ani", "bik", "bsp", "dat", "dem", "dll", "dylib", "exe", "gcf", "gma", "image", "mdl",
    "nav", "ncf", "pcf", "phy", "res", "sav", "so", "vcd", "vcs", "vfont", "vmt", "vpk", "vtf",
    "vtx", "vvd",
];

const NAMES: &[&str] = &["gameinfo.txt"];

/// First bytes of a file and what they mean. Sources: the pages "BSP (Source)", "VPK (file format)",
/// "MDL" and "DEM (file format)" of developer.valvesoftware.com/wiki, and for textures the magic
/// database of the `file` utility. Other formats are recognised by extension only.
const SIGNATURES: &[(&[u8], &str)] = &[
    (b"VBSP", "map"),
    (b"\x34\x12\xaa\x55", "VPK archive"),
    (b"VTF\0", "texture"),
    (b"IDST", "model"),
    (b"HL2DEMO\0", "demo recording"),
];

/// Checks every file git tracks or would add.
pub fn check(root: &Path) -> Result<(), String> {
    let output = Command::new("git")
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .current_dir(root)
        .output()
        .map_err(|error| format!("cannot start git: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }

    let mut problems = Vec::new();
    for name in output.stdout.split(|&byte| byte == 0) {
        if name.is_empty() {
            continue;
        }
        let Ok(name) = std::str::from_utf8(name) else {
            let name = String::from_utf8_lossy(name);
            problems.push(format!("{name}: name is not UTF-8, cannot check"));
            continue;
        };
        let reason = match game_file_name(name) {
            Some(reason) => Some(reason),
            None => match read_head(&root.join(name)) {
                Ok(head) => game_file_content(&head),
                Err(error) => Some(format!("cannot read: {error}")),
            },
        };
        if let Some(reason) = reason {
            problems.push(format!("{name}: {reason}"));
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "Game files must not be in the repository:\n{}",
            problems.join("\n")
        ))
    }
}

fn game_file_name(name: &str) -> Option<String> {
    let path = Path::new(name);
    let is = |known: &&&str, part: Option<&std::ffi::OsStr>| {
        part.is_some_and(|part| part.eq_ignore_ascii_case(known))
    };
    if let Some(known) = NAMES.iter().find(|known| is(known, path.file_name())) {
        return Some(format!("game file name {known}"));
    }
    let extension = EXTENSIONS
        .iter()
        .find(|known| is(known, path.extension()))?;
    Some(format!("game file extension .{extension}"))
}

fn game_file_content(head: &[u8]) -> Option<String> {
    let (_, kind) = SIGNATURES
        .iter()
        .find(|(bytes, _)| head.starts_with(bytes))?;
    // A text that merely starts with "VBSP" is fine; binary headers contain zero bytes.
    head.contains(&0)
        .then(|| format!("content looks like a Source {kind}"))
}

fn read_head(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut head = Vec::new();
    match std::fs::symlink_metadata(path) {
        // Git stores a link itself, not the file it points to. Folders here are nested repositories.
        Ok(metadata) if !metadata.is_file() => {}
        Ok(_) => {
            File::open(path)?.take(64).read_to_end(&mut head)?;
        }
        // Tracked, but deleted from the working copy.
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    Ok(head)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_names_in_any_case() {
        for name in [
            "maps/a.bsp",
            "A.BSP",
            "x/model.dx90.vtx",
            "hl2/GameInfo.txt",
            "resource/closecaption_english.dat",
            "ClientScheme.res",
        ] {
            assert!(game_file_name(name).is_some(), "{name}");
        }
        for name in ["src/bsp.rs", "docs/formats/bsp.md", "Cargo.lock", "bsp"] {
            assert!(game_file_name(name).is_none(), "{name}");
        }
    }

    #[test]
    fn recognises_renamed_binaries_but_not_text() {
        assert!(game_file_content(b"VBSP\x14\0\0\0").is_some());
        assert!(game_file_content(b"\x34\x12\xaa\x55\x02\0\0\0").is_some());
        assert!(game_file_content(b"VBSP is the map format").is_none());
        assert!(game_file_content(b"").is_none());
    }
}
