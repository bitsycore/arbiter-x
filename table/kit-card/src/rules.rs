//! A card's rules text: its words, with each keyword as a small tag in its color. A game cuts
//! its text into [`Piece`]s; this lays them out, says where the lines stand and draws them.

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
		let words: Vec<String> = (pieces.iter())
			.map(|piece| match piece {
				Piece::Plain(words) | Piece::Strong(words) => words.clone(),
				Piece::Tag { word, .. } => {
					let whole = word.replace(' ', "\u{A0}");
					format!("{ROOM}{whole}{ROOM}")
				}
			})
			.collect();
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

	/// The box of each line's words, from the top left corner: what a mark beside the text
	/// must stay clear of.
	pub fn lines(&self) -> Vec<Rect> {
		self.para.boxes(0..self.para.text().len())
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
			let lines = rules.lines();
			assert!(lines.iter().any(|line| line.contains(place.center())));
		}
	}
}
