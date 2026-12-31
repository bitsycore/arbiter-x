//! The table as the window's host drives it: time, the pointer, the keys, a browser's page.

use std::path::PathBuf;

use arbiter_x_kernel_lantern::Choice;
use arbiter_x_kit::edit::EditKey;
use arbiter_x_kit::hits::Cursor;
use arbiter_x_kit::input::{Act, Key};
use arbiter_x_kit::time::Instant;
use arbiter_x_kit_card::{banner, history};
use arbiter_x_play_lantern::Session;
use arbiter_x_table::client::Client;
use arbiter_x_table::design;
use skia_safe::{Canvas, Point, Rect};

use crate::kept::Keep;
use crate::online::{Said, With};
use crate::pages::Page;
use crate::report::Report;
use crate::table::{Button, Open, Table};

/// How far a finger may slip on a card it holds to read it.
const HELD_STILL: f32 = 8.0;

impl Client for Table {
	fn quit(&self) -> bool {
		self.quit
	}

	// ============
	//  A browser's page

	#[cfg(target_arch = "wasm32")]
	fn worker_ready(&mut self, on: bool) {
		arbiter_x_play::thinker::post::ready(on);
	}

	#[cfg(target_arch = "wasm32")]
	fn worker_asks(&mut self) -> Vec<String> {
		arbiter_x_play::thinker::post::asks()
	}

	#[cfg(target_arch = "wasm32")]
	fn worker_answered(&mut self, text: &str) -> bool {
		arbiter_x_play::thinker::post::answered(text)
	}

	fn set_hosted(&mut self) {
		self.online.hosted = true;
	}

	fn set_installable(&mut self, on: bool) -> bool {
		std::mem::replace(&mut self.installable, on) != on
	}

	fn take_install(&mut self) -> bool {
		std::mem::take(&mut self.install_asked)
	}

	fn close(&mut self) {
		self.quit = true;
	}

	// ============
	//  The window

	fn fullscreen(&self) -> bool {
		self.fullscreen
	}

	fn toggle_fullscreen(&mut self) {
		self.act(Button::FullScreen(!self.fullscreen));
	}

	/// A page follows the window and the size the player chose; the table is one height.
	fn canvas(&self) -> design::Canvas {
		if self.at_setup {
			design::pages(self.size.scale())
		} else {
			design::TABLE
		}
	}

	fn next(&mut self) -> Option<Box<dyn Client>> {
		if std::mem::take(&mut self.to_packs) {
			return arbiter_x_table::games::packs_page(self.fullscreen);
		}
		let leaving = std::mem::take(&mut self.leaving);
		leaving
			.then(|| arbiter_x_table::games::choice(self.fullscreen))
			.flatten()
	}

	fn set_size(&mut self, width: f32, height: f32) {
		if (width, height) != (self.width, self.height) {
			(self.width, self.height) = (width, height);
			self.frame = Rect::from_wh(width, height);
			self.text.forget_layers();
			// The other layout: what is held was for this one.
			self.held = None;
		}
	}

	fn set_frame(&mut self, frame: Rect, _safe: (f32, f32)) {
		self.frame = frame;
	}

	// ============
	//  Time

	fn tick(&mut self) -> bool {
		let watched = self.watch_on() | self.poll_import() | self.poll_paste();
		let heard = self.hears() | self.meets_on();
		let told = self.holds_on() | self.tells_unkept() | self.report_answered();
		let changed = self.bot_plays() | self.input.tick() | watched | heard | told;
		self.banner
			.take_if(|(_, since)| since.elapsed() >= banner::TIME);
		self.stage.tick();
		// The frame after the last motion draws the table at rest.
		let moving = self.stage.animating()
			|| self.banner.is_some()
			|| (self.reveal.as_ref()).is_some_and(|reveal| reveal.peek.passing())
			|| self.read_soon();
		let ended = self.moving && !moving;
		self.moving = moving;
		changed || ended
	}

	fn draw(&self, canvas: &Canvas) {
		self.paint(canvas);
	}

	fn animating(&self) -> bool {
		self.lively() || self.burns()
	}

	fn ambient_only(&self) -> bool {
		self.burns() && !self.lively()
	}

	fn release_memory(&mut self) {
		self.text.forget_layers();
		self.faces.drawn.clear();
	}

	fn set_resizing(&mut self, on: bool) {
		self.text.set_passing(on);
		self.faces.drawn.set_passing(on);
	}

	// ============
	//  The pointer

	fn mouse_moved(&mut self) {
		self.touch = false;
		self.input.touch = false;
	}

	fn pointer_moved(&mut self, x: f32, y: f32) -> bool {
		let point = Point::new(x, y);
		self.pointer = Some(point);
		let slipped = |(at, _): &mut (Point, Instant)| (point - *at).length() > HELD_STILL;
		self.finger.take_if(slipped);
		if let Some((_, hold)) = &mut self.held {
			hold.move_to(point);
			if hold.active {
				if !hold.tapped
					&& let Some(reveal) = &mut self.reveal
				{
					reveal.peek.away();
				}
				self.hover = None;
				self.input.gone();
				return true;
			}
		}
		let lit = self.input.moved(point);
		self.slide();
		self.scrub();
		let hover = self.hits.at(point);
		let changed = hover != self.hover;
		self.hover = hover;
		// The names and the cards of the panels are found as they are drawn.
		changed || lit || !self.at_setup
	}

	fn pointer_gone(&mut self) {
		self.hover = None;
		self.pointer = None;
		self.input.gone();
	}

	fn pointer_canceled(&mut self) {
		self.held = None;
		(self.pressed, self.finger, self.on_reveal) = (None, None, false);
		self.input.cancel_press();
		self.pointer_gone();
	}

	fn touched(&mut self, x: f32, y: f32) {
		self.touch = true;
		self.input.touch = true;
		let point = Point::new(x, y);
		self.hover = self.hits.at(point);
		self.pointer = Some(point);
		self.pressed(x, y);
		self.finger = (!self.at_setup).then(|| (point, Instant::now()));
	}

	fn pressed(&mut self, x: f32, y: f32) {
		let point = Point::new(x, y);
		(self.pressed, self.on_reveal) = (None, false);
		// A card shown whole goes away, and nothing else happens.
		if self.look.take().is_some() {
			return;
		}
		// The cards shown take the press on them; one elsewhere is the player going on.
		if !self.covered() && self.reveal_covers(point) {
			self.on_reveal = true;
			return;
		}
		// A finger's may be held to read a card.
		if !self.touch {
			self.reveal_away();
		}
		// A card picked up by a tap: this press puts it on the drop under it, or back.
		if let Some((_, hold)) = self.held.take_if(|(_, hold)| hold.tapped) {
			if let Some(target) = hold.target_at(point) {
				self.gives(target.what);
			}
			return;
		}
		self.input.press(point);
		self.slide();
		self.scrub();
		if self.covered() {
			return;
		}
		if let Some(hit) = self.hits.at(point) {
			self.held = self.pick_up(hit, point);
			if self.held.is_none() {
				self.pressed = Some(hit);
			}
		}
	}

	fn released(&mut self, x: f32, y: f32) {
		let point = Point::new(x, y);
		self.finger = None;
		if std::mem::take(&mut self.on_reveal) {
			if self.reveal_covers(point) {
				self.reveal_away();
			}
			return;
		}
		if self.touch && self.look.is_none() {
			self.reveal_away();
		}
		let slid = self.slid();
		// The button the press began on and ends on.
		let clicked = self.input.release(point);
		if let Some((id, hold)) = self.held.take() {
			self.lets_go_of(id, hold, point);
		} else if let Some(button) = clicked.filter(|_| !slid) {
			self.act(button);
			// A Return after a click is the game's, not the button's again.
			if !self.input.wants_text() {
				self.input.blur();
			}
		} else if let Some(hit) = self.pressed.take() {
			if self.hits.at(point) == Some(hit) {
				self.click(hit);
			} else {
				// One that can't be picked up, pulled all the same.
				self.says_why(hit);
			}
		}
	}

	fn right_click(&mut self, x: f32, y: f32) {
		// What is shown or held goes first.
		if self.look.take().is_some() || self.held.take().is_some() {
			return;
		}
		let reads = matches!(self.open, Some(Open::Discard(_) | Open::Log));
		let cards = self.at_setup && self.page == Page::Cards;
		if cards || !self.at_setup && (!self.covered() || reads) {
			self.pointer = Some(Point::new(x, y));
			self.look_at(Point::new(x, y));
		}
	}

	fn touch(&self) -> bool {
		self.touch
	}

	fn wheel(&mut self, x: f32, y: f32, delta: f32) {
		let point = Point::new(x, y);
		if self.open == Some(Open::History) {
			(self.input).wheel_by(point, delta, |_| history::NOTCH);
		} else {
			self.input.wheel(point, delta);
		}
	}

	fn cursor(&self) -> Cursor {
		self.input.cursor()
	}

	// ============
	//  The keys

	fn wants_text(&self) -> bool {
		self.input.wants_text()
	}

	fn text_focus_rect(&self) -> Option<Rect> {
		self.input
			.focus()
			.and_then(|field| self.input.rect_of(field))
	}

	fn text(&mut self, text: &str) {
		self.type_in(text);
	}

	fn edit_key(&mut self, key: EditKey, shift: bool) {
		self.edit(key, shift);
	}

	fn edit_step(&mut self, down: bool, shift: bool) {
		self.input.step(down, shift);
	}

	fn copy(&mut self, cut: bool) {
		self.copy_field(cut);
	}

	/// Return in a report starts a line; in a field of one line it leaves the field.
	fn enter_text(&mut self) {
		if self.online_enter() {
			return;
		}
		if self.input.focus() == Some(&Button::Report(Report::Words)) {
			self.type_in("\n");
		} else {
			self.input.blur();
		}
	}

	fn paste(&mut self) {
		if self.input.wants_text() {
			self.paste_in();
		} else {
			self.act(Button::Kept(Keep::Import));
		}
	}

	/// Games are taken in; anything else is a pack to install.
	fn files_opened(&mut self, paths: Vec<PathBuf>) {
		for path in self.games_dropped(paths) {
			let said = self.installs(&path);
			self.input.toast(said);
		}
	}

	fn tab(&mut self, back: bool) {
		self.input.key(Key::Tab { back });
	}

	fn at_home(&self) -> bool {
		self.at_setup
			&& self.page == Page::Menu
			&& !(self.from_table && self.session.is_some())
			&& self.games.removing.is_none()
	}

	fn escape(&mut self) {
		if self.games.removing.take().is_some() || self.look.take().is_some() {
			return;
		}
		if self.at_setup {
			self.back();
			return;
		}
		if self.undo_asked() {
			self.act(Button::Said(Said::Undo(false)));
			return;
		}
		// What is over the table goes first: the last thing that came.
		let picked = self.picked.is_some() || self.ending;
		if self.held.is_some() || self.open.is_some() || picked {
			self.let_go();
		} else if self.board {
			self.board = false;
		} else if !self.closes() && !self.covered() {
			self.pause();
		}
	}

	fn key(&mut self, key: Key) -> bool {
		match self.input.key(key) {
			Act::Click(button) => {
				self.act(button);
				return true;
			}
			Act::Used | Act::Step(..) => return true,
			Act::None => {}
		}
		match key {
			Key::Confirm if self.games.removing.is_some() => self.act(Button::Kept(Keep::Removed)),
			Key::Confirm if self.at_setup => match self.page {
				Page::Menu if self.game_waits() => self.act(Button::Resume),
				Page::Menu => self.show(Page::Play),
				Page::Play if self.online.with == With::Bot => self.deal(),
				_ => return false,
			},
			_ if self.at_setup || self.covered() => return false,
			Key::Confirm if self.watching() => self.act(Button::Kept(Keep::Play)),
			Key::Left if self.watching() => self.turn_over(false),
			Key::Right if self.watching() => self.turn_over(true),
			Key::Letter('u') => self.act(Button::Undo),
			Key::Letter('r') => self.travel(Session::redo),
			Key::Confirm if self.picked.is_some() => self.act(Button::Confirm),
			Key::Confirm if self.in_turn() => self.gives(Choice::EndTurn),
			_ => return false,
		}
		true
	}
}

impl Table {
	/// Something of the game or of a page moves: each frame counts.
	fn lively(&self) -> bool {
		self.plays_on()
			|| self.moving
			|| self.finger.is_some()
			|| self.stage.animating()
			|| self.input.animating()
			|| self.read_soon()
			|| self.held.as_ref().is_some_and(|(_, hold)| hold.active)
	}

	/// The fire of the first pages is on the screen: it burns at its own slow pace.
	pub(crate) fn burns(&self) -> bool {
		let page = matches!(self.page, Page::Menu | Page::Play);
		self.at_setup && page && !self.still && !self.compact()
	}
}
