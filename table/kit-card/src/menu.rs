//! A small menu on the table: the answers of one place when a drop or a press there may mean
//! several things ("Play here", "Hide here"). The game gives the items and says what each
//! is called; the menu places itself by the pointer, inside the table. A menu may also open
//! beside a card (what a card on the table can do): it then never covers that card, and its
//! rows may be taller and drawn by the game (a cost, an effect, why a row cannot be used).

use std::time::Duration;

use arbiter_x_kit::text::Text;
use arbiter_x_kit::time::Instant;
use arbiter_x_kit::ui::{self, State, Style};
use arbiter_x_kit::{anim, draw, theme};
use skia_safe::{Canvas, Contains, Point, Rect};

/// The widest a menu is, and each row's height (its button is 4 less).
const WIDTH: f32 = 380.0;
const ROW: f32 = 32.0;

/// How far a menu stands from the card it opened beside.
const BESIDE: f32 = 14.0;

/// How long a menu takes to open, and how far it slides from what it is about.
const OPENING: Duration = Duration::from_millis(140);
const SLIDE: f32 = 12.0;

/// A menu opened at a point of the table, or beside a card.
#[derive(Debug, Clone)]
pub struct Menu<I> {
	pub at: Point,
	pub items: Vec<I>,
	/// The card it is about: the menu stands beside it and never covers it.
	pub beside: Option<Rect>,
	/// The height of each item's row (its button is 4 less).
	pub heights: Vec<f32>,
	/// When it opened: it slides out and fades in. `None` shows it at rest at once.
	pub opened: Option<Instant>,
}

impl<I> Menu<I> {
	/// A menu at the pointer.
	pub fn at(at: Point, items: Vec<I>) -> Self {
		Menu {
			at,
			heights: vec![ROW; items.len()],
			items,
			beside: None,
			opened: Some(Instant::now()),
		}
	}

	/// A menu beside `card`, each row as high as what the game draws in it needs.
	pub fn beside(card: Rect, items: Vec<I>, heights: Vec<f32>) -> Self {
		debug_assert_eq!(items.len(), heights.len());
		Menu {
			at: card.center(),
			items,
			beside: Some(card),
			heights,
			opened: Some(Instant::now()),
		}
	}

	/// How wide a menu's rows are on a table `width` wide.
	pub fn row_width(width: f32) -> f32 {
		WIDTH.min(width - 20.0)
	}

	/// Each item's row, on a table `width` by `height`: beside the point or the card, kept
	/// on the table.
	pub fn rows(&self, width: f32, height: f32) -> impl ExactSizeIterator<Item = Rect> + use<I> {
		let wide = Self::row_width(width);
		let total: f32 = self.heights.iter().sum();
		// The top wins where the menu is taller than the table.
		let middle = |y: f32| (y - total / 2.0).min(height - total - 10.0).max(10.0);
		let (left, top) = match self.beside {
			None => (
				(self.at.x + 10.0).min(width - wide - 10.0),
				middle(self.at.y),
			),
			// Right of the card, else left of it, else above or below it.
			Some(card) if card.right + BESIDE + wide <= width - 10.0 => {
				(card.right + BESIDE, middle(card.center_y()))
			}
			Some(card) if card.left - BESIDE - wide >= 10.0 => {
				(card.left - BESIDE - wide, middle(card.center_y()))
			}
			Some(card) => {
				let left = (card.center_x() - wide / 2.0)
					.min(width - wide - 10.0)
					.max(10.0);
				let above = card.top - BESIDE - total;
				if above >= 10.0 {
					(left, above)
				} else {
					(
						left,
						(card.bottom + BESIDE).min(height - total - 10.0).max(10.0),
					)
				}
			}
		};
		let mut y = top;
		self.heights.clone().into_iter().map(move |height| {
			let row = Rect::from_xywh(left, y, wide, height - 4.0);
			y += height;
			row
		})
	}

	/// The menu's frame, as drawn.
	pub fn frame(&self, width: f32, height: f32) -> Option<Rect> {
		let mut rows = self.rows(width, height);
		let first = rows.next()?;
		let last = rows.last().unwrap_or(first);
		Some(
			Rect::from_ltrb(first.left, first.top, last.right, last.bottom).with_outset((8.0, 8.0)),
		)
	}

	/// The row that holds the point: a host draws again when it changes.
	pub fn row_at(&self, point: Point, width: f32, height: f32) -> Option<usize> {
		self.rows(width, height)
			.position(|rect| rect.contains(point))
	}

	/// The item whose row holds the point.
	pub fn pick(&self, point: Point, width: f32, height: f32) -> Option<&I> {
		self.items.get(self.row_at(point, width, height)?)
	}

	/// Still opening: the host keeps drawing.
	pub fn opening(&self) -> bool {
		self.opened.is_some_and(|since| since.elapsed() < OPENING)
	}

	/// Draws `rows` as far as the menu has opened: sliding from its card or its point, and
	/// fading in.
	fn open(&self, canvas: &Canvas, (width, height): (f32, f32), rows: impl FnOnce()) {
		let (Some(since), Some(frame)) = (self.opened, self.frame(width, height)) else {
			return rows();
		};
		let t = anim::ease_out(anim::progress(since.elapsed(), OPENING));
		if t >= 1.0 {
			return rows();
		}
		let away = frame.center() - self.at;
		let back = SLIDE * (1.0 - t);
		let from = if frame.left >= self.at.x || frame.right <= self.at.x {
			Point::new(-back * away.x.signum(), 0.0)
		} else {
			Point::new(0.0, -back * away.y.signum())
		};
		canvas.save();
		canvas.translate(from);
		canvas.save_layer_alpha_f(frame.with_outset((24.0, 24.0)), t);
		rows();
		canvas.restore();
		canvas.restore();
	}

	/// The light of the row under the pointer, over its button.
	fn light(canvas: &Canvas, rect: Rect) {
		let shape = draw::rounded(rect, ui::button_radius(rect));
		arbiter_x_kit::draw::shape(canvas, shape, &draw::fill(theme::hover_fill()));
	}

	/// The menu: its frame and a button a row, lit under `pointer`.
	pub fn draw(
		&self,
		text: &Text,
		canvas: &Canvas,
		(width, height): (f32, f32),
		pointer: Option<Point>,
		label: impl Fn(&I) -> &str,
	) {
		self.open(canvas, (width, height), || {
			if let Some(frame) = self.frame(width, height) {
				ui::panel(canvas, frame, true);
			}
			for (rect, item) in self.rows(width, height).zip(&self.items) {
				let hover = pointer.is_some_and(|point| rect.contains(point));
				ui::button(
					text,
					canvas,
					rect,
					label(item),
					Style::Normal,
					State::hover(hover),
				);
				if hover {
					Self::light(canvas, rect);
				}
				ui::answer_mark(canvas, rect, hover);
			}
		});
	}
}

impl<I> Menu<I> {
	/// The menu with rows the game fills, with no panel behind them (the rows read by
	/// themselves beside their card): a button a row with no label, lit
	/// under `pointer` when `enabled` says the row can be picked; `content` then draws in each
	/// row (given whether it is lit).
	pub fn draw_rows(
		&self,
		text: &Text,
		canvas: &Canvas,
		(width, height): (f32, f32),
		pointer: Option<Point>,
		enabled: impl Fn(&I) -> bool,
		mut content: impl FnMut(&I, Rect, bool),
	) {
		self.open(canvas, (width, height), || {
			for (rect, item) in self.rows(width, height).zip(&self.items) {
				let on = enabled(item);
				let hover = on && pointer.is_some_and(|point| rect.contains(point));
				if !on {
					// A disabled button is see-through: the menu's own ground under it.
					ui::panel(canvas, rect, false);
				}
				ui::button(
					text,
					canvas,
					rect,
					"",
					Style::Normal,
					State {
						hover,
						disabled: !on,
						..State::default()
					},
				);
				if hover {
					Self::light(canvas, rect);
				}
				if on {
					ui::answer_mark(canvas, rect, hover);
				}
				content(item, rect, hover);
			}
		});
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_menu_stays_on_the_table_and_picks_its_rows() {
		let menu = Menu::at(Point::new(1590.0, 895.0), vec!["play", "hide", "move"]);
		let rows: Vec<Rect> = menu.rows(1600.0, 900.0).collect();
		assert_eq!(rows.len(), 3);
		assert!(
			rows.iter()
				.all(|row| row.right <= 1590.0 && row.bottom <= 890.0)
		);
		let second = rows[1].center();
		assert_eq!(menu.pick(second, 1600.0, 900.0), Some(&"hide"));
		assert_eq!(menu.pick(Point::new(5.0, 5.0), 1600.0, 900.0), None);
		assert_eq!(menu.row_at(second, 1600.0, 900.0), Some(1));
	}

	#[test]
	fn a_menu_opens_then_rests() {
		let mut menu = Menu::at(Point::new(50.0, 50.0), vec!["play"]);
		assert!(menu.opening());
		menu.opened = Instant::now().checked_sub(OPENING);
		assert!(!menu.opening());
		menu.opened = None;
		assert!(!menu.opening());
	}

	#[test]
	fn a_menu_beside_a_card_never_covers_it() {
		let table = Rect::from_wh(1600.0, 900.0);
		let cards = [
			Rect::from_xywh(700.0, 400.0, 90.0, 126.0),
			// No room at its right: the menu goes left.
			Rect::from_xywh(1480.0, 700.0, 90.0, 126.0),
			Rect::from_xywh(10.0, 10.0, 90.0, 126.0),
		];
		for card in cards {
			let menu = Menu::beside(card, vec!["one", "two", "three"], vec![44.0, 80.0, 44.0]);
			let frame = menu.frame(1600.0, 900.0).unwrap();
			assert!(!frame.intersects(card), "{frame:?} covers {card:?}");
			assert!(table.contains(frame), "{frame:?} leaves the table");
			let rows: Vec<Rect> = menu.rows(1600.0, 900.0).collect();
			// Each row has its own height, and none covers the next.
			assert_eq!(rows[0].height(), 40.0);
			assert_eq!(rows[1].height(), 76.0);
			assert_eq!(rows[2].top, rows[1].bottom + 4.0);
			assert_eq!(menu.pick(rows[2].center(), 1600.0, 900.0), Some(&"three"));
		}
		// A phone: no room on either side, the menu stands above or below the card.
		let card = Rect::from_xywh(150.0, 500.0, 90.0, 126.0);
		let menu = Menu::beside(card, vec!["one", "two"], vec![48.0; 2]);
		let frame = menu.frame(390.0, 844.0).unwrap();
		assert!(!frame.intersects(card));
		assert!(frame.bottom <= card.top);
	}
}
