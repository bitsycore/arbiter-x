//! The iOS program's start (`SDL_RunApp`): each game's packs are in the bundle, the player's
//! files in the app's Documents.

use std::path::PathBuf;

/// Runs the program; it never returns.
pub fn main() -> ! {
	// SAFETY: SDL_RunApp takes no arguments here and a callback of the type it asks for.
	let code = unsafe {
		crate::sdl3::sys::main::SDL_RunApp(
			0,
			std::ptr::null_mut(),
			Some(start),
			std::ptr::null_mut(),
		)
	};
	std::process::exit(code);
}

extern "C" fn start(_argc: std::ffi::c_int, _argv: *mut *mut std::ffi::c_char) -> std::ffi::c_int {
	// The bundle's folder: where the first shipped file is found.
	let shipped = crate::games::entries()
		.iter()
		.find_map(|entry| entry.pack_file())
		.and_then(|name| crate::locate(name).parent().map(PathBuf::from))
		.unwrap_or_default();
	let files = std::env::var_os("HOME").map_or_else(|| PathBuf::from("."), PathBuf::from);
	match crate::run_phone(files.join("Documents"), move || Ok(shipped)) {
		Ok(()) => 0,
		Err(error) => {
			eprintln!("AxTable: {error}");
			1
		}
	}
}
