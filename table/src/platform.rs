//! What differs between the desktop and the browser below the host: links, the clipboard, a
//! folder shown, the player's time zone. The clock, randomness and the player's files need no
//! window: they are `arbiter-x-play`'s, named here too. (The fonts are the toolkit's:
//! `arbiter_x_kit::fonts`.)

pub use arbiter_x_play::files;
pub use arbiter_x_play::host::{PHONE, TIGHT, civil_from_days, entropy, secret, unix_seconds};
pub use arbiter_x_play::time::Instant;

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

	/// A wait for the clipboard's text, for what asked for it: a field, a page that takes a
	/// game in.
	#[derive(Debug, Default)]
	pub struct Wait(bool);

	impl Wait {
		/// Asks for the clipboard's text, which [`Wait::poll`] gives once it has come. What was
		/// read for something else is dropped. False when only a paste brings it: it is waited
		/// for all the same.
		pub fn ask(&mut self) -> bool {
			take();
			self.0 = true;
			request()
		}

		/// True from the time it was asked until it came, or what it is for was closed.
		pub fn on(&self) -> bool {
			self.0
		}

		/// The text, once it has come. `open`: what it is for is still there; when it is not,
		/// the wait ends and the text goes nowhere.
		pub fn poll(&mut self, open: bool) -> Option<String> {
			self.0 &= open;
			let text = self.0.then(take).flatten();
			self.0 &= text.is_none();
			text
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

/// Gives the player `text` as the file `name`, and says what became of it: a browser downloads it,
/// a computer writes it in `folder` and shows it there (`show`: not in a test), and where neither
/// can be done the text goes to the clipboard.
pub fn hand_over(folder: Option<&std::path::Path>, name: &str, text: &str, show: bool) -> String {
	#[cfg(target_arch = "wasm32")]
	let given = {
		let _ = (folder, show);
		download(name, text)
			.is_ok()
			.then(|| format!("Downloaded: {name}"))
	};
	#[cfg(not(target_arch = "wasm32"))]
	let given = folder
		.filter(|folder| files::write(&folder.join(name), text).is_ok())
		.filter(|folder| !show || open_folder(folder).is_ok())
		.map(|_| format!("Exported: {name}"));
	given.unwrap_or_else(|| match clipboard::set(text) {
		Ok(()) => "Copied: paste it in a message or a file".to_string(),
		Err(error) => format!("Not exported: {error}"),
	})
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
	use super::clipboard::{Wait, pasted};

	/// The clipboard's text goes to what asked for it, once, and nowhere when that was closed.
	#[test]
	fn a_text_awaited_goes_to_what_asked_for_it() {
		let mut wait = Wait::default();
		pasted("before".into());
		assert_eq!(wait.poll(true), None, "nothing was asked");
		let ask = |wait: &mut Wait, text: &str| {
			wait.ask();
			pasted(text.into());
		};
		ask(&mut wait, "a code");
		assert!(wait.on());
		assert_eq!(wait.poll(true).as_deref(), Some("a code"));
		assert!(!wait.on() && wait.poll(true).is_none());
		ask(&mut wait, "too late");
		assert_eq!(wait.poll(false), None);
		assert!(!wait.on());
		assert_eq!(wait.poll(true), None, "the field is open again");
		wait.ask();
		assert_ne!(wait.poll(true).as_deref(), Some("too late"));
	}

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
