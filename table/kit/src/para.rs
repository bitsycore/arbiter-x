//! Text of several lines: wrapped to a width, in runs of different faces and colors, measured
//! before it is drawn, and read back (the character under a point, the boxes of a range) so
//! that it can be selected. Laid out once and kept: a frame asks the same paragraph again.

use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

use skia_safe::textlayout::{
	Paragraph, ParagraphBuilder, ParagraphStyle, RectHeightStyle, RectWidthStyle, TextAlign,
	TextStyle,
};
use skia_safe::{Canvas, Color, FontStyle, Point, Rect};

use crate::text::{Align, Face, Text};
use crate::theme;

/// A stretch of a paragraph in one face and color.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Run<'a> {
	pub text: &'a str,
	pub face: Face,
	/// None: the paragraph's color.
	pub color: Option<Color>,
}

impl<'a> Run<'a> {
	pub fn plain(text: &'a str) -> Run<'a> {
		Run {
			text,
			face: Face::Regular,
			color: None,
		}
	}

	pub fn bold(text: &'a str) -> Run<'a> {
		Run {
			text,
			face: Face::Bold,
			color: None,
		}
	}

	pub fn colored(self, color: Color) -> Run<'a> {
		Run {
			color: Some(color),
			..self
		}
	}
}

/// How a paragraph is set.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Set {
	pub size: f32,
	pub color: Color,
	pub align: Align,
	/// The most lines shown, the last cut with an ellipsis (0: all of them).
	pub lines: usize,
	/// A line's height in letter sizes.
	pub leading: f32,
}

impl Set {
	pub fn new(size: f32, color: Color) -> Set {
		Set {
			size,
			color,
			align: Align::Left,
			lines: 0,
			leading: theme::LINE_HEIGHT_BODY,
		}
	}

	/// Body text in the theme's ink.
	pub fn body() -> Set {
		Set::new(theme::TEXT_BODY, theme::ink())
	}

	pub fn align(self, align: Align) -> Set {
		Set { align, ..self }
	}

	pub fn lines(self, lines: usize) -> Set {
		Set { lines, ..self }
	}
}

/// A paragraph laid out to a width.
pub struct Para {
	paragraph: Paragraph,
	/// Its whole text, for places in it (the layout counts in UTF-16 units).
	text: String,
}

impl Para {
	pub fn height(&self) -> f32 {
		self.paragraph.height()
	}

	/// The width of its longest line.
	pub fn width(&self) -> f32 {
		self.paragraph.longest_line()
	}

	pub fn lines(&self) -> usize {
		self.paragraph.line_number()
	}

	pub fn text(&self) -> &str {
		&self.text
	}

	/// Draws it with its top left corner at `at`.
	pub fn draw(&self, canvas: &Canvas, at: Point) {
		self.paragraph.paint(canvas, at);
	}

	/// The place in the text nearest to `point` (from the paragraph's top left corner).
	pub fn index_at(&self, point: Point) -> usize {
		let units = self
			.paragraph
			.get_glyph_position_at_coordinate(point)
			.position
			.max(0) as usize;
		from_units(&self.text, units)
	}

	/// The boxes of a range of the text, one per line it is on (a selection's shade).
	pub fn boxes(&self, range: Range<usize>) -> Vec<Rect> {
		if range.is_empty() {
			return Vec::new();
		}
		let units = to_units(&self.text, range.start)..to_units(&self.text, range.end);
		self.paragraph
			.get_rects_for_range(units, RectHeightStyle::Max, RectWidthStyle::Tight)
			.into_iter()
			.map(|found| found.rect)
			.collect()
	}
}

/// The UTF-16 units before byte `at` of `text`.
fn to_units(text: &str, at: usize) -> usize {
	text[..crate::edit::boundary(text, at)]
		.chars()
		.map(char::len_utf16)
		.sum()
}

/// The byte where UTF-16 unit `units` of `text` starts.
fn from_units(text: &str, units: usize) -> usize {
	let mut seen = 0;
	for (at, letter) in text.char_indices() {
		if seen >= units {
			return at;
		}
		seen += letter.len_utf16();
	}
	text.len()
}

/// A color's four parts, to tell it from another.
fn parts(color: Color) -> [u8; 4] {
	[color.a(), color.r(), color.g(), color.b()]
}

/// How many paragraphs are kept; past it, the half asked longest ago goes.
const PARAS_KEPT: usize = 256;

/// The paragraphs already laid out, each with when it was last asked (`clock`).
#[derive(Default)]
struct Kept {
	paras: crate::cache::Hashed<(Rc<Para>, u64)>,
	clock: u64,
}

impl Kept {
	fn get(&mut self, key: u64) -> Option<Rc<Para>> {
		self.clock += 1;
		let now = self.clock;
		self.paras.get_mut(&key).map(|(para, asked)| {
			*asked = now;
			para.clone()
		})
	}

	fn keep(&mut self, key: u64, para: Rc<Para>, most: usize) {
		if self.paras.len() >= most {
			let mut asked: Vec<u64> = self.paras.values().map(|(_, asked)| *asked).collect();
			asked.sort_unstable();
			let oldest = asked[asked.len() / 2];
			self.paras.retain(|_, (_, asked)| *asked >= oldest);
		}
		self.clock += 1;
		self.paras.insert(key, (para, self.clock));
	}
}

thread_local! {
	/// Paragraphs already laid out, by what they hold and how they are set.
	static KEPT: std::cell::RefCell<Kept> = Default::default();
}

/// Lets go of the paragraphs kept (`cache::forget_thread`).
pub(crate) fn forget() {
	KEPT.with(|kept| kept.borrow_mut().paras.clear());
}

/// The width a paragraph is laid out to: whole units (Skia floors the width); a width a hair
/// under a whole number must not fall to the one below.
fn laid_width(width: f32) -> f32 {
	(width + 0.05).floor().max(1.0)
}

impl Text {
	/// `runs` laid out to `width`, kept for the frames that ask it again.
	pub fn paragraph(&self, runs: &[Run], width: f32, set: &Set) -> Rc<Para> {
		let mut hasher = std::collections::hash_map::DefaultHasher::new();
		for run in runs {
			run.text.hash(&mut hasher);
			run.face.hash(&mut hasher);
			run.color.map(parts).hash(&mut hasher);
		}
		(
			laid_width(width).to_bits(),
			set.size.to_bits(),
			parts(set.color),
			set.align as u8,
			set.lines,
			set.leading.to_bits(),
		)
			.hash(&mut hasher);
		let key = hasher.finish();
		if let Some(para) = KEPT.with(|kept| kept.borrow_mut().get(key)) {
			return para;
		}
		let para = Rc::new(self.lay(runs, width, set));
		KEPT.with(|kept| kept.borrow_mut().keep(key, para.clone(), PARAS_KEPT));
		para
	}

	/// Plain text laid out to `width`.
	pub fn wrapped(&self, text: &str, width: f32, set: &Set) -> Rc<Para> {
		self.paragraph(&[Run::plain(text)], width, set)
	}

	/// Plain text wrapped from the top of `rect` (its width; an aligned text is aligned in
	/// it). Returns the height it took.
	pub fn wrap(&self, canvas: &Canvas, text: &str, rect: Rect, set: &Set) -> f32 {
		let para = self.wrapped(text, rect.width(), set);
		para.draw(canvas, Point::new(rect.left, rect.top));
		para.height()
	}

	fn lay(&self, runs: &[Run], width: f32, set: &Set) -> Para {
		let mut style = ParagraphStyle::new();
		// Unhinted, as a line is: the paragraph is scaled to the window after layout.
		style.turn_hinting_off();
		style.set_text_align(match set.align {
			Align::Left => TextAlign::Left,
			Align::Center => TextAlign::Center,
			Align::Right => TextAlign::Right,
		});
		if set.lines > 0 {
			style.set_max_lines(set.lines);
			style.set_ellipsis("…");
		}
		let styled = |run: &Run| {
			let mut style = TextStyle::new();
			let families: &[&str] = match run.face {
				Face::Display if theme::material().display == theme::Display::Serif => {
					&[theme::FACE_DISPLAY, self.family.as_str()]
				}
				_ => &[self.family.as_str()],
			};
			style
				.set_font_families(families)
				.set_font_size(set.size)
				.set_color(run.color.unwrap_or(set.color))
				.set_height(set.leading)
				.set_height_override(true);
			if run.face != Face::Regular {
				style.set_font_style(FontStyle::bold());
			}
			style
		};
		let mut builder = ParagraphBuilder::new(&style, self.collection.clone());
		let mut text = String::new();
		for run in runs {
			builder.push_style(&styled(run));
			builder.add_text(run.text);
			builder.pop();
			text.push_str(run.text);
		}
		let mut paragraph = builder.build();
		paragraph.layout(laid_width(width));
		Para { paragraph, text }
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_paragraph_wraps_and_is_read_back() {
		let text = Text::new();
		let set = Set::body();
		let words = "one two three four five six seven eight nine ten eleven twelve";
		let wide = text.wrapped(words, 2000.0, &set);
		let narrow = text.wrapped(words, 120.0, &set);
		assert_eq!(wide.lines(), 1);
		assert!(narrow.lines() > 2 && narrow.height() > wide.height() * 2.0);
		assert!(narrow.width() <= 120.0);
		// The same paragraph asked again is the one kept.
		assert!(Rc::ptr_eq(&narrow, &text.wrapped(words, 120.0, &set)));
		// Cut to two lines, it is no taller than two.
		let cut = text.wrapped(words, 120.0, &set.lines(2));
		assert_eq!(cut.lines(), 2);
		// A place read back: the start, the end, and a range's boxes on each line it is on.
		assert_eq!(wide.index_at(Point::new(0.0, 5.0)), 0);
		assert_eq!(wide.index_at(Point::new(1990.0, 5.0)), words.len());
		assert_eq!(wide.boxes(0..3).len(), 1);
		assert!(narrow.boxes(0..words.len()).len() >= narrow.lines());
		assert!(wide.boxes(4..4).is_empty());
		// Runs: bold is wider than plain; letters beyond one UTF-16 unit keep their place.
		let plain = text.paragraph(&[Run::plain("Might")], 500.0, &set);
		let bold = text.paragraph(&[Run::bold("Might")], 500.0, &set);
		assert!(bold.width() > plain.width());
		assert_eq!(to_units("a\u{1F600}b", 5), 3);
		assert_eq!(from_units("a\u{1F600}b", 3), 5);
		assert_eq!(from_units("ab", 9), 2);
		// A width between two whole units is the paragraph of the unit under it.
		assert!(Rc::ptr_eq(&narrow, &text.wrapped(words, 120.6, &set)));
	}

	#[test]
	fn past_its_size_the_cache_drops_the_half_asked_longest_ago() {
		let text = Text::new();
		let para = text.wrapped("kept", 100.0, &Set::body());
		let mut kept = Kept::default();
		for key in 0..4 {
			kept.keep(key, para.clone(), 4);
		}
		// The first is asked again: the two asked longest ago are now 1 and 2.
		assert!(kept.get(0).is_some());
		kept.keep(4, para.clone(), 4);
		let mut keys: Vec<u64> = kept.paras.keys().copied().collect();
		keys.sort_unstable();
		assert_eq!(keys, [0, 3, 4]);
	}
}
