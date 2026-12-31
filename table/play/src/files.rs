//! The player's own files (decks, settings, games): a folder on a computer or a phone, the
//! page's `localStorage` in a browser (one entry per file, keyed by its path, kept by the
//! browser for this site).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// The files are read only (`read_only`).
static HELD: AtomicBool = AtomicBool::new(false);

#[cfg(test)]
thread_local! {
	/// The most bytes a folder holds for this thread, as a browser's storage has a most.
	pub(crate) static QUOTA: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// From now on this program reads the player's files and changes none: what is written or
/// removed is let go. For a screenshot from the command line, which plays games of its own.
pub fn read_only() {
	HELD.store(true, Ordering::Relaxed);
}

/// Every file of `dir` with the extension `ext` and its text, by path.
pub fn list(dir: &Path, ext: &str) -> Vec<(PathBuf, String)> {
	#[cfg(not(target_arch = "wasm32"))]
	let mut found: Vec<(PathBuf, String)> = std::fs::read_dir(dir)
		.map(|entries| {
			entries
				.flatten()
				.map(|entry| entry.path())
				.filter(|path| path.extension().is_some_and(|found| found == ext))
				.filter_map(|path| Some((path.clone(), std::fs::read_to_string(&path).ok()?)))
				.collect()
		})
		.unwrap_or_default();
	#[cfg(target_arch = "wasm32")]
	let mut found: Vec<(PathBuf, String)> = web::storage()
		.map(|storage| {
			let count = storage.length().unwrap_or(0);
			(0..count)
				.filter_map(|index| storage.key(index).ok().flatten())
				.filter_map(|key| {
					let path = PathBuf::from(key.strip_prefix(web::PREFIX)?);
					let wanted = path.parent() == Some(dir)
						&& path.extension().is_some_and(|found| found == ext);
					let text = storage.get_item(&key).ok().flatten()?;
					wanted.then_some((path, text))
				})
				.collect()
		})
		.unwrap_or_default();
	found.sort();
	found
}

/// One file's text, if it is there and reads.
pub fn read(path: &Path) -> Option<String> {
	text(path).ok().flatten()
}

/// One file's text, or none when there is no such file. An error is a file that may be there
/// and was not read (held by another program, no text): what is written in its place loses it.
pub fn text(path: &Path) -> std::io::Result<Option<String>> {
	#[cfg(not(target_arch = "wasm32"))]
	{
		match std::fs::read_to_string(path) {
			Ok(text) => Ok(Some(text)),
			Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
			Err(error) => Err(error),
		}
	}
	#[cfg(target_arch = "wasm32")]
	{
		let refused = || std::io::Error::other("no local storage");
		let storage = web::storage().ok_or_else(refused)?;
		storage.get_item(&web::key(path)).map_err(|_| refused())
	}
}

/// Whether there is a file at `path`, one that does not read too.
pub fn exists(path: &Path) -> bool {
	#[cfg(not(target_arch = "wasm32"))]
	{
		path.exists()
	}
	#[cfg(target_arch = "wasm32")]
	{
		read(path).is_some()
	}
}

/// Where a file is written before it takes the place of `path`: a name of its own for each
/// write, so that two of them, or two programs, never write in the same one.
#[cfg(not(target_arch = "wasm32"))]
fn temporary(path: &Path) -> PathBuf {
	static WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
	let write = WRITES.fetch_add(1, Ordering::Relaxed);
	let mut name = path.as_os_str().to_owned();
	name.push(format!(".{}-{write}.tmp", std::process::id()));
	PathBuf::from(name)
}

pub fn write(path: &Path, text: &str) -> Result<(), String> {
	if HELD.load(Ordering::Relaxed) {
		return Ok(());
	}
	let at = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
	#[cfg(not(target_arch = "wasm32"))]
	{
		// Written whole beside it, flushed, then swapped in: a crash or a closed app never
		// leaves half a file (the old one stays until the new one is complete).
		use std::io::Write;
		if let Some(dir) = path.parent() {
			std::fs::create_dir_all(dir).map_err(|error| at(&error))?;
			#[cfg(test)]
			if let Some(most) = QUOTA.get() {
				let others = std::fs::read_dir(dir).map_err(|error| at(&error))?;
				let others = others.flatten().filter(|entry| entry.path() != path);
				let held: u64 = others
					.filter_map(|entry| Some(entry.metadata().ok()?.len()))
					.sum();
				if held as usize + text.len() > most {
					return Err(at(&"the space is full"));
				}
			}
		}
		let temporary = temporary(path);
		let written = std::fs::File::create(&temporary)
			.and_then(|mut file| {
				file.write_all(text.as_bytes())?;
				file.sync_all()
			})
			.and_then(|()| std::fs::rename(&temporary, path));
		written.map_err(|error| {
			let _ = std::fs::remove_file(&temporary);
			at(&error)
		})
	}
	#[cfg(target_arch = "wasm32")]
	{
		web::storage()
			.ok_or_else(|| at(&"no local storage"))?
			.set_item(&web::key(path), text)
			.map_err(|_| at(&"the browser refused to store it"))
	}
}

pub fn remove(path: &Path) -> Result<(), String> {
	if HELD.load(Ordering::Relaxed) {
		return Ok(());
	}
	#[cfg(not(target_arch = "wasm32"))]
	{
		std::fs::remove_file(path).map_err(|error| format!("{}: {error}", path.display()))
	}
	#[cfg(target_arch = "wasm32")]
	{
		web::storage()
			.ok_or("no local storage")?
			.remove_item(&web::key(path))
			.map_err(|_| format!("{}: not removed", path.display()))
	}
}

#[cfg(target_arch = "wasm32")]
mod web {
	use std::path::Path;

	/// Keys of the player's files start with this, apart from anything else on the site.
	pub const PREFIX: &str = "axtable:";

	pub fn storage() -> Option<web_sys::Storage> {
		web_sys::window()?.local_storage().ok().flatten()
	}

	pub fn key(path: &Path) -> String {
		format!("{PREFIX}{}", path.display())
	}
}

#[cfg(test)]
pub(crate) mod tests {
	use super::*;

	/// A folder of its own for the test `name`, empty.
	pub fn folder(name: &str) -> PathBuf {
		let folder = std::env::temp_dir().join(format!("axplay-{name}-{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&folder);
		std::fs::create_dir_all(&folder).expect("a folder");
		folder
	}

	/// `path` opened so that nobody reads it meanwhile, though it can be replaced.
	#[cfg(windows)]
	pub fn unreadable(path: &Path) -> std::fs::File {
		use std::os::windows::fs::OpenOptionsExt;
		const SHARE_DELETE: u32 = 4;
		let mut options = std::fs::OpenOptions::new();
		options.read(true).share_mode(SHARE_DELETE);
		options.open(path).expect("held")
	}

	/// Two writers of one file at the same moment: what is there is always one of their texts,
	/// whole, and nothing of theirs is left beside it.
	#[test]
	fn two_writers_never_leave_a_mixed_file() {
		let folder = folder("writers");
		let path = folder.join("game.json");
		let texts = ["a".repeat(300_000), "b".repeat(200_000)];
		std::thread::scope(|scope| {
			for text in &texts {
				let path = &path;
				scope.spawn(move || {
					for _ in 0..30 {
						write(path, text).expect("written");
						if let Some(found) = read(path) {
							let whole = found.len() == 300_000 || found.len() == 200_000;
							let first = found.as_bytes().first();
							let one = found.bytes().all(|byte| Some(&byte) == first);
							assert!(whole && one, "{} bytes", found.len());
						}
					}
				});
			}
		});
		write(&path, &texts[0]).expect("written");
		let left = std::fs::read_dir(&folder).expect("the folder").count();
		assert_eq!(left, 1);
		let _ = std::fs::remove_dir_all(&folder);
	}
}
