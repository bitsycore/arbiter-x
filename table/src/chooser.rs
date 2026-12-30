//! The first screen of a build that holds several games: one panel a game, and the one
//! chosen takes the window (`Client::next`). A game may go back to it (`games::choice`). Its
//! About says what the program is built from.

use crate::text::Look;
use std::cell::Cell;
use std::rc::Rc;

use arbiter_x_kit::cols;
use arbiter_x_kit::draw::rounded;
use arbiter_x_kit::input::Input;
use arbiter_x_kit::layout::FILL;
use arbiter_x_kit::memo::{Memo, Scene};
use arbiter_x_kit::para::Set;
use arbiter_x_kit::ui::Style;
use arbiter_x_kit::widgets::Ui;
use skia_safe::{Canvas, Point, Rect};

use crate::client::{Client, Key};
use crate::design::{self, HEIGHT, is_compact};
use crate::games::Choices;
use crate::text::Text;
use crate::{theme, ui};

const PANEL_W: f32 = 400.0;
const PANEL_H: f32 = 170.0;
const GAP: f32 = 24.0;
const MARGIN: f32 = 24.0;
/// The words over the panels, and the line under them.
const HEAD_H: f32 = 150.0;
const FOOT_H: f32 = 60.0;
const ABOUT_W: f32 = 560.0;

/// What can be clicked here.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Hit {
	Game(usize),
	/// Shows what the program is built from.
	About,
	/// Puts that on the clipboard.
	Copy,
	Close,
	/// The panels, scrolled where the window is too low for them all.
	List,
	/// The About page's facts, scrolled the same.
	Facts,
}

/// What the layout and the words over it depend on: the canvas's size and the theme.
type Shape = (u32, u32, &'static str);

pub struct Chooser {
	text: Text,
	games: Choices,
	width: f32,
	height: f32,
	frame: Rect,
	/// What only a new size changes: the panels' boxes, and the words above them (their
	/// code runs once, not at every frame).
	boxes: Memo<Shape, Rc<Vec<Rect>>>,
	heading: Scene<Shape>,
	/// The pointer on the panels (the kit's input), and the panel the arrows went to.
	input: Input<Hit>,
	keyed: Option<usize>,
	/// The About panel is shown in place of the games.
	about: bool,
	/// What the last Copy said.
	copied: Option<&'static str>,
	/// The game being opened, once a frame has said so (opening one may take a moment).
	picked: Option<usize>,
	said: Cell<bool>,
	error: Option<String>,
	quit: bool,
	fullscreen: bool,
	/// The player switched full screen here: the game opens as the window is.
	switched: bool,
}

impl Chooser {
	pub fn new(games: Choices) -> Chooser {
		Chooser {
			text: Text::new(),
			games,
			width: 1600.0,
			height: HEIGHT,
			frame: Rect::from_wh(1600.0, HEIGHT),
			boxes: Memo::new(),
			heading: Scene::new(),
			input: Input::default(),
			keyed: None,
			about: false,
			copied: None,
			picked: None,
			said: Cell::new(false),
			error: None,
			quit: false,
			fullscreen: false,
			switched: false,
		}
	}

	/// In a window already full screen, or not.
	pub fn filling(mut self, fullscreen: bool) -> Chooser {
		self.fullscreen = fullscreen;
		self
	}

	fn pick(&mut self, index: usize) {
		if self.picked.is_none() && !self.about {
			self.picked = Some(index);
			self.said.set(false);
			self.error = None;
		}
	}

	fn act(&mut self, hit: Hit) {
		match hit {
			Hit::Game(index) => self.pick(index),
			Hit::About => {
				self.about = true;
				self.copied = None;
			}
			Hit::Copy => {
				let text = crate::about::report(&crate::about::sections());
				self.copied = Some(match crate::platform::clipboard::set(&text) {
					Ok(()) => "Copied",
					Err(_) => "The clipboard refused the text",
				});
			}
			Hit::Close => self.about = false,
			Hit::List | Hit::Facts => {}
		}
	}

	/// The arrows go to the game at `place`, which is brought into view.
	fn key_to(&mut self, place: usize) {
		self.keyed = Some(place);
		if let Some(panel) = self.panels().get(place) {
			let (top, bottom) = (panel.top - GAP, panel.bottom + GAP);
			self.input.reveal(&Hit::List, top, bottom);
		}
	}

	/// The About page: what the program is built from in a panel, Copy and Close under it.
	fn draw_about(&self, kit: &Ui<Hit>) {
		let sections = crate::about::sections();
		let width = (self.width - 2.0 * MARGIN).min(ABOUT_W);
		let foot = GAP + theme::BUTTON_H;
		let deep = crate::about::page_height(&sections, 0, "");
		let deep = deep.min(self.height - 2.0 * MARGIN - foot);
		let top = (self.height - deep - foot) / 2.0;
		let panel = Rect::from_xywh((self.width - width) / 2.0, top, width, deep);
		crate::about::page(kit, panel, &sections, Hit::Facts, &[], "");
		let row = Rect::from_xywh(panel.left, panel.bottom + GAP, width, theme::BUTTON_H);
		let [copy, close] = cols!(row, GAP; FILL, FILL);
		let label = self.copied.unwrap_or("Copy");
		kit.button(copy, label, Style::Normal, Hit::Copy);
		kit.button(close, "Close", Style::Normal, Hit::Close);
	}

	fn shape(&self) -> Shape {
		let look = theme::current().name;
		(self.width.to_bits(), self.height.to_bits(), look)
	}

	/// Each game's panel, kept until the canvas's size changes.
	fn panels(&self) -> Rc<Vec<Rect>> {
		self.boxes
			.get(self.shape(), || Rc::new(self.place_panels()))
	}

	/// Each game's panel: rows as even as they can be, or a column where the window is
	/// narrow. In the middle of the window, or from its top where they are taller (they
	/// scroll).
	fn place_panels(&self) -> Vec<Rect> {
		let count = self.games.len();
		let (width, most) = if is_compact(self.width) {
			((self.width - 2.0 * MARGIN).min(PANEL_W), 1)
		} else {
			let room = self.width - 2.0 * 16.0 + GAP;
			(PANEL_W, (room / (PANEL_W + GAP)) as usize)
		};
		let rows = count.div_ceil(most.max(1)).max(1);
		let across = count.div_ceil(rows).max(1);
		let deep = rows as f32 * (PANEL_H + GAP) - GAP;
		let top = ((self.height - HEAD_H - deep - FOOT_H) / 2.0).max(0.0) + HEAD_H;
		(0..count)
			.map(|index| {
				let (row, column) = (index / across, index % across);
				let here = across.min(count - row * across) as f32;
				let left = (self.width - here * (PANEL_W.min(width) + GAP) + GAP) / 2.0;
				Rect::from_xywh(
					left + column as f32 * (width + GAP),
					top + row as f32 * (PANEL_H + GAP),
					width,
					PANEL_H,
				)
			})
			.collect()
	}

	/// The name, the games and what is said under them.
	fn draw_games(&self, kit: &Ui<Hit>, canvas: &Canvas, panels: &[Rect]) {
		let top = panels.first().map_or(self.height / 2.0, |panel| panel.top);
		let words = Rect::from_xywh(0.0, top - HEAD_H, self.width, 90.0);
		self.heading.draw(canvas, words, self.shape(), |canvas| {
			self.text.draw(
				canvas,
				"AxTable",
				Rect::from_xywh(0.0, top - HEAD_H, self.width, 56.0),
				Look::new(theme::TEXT_HERO, theme::ink()).display().center(),
			);
			self.text.draw(
				canvas,
				"Choose a game",
				Rect::from_xywh(0.0, top - 84.0, self.width, 24.0),
				Look::new(theme::TEXT_LEAD, theme::ink_muted()).center(),
			);
		});
		for (index, ((game, _), rect)) in self.games.iter().zip(panels).enumerate() {
			let rect = *rect;
			if !kit.visible(rect) {
				// Not drawn, still where the keyboard finds it.
				kit.spot(rect, Hit::Game(index));
				continue;
			}
			ui::panel(canvas, rect, true);
			if self.picked.is_none() {
				let shape = rounded(rect, theme::RADIUS_PANEL);
				let lit = kit.spot(rect, Hit::Game(index)).hover || self.keyed == Some(index);
				ui::act_ring(canvas, shape, lit);
			}
			let inner = rect.with_inset((22.0, 0.0));
			self.text.draw(
				canvas,
				game.name,
				Rect::from_xywh(inner.left, rect.top + 28.0, inner.width(), 40.0),
				Look::new(theme::TEXT_DISPLAY, theme::ink()).display(),
			);
			let line = Rect::from_xywh(inner.left, rect.top + 84.0, inner.width(), 48.0);
			let set = Set::new(theme::TEXT_BODY, theme::ink_muted());
			self.text.wrap(canvas, game.line, line, &set.lines(2));
		}
		let bottom = panels
			.last()
			.map_or(self.height / 2.0, |panel| panel.bottom);
		let note = Rect::from_xywh(MARGIN, bottom + 30.0, self.width - 2.0 * MARGIN, 24.0);
		if let Some(index) = self.picked {
			self.text.draw(
				canvas,
				&format!("Opening {}…", self.games[index].0.name),
				note,
				Look::new(theme::TEXT_LEAD, theme::ink()).center(),
			);
			self.said.set(true);
		} else if let Some(error) = &self.error {
			self.text.draw(
				canvas,
				error,
				note,
				Look::new(theme::TEXT_BODY, theme::danger_ink()).center(),
			);
		}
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
		self.switched = true;
	}

	fn canvas(&self) -> design::Canvas {
		design::pages(1.0)
	}

	fn set_size(&mut self, width: f32, height: f32) {
		if (width, height) != (self.width, self.height) {
			self.width = width;
			self.height = height;
			self.frame = Rect::from_wh(width, height);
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
				crate::games::hand_over(client.as_mut());
				// The window stays full screen, or as the player just switched it.
				if (self.fullscreen || self.switched) && client.fullscreen() != self.fullscreen {
					client.toggle_fullscreen();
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
		self.input.tick() | self.picked.is_some()
	}

	fn draw(&self, canvas: &Canvas) {
		self.input.begin();
		let kit = Ui::new(canvas, &self.text, &self.input, self.frame);
		ui::background(&self.text, canvas, self.frame);
		if self.about {
			self.draw_about(&kit);
			return;
		}
		let panels = self.panels();
		let deep = panels.last().map_or(0.0, |panel| panel.bottom) + FOOT_H;
		let view = Rect::from_wh(self.width, self.height);
		kit.scroll(Hit::List, view, deep, |_| {
			self.draw_games(&kit, canvas, &panels);
		});
		if self.picked.is_none() {
			kit.chip(
				Rect::from_xywh(self.width - MARGIN - 84.0, MARGIN, 84.0, 30.0),
				"About",
				false,
				None,
				Hit::About,
			);
		}
	}

	fn animating(&self) -> bool {
		self.picked.is_some() || self.input.animating()
	}

	fn ambient_only(&self) -> bool {
		false
	}

	fn at_home(&self) -> bool {
		!self.about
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
		if let Some(hit) = self.input.release(Point::new(x, y)) {
			self.act(hit);
		}
	}

	fn wheel(&mut self, x: f32, y: f32, delta: f32) {
		self.input.wheel(Point::new(x, y), delta);
	}

	fn escape(&mut self) {
		self.about = false;
	}

	fn key(&mut self, key: Key) -> bool {
		let count = self.games.len();
		if self.about {
			return false;
		}
		let hover = match self.input.hover() {
			Some(Hit::Game(index)) => Some(*index),
			_ => None,
		};
		let lit = self.keyed.or(hover);
		let at = lit.unwrap_or(0);
		match key {
			Key::Confirm => self.pick(at),
			Key::Left => self.key_to((at + count - 1) % count),
			Key::Right => self.key_to(if lit.is_some() { (at + 1) % count } else { 0 }),
			_ => return false,
		}
		true
	}

	/// Kept for the game chosen (`games::told`).
	fn add_art(&mut self, _bytes: Vec<u8>) -> Result<usize, String> {
		Ok(0)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn what_only_a_size_changes_is_made_once_a_size() {
		let mut chooser = Chooser::new(Vec::new());
		// A page follows the window: a larger one gives it more canvas, not a larger picture.
		let small = crate::shot_png(&mut chooser, 1280, 720, (0.0, 0.0));
		assert_eq!((chooser.width, chooser.height), (1280.0, 720.0));
		crate::shot_png(&mut chooser, 1280, 720, (0.0, 0.0));
		assert_eq!((chooser.boxes.made(), chooser.heading.drawn()), (1, 1));
		let large = crate::shot_png(&mut chooser, 1920, 1080, (0.0, 0.0));
		assert_eq!((chooser.width, chooser.height), (1920.0, 1080.0));
		assert_eq!((chooser.boxes.made(), chooser.heading.drawn()), (2, 2));
		assert!(small.len() > 1000 && large.len() > 1000);
	}

	fn choices(count: usize) -> Choices {
		static GAME: crate::games::Game = crate::games::Game {
			id: "game",
			name: "Game",
			line: "A line that says what it is, long enough to need a second one here.",
		};
		let closed = || Err("closed".to_string());
		(0..count)
			.map(|_| (&GAME, Box::new(closed) as crate::games::Open))
			.collect()
	}

	/// Every game is in the window or a scroll away, never past its sides, and no two of them
	/// share a place.
	#[test]
	fn any_number_of_games_fits_every_window() {
		for count in 1..=7 {
			for (width, height) in [(1280, 900), (1280, 560), (2400, 900), (400, 800)] {
				let mut chooser = Chooser::new(choices(count));
				crate::shot_png(&mut chooser, width, height, (0.0, 0.0));
				let panels = chooser.panels();
				assert_eq!(panels.len(), count);
				for (place, panel) in panels.iter().enumerate() {
					assert!(panel.left >= 16.0 && panel.right <= chooser.width - 16.0);
					let others = &panels[place + 1..];
					assert!(!others.iter().any(|other| panel.intersects(other)));
				}
				for _ in 0..count {
					chooser.key(Key::Right);
				}
				while chooser.input.animating() {
					chooser.tick();
				}
				crate::shot_png(&mut chooser, width, height, (0.0, 0.0));
				let last = chooser
					.input
					.rect_of(&Hit::Game(count - 1))
					.expect("in view");
				assert!(
					last.height() >= PANEL_H - 1.0,
					"{count} at {width}: {last:?}"
				);
			}
		}
	}

	#[test]
	fn the_words_are_drawn_again_in_another_look() {
		static OTHER: theme::Theme = theme::Theme {
			name: "Other",
			..theme::MIDNIGHT_GOLD
		};
		let mut chooser = Chooser::new(choices(2));
		crate::shot_png(&mut chooser, 1280, 720, (0.0, 0.0));
		theme::set(&OTHER);
		crate::shot_png(&mut chooser, 1280, 720, (0.0, 0.0));
		theme::set(&theme::MIDNIGHT_GOLD);
		assert_eq!(chooser.heading.drawn(), 2);
	}

	#[test]
	fn a_browsers_back_closes_the_about_page_before_it_leaves() {
		let mut chooser = Chooser::new(choices(2));
		assert!(chooser.at_home());
		chooser.act(Hit::About);
		assert!(!chooser.at_home());
		// Its buttons are in reach whatever its height.
		for (width, height) in [(1280, 900), (1280, 560), (400, 700)] {
			crate::shot_png(&mut chooser, width, height, (0.0, 0.0));
			for hit in [Hit::Copy, Hit::Close] {
				let rect = chooser.input.rect_of(&hit).expect("in the window");
				assert!(rect.bottom <= chooser.height, "{hit:?} at {rect:?}");
			}
		}
		chooser.escape();
		assert!(chooser.at_home());
	}
}
