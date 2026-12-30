//! What rules tests written as data share, for any game on the kernel.
//!
//! A scenario is a file: a situation, steps, and what is true at the end. The situation and
//! the steps are each game's (its cards, its words, its file format). Here is the rest:
//! - [`Expect`] and [`unmet`]: values expected at paths of a game's views;
//! - [`snapshot`]: a game's outcome as text, so a rules change shows up as a diff;
//! - [`Coverage`]: which rule keys have a scenario, and which are written wrong;
//! - [`find`]: the scenario files of a folder.

#![forbid(unsafe_code)]

mod coverage;
mod expect;

use std::fmt::Write;
use std::path::{Path, PathBuf};

use arbiter_x_kernel::{Engine, Ruleset};

pub use coverage::{Coverage, KeyUse, index_keys, source_keys};
pub use expect::{Expect, unmet};

/// The outcome of a scenario as text: its `id`, the state's hash, the events. `ruleset` is the
/// rules version the scenario names.
pub fn snapshot<R: Ruleset>(id: &str, ruleset: &str, game: &Engine<R>) -> String {
	let mut out = format!(
		"scenario: {id}\nruleset: {ruleset}\nstate_hash: {:016x}\nenforcement: {:?}\njournal_len: {}\nevents:\n",
		game.state_hash(),
		game.enforcement(),
		game.journal().len()
	);
	for event in game.log() {
		let event = serde_json::to_string(event).unwrap_or_default();
		let _ = writeln!(out, "  - {event}");
	}
	out
}

/// Every file under `root` whose name ends with `suffix`, sorted.
pub fn find(root: &Path, suffix: &str) -> Vec<PathBuf> {
	let mut found = Vec::new();
	let mut folders = vec![root.to_path_buf()];
	while let Some(folder) = folders.pop() {
		let Ok(entries) = std::fs::read_dir(&folder) else {
			continue;
		};
		for path in entries.flatten().map(|entry| entry.path()) {
			if path.is_dir() {
				folders.push(path);
			} else if path.to_string_lossy().ends_with(suffix) {
				found.push(path);
			}
		}
	}
	found.sort();
	found
}

/// This library's name and version, for a page or a report that lists what a program is
/// built from.
pub const fn version_info() -> (&'static str, &'static str) {
	(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
}
