//! A game as a file, to send or keep, and one read back as a stranger's: of a size, a form and a
//! version this program knows. What else a game checks and cleans in it is the game's.

use serde::{Deserialize, Serialize};

use crate::store::Kept;

/// The extension of a game exported to a file, and the form's version.
pub const EXTENSION: &str = "axgame";
const FORM: u32 = 1;
/// What an imported game may weigh, and a name in it.
const BYTES: usize = 8 << 20;
const NAME: usize = 60;
/// The most entries of an imported game's journal.
pub const ENTRIES: usize = 20_000;

#[derive(Serialize)]
struct Written<'a, K> {
	axgame: u32,
	finished: bool,
	record: &'a K,
}

#[derive(Deserialize)]
struct Read<K> {
	axgame: u32,
	finished: bool,
	record: K,
}

/// The file an exported game is given.
pub fn file_name<K: Kept>(record: &K) -> String {
	let (finished, seed) = (record.finished(), record.seed());
	format!("AxTable-game-{finished}-{seed}.{EXTENSION}")
}

/// A game as text, and whether it is `finished`.
pub fn write<K: Kept>(record: &K, finished: bool) -> Result<String, String> {
	serde_json::to_string(&Written {
		axgame: FORM,
		finished,
		record,
	})
	.map_err(|error| error.to_string())
}

/// Reads an exported game, and whether it was finished. Its content is a stranger's still.
pub fn read<K: Kept>(text: &str) -> Result<(K, bool), String> {
	if text.len() > BYTES {
		return Err("it is too large to be a game".into());
	}
	let Read {
		axgame,
		finished,
		record,
	} = serde_json::from_str::<Read<K>>(text.trim()).map_err(|_| "this is not an exported game")?;
	if axgame != FORM || record.version() != K::VERSION {
		return Err("it was made by another version of the game".into());
	}
	Ok((record, finished))
}

/// A name as an imported game may carry one: its letters, cut short.
pub fn name(name: &str) -> String {
	name.chars()
		.filter(|letter| !letter.is_control())
		.take(NAME)
		.collect()
}
