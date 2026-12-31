//! The player's own files (decks, settings, games): a folder on a computer or a phone, the
//! page's `localStorage` in a browser (one entry per file, keyed by its path, kept by the
//! browser for this site).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// The files are read only (`read_only`).
static HELD: AtomicBool = AtomicBool::new(false);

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

/// One file's text, if it is there.
pub fn read(path: &Path) -> Option<String> {
	#[cfg(not(target_arch = "wasm32"))]
	{
		std::fs::read_to_string(path).ok()
	}
	#[cfg(target_arch = "wasm32")]
	{
		web::storage()?.get_item(&web::key(path)).ok().flatten()
	}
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
		}
		let mut temporary = path.as_os_str().to_owned();
		temporary.push(".tmp");
		let temporary = std::path::PathBuf::from(temporary);
		let mut file = std::fs::File::create(&temporary).map_err(|error| at(&error))?;
		file.write_all(text.as_bytes())
			.and_then(|()| file.sync_all())
			.map_err(|error| at(&error))?;
		drop(file);
		std::fs::rename(&temporary, path).map_err(|error| at(&error))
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
