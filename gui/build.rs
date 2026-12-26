//! Gives the client its build version (`AX_BUILD`). `ax.py gui` sets it for every program
//! it builds (`ax.py gui version`: the shell's version, then the commit of each game that is
//! a repository of its own); a plain `cargo` build reads this repository's git alone. The
//! Windows program's icon is the desktop wrapper's (`desktop/build.rs`).

use std::process::Command;

fn main() {
	// The version moves with commits, tags and edits anywhere in the code it builds.
	for watched in [
		"../.git/HEAD",
		"../.git/index",
		"../.git/refs",
		"src",
		"ax-kit/src",
		"../core/src",
		"../games",
	] {
		println!("cargo:rerun-if-changed={watched}");
	}
	println!("cargo:rerun-if-env-changed=AX_BUILD");
	let build = std::env::var("AX_BUILD")
		.ok()
		.filter(|build| !build.is_empty())
		.or_else(build_version)
		.unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").unwrap_or_default());
	println!("cargo:rustc-env=AX_BUILD={build}");
}

/// The version of this build: the last `gui-vX.Y.Z` tag's version, then, unless the code is
/// exactly that tag, `+COMMITS-BRANCH-HASH`, and `-dirty` when tracked files are changed
/// (`0.1.0+25-main-88391af-dirty`). None without git or a tag.
fn build_version() -> Option<String> {
	let git = |args: &[&str]| -> Option<String> {
		let out = Command::new("git").args(args).output().ok()?;
		out.status
			.success()
			.then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
	};
	let tag = git(&["describe", "--tags", "--match", "gui-v*", "--abbrev=0"])?;
	let base = tag.strip_prefix("gui-v")?.to_string();
	let commits = git(&["rev-list", "--count", &format!("{tag}..HEAD")])?;
	let branch = git(&["rev-parse", "--abbrev-ref", "HEAD"])?.replace('/', "-");
	let hash = git(&["rev-parse", "--short", "HEAD"])?;
	let dirty = Command::new("git")
		.args(["diff", "--quiet", "HEAD", "--"])
		.status()
		.ok()
		.is_some_and(|status| !status.success());
	if commits == "0" && !dirty {
		return Some(base);
	}
	let dirty = if dirty { "-dirty" } else { "" };
	Some(format!("{base}+{commits}-{branch}-{hash}{dirty}"))
}
