//! Games kept on disk, one file each, beside the player's decks: the finished ones, of which
//! the newest are kept (`games/`), those saved at will (`saves/`), and the one being played.
//! What a record holds is each game's own (`Kept`).

use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::files;

/// How many finished games are kept, newest first (the browser's storage is small).
pub const NEWEST: usize = if cfg!(target_arch = "wasm32") {
	25
} else {
	100
};

/// A game's record. Its file has the fields `finished` (when it ended, in seconds since 1970)
/// and, for one that came from elsewhere, `kept` (when it came), whatever its version: the
/// oldest are found by them.
pub trait Kept: Serialize + DeserializeOwned {
	/// The record's form of now; a file of another one is not listed.
	const VERSION: u32;

	fn version(&self) -> u32;
	fn finished(&self) -> u64;
	fn seed(&self) -> u64;
}

/// A record on disk.
#[derive(Debug, Clone)]
pub struct Saved<K> {
	pub record: K,
	pub path: PathBuf,
}

/// The finished games.
pub fn dir(user_dir: &Path) -> PathBuf {
	user_dir.join("games")
}

/// The games saved at will, to take up later.
pub fn saves_dir(user_dir: &Path) -> PathBuf {
	user_dir.join("saves")
}

/// The game being played, kept after every change so closing the app loses nothing.
pub fn current_path(user_dir: &Path) -> PathBuf {
	user_dir.join("current-game.json")
}

/// The game left running when the app closed, if any.
pub fn load_current<K: Kept>(user_dir: &Path) -> Option<K> {
	let text = files::read(&current_path(user_dir))?;
	serde_json::from_str(&text).ok()
}

/// Keeps a finished game, then drops the oldest beyond `NEWEST`.
pub fn save<K: Kept>(user_dir: &Path, record: &K) -> Result<PathBuf, String> {
	let text = serde_json::to_string(record).map_err(|error| error.to_string())?;
	let path = dir(user_dir).join(format!("{}-{}.json", record.finished(), record.seed()));
	files::write(&path, &text).or_else(|why| make_room(user_dir, &path, &text).ok_or(why))?;
	for old in by_age(user_dir).into_iter().skip(NEWEST) {
		let _ = files::remove(&old);
	}
	Ok(path)
}

/// Writes the game `text` at `path` in a full storage: the oldest finished games go, one after
/// the other, until it has its place. None when it has none for the `MOST_GIVEN_UP` oldest, which
/// are then put back. Only where the storage is of a fixed size, a browser's: a disk refuses a
/// file for other reasons, and no game is given up for them.
fn make_room(user_dir: &Path, path: &Path, text: &str) -> Option<()> {
	const MOST_GIVEN_UP: usize = 8;
	if !cfg!(any(target_arch = "wasm32", test)) {
		return None;
	}
	let mut given_up = Vec::new();
	for old in by_age(user_dir).into_iter().rev().take(MOST_GIVEN_UP) {
		let Some(game) = files::read(&old) else {
			continue;
		};
		if files::remove(&old).is_err() {
			continue;
		}
		given_up.push((old, game));
		if files::write(path, text).is_ok() {
			return Some(());
		}
	}
	for (old, game) in given_up {
		let _ = files::write(&old, &game);
	}
	None
}

/// Every game file, newest first, whatever its record version (`list` skips other versions,
/// which pruning must not): by the record's end time or the time it was imported, else the
/// time its name starts with (`save` names files so), else as the oldest.
fn by_age(user_dir: &Path) -> Vec<PathBuf> {
	/// The one field every record version has.
	#[derive(Deserialize)]
	struct Ended {
		finished: u64,
		#[serde(default)]
		kept: u64,
	}
	let mut found: Vec<(u64, PathBuf)> = files::list(&dir(user_dir), "json")
		.into_iter()
		.map(|(path, text)| {
			let named = || {
				let stem = path.file_stem()?.to_str()?;
				stem.split('-').next()?.parse::<u64>().ok()
			};
			let finished = serde_json::from_str::<Ended>(&text)
				.map(|ended| ended.finished.max(ended.kept))
				.ok()
				.or_else(named)
				.unwrap_or(0);
			(finished, path)
		})
		.collect();
	found.sort_by_key(|(finished, _)| std::cmp::Reverse(*finished));
	found.into_iter().map(|(_, path)| path).collect()
}

/// Every finished game kept, newest first.
pub fn list<K: Kept>(user_dir: &Path) -> Vec<Saved<K>> {
	records(&dir(user_dir))
}

/// Every game saved at will, newest first.
pub fn saves<K: Kept>(user_dir: &Path) -> Vec<Saved<K>> {
	records(&saves_dir(user_dir))
}

fn records<K: Kept>(dir: &Path) -> Vec<Saved<K>> {
	let mut found: Vec<Saved<K>> = files::list(dir, "json")
		.into_iter()
		.filter_map(|(path, text)| {
			let record: K = serde_json::from_str(&text).ok()?;
			(record.version() == K::VERSION).then_some(Saved { record, path })
		})
		.collect();
	found.sort_by_key(|saved| std::cmp::Reverse(saved.record.finished()));
	found
}

/// Saves a running game to take up later. Nothing is dropped: the player made each save and
/// removes it (`remove`).
pub fn save_as<K: Kept>(user_dir: &Path, record: &K) -> Result<PathBuf, String> {
	let text = serde_json::to_string(record).map_err(|error| error.to_string())?;
	let dir = saves_dir(user_dir);
	let name = format!("{}-{}", record.finished(), record.seed());
	// One name a save: two made in the same second do not replace each other.
	let mut path = dir.join(format!("{name}.json"));
	let mut again = 1;
	while files::exists(&path) {
		again += 1;
		path = dir.join(format!("{name}-{again}.json"));
	}
	files::write(&path, &text)?;
	Ok(path)
}

/// Removes a kept game, saved or finished: its own file, nothing else.
pub fn remove<K>(saved: &Saved<K>) -> Result<(), String> {
	files::remove(&saved.path)
}

/// `at` (seconds since 1970, UTC) on a clock `offset` seconds east of UTC: "2026-12-14 20:47".
pub fn dated(at: u64, offset: i64) -> String {
	let at = i64::try_from(at).unwrap_or(0).saturating_add(offset);
	let (days, rest) = (at.div_euclid(86_400), at.rem_euclid(86_400));
	let (year, month, day) = crate::host::civil_from_days(days);
	format!(
		"{year:04}-{month:02}-{day:02} {:02}:{:02}",
		rest / 3600,
		rest % 3600 / 60
	)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[derive(Serialize, Deserialize)]
	struct Told {
		version: u32,
		finished: u64,
		#[serde(default)]
		seed: u64,
		#[serde(default)]
		note: String,
	}

	impl Kept for Told {
		const VERSION: u32 = 1;

		fn version(&self) -> u32 {
			self.version
		}

		fn finished(&self) -> u64 {
			self.finished
		}

		fn seed(&self) -> u64 {
			self.seed
		}
	}

	#[test]
	fn dates_read_as_calendar_days() {
		// 23:30 UTC is the next day in Paris, the same evening in New York.
		let at = 20_801 * 86_400 + 23 * 3600 + 1800;
		assert_eq!(dated(at, 0), "2026-12-14 23:30");
		assert_eq!(dated(at, 3600), "2026-12-15 00:30");
		assert_eq!(dated(at, -5 * 3600), "2026-12-14 18:30");
		assert_eq!(dated(0, -60), "1969-12-31 23:59");
		assert_eq!(crate::host::civil_from_days(0), (1970, 1, 1));
		assert_eq!(crate::host::civil_from_days(19_723), (2024, 1, 1));
		assert_eq!(crate::host::civil_from_days(20_801), (2026, 12, 14));
	}

	/// Pruning sees every game file, also those of another record version that `list` skips:
	/// by the record's end time, else by the time in its name.
	#[test]
	fn pruning_sees_every_record_version() {
		let user_dir = std::env::temp_dir().join(format!("arbiter-x-prune-{}", std::process::id()));
		let games = dir(&user_dir);
		std::fs::create_dir_all(&games).unwrap();
		std::fs::write(games.join("5-1.json"), r#"{"version":0,"finished":5}"#).unwrap();
		std::fs::write(games.join("9-2.json"), "not a record").unwrap();
		std::fs::write(games.join("x.json"), "{}").unwrap();
		let names: Vec<String> = by_age(&user_dir)
			.iter()
			.map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
			.collect();
		assert_eq!(names, ["9-2.json", "5-1.json", "x.json"]);
		assert!(
			list::<Told>(&user_dir).is_empty(),
			"no record of this version"
		);
		let _ = std::fs::remove_dir_all(&user_dir);
	}

	/// The newest stay, two saves of one second do not replace each other, and a removal
	/// takes one file.
	#[test]
	fn games_are_kept_and_saved() {
		let user_dir = std::env::temp_dir().join(format!("arbiter-x-store-{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&user_dir);
		let game = |finished| Told {
			version: 1,
			finished,
			seed: 7,
			note: String::new(),
		};
		for finished in 0..=NEWEST as u64 {
			save(&user_dir, &game(finished)).unwrap();
		}
		let kept = list::<Told>(&user_dir);
		assert_eq!(kept.len(), NEWEST);
		assert_eq!(kept[0].record.finished, NEWEST as u64);
		assert_eq!(kept[NEWEST - 1].record.finished, 1, "the oldest is gone");
		let first = save_as(&user_dir, &game(3)).unwrap();
		assert_ne!(save_as(&user_dir, &game(3)).unwrap(), first);
		let saved = saves::<Told>(&user_dir);
		assert_eq!(saved.len(), 2);
		remove(&saved[0]).unwrap();
		assert_eq!(saves::<Told>(&user_dir).len(), 1);
		let _ = std::fs::remove_dir_all(&user_dir);
	}

	/// A save that does not read keeps its file: the next one takes another name.
	#[test]
	fn a_save_that_does_not_read_is_not_written_over() {
		let user_dir = files::tests::folder("store-unread");
		let game = Told {
			version: 1,
			finished: 3,
			seed: 7,
			note: String::new(),
		};
		let first = save_as(&user_dir, &game).unwrap();
		std::fs::write(&first, b"\xff").unwrap();
		assert_ne!(save_as(&user_dir, &game).unwrap(), first);
		assert_eq!(std::fs::read(&first).unwrap(), b"\xff");
		let _ = std::fs::remove_dir_all(&user_dir);
	}

	/// In a space that is full the oldest games give way to the new one, and none is lost for
	/// one that has no place at all.
	#[test]
	fn a_full_space_keeps_the_newest_games() {
		let user_dir = files::tests::folder("store-full");
		let game = |finished| Told {
			version: 1,
			finished,
			seed: 7,
			note: String::new(),
		};
		for finished in 1..=5 {
			save(&user_dir, &game(finished)).unwrap();
		}
		let size = serde_json::to_string(&game(1)).unwrap().len();
		files::QUOTA.set(Some(size * 5));
		let kept = |user_dir: &Path| -> Vec<u64> {
			let games = list::<Told>(user_dir);
			games.iter().map(|saved| saved.record.finished).collect()
		};
		save(&user_dir, &game(6)).expect("the oldest gives way");
		assert_eq!(kept(&user_dir), [6, 5, 4, 3, 2]);
		let long = Told {
			note: "x".repeat(size * 5),
			..game(7)
		};
		let refused = save(&user_dir, &long);
		files::QUOTA.set(None);
		assert!(refused.is_err());
		assert_eq!(kept(&user_dir), [6, 5, 4, 3, 2]);
		let _ = std::fs::remove_dir_all(&user_dir);
	}
}
