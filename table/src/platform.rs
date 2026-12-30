//! What differs between the desktop and the browser below the host: the clock, a random seed,
//! files and the clipboard. The browser (`wasm32`) has no `std::time::Instant` and no process
//! id, so it reads the page's clock. (The fonts are the toolkit's: `arbiter_x_kit::fonts`.)

/// A phone or tablet build (Android, iOS): smaller caches, as the system ends an app that
/// holds too much memory.
pub const PHONE: bool = cfg!(any(target_os = "android", target_os = "ios"));

/// Little memory to hold: a phone or tablet, and a browser's page, which may be on one (a
/// tab that holds too much is ended too, and a page's memory never shrinks).
pub const TIGHT: bool = PHONE || cfg!(target_arch = "wasm32");

/// The program can be quit from its own menus: only on a computer (a phone's or tablet's app is
/// left with the system's gestures, a browser's by closing its tab).
pub const CAN_QUIT: bool = !PHONE && cfg!(not(target_arch = "wasm32"));

/// Opens `address` in the system's browser (a new tab, in a browser). Called from a click,
/// which a browser asks for before it opens anything. Nothing in a test.
pub fn open_link(address: &str) {
	#[cfg(all(not(test), not(target_arch = "wasm32")))]
	let _ = sdl3::url::open_url(address);
	#[cfg(all(not(test), target_arch = "wasm32"))]
	if let Some(window) = web_sys::window() {
		let _ = window.open_with_url_and_target_and_features(address, "_blank", "noopener");
	}
	#[cfg(test)]
	let _ = address;
}

/// The clock: `std::time::Instant`, or the page's in a browser (`arbiter_x_kit::time`).
pub use arbiter_x_kit::time::Instant;

/// A number that differs from run to run (a random opponent).
pub fn entropy() -> u64 {
	#[cfg(not(target_arch = "wasm32"))]
	{
		let nanos = std::time::SystemTime::now()
			.duration_since(std::time::UNIX_EPOCH)
			.map_or(0, |elapsed| elapsed.as_nanos() as u64);
		nanos ^ u64::from(std::process::id())
	}
	#[cfg(target_arch = "wasm32")]
	{
		(js_sys::Math::random() * u32::MAX as f64) as u64 ^ js_sys::Date::now() as u64
	}
}

/// Fills `bytes` from the system's random source (the browser's `crypto`): what a secret is
/// made of. False when there is none; `bytes` is then not to be used.
pub fn secret(bytes: &mut [u8]) -> bool {
	#[cfg(not(target_arch = "wasm32"))]
	{
		getrandom::fill(bytes).is_ok()
	}
	#[cfg(target_arch = "wasm32")]
	{
		web_sys::window()
			.and_then(|window| window.crypto().ok())
			.is_some_and(|crypto| crypto.get_random_values_with_u8_array(bytes).is_ok())
	}
}

/// Days since 1970-01-01 to a calendar date (proleptic Gregorian; Howard Hinnant's method).
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
	let z = days + 719_468;
	let era = z.div_euclid(146_097);
	let doe = z - era * 146_097;
	let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
	let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
	let mp = (5 * doy + 2) / 153;
	let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
	let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
	let year = yoe + era * 400 + i64::from(month <= 2);
	(year, month, day)
}

/// Seconds since 1970 (UTC), for dating finished games.
pub fn unix_seconds() -> u64 {
	#[cfg(not(target_arch = "wasm32"))]
	{
		std::time::SystemTime::now()
			.duration_since(std::time::UNIX_EPOCH)
			.map_or(0, |since| since.as_secs())
	}
	#[cfg(target_arch = "wasm32")]
	{
		(js_sys::Date::now() / 1000.0) as u64
	}
}

/// Seconds east of UTC on the player's clock at `at` (seconds since 1970): a date is shown in
/// their own time. 0 when the system does not say.
pub fn utc_offset(at: u64) -> i64 {
	#[cfg(not(target_arch = "wasm32"))]
	{
		use sdl3_sys::time::{SDL_DateTime, SDL_TimeToDateTime};
		let Some(ticks) = i64::try_from(at)
			.ok()
			.and_then(|at| at.checked_mul(1_000_000_000))
		else {
			return 0;
		};
		let mut date = SDL_DateTime::default();
		// SAFETY: SDL reads the system's clock settings and writes `date`, which outlives the
		// call; it needs no window and no `SDL_Init`.
		if unsafe { SDL_TimeToDateTime(ticks, &raw mut date, true) } {
			i64::from(date.utc_offset)
		} else {
			0
		}
	}
	#[cfg(target_arch = "wasm32")]
	{
		let date = js_sys::Date::new(&(at as f64 * 1000.0).into());
		let minutes = date.get_timezone_offset();
		if minutes.is_finite() {
			-(minutes as i64) * 60
		} else {
			0
		}
	}
}

/// The player's own files (their decks): a folder on the desktop, the page's `localStorage` in
/// the browser (one entry per file, keyed by its path, kept by the browser for this site).
pub mod files {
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
}

/// The system clipboard, for deck lists: SDL's on the desktop and Android; in a browser, the
/// page's (writing through a selected text area, which works without a secure page; reading
/// through `navigator.clipboard` where the page allows it, else a Ctrl+V the page forwards).
/// A read is asked for, then taken when it has come (`take`).
pub mod clipboard {
	use std::cell::RefCell;

	thread_local! {
		/// Text read from the clipboard (or pasted) and not taken yet.
		static READ: RefCell<Option<String>> = const { RefCell::new(None) };
	}

	/// Puts `text` on the clipboard.
	pub fn set(text: &str) -> Result<(), String> {
		#[cfg(not(target_arch = "wasm32"))]
		{
			let text = std::ffi::CString::new(text).map_err(|error| error.to_string())?;
			// SAFETY: a valid NUL-terminated string; SDL copies it.
			let done = unsafe { sdl3::sys::clipboard::SDL_SetClipboardText(text.as_ptr()) };
			if done {
				Ok(())
			} else {
				Err("the clipboard refused the text".into())
			}
		}
		#[cfg(target_arch = "wasm32")]
		{
			use wasm_bindgen::JsCast;
			let document = web_sys::window()
				.and_then(|window| window.document())
				.ok_or("no page")?;
			let area: web_sys::HtmlTextAreaElement = document
				.create_element("textarea")
				.map_err(|_| "no text area")?
				.dyn_into()
				.map_err(|_| "no text area")?;
			area.set_value(text);
			let body = document.body().ok_or("no page body")?;
			body.append_child(&area).map_err(|_| "no text area")?;
			area.select();
			let html: web_sys::HtmlDocument = document.dyn_into().map_err(|_| "no page")?;
			let done = html.exec_command("copy").unwrap_or(false);
			area.remove();
			if done {
				Ok(())
			} else {
				Err("the browser refused to copy".into())
			}
		}
	}

	/// Asks for the clipboard's text: at once on the desktop; in a browser it comes later (or
	/// with the next Ctrl+V). False when it cannot be read and only a paste brings it.
	pub fn request() -> bool {
		#[cfg(not(target_arch = "wasm32"))]
		{
			// SAFETY: SDL returns a string it allocated (empty when there is none), freed here.
			let text = unsafe {
				let raw = sdl3::sys::clipboard::SDL_GetClipboardText();
				if raw.is_null() {
					return false;
				}
				let text = std::ffi::CStr::from_ptr(raw).to_string_lossy().into_owned();
				sdl3::sys::stdinc::SDL_free(raw.cast());
				text
			};
			pasted(text);
			true
		}
		#[cfg(target_arch = "wasm32")]
		{
			let Some(clipboard) = web_sys::window().map(|window| window.navigator().clipboard())
			else {
				return false;
			};
			// Undefined on a page that is not secure (a plain http address on the network).
			if wasm_bindgen::JsValue::from(clipboard.clone()).is_undefined() {
				return false;
			}
			let promise = clipboard.read_text();
			wasm_bindgen_futures::spawn_local(async move {
				if let Ok(text) = wasm_bindgen_futures::JsFuture::from(promise).await
					&& let Some(text) = text.as_string()
				{
					pasted(text);
				}
			});
			true
		}
	}

	/// Text that came from the clipboard or a paste.
	pub fn pasted(text: String) {
		READ.with(|read| *read.borrow_mut() = Some(text));
	}

	/// The text read, once (None until it has come).
	pub fn take() -> Option<String> {
		READ.with(|read| read.borrow_mut().take())
	}
}

/// Hands the player `text` as a file named `name`: a browser downloads it.
#[cfg(target_arch = "wasm32")]
pub fn download(name: &str, text: &str) -> Result<(), String> {
	use wasm_bindgen::JsCast;
	let document = web_sys::window()
		.and_then(|window| window.document())
		.ok_or("no page")?;
	let link: web_sys::HtmlElement = document
		.create_element("a")
		.map_err(|_| "no link")?
		.dyn_into()
		.map_err(|_| "no link")?;
	let address = format!(
		"data:application/octet-stream;charset=utf-8,{}",
		String::from(js_sys::encode_uri_component(text))
	);
	link.set_attribute("href", &address)
		.map_err(|_| "no link")?;
	link.set_attribute("download", name)
		.map_err(|_| "no link")?;
	let body = document.body().ok_or("no page body")?;
	body.append_child(&link).map_err(|_| "no link")?;
	link.click();
	link.remove();
	Ok(())
}

/// Shows `dir` in the system's file manager (created first if it is not there yet).
pub fn open_folder(dir: &std::path::Path) -> Result<(), String> {
	#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
	{
		std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
		let program = if cfg!(target_os = "macos") {
			"open"
		} else if cfg!(windows) {
			"explorer"
		} else {
			"xdg-open"
		};
		std::process::Command::new(program)
			.arg(dir)
			.spawn()
			.map(|_| ())
			.map_err(|error| error.to_string())
	}
	#[cfg(any(target_arch = "wasm32", target_os = "android", target_os = "ios"))]
	{
		let _ = dir;
		Err("no file manager here".into())
	}
}

#[cfg(test)]
mod tests {
	/// A time zone is at most 14 hours from UTC and a whole number of minutes; a date too far
	/// to be one is no error.
	#[test]
	fn the_players_clock_is_near_utc() {
		for at in [0, 1_766_000_000, 1_782_000_000] {
			let offset = super::utc_offset(at);
			assert!(offset.abs() <= 14 * 3600, "{offset}");
			assert_eq!(offset % 60, 0);
		}
		assert_eq!(super::utc_offset(u64::MAX), 0);
	}
}
