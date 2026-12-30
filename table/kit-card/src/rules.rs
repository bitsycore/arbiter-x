//! A card's rules text: its words, with each keyword as a small tag in its color. A game cuts
//! its text into [`Piece`]s; [`Rules`] lays them out to a width, and [`Flow`] in the room a card
//! has for them, around the mark in its corner: what does not fit is cut between two lines, and
//! can be read from a later one.

use std::cell::Cell;
use std::rc::Rc;

use arbiter_x_kit::draw::{fill, rounded, shape};
use arbiter_x_kit::para::{Para, Run, Set};
use arbiter_x_kit::text::Text;
use skia_safe::{Canvas, Color, Point, Rect};

/// A stretch of a rules text.
#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
	Plain(String),
	Strong(String),
	/// A keyword: a word that is never cut in two, on its ground.
	Tag {
		word: String,
		ground: Color,
		ink: Color,
	},
}

impl Piece {
	/// The words as they are laid out.
	fn laid(&self) -> String {
		match self {
			Piece::Plain(words) | Piece::Strong(words) => words.clone(),
			Piece::Tag { word, .. } => {
				let whole = word.replace(' ', "\u{A0}");
				format!("{ROOM}{whole}{ROOM}")
			}
		}
	}
}

/// `pieces` in two, before and from byte `at` of their words as laid out; a tag is not cut.
fn split(pieces: &[Piece], at: usize) -> (Vec<Piece>, Vec<Piece>) {
	let (mut before, mut after) = (Vec::new(), Vec::new());
	let mut from = 0;
	for piece in pieces {
		let end = from + piece.laid().len();
		if end <= at {
			before.push(piece.clone());
		} else if from >= at {
			after.push(piece.clone());
		} else {
			let halves = |words: &str| {
				let (one, two) = words.split_at(at - from);
				(one.to_string(), two.to_string())
			};
			match piece {
				Piece::Plain(words) => {
					let (one, two) = halves(words);
					before.push(Piece::Plain(one));
					after.push(Piece::Plain(two));
				}
				Piece::Strong(words) => {
					let (one, two) = halves(words);
					before.push(Piece::Strong(one));
					after.push(Piece::Strong(two));
				}
				Piece::Tag { .. } => after.push(piece.clone()),
			}
		}
		from = end;
	}
	(before, after)
}

/// The room on each side of a tag's word: a space no line breaks at.
const ROOM: char = '\u{A0}';

/// A rules text laid out to a width.
pub struct Rules {
	para: Rc<Para>,
	/// Each tag's box and ground.
	tags: Vec<(Rect, Color)>,
	size: f32,
}

impl Rules {
	/// `pieces` laid out to `width`, as `set` says.
	pub fn lay(text: &Text, pieces: &[Piece], width: f32, set: &Set) -> Rules {
		let words: Vec<String> = pieces.iter().map(Piece::laid).collect();
		let runs: Vec<Run> = (pieces.iter().zip(&words))
			.map(|(piece, words)| match piece {
				Piece::Plain(_) => Run::plain(words),
				Piece::Strong(_) => Run::bold(words),
				Piece::Tag { ink, .. } => Run::bold(words).colored(*ink),
			})
			.collect();
		let para = text.paragraph(&runs, width, set);
		let mut tags = Vec::new();
		let mut at = 0;
		for (piece, words) in pieces.iter().zip(&words) {
			let end = at + words.len();
			if let Piece::Tag { ground, .. } = piece {
				tags.extend(
					para.boxes(at..end)
						.into_iter()
						.map(|found| (found, *ground)),
				);
			}
			at = end;
		}
		Rules {
			para,
			tags,
			size: set.size,
		}
	}

	pub fn height(&self) -> f32 {
		self.para.height()
	}

	fn lines(&self) -> usize {
		self.para.lines()
	}

	/// The height of one line: they are all the same.
	fn line(&self) -> f32 {
		self.height() / self.lines().max(1) as f32
	}

	/// Where line `line` starts, in bytes of the words as laid out.
	fn start_of(&self, line: usize) -> usize {
		let middle = self.line() * (line as f32 + 0.5);
		self.para.index_at(Point::new(0.0, middle))
	}

	/// Draws it with its top left corner at `at`.
	pub fn draw(&self, canvas: &Canvas, at: Point) {
		let high = self.size * 1.16;
		for (found, ground) in &self.tags {
			let place = Rect::from_xywh(
				at.x + found.left,
				at.y + found.center_y() - high / 2.0,
				found.width(),
				high,
			);
			shape(canvas, rounded(place, self.size * 0.2), &fill(*ground));
		}
		self.para.draw(canvas, at);
	}
}

/// The room a card has for its text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
	pub width: f32,
	pub height: f32,
	/// The width and the height of what stands in its bottom right corner; the lines beside it
	/// are shorter.
	pub corner: (f32, f32),
}

/// A rules text in the room of a card.
pub struct Flow {
	/// The lines above the corner's mark, then those beside it, each with its top.
	parts: Vec<(Rules, f32)>,
	/// The height of the lines shown.
	shown: f32,
	size: f32,
	/// The line it starts from: the one asked, or the last from which the room is full.
	pub from: usize,
	/// Lines are left out under the last one shown.
	pub more: bool,
}

impl Flow {
	/// `pieces` in `room`, from line `from`.
	pub fn lay(text: &Text, pieces: &[Piece], room: Room, set: &Set, from: usize) -> Flow {
		let whole = Rules::lay(text, pieces, room.width, set);
		let from = from.min(whole.lines().saturating_sub(1));
		let mut flow = Flow::starting(text, &whole, pieces, room, set, from);
		// No further than what fills the room.
		while !flow.more && flow.from > 0 {
			let before = Flow::starting(text, &whole, pieces, room, set, flow.from - 1);
			if before.more {
				break;
			}
			flow = before;
		}
		flow
	}

	fn starting(
		text: &Text,
		whole: &Rules,
		pieces: &[Piece],
		room: Room,
		set: &Set,
		from: usize,
	) -> Flow {
		let line = whole.line();
		let count = |height: f32| ((height + 0.5) / line).floor().max(0.0) as usize;
		let most = count(room.height).max(1);
		let (wide, high) = room.corner;
		let above = if high > 0.0 {
			count(room.height - high).min(most)
		} else {
			most
		};
		let rest = if from == 0 {
			pieces.to_vec()
		} else {
			split(pieces, whole.start_of(from)).1
		};
		let first = Rules::lay(text, &rest, room.width, set);
		let mut lines = first.lines();
		let mut parts = Vec::new();
		if lines <= above || high <= 0.0 {
			parts.push((first, 0.0));
		} else {
			let mut beside = rest;
			if above > 0 {
				let (top, under) = split(&beside, first.start_of(above));
				parts.push((Rules::lay(text, &top, room.width, set), 0.0));
				beside = under;
			}
			let beside = Rules::lay(text, &beside, room.width - wide, set);
			lines = above + beside.lines();
			parts.push((beside, above as f32 * line));
		}
		Flow {
			parts,
			shown: lines.min(most) as f32 * line,
			size: set.size,
			from,
			more: lines > most,
		}
	}

	/// Draws it with its top left corner at `at`, `width` wide; three dots of `ink` stand for
	/// what is left out, under it and over it.
	pub fn draw(&self, canvas: &Canvas, at: Point, width: f32, ink: Color) {
		canvas.save();
		let shown = Rect::from_xywh(at.x, at.y, width, self.shown);
		canvas.clip_rect(shown, None, true);
		for (rules, top) in &self.parts {
			rules.draw(canvas, Point::new(at.x, at.y + top));
		}
		canvas.restore();
		let dot = (self.size * 0.09).max(0.7);
		let dots = |y: f32| {
			for step in [-1.0, 0.0, 1.0] {
				let center = Point::new(shown.center_x() + step * dot * 3.5, y);
				canvas.draw_circle(center, dot, &fill(ink));
			}
		};
		if self.more {
			dots(shown.bottom + self.size * 0.12);
		}
		if self.from > 0 {
			dots(shown.top - self.size * 0.12);
		}
	}
}

/// The card whose text the wheel scrolled, and the line it is shown from: one card at a time.
/// `K` names a card on the table.
pub struct Scrolled<K>(Cell<Option<(K, usize)>>);

impl<K> Default for Scrolled<K> {
	fn default() -> Self {
		Scrolled(Cell::new(None))
	}
}

impl<K: Copy + PartialEq> Scrolled<K> {
	/// The line the text of `card` is shown from.
	pub fn line(&self, card: K) -> usize {
		let line = self.0.get().filter(|(of, _)| *of == card);
		line.map_or(0, |(_, line)| line)
	}

	/// The wheel turned over `card`: a line a notch, down for a negative `delta`.
	pub fn wheel(&self, card: K, delta: f32) {
		let line = self.line(card);
		let line = if delta < 0.0 {
			line + 1
		} else if delta > 0.0 {
			line.saturating_sub(1)
		} else {
			line
		};
		self.0.set(Some((card, line)));
	}

	/// The text of `card` was drawn, and could start no further than `line` ([`Flow::from`]):
	/// the wheel goes back from there at once.
	pub fn reached(&self, card: K, line: usize) {
		if self.line(card) > line {
			self.0.set(Some((card, line)));
		}
	}

	pub fn clear(&self) {
		self.0.set(None);
	}
}

#[cfg(test)]
mod tests {
	use skia_safe::Contains;

	use super::*;

	#[test]
	fn a_tag_is_whole_and_on_the_line_of_its_word() {
		let text = Text::new();
		let tag = |word: &str| Piece::Tag {
			word: word.into(),
			ground: Color::RED,
			ink: Color::BLACK,
		};
		let pieces = [
			Piece::Plain("Some words before it, then ".into()),
			tag("TWO WORDS"),
			Piece::Plain(" and more after".into()),
		];
		let set = Set::new(10.0, Color::WHITE);
		for width in [400.0, 150.0, 120.0, 90.0] {
			let rules = Rules::lay(&text, &pieces, width, &set);
			assert_eq!(rules.tags.len(), 1, "cut in two at {width}");
			let (place, _) = rules.tags[0];
			assert!(
				place.left >= -0.5 && place.right <= width + 0.5,
				"{place:?}"
			);
			let line = Rect::from_wh(width, rules.height());
			assert!(line.contains(place.center()));
		}
	}

	#[test]
	fn the_wheel_scrolls_one_card_and_stops_at_its_last_lines() {
		let scrolled = Scrolled::default();
		for _ in 0..9 {
			scrolled.wheel(1, -0.5);
		}
		assert_eq!((scrolled.line(1), scrolled.line(2)), (9, 0));
		scrolled.reached(2, 0);
		scrolled.reached(1, 4);
		scrolled.wheel(1, 1.0);
		assert_eq!(scrolled.line(1), 3);
		scrolled.wheel(2, 1.0);
		assert_eq!((scrolled.line(1), scrolled.line(2)), (0, 0));
		scrolled.wheel(2, -1.0);
		scrolled.clear();
		assert_eq!(scrolled.line(2), 0);
	}

	const WORDS: &str = "one two three four five six seven eight nine ten eleven twelve \
		thirteen fourteen fifteen sixteen seventeen eighteen nineteen twenty";

	fn words(flow: &Flow) -> String {
		(flow.parts.iter())
			.map(|(rules, _)| rules.para.text())
			.collect()
	}

	#[test]
	fn a_text_goes_around_the_corner_and_loses_no_word() {
		let text = Text::new();
		let pieces = [Piece::Plain(WORDS.into())];
		let set = Set::new(10.0, Color::WHITE);
		let room = Room {
			width: 120.0,
			height: 200.0,
			corner: (40.0, 170.0),
		};
		let flow = Flow::lay(&text, &pieces, room, &set, 0);
		assert!(!flow.more);
		assert_eq!(flow.parts.len(), 2);
		assert!(flow.parts[1].0.para.width() <= 80.0);
		assert_eq!(words(&flow), WORDS);
	}

	#[test]
	fn a_long_text_is_cut_and_read_from_a_later_line() {
		let text = Text::new();
		let pieces = [Piece::Plain(WORDS.into())];
		let set = Set::new(10.0, Color::WHITE);
		for corner in [(0.0, 0.0), (40.0, 20.0)] {
			let room = Room {
				width: 120.0,
				height: 45.0,
				corner,
			};
			let flow = |from| Flow::lay(&text, &pieces, room, &set, from);
			let first = flow(0);
			assert!(first.more && first.from == 0 && first.shown <= room.height + 0.5);
			let second = flow(1);
			assert_eq!(second.from, 1);
			assert!(words(&first).ends_with(&words(&second)));
			// Past the end: the last lines, and the room still full.
			let last = flow(99);
			assert!(!last.more && last.from > 1);
			assert!(flow(last.from - 1).more);
			assert!(words(&last).ends_with("twenty"));
		}
	}
}
