//! What happened, as a list in a rail: a pill on a hairline where a turn begins, a mark in the
//! gutter at what matters, and before each card's name a small card, both of which show the
//! card when they are pointed at. A long line wraps on the rows it needs, all of one height;
//! [`Heights`] keeps them, so a long log is not laid out again at every frame.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use arbiter_x_kit::cache::{Hashed, key_of};
use arbiter_x_kit::draw::{fill, rounded, shape, stroke, with_alpha};
use arbiter_x_kit::para::{Para, Run, Set};
use arbiter_x_kit::text::{Face, Look, Text};
use arbiter_x_kit::{theme, ui};
use skia_safe::{Canvas, Color, Path, Point, Rect};

/// What a line is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
	/// A turn begins: its words in a pill, filled with `color` or outlined with it.
	Turn { color: Color, filled: bool },
	/// Said in passing: small and faint.
	Detail,
	/// Something done.
	Plain,
	/// What changes the game: in bold.
	Strong,
	/// The game's end: large, in the accent's color.
	Win,
}

/// What stands in the gutter beside a line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mark {
	None,
	Dot(Color),
	Ring(Color),
	/// Something scored.
	Diamond(Color),
	/// Something lost.
	Cross(Color),
	/// A fight: two crossed blades.
	Blades(Color),
	/// The game was taken back.
	Back(Color),
}

/// A line of the log.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line<'a> {
	pub text: &'a str,
	/// The parts of the text that name a card, each with the card's key, in their order.
	pub links: &'a [(Range<usize>, String)],
	pub kind: Kind,
	pub mark: Mark,
	/// The words' color; none: muted, and in the theme's ink once lit.
	pub ink: Option<Color>,
}

/// Whether a line stands out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lit {
	No,
	/// The newest one.
	New,
	/// The one pointed at.
	Pointed,
}

/// The small card drawn before each card's name: its width over its height, and how it is
/// drawn from the card's key.
pub struct Thumb<'a> {
	pub ratio: f32,
	pub draw: &'a dyn Fn(Rect, &str),
}

const GUTTER: f32 = 14.0;
const ROW: f32 = 16.0;
const WIN_ROW: f32 = 22.0;
const TURN_H: f32 = 30.0;
const PILL_H: f32 = 18.0;
/// The middle of a turn's pill under its line's top.
const PILL_AT: f32 = 16.0;
/// How much higher than its row a line's words are drawn, to stand on the row's middle.
const RISE: f32 = 1.0;
/// The room of a small card before its card's name: spaces that keep it on the name's row.
const ROOM: &str = "\u{A0}\u{A0}\u{A0}\u{A0}";

fn row(kind: Kind) -> f32 {
	match kind {
		Kind::Win => WIN_ROW,
		_ => ROW,
	}
}

fn face(kind: Kind) -> Face {
	Face::of(matches!(kind, Kind::Strong | Kind::Win))
}

fn size(kind: Kind) -> f32 {
	match kind {
		Kind::Detail => theme::TEXT_S,
		Kind::Win => theme::TEXT_STRONG,
		_ => theme::TEXT_HELP,
	}
}

fn ink(line: &Line, lit: Lit) -> Color {
	match (line.ink, line.kind) {
		(Some(ink), _) => ink,
		(None, Kind::Detail) => with_alpha(theme::ink_muted(), 0.75),
		(None, Kind::Win) => theme::accent(),
		(None, _) if lit == Lit::No => theme::ink_muted(),
		(None, _) => theme::ink(),
	}
}

/// A line's text with the room of a small card before each name, and where the names are then.
fn spaced(line: &Line) -> (String, Vec<Range<usize>>) {
	let mut text = String::with_capacity(line.text.len() + line.links.len() * ROOM.len());
	let mut names = Vec::with_capacity(line.links.len());
	let mut at = 0;
	for (range, _) in line.links {
		text.push_str(&line.text[at..range.start]);
		text.push_str(ROOM);
		let start = text.len();
		text.push_str(&line.text[range.clone()]);
		names.push(start..text.len());
		at = range.end;
	}
	text.push_str(&line.text[at..]);
	(text, names)
}

/// A line's words laid out in a log `width` wide, and where its names are in them.
fn lay(text: &Text, line: &Line, width: f32, color: Color) -> (Rc<Para>, Vec<Range<usize>>) {
	let (words, names) = spaced(line);
	let size = size(line.kind);
	let set = Set {
		leading: row(line.kind) / size,
		..Set::new(size, color)
	};
	let run = Run {
		text: &words,
		face: face(line.kind),
		color: None,
	};
	(text.paragraph(&[run], width - GUTTER, &set), names)
}

/// A line's height in a log `width` wide.
pub fn height(text: &Text, line: &Line, width: f32) -> f32 {
	if let Kind::Turn { .. } = line.kind {
		return TURN_H;
	}
	let (para, _) = lay(text, line, width, ink(line, Lit::No));
	para.lines().max(1) as f32 * row(line.kind)
}

/// The heights of a log's lines, kept from one frame to the next by what each line says: only
/// a line not seen before is laid out.
#[derive(Default)]
pub struct Heights {
	/// Each height, and the last time it was asked.
	kept: RefCell<(Hashed<(f32, u64)>, u64)>,
}

impl Heights {
	/// The height of each of `lines` in a log `width` wide.
	pub fn of(&self, text: &Text, lines: &[Line], width: f32) -> Vec<f32> {
		let (kept, clock) = &mut *self.kept.borrow_mut();
		*clock += 1;
		let heights = lines.iter().map(|line| {
			let sizes = (size(line.kind).to_bits(), width.to_bits());
			let starts = line.links.iter().map(|(range, _)| range.start);
			let turn = matches!(line.kind, Kind::Turn { .. });
			let face = face(line.kind) as u8;
			let key = key_of((line.text, starts.collect::<Vec<_>>(), sizes, turn, face));
			let (high, asked) = kept
				.entry(key)
				.or_insert_with(|| (height(text, line, width), 0));
			*asked = *clock;
			*high
		});
		let heights = heights.collect();
		// What left the log, or was of another width, goes once there is much of it.
		if kept.len() > 2 * lines.len() + 64 {
			kept.retain(|_, (_, asked)| asked == clock);
		}
		heights
	}
}

/// Draws a line from the top of `rect`; `link` is told where each card's name is, its small
/// card with it.
pub fn draw(
	text: &Text,
	canvas: &Canvas,
	line: &Line,
	rect: Rect,
	lit: Lit,
	thumb: &Thumb,
	mut link: impl FnMut(Rect, &str),
) {
	if lit == Lit::Pointed {
		let frame = rounded(rect.with_outset((2.0, 0.0)), 3.0);
		shape(canvas, frame, &fill(theme::hover_fill()));
	}
	if let Kind::Turn { color, filled } = line.kind {
		draw_turn(text, canvas, line.text, rect, color, filled);
		return;
	}
	let at = Point::new(rect.left + 5.0, rect.top + 8.0);
	draw_mark(canvas, line, at);
	let color = ink(line, lit);
	let (para, names) = lay(text, line, rect.width(), color);
	let from = Point::new(rect.left + GUTTER, rect.top);
	let row = row(line.kind);
	let room = text.width(ROOM, size(line.kind), face(line.kind));
	let space = text.width(" ", size(line.kind), face(line.kind));
	let under = stroke(with_alpha(color, 0.45), theme::LINE_HAIR_W);
	for (range, (_, key)) in names.into_iter().zip(line.links) {
		let boxes = para.boxes(range);
		let last = boxes.len().saturating_sub(1);
		for (index, name) in boxes.into_iter().enumerate() {
			let mut whole = name.with_offset((from.x, from.y));
			// The space a name wraps at hangs at the end of its row.
			if index < last {
				whole.right -= space;
			}
			let foot = whole.bottom - 1.5;
			canvas.draw_line((whole.left, foot), (whole.right, foot), &under);
			if index == 0 {
				let tall = (row - 2.0).min((room - 2.0) / thumb.ratio);
				let small = Rect::from_xywh(
					whole.left - room + 1.0,
					whole.center_y() - tall / 2.0,
					tall * thumb.ratio,
					tall,
				);
				(thumb.draw)(small, key);
				whole.join(small);
			}
			link(whole, key);
		}
	}
	para.draw(canvas, Point::new(from.x, from.y - RISE));
}

fn draw_turn(text: &Text, canvas: &Canvas, words: &str, rect: Rect, color: Color, filled: bool) {
	let words = words.to_uppercase();
	let size = theme::TEXT_XS;
	let width = text.width(&words, size, Face::Bold) + 18.0;
	let middle = rect.top + PILL_AT;
	let hair = stroke(theme::line_soft(), theme::LINE_HAIR_W);
	canvas.draw_line((rect.left, middle), (rect.right, middle), &hair);
	let pill = Rect::from_xywh(rect.left + 6.0, middle - PILL_H / 2.0, width, PILL_H);
	let frame = rounded(pill, PILL_H / 2.0);
	let ink = if filled {
		shape(canvas, frame, &fill(color));
		theme::ink_on_ivory()
	} else {
		shape(canvas, frame, &fill(theme::panel()));
		shape(canvas, frame, &stroke(color, 1.0));
		theme::ink()
	};
	text.draw(canvas, &words, pill, Look::new(size, ink).bold().center());
}

fn draw_mark(canvas: &Canvas, line: &Line, at: Point) {
	let lines = |ends: &[[f32; 4]], color: Color, width: f32| {
		let stroke = stroke(color, width);
		for [x, y, to_x, to_y] in ends {
			canvas.draw_line((at.x + x, at.y + y), (at.x + to_x, at.y + to_y), &stroke);
		}
	};
	match line.mark {
		Mark::None => {}
		Mark::Dot(color) => {
			canvas.draw_circle(at, 2.6, &fill(color));
		}
		Mark::Ring(color) => {
			canvas.draw_circle(at, 2.4, &stroke(color, 1.0));
		}
		Mark::Diamond(color) => {
			let r = if line.kind == Kind::Win { 5.5 } else { 4.5 };
			let corners = [(0.0, -r), (r * 0.8, 0.0), (0.0, r), (-r * 0.8, 0.0)];
			let corners = corners.map(|(x, y)| Point::new(at.x + x, at.y + y));
			let diamond = Path::polygon(&corners, true, None, None);
			canvas.draw_path(&diamond, &fill(color));
		}
		Mark::Cross(color) => {
			let ends = [[-3.5, -3.5, 3.5, 3.5], [3.5, -3.5, -3.5, 3.5]];
			lines(&ends, color, 1.6);
		}
		Mark::Blades(color) => {
			let ends = [
				[-4.0, 4.0, 4.0, -4.0],
				[-4.0, -4.0, 4.0, 4.0],
				[-4.5, 1.5, -1.5, 4.5],
				[4.5, 1.5, 1.5, 4.5],
			];
			lines(&ends, color, 1.4);
		}
		Mark::Back(color) => ui::history_arrow(canvas, at, 11.0, color, false),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const PLAIN: Line = Line {
		text: "",
		links: &[],
		kind: Kind::Plain,
		mark: Mark::None,
		ink: None,
	};

	#[test]
	fn a_small_card_stands_before_its_name_and_long_lines_wrap() {
		let text = Text::new();
		let line = Line {
			text: "You sent the red Fox to the far end of the table and it stayed there",
			mark: Mark::Dot(Color::WHITE),
			..PLAIN
		};
		let one = Line {
			text: "You played Fox",
			..line
		};
		assert_eq!(height(&text, &one, 220.0), ROW);
		let high = height(&text, &line, 220.0);
		assert!(high >= 2.0 * ROW && high % ROW == 0.0);
		// The names, in rooms where some wrap: each has its card once, on its first row.
		let links = [(17..20, "one".to_string()), (31..46, "two".to_string())];
		let line = Line {
			links: &links,
			..line
		};
		let mut surface = skia_safe::surfaces::raster_n32_premul((400, 400)).unwrap();
		for width in 110..400 {
			let width = width as f32;
			let rect = Rect::from_wh(width, height(&text, &line, width));
			let (thumbs, mut found) = (RefCell::new(Vec::new()), Vec::new());
			let thumb = Thumb {
				ratio: 0.7,
				draw: &|rect, key| thumbs.borrow_mut().push((rect, key.to_string())),
			};
			let canvas = surface.canvas();
			draw(&text, canvas, &line, rect, Lit::No, &thumb, |rect, key| {
				found.push((rect, key.to_string()));
			});
			let thumbs = thumbs.into_inner();
			let keys: Vec<&str> = thumbs.iter().map(|(_, key)| key.as_str()).collect();
			assert_eq!(keys, ["one", "two"], "{width}");
			for (small, key) in &thumbs {
				let (whole, _) = found.iter().find(|(_, of)| of == key).unwrap();
				assert!(small.left >= GUTTER && small.height() <= ROW, "{width}");
				assert_eq!(whole.left, small.left, "{width}");
				assert!(whole.right > small.right + 1.0, "{width}");
			}
			for (whole, _) in &found {
				let inside = whole.right <= width + 0.5 && whole.bottom <= rect.bottom + 0.5;
				assert!(inside, "{whole:?} in {rect:?}");
			}
		}
	}

	#[test]
	fn heights_are_kept_until_their_lines_go() {
		let text = Text::new();
		let words: Vec<String> = (0..500)
			.map(|index| format!("Line {index} says what happened in a few words"))
			.collect();
		let lines: Vec<Line> = (words.iter()).map(|text| Line { text, ..PLAIN }).collect();
		let heights = Heights::default();
		let first = heights.of(&text, &lines, 120.0);
		assert_eq!(first[7], height(&text, &lines[7], 120.0));
		let seen = |heights: &Heights| heights.kept.borrow().0.len();
		assert_eq!(heights.of(&text, &lines, 120.0), first);
		assert_eq!(seen(&heights), 500);
		// Bold words are wider: the same words of another kind are another line.
		let strong = Line {
			kind: Kind::Strong,
			..lines[7]
		};
		heights.of(&text, &[strong], 120.0);
		assert_eq!(seen(&heights), 1, "the others left the log");
		let turn = Line {
			kind: Kind::Turn {
				color: Color::WHITE,
				filled: true,
			},
			..lines[7]
		};
		assert_eq!(heights.of(&text, &[turn], 120.0), [TURN_H]);
	}
}
