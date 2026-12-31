//! Cards shown over the table: a popup of cards just revealed, which goes away by itself or
//! when the player acts, and comes back when asked ([`Peek`]), a pile opened to be read, its cards sized so that all of it fits, and the large card
//! beside the one pointed at. All give where each card goes; the game draws its faces there.

use std::time::Duration;

use arbiter_x_kit::draw;
use arbiter_x_kit::text::{Look, Text};
use arbiter_x_kit::theme;
use arbiter_x_kit::time::Instant;
use arbiter_x_kit::ui::{self, Within};
use skia_safe::{Canvas, Contains, Point, Rect};

// ==================
// MARK: A card to read
// ==================

/// Where a card of `size` is shown for what is at `anchor` (a card, or the pointer as an empty
/// rect): `gap` to its right, else to its left, on its middle, inside `room`.
pub fn beside(anchor: Rect, size: (f32, f32), gap: f32, room: Rect) -> Rect {
	let (width, height) = size;
	let left = if anchor.right + gap + width < room.right {
		anchor.right + gap
	} else {
		anchor.left - gap - width
	};
	let top = (anchor.center_y() - height / 2.0).within(room.top, room.bottom - height);
	Rect::from_xywh(left.max(room.left), top, width, height)
}

/// The same over `anchor`, centered on it, its foot `gap` above `top`.
pub fn above(anchor: Rect, top: f32, size: (f32, f32), gap: f32, room: Rect) -> Rect {
	let (width, height) = size;
	Rect::from_xywh(
		(anchor.center_x() - width / 2.0).within(room.left, room.right - width),
		(top - gap - height).max(room.top),
		width,
		height,
	)
}

// ==================
// MARK: Revealed cards
// ==================

/// How long a reveal fades at its end.
const FADE: Duration = Duration::from_millis(500);
/// The widest card of a strip, the narrowest before it takes another row, the gap between
/// two, the room under a card for what became of it, the most room a strip takes.
const STRIP_CARD_W: f32 = 120.0;
const STRIP_CARD_MIN_W: f32 = 84.0;
const STRIP_GAP: f32 = 10.0;
const STRIP_CAPTION: f32 = 26.0;
const STRIP_ROOM: f32 = 900.0;
/// The narrowest strip, and its eye's button.
const STRIP_MIN_W: f32 = 320.0;
const EYE: (f32, f32) = (40.0, 32.0);

/// Whether the popup of a reveal is open: for a time, until it is put away, or brought back by
/// the player, until it is put away again.
#[derive(Debug, Clone, Copy)]
pub struct Peek {
	pub since: Instant,
	time: Duration,
	/// What the player did with it, once they did.
	chosen: Option<bool>,
}

impl Peek {
	/// Open since `since`, for `time`.
	pub fn new(since: Instant, time: Duration) -> Peek {
		Peek {
			since,
			time,
			chosen: None,
		}
	}

	/// Puts it away: the player acts, or has read it.
	pub fn away(&mut self) {
		self.chosen = Some(false);
	}

	/// Opens it again.
	pub fn back(&mut self) {
		self.chosen = Some(true);
	}

	pub fn open(&self) -> bool {
		self.chosen
			.unwrap_or_else(|| self.since.elapsed() < self.time)
	}

	/// It is to go away by itself.
	pub fn passing(&self) -> bool {
		self.chosen.is_none() && self.open()
	}

	/// How visible it is: less in its last half second.
	pub fn alpha(&self) -> f32 {
		if self.chosen.is_some() {
			return 1.0;
		}
		let left = self.time.saturating_sub(self.since.elapsed());
		(left.as_secs_f32() / FADE.as_secs_f32()).min(1.0)
	}

	/// As if `by` had passed (tests).
	pub fn age(&mut self, by: Duration) {
		self.since -= by;
	}
}

/// A strip of revealed cards: its panel and each card's place.
pub struct Strip {
	pub panel: Rect,
	/// The button that puts it away.
	pub eye: Rect,
	pub cards: Vec<Rect>,
	/// How visible it is (0 to 1): less in its last half second.
	pub alpha: f32,
}

/// The strip of `count` cards of `ratio` (width over height) centered on `center` in a
/// window `width` wide: one row while its cards stay readable, more rows in a narrow window.
/// None once it is away, or empty.
pub fn strip(center: Point, width: f32, count: usize, ratio: f32, peek: &Peek) -> Option<Strip> {
	if !peek.open() || count == 0 {
		return None;
	}
	let room = (width - 60.0).min(STRIP_ROOM);
	// As many cards a row as stay readable, then the rows shared evenly.
	let fit = (((room + STRIP_GAP) / (STRIP_CARD_MIN_W + STRIP_GAP)).floor() as usize).max(1);
	let rows = count.div_ceil(fit);
	let columns = count.div_ceil(rows);
	let across = columns as f32;
	let card_w = ((room - STRIP_GAP * (across - 1.0)) / across).min(STRIP_CARD_W);
	let card_h = card_w / ratio;
	let row_w = card_w * across + STRIP_GAP * (across - 1.0);
	let row_h = card_h + STRIP_CAPTION;
	// Room for its title beside the eye.
	let wide = (row_w + 40.0).max(STRIP_MIN_W);
	let height = rows as f32 * row_h + STRIP_GAP * (rows as f32 - 1.0) + 70.0;
	let panel = Rect::from_xywh(center.x - wide / 2.0, center.y - height / 2.0, wide, height);
	let top = panel.top + 48.0;
	let eye = Rect::from_xywh(panel.right - 8.0 - EYE.0, panel.top + 8.0, EYE.0, EYE.1);
	Some(Strip {
		panel,
		eye,
		cards: (0..count)
			.map(|index| {
				let (column, row) = (index % columns, index / columns);
				// A last row with fewer cards stands in the middle.
				let in_row = if row + 1 == rows {
					count - row * columns
				} else {
					columns
				} as f32;
				let left = center.x - (card_w * in_row + STRIP_GAP * (in_row - 1.0)) / 2.0;
				Rect::from_xywh(
					left + column as f32 * (card_w + STRIP_GAP),
					top + row as f32 * (row_h + STRIP_GAP),
					card_w,
					card_h,
				)
			})
			.collect(),
		alpha: peek.alpha(),
	})
}

impl Strip {
	/// Draws the panel, its title and its eye crossed out (lit when `pointer` is on it),
	/// fading with the strip. The game takes the press: on the eye or anywhere on the panel. What is drawn after it fades
	/// too, until `canvas.restore()`: the caller's, once the cards are drawn.
	pub fn begin(&self, painter: &Text, canvas: &Canvas, title: &str, pointer: Option<Point>) {
		draw::fade(canvas, self.panel.with_outset((48.0, 48.0)), self.alpha);
		ui::panel(canvas, self.panel, true);
		painter.draw(
			canvas,
			title,
			Rect::from_xywh(
				self.panel.left + 20.0,
				self.panel.top + 10.0,
				self.eye.left - self.panel.left - 28.0,
				28.0,
			),
			Look::new(theme::TEXT_HEADING, theme::ink()).display(),
		);
		let ink = if pointer.is_some_and(|point| self.eye.contains(point)) {
			theme::ink()
		} else {
			theme::ink_muted()
		};
		ui::eye_icon(canvas, self.eye.center(), 20.0, ink, true);
	}

	/// What became of the card at `rect`, under it (ivory: the accent is for what can be
	/// acted on).
	pub fn caption(painter: &Text, canvas: &Canvas, rect: Rect, caption: &str) {
		painter.draw(
			canvas,
			&caption.to_uppercase(),
			Rect::from_xywh(rect.left - 4.0, rect.bottom + 6.0, rect.width() + 8.0, 18.0),
			Look::new(theme::TEXT_S, theme::ink()).bold().center(),
		);
	}
}

// ==================
// MARK: An open pile
// ==================

/// The widest and the narrowest card of an open pile, and the gap between two.
const PILE_CARD_W: f32 = 110.0;
const PILE_CARD_MIN_W: f32 = 34.0;
const PILE_GAP: f32 = 8.0;
/// A section's title and the room it takes.
const SECTION_H: f32 = 34.0;

/// An open pile: where each part is drawn.
pub struct Opened {
	pub panel: Rect,
	/// The close button, at the panel's top right.
	pub close: Rect,
	pub title: Rect,
	/// Each section's title ("Trash · 4") and its cards' places, in the order given.
	pub sections: Vec<(Rect, String, Vec<Rect>)>,
}

/// Lays `sections` (a name and how many cards each) out in `panel`, the cards of `ratio`
/// (width over height) the largest with which every section fits.
pub fn opened(panel: Rect, sections: &[(&str, usize)], ratio: f32) -> Opened {
	let inner = panel.width() - 40.0;
	let room = panel.height() - 60.0 - sections.len() as f32 * SECTION_H;
	let columns_of = |card_w: f32| ((inner + PILE_GAP) / (card_w + PILE_GAP)).floor().max(1.0);
	let rows_of = |card_w: f32, count: usize| count.div_ceil(columns_of(card_w) as usize).max(1);
	let mut card_w = PILE_CARD_W;
	while card_w > PILE_CARD_MIN_W {
		let card_h = card_w / ratio;
		let height: f32 = sections
			.iter()
			.map(|(_, count)| rows_of(card_w, *count) as f32 * (card_h + PILE_GAP))
			.sum();
		if height <= room {
			break;
		}
		card_w -= 4.0;
	}
	let card_h = card_w / ratio;
	let columns = columns_of(card_w) as usize;
	let mut y = panel.top + 56.0;
	let mut laid = Vec::new();
	for (name, count) in sections {
		let title = Rect::from_xywh(panel.left + 20.0, y, inner, 26.0);
		let label = if *count == 0 {
			format!("{name} · empty")
		} else {
			format!("{name} · {count}")
		};
		y += SECTION_H;
		let cards = (0..*count)
			.map(|index| {
				let (column, row) = (index % columns, index / columns);
				Rect::from_xywh(
					panel.left + 20.0 + column as f32 * (card_w + PILE_GAP),
					y + row as f32 * (card_h + PILE_GAP),
					card_w,
					card_h,
				)
			})
			.collect();
		y += rows_of(card_w, *count) as f32 * (card_h + PILE_GAP);
		laid.push((title, label, cards));
	}
	Opened {
		panel,
		close: Rect::from_xywh(panel.right - 50.0, panel.top + 6.0, 44.0, 44.0),
		title: Rect::from_xywh(
			panel.left + 20.0,
			panel.top + 14.0,
			panel.width() - 80.0,
			28.0,
		),
		sections: laid,
	}
}

impl Opened {
	/// Draws the scrim over the table, the panel, its title and the sections' titles. The
	/// close button and the cards are the caller's (they are what a click answers).
	pub fn draw(&self, painter: &Text, canvas: &Canvas, title: &str) {
		canvas.draw_rect(
			Rect::from_xywh(-2000.0, -2000.0, 6000.0, 6000.0),
			&draw::fill(theme::scrim()),
		);
		ui::panel(canvas, self.panel, true);
		painter.draw(
			canvas,
			title,
			self.title,
			Look::new(theme::TEXT_HEADING, theme::ink()).display(),
		);
		for (rect, text, _) in &self.sections {
			painter.draw(
				canvas,
				text,
				*rect,
				Look::new(theme::TYPE_BODY, theme::ink_muted()).bold(),
			);
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_large_card_stays_in_its_room_and_off_what_it_is_of() {
		let room = Rect::from_ltrb(8.0, 8.0, 1000.0, 892.0);
		let size = (300.0, 420.0);
		let small = |left: f32, top: f32| Rect::from_xywh(left, top, 80.0, 112.0);
		let right = beside(small(100.0, 400.0), size, 16.0, room);
		assert_eq!((right.left, right.center_y()), (196.0, 456.0));
		// No room at the right: at the left. Near an edge: moved into the room.
		assert_eq!(beside(small(800.0, 400.0), size, 16.0, room).right, 784.0);
		assert_eq!(beside(small(100.0, 0.0), size, 16.0, room).top, 8.0);
		assert_eq!(beside(small(100.0, 800.0), size, 16.0, room).bottom, 892.0);
		// A room too narrow for both sides keeps its left edge.
		let narrow = Rect::from_ltrb(8.0, 8.0, 340.0, 892.0);
		assert_eq!(beside(small(100.0, 400.0), size, 16.0, narrow).left, 8.0);
		let over = above(small(500.0, 700.0), 700.0, size, 12.0, room);
		assert_eq!((over.center_x(), over.bottom), (540.0, 688.0));
		assert_eq!(above(small(8.0, 700.0), 700.0, size, 12.0, room).left, 8.0);
		assert_eq!(above(small(8.0, 100.0), 100.0, size, 12.0, room).top, 8.0);
	}

	#[test]
	fn a_reveal_goes_away_and_comes_back() {
		let peek = |elapsed| {
			let mut peek = Peek::new(Instant::now(), Duration::from_secs(4));
			peek.age(Duration::from_millis(elapsed));
			peek
		};
		let at = |peek: &Peek| strip(Point::new(500.0, 400.0), 1000.0, 3, 0.7, peek);
		let whole = at(&peek(0)).unwrap();
		assert_eq!((whole.alpha, whole.cards.len()), (1.0, 3));
		assert!((whole.panel.center_x() - 500.0).abs() < 0.01);
		assert!(whole.panel.contains(whole.eye));
		assert!((at(&peek(3750)).unwrap().alpha - 0.5).abs() < 0.01);
		let mut over = peek(4000);
		assert!(at(&over).is_none() && !over.passing());
		over.back();
		assert_eq!(at(&over).unwrap().alpha, 1.0, "it stays until put away");
		assert!(!over.passing());
		let mut read = peek(1000);
		assert!(read.passing());
		read.away();
		assert!(at(&read).is_none());
		assert!(strip(Point::default(), 1000.0, 0, 0.7, &peek(0)).is_none());
	}

	#[test]
	fn a_strip_takes_rows_in_a_narrow_window() {
		let at = |width, count| {
			strip(
				Point::new(width / 2.0, 400.0),
				width,
				count,
				0.7,
				&Peek::new(Instant::now(), Duration::from_secs(4)),
			)
			.unwrap()
		};
		// A wide window: one row.
		let wide = at(1600.0, 7);
		assert!(wide.cards.iter().all(|card| card.top == wide.cards[0].top));
		// A phone: seven cards in rows, none narrower than the least, all inside the panel.
		let phone = at(420.0, 7);
		assert!(
			phone
				.cards
				.iter()
				.all(|card| card.width() >= STRIP_CARD_MIN_W)
		);
		assert!(phone.cards.last().unwrap().top > phone.cards[0].top);
		assert!(
			phone
				.cards
				.iter()
				.all(|card| card.left >= phone.panel.left && card.right <= phone.panel.right)
		);
		assert!(phone.cards.last().unwrap().bottom + STRIP_CAPTION <= phone.panel.bottom);
	}

	#[test]
	fn an_open_pile_fits_its_panel() {
		let panel = Rect::from_xywh(0.0, 0.0, 760.0, 720.0);
		let few = opened(panel, &[("Trash", 4), ("Banished", 0)], 0.7);
		assert_eq!(few.sections[0].1, "Trash · 4");
		assert_eq!(few.sections[1].1, "Banished · empty");
		assert_eq!(few.sections[0].2[0].width(), PILE_CARD_W);
		// Many cards: smaller, and the last one still inside the panel.
		let many = opened(panel, &[("Trash", 60), ("Banished", 20)], 0.7);
		let last = many.sections[1].2.last().unwrap();
		assert!(last.width() < PILE_CARD_W);
		assert!(last.bottom <= panel.bottom);
	}
}
