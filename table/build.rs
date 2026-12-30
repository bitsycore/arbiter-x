//! Gives the client its build version (`AX_BUILD`). `ax.py table` sets it for every program
//! it builds (`ax.py table version`: the shell's version, then the commit of each game that is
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
		"kit/src",
		"../kernel/src",
		"../play/src",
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
	println!("cargo:rerun-if-env-changed=AX_SOURCES");
	let sources = std::env::var("AX_SOURCES")
		.ok()
		.filter(|sources| !sources.is_empty())
		.or_else(sources)
		.unwrap_or_default();
	println!("cargo:rustc-env=AX_SOURCES={sources}");
}

/// The commit this repository is at, and `-dirty` when tracked files are changed
/// (`arbiter-x 1c41c76`): what `ax.py table` gives with each game's after it (`AX_SOURCES`).
/// None without git.
fn sources() -> Option<String> {
	let hash = Command::new("git")
		.args(["rev-parse", "--short", "HEAD"])
		.output()
		.ok()
		.filter(|out| out.status.success())?;
	let dirty = Command::new("git")
		.args(["diff", "--quiet", "HEAD", "--"])
		.status()
		.ok()
		.is_some_and(|status| !status.success());
	let hash = String::from_utf8_lossy(&hash.stdout).trim().to_string();
	Some(format!(
		"arbiter-x {hash}{}",
		if dirty { "-dirty" } else { "" }
	))
}

/// What a program is built from in this repository (`:/` is its root): a commit that touches
/// nothing of it (the server, a document, a script) leaves the version as it was.
/// `table/scripts/build.py` has the same list.
const BUILT_FROM: [&str; 9] = [
	":/table",
	":/kernel",
	":/pack",
	":/play",
	":/relay/client",
	":/games/lantern",
	":/rust-toolchain.toml",
	":(top,exclude)table/scripts",
	":(top,exclude,glob)**/*.md",
];

/// The version of this build: the last `table-vX.Y.Z` tag's version, then, unless what a
/// program is built from is exactly that tag's, `+COMMITS-BRANCH-HASH` (the commits that
/// touched it, the last one's hash), and `-dirty` when its tracked files are changed
/// (`0.1.0+25-main-88391af-dirty`). None without git or a tag.
fn build_version() -> Option<String> {
	let git = |args: &[&str]| -> Option<String> {
		let out = Command::new("git").args(args).output().ok()?;
		out.status
			.success()
			.then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
	};
	let tag = git(&[
		"describe",
		"--tags",
		"--match",
		"table-v*",
		"--match",
		"gui-v*",
		"--abbrev=0",
	])?;
	// `gui-v` is what the tags were called up to 0.18.1.
	let base = tag.rsplit_once("-v")?.1.to_string();
	let since = format!("{tag}..HEAD");
	let commits = git(&[&["rev-list", "--count", &since, "--"], &BUILT_FROM[..]].concat())?;
	let branch = git(&["rev-parse", "--abbrev-ref", "HEAD"])?.replace('/', "-");
	let last = ["rev-list", "-1", "--abbrev-commit", "HEAD", "--"];
	let hash = git(&[&last, &BUILT_FROM[..]].concat())?;
	let dirty = Command::new("git")
		.args(["diff", "--quiet", "HEAD", "--"])
		.args(BUILT_FROM)
		.status()
		.ok()
		.is_some_and(|status| !status.success());
	if commits == "0" && !dirty {
		return Some(base);
	}
	let dirty = if dirty { "-dirty" } else { "" };
	Some(format!("{base}+{commits}-{branch}-{hash}{dirty}"))
}
