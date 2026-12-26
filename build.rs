//! Adds the current commit to the version of the game, so that players notice if they have different ones.

use std::path::Path;
use std::process::Command;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");

    let mut version = std::env::var("CARGO_PKG_VERSION").unwrap();
    // Somebody might have downloaded the source code without Git
    if let Some(commit) = run_git(&["rev-parse", "--short=8", "HEAD"]) {
        version += &format!(" ({commit})");
    }
    println!("cargo::rustc-env=GAME_VERSION={version}");

    // Git adds a line to this file with every new commit, and whenever we switch to another one
    if let Some(log) = run_git(&["rev-parse", "--git-path", "logs/HEAD"])
        && Path::new(&log).exists()
    {
        println!("cargo::rerun-if-changed={log}");
    }
}

fn run_git(arguments: &[&str]) -> Option<String> {
    let output = Command::new("git").args(arguments).output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| text.trim().into())
}
