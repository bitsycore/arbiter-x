//! The browser host: the page (`web/page/main.js`) forwards its canvas size, pointer, wheel and keys
//! here. Frames are drawn on the GPU (`gpu.rs`: WebGPU, else WebGL2) when the page could set it
//! up; otherwise Skia draws on the CPU and the page copies the RGBA bytes into the canvas.
//! The game's client (`client::Client`) is the desktop's; only this loop differs.
//!
//! Packs come from the page as bytes (fetched from the local server or picked by the player):
//! no game's data is compiled into the module.

use skia_safe::{AlphaType, ColorType, ImageInfo, Surface, surfaces};
use wasm_bindgen::prelude::*;

use crate::client::Client;
use crate::gpu::Gpu;
use crate::theme;

/// The game, its frame and how page pixels map to it.
#[wasm_bindgen]
pub struct WebApp {
	app: Box<dyn Client>,
	/// The CPU frame, when there is no GPU.
	surface: Option<Surface>,
	gpu: Option<Gpu>,
	size: (i32, i32),
	/// Device pixels per page (CSS) pixel.
	density: f32,
	dirty: bool,
	/// When the last frame was drawn.
	drawn: arbiter_x_kit::time::Instant,
	/// When the page's size last changed, until the game was told it settled.
	resized: Option<arbiter_x_kit::time::Instant>,
}

/// How long after the page's last change of size the game still draws without its kept
/// images (`Client::set_resizing`).
const RESIZING: std::time::Duration = std::time::Duration::from_millis(200);

/// The time between frames when only ambient motion is left (15 a second, as on the desktop).
const AMBIENT_FRAME: std::time::Duration = std::time::Duration::from_millis(66);
/// The least time between two frames: under a 60 Hz screen's 16.7 ms, so every frame of one
/// is drawn, and over a 120 Hz screen's 8.3 ms, so every other frame of that one is.
const FASTEST_FRAME: std::time::Duration = std::time::Duration::from_millis(10);

/// The bots' side of the page's worker: a second copy of this module, on its own thread,
/// that answers the questions the page posts (`WebApp::bot_asks`) while the page draws.
#[wasm_bindgen]
pub struct BotWorker {
	think: Box<dyn FnMut(&str) -> String>,
}

#[wasm_bindgen]
impl BotWorker {
	/// The bots of the game `game` names (empty: the first that has some), with the packs
	/// the page opened.
	#[wasm_bindgen(constructor)]
	pub fn new(pack: Vec<u8>, game: &str) -> Result<BotWorker, String> {
		Ok(BotWorker {
			think: crate::games::web_worker(pack, game)?,
		})
	}

	/// Answers one question (text) with text for `WebApp::bot_answered`.
	pub fn think(&mut self, question: &str) -> String {
		(self.think)(question)
	}
}

#[wasm_bindgen(start)]
fn start() {
	std::panic::set_hook(Box::new(|info| {
		web_sys::console::error_1(&info.to_string().into());
	}));
}

#[wasm_bindgen]
impl WebApp {
	/// Text pasted into the page (Ctrl+V) while no field takes it: a deck list for Import.
	pub fn paste(&mut self, text: String) {
		// A field with the keyboard takes it (line breaks kept, which a page input would
		// drop); else it is a deck list for Import.
		if self.app.wants_text() {
			self.app.text(&text);
		} else {
			crate::platform::clipboard::pasted(text);
		}
		self.dirty = true;
	}

	/// Opens the game `game` names (empty: the only one, or the choice) with the packs
	/// (one `*.axpak`, a zip) read from `pack`; art packs in it are used too.
	#[wasm_bindgen(constructor)]
	pub fn new(pack: Vec<u8>, seed: u32, game: &str) -> Result<WebApp, String> {
		crate::about::set_drawing(crate::about::Drawing::Cpu);
		Ok(WebApp {
			app: crate::games::web(pack, seed, game)?,
			surface: None,
			gpu: None,
			size: (0, 0),
			density: 1.0,
			dirty: true,
			drawn: arbiter_x_kit::time::Instant::now(),
			resized: None,
		})
	}

	/// Adds the art packs of a zip (any `*.axpak` holding a
	/// `kind: arts` pack) to those already loaded; returns how many cards have art now.
	pub fn add_art(&mut self, bytes: Vec<u8>) -> Result<usize, String> {
		self.dirty = true;
		if crate::games::several() {
			crate::games::told(|told| told.art.push(bytes.clone()));
		}
		self.app.add_art(bytes)
	}

	/// Card images to fetch now: each art key, then its address (the host the game allows).
	pub fn art_wanted(&mut self) -> Vec<String> {
		self.app.art_wanted()
	}

	/// The page decodes images itself (`createImageBitmap`): see `art_jobs`.
	pub fn page_decodes(&mut self) {
		crate::games::told(|told| told.decodes = true);
		self.app.page_decodes();
	}

	/// Images for the page to decode, each once: a ticket, then the file's bytes.
	pub fn art_jobs(&mut self) -> js_sys::Array {
		let jobs = js_sys::Array::new();
		for (ticket, bytes) in self.app.art_jobs() {
			jobs.push(&ticket.into());
			jobs.push(&js_sys::Uint8Array::from(bytes.as_slice()).into());
		}
		jobs
	}

	/// A ticket's image as the page decoded it: RGBA pixels, not premultiplied (absent: it
	/// could not; the game then decodes it).
	pub fn art_decoded(&mut self, ticket: u32, width: u32, height: u32, pixels: Option<Vec<u8>>) {
		if self.app.art_decoded(ticket, (width, height), pixels) {
			self.dirty = true;
		}
	}

	/// An image the page fetched (`bytes` absent: it could not be had).
	pub fn art_fetched(&mut self, key: &str, bytes: Option<Vec<u8>>) {
		if self.app.art_fetched(key, bytes) {
			self.dirty = true;
		}
	}

	/// The page's worker is ready to think for the bots (`BotWorker`), or it is gone.
	pub fn bot_worker(&mut self, on: bool) {
		crate::games::told(|told| told.worker = on);
		self.app.worker_ready(on);
	}

	/// The questions to post to the page's worker, each once.
	pub fn bot_asks(&mut self) -> Vec<String> {
		self.app.worker_asks()
	}

	/// What the page's worker answered.
	pub fn bot_answered(&mut self, text: &str) {
		if self.app.worker_answered(text) {
			self.dirty = true;
		}
	}

	/// The page can be installed as an app (the browser offers it), or no longer can.
	pub fn set_installable(&mut self, on: bool) {
		crate::games::told(|told| told.installable = on);
		if self.app.set_installable(on) {
			self.dirty = true;
		}
	}

	/// Whether the player asked to install the page since the last call: the page then
	/// opens the browser's own dialog.
	pub fn take_install(&mut self) -> bool {
		self.app.take_install()
	}

	/// The page is on a public site with no relay beside it: no games on the local network.
	pub fn set_hosted(&mut self) {
		crate::games::told(|told| told.hosted = true);
		self.app.set_hosted();
		self.dirty = true;
	}

	/// Starts a game against the bot right away (`?deck=NAME&vs=NAME`), skipping the hub.
	pub fn start_game(&mut self, yours: &str, theirs: &str, easy: bool) -> Result<(), String> {
		self.app.quick_start(yours, theirs, easy)?;
		self.dirty = true;
		Ok(())
	}

	/// Draws on the GPU from now on (the canvas then has no 2D context to copy frames into).
	pub fn use_gpu(&mut self, gpu: Gpu) {
		crate::about::set_drawing(crate::about::Drawing::Web);
		self.surface = None;
		self.gpu = Some(gpu);
		self.size = (0, 0);
		self.dirty = true;
	}

	/// Whether frames are drawn on the GPU.
	pub fn on_gpu(&self) -> bool {
		self.gpu.is_some()
	}

	/// The canvas size in device pixels and the device pixel ratio.
	pub fn resize(&mut self, width: u32, height: u32, density: f32) {
		let size = (width.max(1) as i32, height.max(1) as i32);
		self.density = density.max(0.1);
		// A new size (not the first): pictures kept by size wait until it settles.
		if size != self.size && self.size != (0, 0) {
			self.resized = Some(arbiter_x_kit::time::Instant::now());
			self.app.set_resizing(true);
		}
		if size != self.size
			&& let Some(gpu) = self.gpu.as_mut()
		{
			self.size = size;
			gpu.resize(size.0 as u32, size.1 as u32);
			self.dirty = true;
		} else if size != self.size {
			self.size = size;
			// RGBA, as the canvas's ImageData wants. The background is opaque, so the
			// premultiplied pixels are also the straight ones.
			self.surface = surfaces::raster(
				&ImageInfo::new(size, ColorType::RGBA8888, AlphaType::Premul, None),
				None,
				None,
			);
			self.dirty = true;
		}
		self.settle();
	}

	/// Where the screen shown now stands in the page's canvas.
	fn placed(&self) -> arbiter_x_kit::place::Placement {
		crate::place(
			self.size.0 as f32,
			self.size.1 as f32,
			(0.0, 0.0, 0.0, 0.0),
			self.density,
			&self.app.canvas(),
		)
	}

	/// Tells the app where it stands (its screen may ask for another canvas at any frame).
	fn settle(&mut self) {
		let placed = self.placed();
		crate::settle(self.app.as_mut(), &placed);
	}

	/// A page position (CSS pixels from the canvas's corner) in design units.
	fn to_design(&self, x: f32, y: f32) -> (f32, f32) {
		self.placed().to_design(x * self.density, y * self.density)
	}

	pub fn pointer_move(&mut self, x: f32, y: f32) {
		let (x, y) = self.to_design(x, y);
		if self.app.pointer_moved(x, y) {
			self.dirty = true;
		}
	}

	/// A button or finger down; `touch` for a finger (held still, it opens the card).
	pub fn pointer_down(&mut self, x: f32, y: f32, touch: bool) {
		let (x, y) = self.to_design(x, y);
		if touch {
			self.app.touched(x, y);
		} else {
			self.app.pressed(x, y);
		}
		self.dirty = true;
	}

	pub fn pointer_up(&mut self, x: f32, y: f32) {
		let (x, y) = self.to_design(x, y);
		self.app.released(x, y);
		// A finger has no hover: nothing stays lit or zoomed where it lifted.
		if self.app.touch() {
			self.app.pointer_gone();
		}
		self.dirty = true;
	}

	/// The browser took the pointer while it was down (a gesture of its own).
	pub fn pointer_cancel(&mut self) {
		self.app.pointer_canceled();
		self.dirty = true;
	}

	/// The pointer left the canvas.
	pub fn pointer_leave(&mut self) {
		self.app.pointer_gone();
		self.dirty = true;
	}

	/// The page shows again: its canvas may hold an old frame.
	pub fn shown(&mut self) {
		self.dirty = true;
	}

	pub fn right_click(&mut self, x: f32, y: f32) {
		let (x, y) = self.to_design(x, y);
		self.app.right_click(x, y);
		self.dirty = true;
	}

	/// Wheel notches, or a part of one: positive scrolls up, as on the desktop.
	pub fn wheel(&mut self, x: f32, y: f32, notches: f32) {
		let (x, y) = self.to_design(x, y);
		self.app.wheel(x, y, notches);
		self.dirty = true;
	}

	/// Whether a text field has the keyboard (printable keys then type instead of acting).
	pub fn wants_text(&self) -> bool {
		self.app.wants_text()
	}

	/// The bottom of the field that has the keyboard, in page pixels from the canvas's top
	/// (a screen keyboard must not cover it); negative when no field has it.
	pub fn text_focus_bottom(&self) -> f32 {
		let placed = self.placed();
		self.app.text_focus_rect().map_or(-1.0, |field| {
			(placed.y + field.bottom() * placed.scale) / self.density
		})
	}

	pub fn text(&mut self, text: &str) {
		self.app.text(text);
		self.dirty = true;
	}

	/// A key while a text field has the keyboard, by its `KeyboardEvent.key` name and the
	/// modifiers held (`command`: Ctrl, or Cmd on a Mac): it moves the caret, selects,
	/// deletes, copies or cuts. False when the key is not one of a field's: it types, or
	/// the browser acts on it (Ctrl+V pastes through the page).
	pub fn edit_key(&mut self, key: &str, shift: bool, command: bool, alt: bool) -> bool {
		use arbiter_x_kit::keys::{self, Mods, Named, TextAsk};
		let app = &mut self.app;
		if !app.wants_text() {
			return false;
		}
		// The page gives Ctrl and Cmd as one: either is the shortcuts' key, and a word's.
		let mods = Mods {
			shift,
			command,
			word: command || alt,
		};
		match Named::of_dom(key).and_then(|key| keys::in_text(key, mods)) {
			Some(TextAsk::Edit(edit)) => app.edit_key(edit, shift),
			Some(TextAsk::Step { down }) => app.edit_step(down, shift),
			Some(TextAsk::Copy { cut }) => app.copy(cut),
			// Pasted through the page; Return comes by `key`.
			Some(TextAsk::Paste | TextAsk::Enter) | None => return false,
		}
		self.dirty = true;
		true
	}

	/// Tab (`back`: with Shift): the keyboard goes to the next field of the screen.
	pub fn tab(&mut self, back: bool) {
		self.app.tab(back);
		self.dirty = true;
	}

	/// The pointer's look where it is now, as a CSS cursor.
	pub fn cursor(&self) -> String {
		use arbiter_x_kit::hits::Cursor;
		match self.app.cursor() {
			Cursor::Arrow => "default",
			Cursor::Text => "text",
			Cursor::Hand => "pointer",
		}
		.to_string()
	}

	/// A key by its `KeyboardEvent.key` name; returns whether the game used it.
	pub fn key(&mut self, key: &str) -> bool {
		use arbiter_x_kit::keys::{self, Mods, Named};
		let app = &mut self.app;
		let used = match Named::of_dom(key) {
			Some(Named::Return) if app.wants_text() => {
				app.enter_text();
				true
			}
			Some(Named::Escape) => {
				app.escape();
				true
			}
			// Tab comes by `tab`.
			Some(Named::Tab) | None => false,
			_ if app.wants_text() => false,
			Some(key) => keys::on_screen(key, Mods::default()).is_some_and(|key| app.key(key)),
		};
		if !used {
			return false;
		}
		self.dirty = true;
		true
	}

	/// The browser's Back (a phone's button or swipe): goes back in the game as Escape does.
	/// False on the first screen, where there is nothing to go back to: the page is left.
	/// Nothing is open to go back from (the first screen): a phone's Back then leaves the app.
	pub fn at_home(&self) -> bool {
		self.app.at_home()
	}

	pub fn back(&mut self) -> bool {
		if self.app.at_home() {
			return false;
		}
		self.app.escape();
		self.dirty = true;
		true
	}

	/// Whether the player asked to quit (the page then shows a note: a tab is closed by hand).
	pub fn quit(&self) -> bool {
		self.app.quit()
	}

	/// A call for the player raised since the last frame: 0 none, 1 show it (the page's
	/// title, a notification), 2 with the chime too.
	pub fn take_alert(&mut self) -> u8 {
		match self.app.take_alert() {
			None => 0,
			Some(alert) if alert.sound => 2,
			Some(_) => 1,
		}
	}

	/// Whether a call may come: the page then asks leave to show notifications.
	pub fn alerts_wanted(&self) -> bool {
		self.app.alerts_wanted()
	}

	/// Advances timers, bots and animations, and draws when something changed. Returns whether
	/// it drew: on the CPU, the frame is then ready in `pixels`; a GPU frame is on the canvas.
	pub fn frame(&mut self) -> bool {
		if self.app.tick() {
			self.dirty = true;
		}
		// A size that stopped changing: the game keeps its pictures again.
		if self.resized.is_some_and(|at| at.elapsed() >= RESIZING) {
			self.resized = None;
			self.app.set_resizing(false);
			self.dirty = true;
		}
		// The game chosen on the first screen takes the page, or that screen again.
		if let Some(next) = self.app.next() {
			self.app = next;
			self.dirty = true;
		}
		if !(self.dirty || self.app.animating()) {
			return false;
		}
		// A screen that asks for 120 frames a second gets 60: half the heat for motion no
		// one tells apart on a card table. What changed stays to draw at the next frame.
		if self.drawn.elapsed() < FASTEST_FRAME {
			return false;
		}
		// Ambient motion alone (a menu's drifting wall, its embers) is drawn at a lower rate.
		if !self.dirty && self.app.ambient_only() && self.drawn.elapsed() < AMBIENT_FRAME {
			return false;
		}
		self.drawn = arbiter_x_kit::time::Instant::now();
		self.dirty = false;
		self.settle();
		let arbiter_x_kit::place::Placement {
			scale,
			x: offset_x,
			y: offset_y,
			..
		} = self.placed();
		let app = &self.app;
		let draw = |canvas: &skia_safe::Canvas| {
			canvas.clear(theme::table());
			canvas.save();
			canvas.translate((offset_x, offset_y));
			canvas.scale((scale, scale));
			app.draw(canvas);
			canvas.restore();
		};
		if let Some(gpu) = self.gpu.as_mut() {
			if let Err(error) = gpu.frame(draw) {
				web_sys::console::error_1(&error.into());
			}
			return true;
		}
		let Some(surface) = self.surface.as_mut() else {
			return false;
		};
		draw(surface.canvas());
		true
	}

	/// The sounds asked since the last call, for the page to play: each cue's number, then
	/// how loud (0 to 1).
	pub fn take_sounds(&mut self, in_front: bool) -> Vec<f32> {
		arbiter_x_kit::sound::take()
			.into_iter()
			.filter(|cue| crate::sound::heard(*cue, in_front))
			.filter_map(|cue| Some([f32::from(cue.0), crate::sound::gain(cue)?]))
			.flatten()
			.collect()
	}

	/// The samples of the sound of that number (16 bits, one channel, `sound_rate` a second).
	pub fn sound_samples(&self, cue: u8) -> Vec<i16> {
		crate::sound::samples(arbiter_x_kit::sound::Cue(cue)).unwrap_or_default()
	}

	pub fn sound_rate(&self) -> u32 {
		crate::sound::RATE as u32
	}

	/// Where the last frame's RGBA bytes start in the module's memory (`width × height × 4`).
	pub fn pixels(&mut self) -> *const u8 {
		self.surface
			.as_mut()
			.and_then(Surface::peek_pixels)
			.and_then(|pixels| pixels.bytes().map(<[u8]>::as_ptr))
			.unwrap_or(std::ptr::null())
	}
}
