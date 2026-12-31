//! The player's own decks, a file each, named after the deck. What a list says and which decks
//! are legal is the game's.

use std::path::{Path, PathBuf};

use crate::files;

/// What a deck's file is.
pub const EXTENSION: &str = "txt";

/// A deck's name as a file's: letters and digits in lower case, a dash between words.
pub fn file_stem(name: &str) -> String {
	let mut stem = String::new();
	for letter in name.trim().to_lowercase().chars() {
		if letter.is_alphanumeric() {
			stem.push(letter);
		} else if !stem.is_empty() && !stem.ends_with('-') {
			stem.push('-');
		}
	}
	stem.trim_end_matches('-').to_string()
}

/// Writes the deck `name` in `folder` in place of the file it came from (`from`). Returns its
/// path. Another deck's file is never written over: two decks of one name would be one.
pub fn save(folder: &Path, name: &str, text: &str, from: Option<&Path>) -> Result<PathBuf, String> {
	let stem = file_stem(name);
	if stem.is_empty() {
		return Err("name the deck first".into());
	}
	let path = folder.join(format!("{stem}.{EXTENSION}"));
	let own = from.is_some_and(|from| same_file(from, &path));
	if !own && files::exists(&path) {
		return Err(format!(
			"another deck is already named \"{}\": give this one another name",
			name.trim()
		));
	}
	files::write(&path, text)?;
	if let Some(old) = from
		&& !own
	{
		let _ = files::remove(old);
	}
	Ok(path)
}

/// Whether two paths are one file: the same path, or names that differ by their capitals alone
/// where the system takes them for one.
fn same_file(one: &Path, other: &Path) -> bool {
	if one == other {
		return true;
	}
	let small = |path: &Path| path.to_string_lossy().to_lowercase();
	if small(one) != small(other) {
		return false;
	}
	#[cfg(unix)]
	let place = |path: &Path| {
		use std::os::unix::fs::MetadataExt;
		let data = std::fs::metadata(path).ok()?;
		Some((data.dev(), data.ino()))
	};
	#[cfg(not(unix))]
	let place = |path: &Path| path.canonicalize().ok();
	place(one).is_some_and(|found| place(other) == Some(found))
}

/// How many cards cost 0 to 6, then 7 and more.
pub fn curve(costs: impl IntoIterator<Item = u32>) -> [usize; 8] {
	let mut curve = [0; 8];
	for cost in costs {
		curve[(cost as usize).min(7)] += 1;
	}
	curve
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_name_is_a_file_name() {
		assert_eq!(file_stem("  My Deck: v2!  "), "my-deck-v2");
		assert_eq!(file_stem("é / È"), "é-è");
		assert_eq!(file_stem("../.."), "");
	}

	#[test]
	fn a_deck_replaces_its_own_file_and_no_other() {
		let folder = std::env::temp_dir().join(format!("play-decks-{}", std::process::id()));
		let first = save(&folder, "One", "1 a", None).expect("written");
		let second = save(&folder, "Two", "1 b", None).expect("written");
		assert!(save(&folder, "one", "1 c", None).is_err());
		assert!(save(&folder, "one", "1 c", Some(&second)).is_err());
		assert!(save(&folder, " - ", "1 c", None).is_err());
		assert_eq!(save(&folder, "ONE", "1 c", Some(&first)), Ok(first.clone()));
		let renamed = save(&folder, "Three", "1 b", Some(&second)).expect("written");
		let kept = files::list(&folder, EXTENSION);
		assert_eq!(kept.len(), 2);
		assert!(kept.iter().any(|(path, _)| *path == renamed));
		assert!(kept.contains(&(first, "1 c".into())));
		std::fs::remove_dir_all(&folder).expect("the test's own folder");
	}

	#[test]
	fn a_curve_ends_at_seven_and_more() {
		assert_eq!(curve([0, 1, 1, 7, 12]), [1, 2, 0, 0, 0, 0, 0, 2]);
	}

	/// A file that is no text is another deck all the same.
	#[test]
	fn a_file_that_does_not_read_is_not_written_over() {
		let folder = files::tests::folder("decks-unread");
		let path = folder.join("aggro.txt");
		std::fs::write(&path, b"1 \xff").unwrap();
		assert!(save(&folder, "Aggro", "1 a", None).is_err());
		assert_eq!(std::fs::read(&path).unwrap(), b"1 \xff");
		let _ = std::fs::remove_dir_all(&folder);
	}

	/// A deck copied in by hand keeps its capitals: where a file's name has none, it is its own
	/// file all the same.
	#[test]
	fn a_deck_whose_file_has_capitals_is_saved_over_itself() {
		let folder = files::tests::folder("decks-capitals");
		let from = folder.join("Aggro.txt");
		std::fs::write(&from, "1 a").unwrap();
		let path = save(&folder, "Aggro", "1 b", Some(&from)).expect("written");
		let kept = files::list(&folder, EXTENSION);
		assert_eq!(kept.len(), 1);
		assert_eq!(kept[0].1, "1 b");
		assert_eq!(files::read(&path).as_deref(), Some("1 b"));
		let _ = std::fs::remove_dir_all(&folder);
	}
}
