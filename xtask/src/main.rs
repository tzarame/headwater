//! `cargo xtask check`: everything that must pass before a change is accepted.
//! `cargo xtask shaders`: compiles the shaders.

mod game_files;
mod shaders;

use std::path::Path;
use std::process::{Command, ExitCode};
use std::thread;
use std::time::Instant;

/// Runs next to `CROSS`. Steps inside a lane share a build directory, so they run in order.
const NATIVE: &[(&str, &[&str])] = &[
    (
        "lints",
        &[
            "clippy",
            "--locked",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
    ),
    ("tests", &["test", "--locked", "--workspace"]),
    (
        "build Linux x86_64",
        &["build", "--locked", "--workspace", "--exclude", "xtask"],
    ),
];

const CROSS: &[(&str, &[&str])] = &[
    (
        "build Linux ARM64",
        &[
            "zigbuild",
            "--locked",
            "--workspace",
            "--exclude",
            "xtask",
            "--target",
            "aarch64-unknown-linux-gnu",
        ],
    ),
    (
        "build Windows x86_64",
        &[
            "zigbuild",
            "--locked",
            "--workspace",
            "--exclude",
            "xtask",
            "--target",
            "x86_64-pc-windows-gnu",
        ],
    ),
];

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives in the repository root");
    let is_ok = match &args[..] {
        [command] if command == "check" => check(root),
        [command] if command == "shaders" => step("shaders", || shaders::write(root)),
        _ => {
            eprintln!(
                "Usage: cargo xtask check    everything that must pass before a change\n       \
                 cargo xtask shaders  compile the shaders after changing them"
            );
            return ExitCode::from(2);
        }
    };
    if is_ok {
        println!("{} passed", args[0]);
        ExitCode::SUCCESS
    } else {
        eprintln!("{} FAILED", args[0]);
        ExitCode::FAILURE
    }
}

fn check(root: &Path) -> bool {
    // Each lane gets half of the cores, so together they do not overload the machine.
    let jobs = thread::available_parallelism().map_or(1, |n| (n.get() / 2).max(1));

    // Run every step even after a failure, to report all problems at once.
    let mut ok = step("no game files", || game_files::check(root));
    ok &= step("shaders", || shaders::check(root));
    ok &= step("formatting", || {
        cargo(root, "target", jobs, &["fmt", "--all", "--check"])
    });
    let lane = |target_dir, steps: &[(&str, &[&str])]| {
        steps.iter().fold(true, |ok, (name, args)| {
            step(name, || cargo(root, target_dir, jobs, args)) && ok
        })
    };
    let (native, cross) = thread::scope(|scope| {
        let cross = scope.spawn(|| lane("target/cross", CROSS));
        (lane("target", NATIVE), cross.join().unwrap_or(false))
    });
    ok && native && cross
}

fn step(name: &str, run: impl FnOnce() -> Result<(), String>) -> bool {
    let start = Instant::now();
    let result = run();
    let seconds = start.elapsed().as_secs_f32();
    match &result {
        Ok(()) => println!("ok      {name} ({seconds:.1} s)"),
        Err(details) => eprintln!("FAILED  {name} ({seconds:.1} s)\n{}\n", details.trim_end()),
    }
    result.is_ok()
}

/// Which Vulkan drivers the tests use. The one that needs no card gives the same pictures everywhere,
/// and NVIDIA's can hang when tests open and close it a hundred times.
const DRIVERS: &str = "VK_LOADER_DRIVERS_SELECT";

fn cargo(root: &Path, target_dir: &str, jobs: usize, args: &[&str]) -> Result<(), String> {
    let output = Command::new(env!("CARGO"))
        .args(args)
        .current_dir(root)
        .env("CARGO_TARGET_DIR", root.join(target_dir))
        .env("CARGO_BUILD_JOBS", jobs.to_string())
        .env(DRIVERS, std::env::var_os(DRIVERS).unwrap_or("*lvp*".into()))
        .output()
        .map_err(|error| format!("cannot start cargo: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    Err(format!(
        "{}{}Command: cargo {}\nTools it needs: docs/build.md",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
        args.join(" ")
    ))
}
