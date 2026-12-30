//! What happened, as a list in a rail: a pill where a turn begins, a mark in the gutter at what
//! matters, and names in the text that show a card when they are pointed at.

use std::ops::Range;

use arbiter_x_kit::draw::{fill, rounded, shape, stroke, with_alpha};
use arbiter_x_kit::para::{Run, Set};
use arbiter_x_kit::text::{Face, Look, Text};
use arbiter_x_kit::theme;
use skia_safe::{Canvas, Color, Point, Rect};

/// How much a line matters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Weight {
	/// A turn begins: a pill of this color across the log.
	Turn(Color),
	/// Said in passing: muted.
	Note,
	/// Something done: a dot of this color in the gutter.
	Act(Color),
	/// What changes the game: a diamond of this color, the text in bold.
	Strong(Color),
}

/// A line of the log.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line<'a> {
	pub text: &'a str,
	/// The parts of the text that name a card, each with the card's key.
	pub links: &'a [(Range<usize>, String)],
	pub weight: Weight,
}

const GUTTER: f32 = 14.0;
const BETWEEN: f32 = 4.0;
const PILL_H: f32 = 22.0;
/// Room over and under a turn's pill.
const PILL_ROOM: f32 = 8.0;

fn set(weight: Weight) -> Set {
	let ink = match weight {
		Weight::Note => theme::ink_muted(),
		_ => theme::ink(),
	};
	Set::new(theme::TEXT_HELP, ink)
}

fn runs<'a>(line: &Line<'a>) -> Vec<Run<'a>> {
	let face = match line.weight {
		Weight::Strong(_) => Face::Bold,
		_ => Face::Regular,
	};
	let plain = |text| Run {
		text,
		face,
		color: None,
	};
	let mut runs = Vec::new();
	let mut at = 0;
	for (range, _) in line.links {
		runs.push(plain(&line.text[at..range.start]));
		runs.push(plain(&line.text[range.clone()]).colored(theme::ink()));
		at = range.end;
	}
	runs.push(plain(&line.text[at..]));
	runs.retain(|run| !run.text.is_empty());
	runs
}

/// A line's height in a log `width` wide.
pub fn height(text: &Text, line: &Line, width: f32) -> f32 {
	match line.weight {
		Weight::Turn(_) => PILL_H + 2.0 * PILL_ROOM,
		_ => {
			let para = text.paragraph(&runs(line), width - GUTTER, &set(line.weight));
			para.height() + BETWEEN
		}
	}
}

/// Draws a line from the top of `rect`; `link` is told where each card's name is.
pub fn draw(
	text: &Text,
	canvas: &Canvas,
	line: &Line,
	rect: Rect,
	mut link: impl FnMut(Rect, &str),
) {
	let color = match line.weight {
		Weight::Turn(color) => {
			let pill = Rect::from_xywh(rect.left, rect.top + PILL_ROOM, rect.width(), PILL_H);
			let frame = rounded(pill, PILL_H / 2.0);
			shape(canvas, frame, &fill(with_alpha(color, 0.16)));
			shape(canvas, frame, &stroke(with_alpha(color, 0.6), 1.0));
			let look = Look::new(theme::TEXT_S, color).bold().center();
			text.draw(canvas, &line.text.to_uppercase(), pill, look);
			return;
		}
		Weight::Note => None,
		Weight::Act(color) | Weight::Strong(color) => Some(color),
	};
	let para = text.paragraph(&runs(line), rect.width() - GUTTER, &set(line.weight));
	let at = Point::new(rect.left + GUTTER, rect.top);
	if let Some(color) = color {
		let first = para.height() / para.lines().max(1) as f32;
		let mark = Point::new(rect.left + 4.0, rect.top + first / 2.0);
		if matches!(line.weight, Weight::Strong(_)) {
			canvas.save();
			canvas.rotate(45.0, Some(mark));
			let side = Rect::from_xywh(mark.x - 3.0, mark.y - 3.0, 6.0, 6.0);
			canvas.draw_rect(side, &fill(color));
			canvas.restore();
		} else {
			canvas.draw_circle(mark, 2.2, &fill(color));
		}
	}
	para.draw(canvas, at);
	for (range, key) in line.links {
		for name in para.boxes(range.clone()) {
			let name = name.with_offset((at.x, at.y));
			let under = name.bottom - 1.0;
			let edge = stroke(with_alpha(theme::ink(), 0.4), 1.0);
			canvas.draw_line((name.left, under), (name.right, under), &edge);
			link(name, key);
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_name_is_linked_where_it_is_and_long_lines_wrap() {
		let text = Text::new();
		let links = [(4..15, "one".to_string())];
		let mut line = Line {
			text: "You played Fox",
			links: &[],
			weight: Weight::Act(Color::WHITE),
		};
		let short = height(&text, &line, 220.0);
		line.text = "You sent the red Fox to the far end of the table and it stayed there";
		assert!(height(&text, &line, 220.0) > short * 1.5);
		line.links = &links;
		let mut surface = skia_safe::surfaces::raster_n32_premul((220, 100)).unwrap();
		let mut found = Vec::new();
		let rect = Rect::from_wh(220.0, 60.0);
		draw(&text, surface.canvas(), &line, rect, |rect, key| {
			found.push((rect, key.to_string()));
		});
		assert_eq!(found.len(), 1);
		assert_eq!(found[0].1, "one");
		assert!(found[0].0.left > GUTTER && found[0].0.right < 220.0);
	}
}
