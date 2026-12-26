//! Compiled shaders lie in the repository, so that building the engine needs no compiler for them.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const FOLDER: &str = "crates/render/shaders";
const NAMES: [&str; 19] = [
    "map.vert",
    "map.frag",
    "model.vert",
    "model.frag",
    "moving.vert",
    "water.frag",
    "shadow.frag",
    "overlay.vert",
    "overlay.frag",
    "picture.frag",
    "blend.frag",
    "map.rays.frag",
    "model.rays.frag",
    "water.rays.frag",
    "bend.rays.comp",
    "reach.rays.comp",
    "bounce.rays.comp",
    "soft.vert",
    "soft.frag",
];

/// Those that also exist in a kind that sends out rays: `map.rays.frag` comes from `map.frag`.
const RAYS: &str = ".rays.";

fn compiled(root: &Path, name: &str) -> (PathBuf, Result<Vec<u8>, String>) {
    let folder = root.join(FOLDER);
    let options: &[&str] = if name.contains(RAYS) {
        &["--target-env=vulkan1.2", "-DRAYS", "-std=460"]
    } else {
        &["--target-env=vulkan1.0"]
    };
    let output = Command::new("glslc")
        .arg("-O")
        .args(options)
        .args([&name.replace(RAYS, "."), "-o", "-"])
        .current_dir(&folder)
        .output();
    let code = match output {
        Err(error) => Err(format!("cannot start glslc, see docs/build.md: {error}")),
        Ok(output) if output.status.success() => Ok(output.stdout),
        Ok(output) => Err(String::from_utf8_lossy(&output.stderr).into_owned()),
    };
    (folder.join(format!("{name}.spv")), code)
}

pub fn write(root: &Path) -> Result<(), String> {
    for name in NAMES {
        let (file, code) = compiled(root, name);
        fs::write(&file, code?).map_err(|error| format!("{}: {error}", file.display()))?;
    }
    Ok(())
}

/// Fails if a shader was changed but not compiled.
pub fn check(root: &Path) -> Result<(), String> {
    for name in NAMES {
        let (file, code) = compiled(root, name);
        if fs::read(&file).ok() != Some(code?) {
            return Err(format!(
                "{} does not match its source. Run `cargo xtask shaders`. This also happens with \
                 another version of glslc",
                file.display()
            ));
        }
    }
    Ok(())
}
