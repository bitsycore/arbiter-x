//! What a window host asks of a game: draw, take the pointer and the keys, keep time. The
//! desktop, phone and browser hosts know only this; each game's own client implements it
//! (Lantern Duel's `Table`), and so does the
//! screen that chooses between them (`chooser`).

use std::path::PathBuf;

use skia_safe::{Canvas, Rect};

pub use arbiter_x_kit::edit::EditKey;

/// A key outside a text field (the kit's, with letters): what it does is the game's to say.
pub use arbiter_x_kit::input::Key;
use arbiter_x_kit::keys::{self, Mods, Named, TextAsk};

/// A key went down on a host with a keyboard: Tab and Escape first, then the text that has
/// the keyboard (its moves, its shortcuts; a letter is typed by the host's text event), then
/// the game. True when the game used it.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn key_down(app: &mut dyn Client, key: Named, mods: Mods) -> bool {
	match key {
		Named::Tab => {
			app.tab(mods.shift);
			return true;
		}
		Named::Escape => {
			app.escape();
			return true;
		}
		_ => {}
	}
	if app.wants_text() {
		match keys::in_text(key, mods) {
			Some(TextAsk::Edit(edit)) => app.edit_key(edit, mods.shift),
			Some(TextAsk::Step { down }) => app.edit_step(down, mods.shift),
			Some(TextAsk::Copy { cut }) => app.copy(cut),
			Some(TextAsk::Paste) => app.paste(),
			Some(TextAsk::Enter) => app.enter_text(),
			None => {}
		}
		return true;
	}
	keys::on_screen(key, mods).is_some_and(|key| app.key(key))
}

/// A call for the player: a game waits for them (their move in a game against a person).
/// The host shows it where the player may be looking: the window's entry blinks while it is
/// not in front, and a chime plays when `sound`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Alert {
	pub sound: bool,
}

/// A game's client. Positions are in design units (`crate::design`).
pub trait Client {
	// ============
	//  The window

	/// True once the client asks to end.
	fn quit(&self) -> bool;
	/// The window is closing, or the system ends the app.
	fn close(&mut self);
	fn fullscreen(&self) -> bool;
	fn toggle_fullscreen(&mut self);
	/// The canvas the screen shown now wants (`design::TABLE`, `design::pages`): asked
	/// before every frame, so a client that goes from a menu to its table is placed again.
	fn canvas(&self) -> arbiter_x_kit::place::Canvas {
		crate::design::TABLE
	}
	/// The canvas's size in design units: what the window gives of what `canvas` asks.
	fn set_size(&mut self, width: f32, height: f32);
	/// Density-independent pixels per design unit (`Placement::zoom`): a client that asked
	/// for a UI size the window could not give makes its text larger instead.
	fn set_zoom(&mut self, _zoom: f32) {}
	/// The whole window in design units, and what the system's bars cover at the top and
	/// bottom.
	fn set_frame(&mut self, frame: Rect, safe: (f32, f32));

	/// Another client to hand the window to, asked after every `tick`: the game chosen on the
	/// first screen (`chooser`), or that screen again (`games::choice`).
	fn next(&mut self) -> Option<Box<dyn Client>> {
		None
	}

	// ============
	//  Frames

	/// Moves time on; true when something changed and a frame is due.
	fn tick(&mut self) -> bool;
	fn draw(&self, canvas: &Canvas);
	/// A call for the player raised since the last time this was asked, if any.
	fn take_alert(&mut self) -> Option<Alert> {
		None
	}
	/// True while a call may come (a game against a person, calls not turned off): a
	/// browser's page then asks leave to show notifications.
	#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
	fn alerts_wanted(&self) -> bool {
		false
	}
	/// True while something moves and frames must follow one another.
	fn animating(&self) -> bool;
	/// True when all that moves is slow decoration, which a slower pace draws as well.
	fn ambient_only(&self) -> bool;
	/// Writes what is not on disk yet (the app may be ended without a word).
	fn flush_saves(&self) {}
	/// Lets go of what can be made again (low memory, the app in the background).
	fn release_memory(&mut self);

	// ============
	//  The pointer

	fn mouse_moved(&mut self);
	/// True when the move changed what is drawn.
	fn pointer_moved(&mut self, x: f32, y: f32) -> bool;
	/// The pointer left the window, or a finger lifted: nothing stays lit or zoomed.
	fn pointer_gone(&mut self);
	/// The system took the pointer while it was down (a gesture of its own): the press ends
	/// and must not act. A game that holds a card puts it back here; as written, the press
	/// is let go far from everything.
	#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
	fn pointer_canceled(&mut self) {
		self.released(-1.0e6, -1.0e6);
		self.pointer_gone();
	}
	/// A finger went down (no hover came before it).
	fn touched(&mut self, x: f32, y: f32);
	fn pressed(&mut self, x: f32, y: f32);
	fn released(&mut self, x: f32, y: f32);
	fn right_click(&mut self, _x: f32, _y: f32) {}
	/// True when the last pointer was a finger: nothing stays lit where it lifted.
	#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
	fn touch(&self) -> bool {
		false
	}
	fn wheel(&mut self, _x: f32, _y: f32, _delta: f32) {}

	// ============
	//  The keyboard

	/// True while a text field has the keyboard: keys type instead of acting.
	fn wants_text(&self) -> bool {
		false
	}
	/// The focused field, so a screen keyboard does not cover it.
	fn text_focus_rect(&self) -> Option<Rect> {
		None
	}
	fn text(&mut self, _text: &str) {}
	/// A key that moves in the focused field or edits it (`shift`: it selects).
	fn edit_key(&mut self, _key: EditKey, _shift: bool) {}
	/// Tab (`back`: with Shift): the keyboard goes to the next field of the screen.
	fn tab(&mut self, _back: bool) {}
	/// What the pointer looks like where it is now.
	fn cursor(&self) -> arbiter_x_kit::hits::Cursor {
		arbiter_x_kit::hits::Cursor::Arrow
	}
	/// Up or Down in the focused field (a text of several lines).
	fn edit_step(&mut self, _down: bool, _shift: bool) {}
	/// Ctrl+C, or Ctrl+X with `cut`: what is selected goes to the clipboard.
	fn copy(&mut self, _cut: bool) {}
	fn enter_text(&mut self) {}
	fn paste(&mut self) {}
	/// Escape, or a phone's Back.
	fn escape(&mut self);
	/// Nothing is left to go back to (the first screen): a browser's Back leaves the page.
	#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
	fn at_home(&self) -> bool {
		false
	}
	/// True when the game used the key.
	fn key(&mut self, key: Key) -> bool;

	// ============
	//  Files

	/// Files dropped on the window or opened with the app.
	fn files_opened(&mut self, _paths: Vec<PathBuf>) {}

	// ============
	//  The browser's page

	/// A file the page hands over as bytes after the start (a browser has no folders): more
	/// art. Returns how many cards have art now.
	#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
	fn add_art(&mut self, _bytes: Vec<u8>) -> Result<usize, String> {
		Err("this game takes no art pack".into())
	}
	/// Card images the page should fetch now: each art key, then its address.
	#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
	fn art_wanted(&mut self) -> Vec<String> {
		Vec::new()
	}
	/// The page's answer: the image's bytes, or none when it could not be had. True when
	/// it changes what is drawn.
	#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
	fn art_fetched(&mut self, _key: &str, _bytes: Option<Vec<u8>>) -> bool {
		false
	}
	/// The page can decode images off its one thread: the game hands it those it needs
	/// (`art_jobs`) in place of decoding them where it draws.
	#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
	fn page_decodes(&mut self) {}
	/// Images for the page to decode now, each once: a ticket and the file's bytes.
	#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
	fn art_jobs(&mut self) -> Vec<(u32, std::sync::Arc<Vec<u8>>)> {
		Vec::new()
	}
	/// A ticket's image: its size and its pixels (RGBA, not premultiplied), or none when
	/// the page could not decode it. True when it changes what is drawn.
	#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
	fn art_decoded(&mut self, _ticket: u32, _size: (u32, u32), _pixels: Option<Vec<u8>>) -> bool {
		false
	}
	/// The page's worker (a second thread, where a browser's bots think) is ready, or gone.
	#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
	fn worker_ready(&mut self, _on: bool) {}
	/// What the game asks of the page's worker now: texts to hand it, each once.
	#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
	fn worker_asks(&mut self) -> Vec<String> {
		Vec::new()
	}
	/// What the worker answered. True when the game took it.
	#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
	fn worker_answered(&mut self, _text: &str) -> bool {
		false
	}
	/// The page is on a public site, with no relay beside it: games on the local network
	/// are not offered.
	#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
	fn set_hosted(&mut self) {}
	/// The window's size is changing (true), or has settled: while it changes, every frame has
	/// another size, so pictures kept by size would all be made again for one frame each.
	fn set_resizing(&mut self, _on: bool) {}
	/// The page can be installed on the device as an app, or no longer can.
	#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
	fn set_installable(&mut self, _on: bool) -> bool {
		false
	}
	/// Whether the player asked to install the page since the last call.
	#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
	fn take_install(&mut self) -> bool {
		false
	}
	/// Starts a game against a bot right away from a link's words (`?deck=…&vs=…`), skipping
	/// the game's first page.
	#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
	fn quick_start(&mut self, _yours: &str, _theirs: &str, _easy: bool) -> Result<(), String> {
		Err("this game has no quick start".into())
	}
}
