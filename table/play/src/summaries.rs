//! What is kept of every game for the statistics of all of them: a line a game in one file, long
//! after the games themselves are gone. What a summary holds is the game's.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::files;

/// The most summaries kept (a browser's storage is small).
const KEPT: usize = if cfg!(target_arch = "wasm32") {
	500
} else {
	5_000
};

pub trait Summed: Serialize + DeserializeOwned {
	/// The summary's form of now; a line of another one is passed over.
	const VERSION: u32;

	fn version(&self) -> u32;

	/// When the game ended and its seed: a game is counted once.
	fn key(&self) -> (u64, u64);
}

pub fn path(user_dir: &Path) -> PathBuf {
	user_dir.join("statistics.jsonl")
}

/// The summaries kept, oldest first; a line that does not read is passed over.
pub fn load<S: Summed>(user_dir: &Path) -> Vec<S> {
	let mut found: Vec<S> = files::read(&path(user_dir))
		.unwrap_or_default()
		.lines()
		.filter_map(|line| serde_json::from_str::<S>(line).ok())
		.filter(|summary| summary.version() == S::VERSION)
		.collect();
	found.sort_by_key(Summed::key);
	found.dedup_by_key(|summary| summary.key());
	found
}

/// Adds games to those kept (one already there stays as it is), the oldest dropped beyond the
/// most kept.
pub fn add<S: Summed>(user_dir: &Path, more: Vec<S>) -> Result<(), String> {
	let mut all: Vec<S> = load(user_dir);
	let known: HashSet<(u64, u64)> = all.iter().map(Summed::key).collect();
	all.extend(more.into_iter().filter(|new| !known.contains(&new.key())));
	all.sort_by_key(Summed::key);
	let extra = all.len().saturating_sub(KEPT);
	let mut text = String::new();
	for summary in &all[extra..] {
		text.push_str(&serde_json::to_string(summary).map_err(|error| error.to_string())?);
		text.push('\n');
	}
	files::write(&path(user_dir), &text)
}

#[cfg(test)]
mod tests {
	use serde::Deserialize;

	use super::*;

	#[derive(Debug, PartialEq, Serialize, Deserialize)]
	struct Line(u32, u64, u64);

	impl Summed for Line {
		const VERSION: u32 = 2;

		fn version(&self) -> u32 {
			self.0
		}

		fn key(&self) -> (u64, u64) {
			(self.1, self.2)
		}
	}

	#[test]
	fn a_game_is_counted_once_and_a_strange_line_is_passed_over() {
		let user_dir = std::env::temp_dir().join(format!("arbiter-x-sums-{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&user_dir);
		assert!(load::<Line>(&user_dir).is_empty());
		add(&user_dir, vec![Line(2, 9, 1), Line(2, 4, 1)]).unwrap();
		add(&user_dir, vec![Line(2, 9, 1), Line(2, 9, 2)]).unwrap();
		let mut text = std::fs::read_to_string(path(&user_dir)).unwrap();
		text.push_str("not a line\n[1,5,5]\n");
		std::fs::write(path(&user_dir), text).unwrap();
		let kept: Vec<Line> = load(&user_dir);
		assert_eq!(kept, [Line(2, 4, 1), Line(2, 9, 1), Line(2, 9, 2)]);
		let _ = std::fs::remove_dir_all(&user_dir);
	}
}
