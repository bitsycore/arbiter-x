//! The first screen of a build that holds several games: one panel a game, and the one
//! chosen takes the window (`Client::next`).

use crate::text::Look;
use std::cell::Cell;

use arbiter_x_kit::draw::rounded;
use arbiter_x_kit::input::Input;
use arbiter_x_kit::widgets::Ui;
use skia_safe::{Canvas, Point, Rect};

use crate::client::{Client, Key};
use crate::design::{HEIGHT, is_compact};
use crate::games::{Game, Open};
use crate::text::Text;
use crate::{theme, ui};

const PANEL_W: f32 = 400.0;
const PANEL_H: f32 = 170.0;
const GAP: f32 = 24.0;
const MARGIN: f32 = 24.0;

pub struct Chooser {
	text: Text,
	games: Vec<(&'static Game, Open)>,
	width: f32,
	frame: Rect,
	/// The pointer on the panels (the kit's input), and the panel the arrows went to.
	input: Input<usize>,
	keyed: Option<usize>,
	/// The game being opened, once a frame has said so (opening one may take a moment).
	picked: Option<usize>,
	said: Cell<bool>,
	error: Option<String>,
	/// Art the page handed over before a game was chosen: the game gets it.
	art: Vec<Vec<u8>>,
	/// The page's worker said it is ready before a game was chosen: the game is told.
	worker: bool,
	quit: bool,
	fullscreen: bool,
}

impl Chooser {
	pub fn new(games: Vec<(&'static Game, Open)>) -> Chooser {
		Chooser {
			text: Text::new(),
			games,
			width: 1600.0,
			frame: Rect::from_wh(1600.0, HEIGHT),
			input: Input::default(),
			keyed: None,
			picked: None,
			said: Cell::new(false),
			error: None,
			art: Vec::new(),
			worker: false,
			quit: false,
			fullscreen: false,
		}
	}

	fn pick(&mut self, index: usize) {
		if self.picked.is_none() {
			self.picked = Some(index);
			self.said.set(false);
			self.error = None;
		}
	}

	/// Each game's panel: a row, or a column where the window is narrow.
	fn panels(&self) -> Vec<Rect> {
		let count = self.games.len() as f32;
		if is_compact(self.width) {
			let width = (self.width - 2.0 * MARGIN).min(PANEL_W);
			let top = (HEIGHT - count * (PANEL_H + GAP)) / 2.0 + 40.0;
			return (0..self.games.len())
				.map(|index| {
					Rect::from_xywh(
						(self.width - width) / 2.0,
						top + index as f32 * (PANEL_H + GAP),
						width,
						PANEL_H,
					)
				})
				.collect();
		}
		let left = (self.width - count * PANEL_W - (count - 1.0) * GAP) / 2.0;
		(0..self.games.len())
			.map(|index| {
				Rect::from_xywh(
					left + index as f32 * (PANEL_W + GAP),
					HEIGHT / 2.0 - 40.0,
					PANEL_W,
					PANEL_H,
				)
			})
			.collect()
	}
}

impl Client for Chooser {
	fn quit(&self) -> bool {
		self.quit
	}

	fn close(&mut self) {
		self.quit = true;
	}

	fn fullscreen(&self) -> bool {
		self.fullscreen
	}

	fn toggle_fullscreen(&mut self) {
		self.fullscreen = !self.fullscreen;
	}

	fn set_width(&mut self, width: f32) {
		if width != self.width {
			self.width = width;
			self.frame = Rect::from_wh(width, HEIGHT);
			self.text.forget_layers();
		}
	}

	fn set_frame(&mut self, frame: Rect, _safe: (f32, f32)) {
		self.frame = frame;
	}

	fn next(&mut self) -> Option<Box<dyn Client>> {
		let index = self.picked.filter(|_| self.said.get())?;
		self.picked = None;
		match (self.games[index].1)() {
			Ok(mut client) => {
				for bytes in self.art.drain(..) {
					// A game without art says so; nothing to tell the player.
					let _ = client.add_art(bytes);
				}
				if self.worker {
					client.worker_ready(true);
				}
				Some(client)
			}
			Err(error) => {
				crate::note(&format!("{}: {error}", self.games[index].0.name));
				self.error = Some(format!("{}: {error}", self.games[index].0.name));
				None
			}
		}
	}

	fn tick(&mut self) -> bool {
		self.picked.is_some()
	}

	fn draw(&self, canvas: &Canvas) {
		self.input.begin();
		let kit = Ui::new(canvas, &self.text, &self.input, self.frame);
		ui::background(&self.text, canvas, self.frame);
		let panels = self.panels();
		let top = panels.first().map_or(HEIGHT / 2.0, |panel| panel.top);
		self.text.draw(
			canvas,
			"AxTable",
			Rect::from_xywh(0.0, top - 150.0, self.width, 56.0),
			Look::new(theme::TEXT_HERO, theme::INK).display().center(),
		);
		self.text.draw(
			canvas,
			"Choose a game",
			Rect::from_xywh(0.0, top - 84.0, self.width, 24.0),
			Look::new(theme::TEXT_LEAD, theme::INK_MUTED).center(),
		);
		for (index, ((game, _), rect)) in self.games.iter().zip(&panels).enumerate() {
			let rect = *rect;
			ui::panel(canvas, rect, true);
			if self.picked.is_none() {
				let shape = rounded(rect, theme::RADIUS_PANEL);
				let lit = kit.spot(rect, index).hover || self.keyed == Some(index);
				ui::act_ring(canvas, shape, lit);
			}
			let inner = rect.with_inset((22.0, 0.0));
			self.text.draw(
				canvas,
				game.name,
				Rect::from_xywh(inner.left, rect.top + 28.0, inner.width(), 40.0),
				Look::new(theme::TEXT_DISPLAY, theme::INK).display(),
			);
			// The line in two halves where it is too long for the panel.
			let words: Vec<&str> = game.line.split(' ').collect();
			let mut first = String::new();
			let mut rest = String::new();
			for word in words {
				let longer = format!("{first}{word} ");
				if rest.is_empty()
					&& self
						.text
						.width(&longer, theme::TEXT_BODY, crate::text::Face::Regular)
						<= inner.width()
				{
					first = longer;
				} else {
					rest.push_str(word);
					rest.push(' ');
				}
			}
			for (row, line) in [first, rest].iter().enumerate() {
				self.text.draw(
					canvas,
					line.trim_end(),
					Rect::from_xywh(
						inner.left,
						rect.top + 84.0 + row as f32 * 24.0,
						inner.width(),
						22.0,
					),
					Look::new(theme::TEXT_BODY, theme::INK_MUTED),
				);
			}
		}
		let bottom = panels.last().map_or(HEIGHT / 2.0, |panel| panel.bottom);
		let note = Rect::from_xywh(MARGIN, bottom + 30.0, self.width - 2.0 * MARGIN, 24.0);
		if let Some(index) = self.picked {
			self.text.draw(
				canvas,
				&format!("Opening {}…", self.games[index].0.name),
				note,
				Look::new(theme::TEXT_LEAD, theme::INK).center(),
			);
			self.said.set(true);
		} else if let Some(error) = &self.error {
			self.text.draw(
				canvas,
				error,
				note,
				Look::new(theme::TEXT_BODY, theme::DANGER_INK).center(),
			);
		}
	}

	fn animating(&self) -> bool {
		self.picked.is_some()
	}

	fn ambient_only(&self) -> bool {
		false
	}

	fn at_home(&self) -> bool {
		true
	}

	fn release_memory(&mut self) {
		self.text.forget_layers();
	}

	fn set_resizing(&mut self, on: bool) {
		self.text.set_passing(on);
	}

	fn mouse_moved(&mut self) {
		self.input.touch = false;
	}

	fn pointer_moved(&mut self, x: f32, y: f32) -> bool {
		let changed = self.input.moved(Point::new(x, y));
		if changed {
			self.keyed = None;
		}
		changed
	}

	fn pointer_gone(&mut self) {
		self.input.gone();
	}

	fn pointer_canceled(&mut self) {
		self.input.cancel_press();
		self.input.gone();
	}

	fn touched(&mut self, x: f32, y: f32) {
		self.input.touch = true;
		self.input.press(Point::new(x, y));
	}

	fn pressed(&mut self, x: f32, y: f32) {
		self.input.press(Point::new(x, y));
	}

	fn released(&mut self, x: f32, y: f32) {
		if let Some(index) = self.input.release(Point::new(x, y)) {
			self.pick(index);
		}
	}

	fn escape(&mut self) {}

	fn key(&mut self, key: Key) -> bool {
		let count = self.games.len();
		let lit = self.keyed.or(self.input.hover().copied());
		let at = lit.unwrap_or(0);
		match key {
			Key::Confirm => self.pick(at),
			Key::Left => self.keyed = Some((at + count - 1) % count),
			Key::Right => self.keyed = Some(if lit.is_some() { (at + 1) % count } else { 0 }),
			_ => return false,
		}
		true
	}

	fn add_art(&mut self, bytes: Vec<u8>) -> Result<usize, String> {
		self.art.push(bytes);
		Ok(0)
	}

	fn worker_ready(&mut self, on: bool) {
		self.worker = on;
	}
}
