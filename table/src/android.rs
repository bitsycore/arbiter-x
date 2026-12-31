//! The Android program's start: SDL's Java activity loads `libmain.so` and calls `SDL_main`
//! on its own thread, which a program crate hands to [`main`]. The app's private storage
//! holds each game's packs (copied from the APK's assets when they differ), the settings,
//! the decks and the game history.

use std::path::{Path, PathBuf};

use crate::{note, sdl3};

/// What `SDL_main` returns: the program, until its window closes.
pub fn main() -> std::ffi::c_int {
	match run() {
		Ok(()) => 0,
		Err(error) => {
			eprintln!("AxTable: {error}");
			1
		}
	}
}

/// The window shows the loading screen while the packs are copied and read.
fn run() -> Result<(), String> {
	let files = internal_storage()?;
	let to = files.clone();
	crate::run_phone(files, move || {
		for entry in crate::games::entries() {
			let extras = entry.extra_files().iter().copied();
			let files = entry.pack_file().into_iter().chain(entry.art_file());
			for name in files.chain(extras) {
				unpack_asset(name, &to.join(name));
			}
		}
		Ok(to)
	})
}

/// The app's private storage (`SDL_GetAndroidInternalStoragePath`).
fn internal_storage() -> Result<PathBuf, String> {
	// SAFETY: SDL returns a static, NUL-terminated path (or null) once its Java side is up.
	let files = unsafe {
		let path = sdl3::sys::system::SDL_GetAndroidInternalStoragePath();
		if path.is_null() {
			return Err("no internal storage".into());
		}
		PathBuf::from(
			std::ffi::CStr::from_ptr(path)
				.to_string_lossy()
				.into_owned(),
		)
	};
	Ok(files)
}

/// Copies an APK asset to `to` unless a file of the same size is already there.
fn unpack_asset(name: &str, to: &Path) {
	use std::io::Read;
	let Ok(mut stream) = sdl3::iostream::IOStream::from_file(name, "rb") else {
		note(&format!("{name}: not in the APK"));
		return;
	};
	let size = stream.len();
	if size.is_some_and(|size| std::fs::metadata(to).is_ok_and(|meta| meta.len() == size as u64)) {
		return;
	}
	let mut bytes = Vec::new();
	match stream.read_to_end(&mut bytes) {
		Ok(_) => match std::fs::write(to, &bytes) {
			Ok(()) => note(&format!("{name}: copied, {} bytes", bytes.len())),
			Err(error) => note(&format!("{name}: not copied: {error}")),
		},
		Err(error) => note(&format!("{name}: not read: {error}")),
	}
}
