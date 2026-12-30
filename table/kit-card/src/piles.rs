//! Piles and hands seen from the other side: a deck as a back with another under it, the
//! empty place of a pile, a hand as overlapping backs. A game draws its own back: every
//! function here takes it as a closure.

use arbiter_x_kit::draw::{round, rounded, shape};
use arbiter_x_kit::theme;
use arbiter_x_kit::ui::dashed;
use skia_safe::{Canvas, Rect};

/// A pile of `cards` face down at `rect`: a back, with a second one `under` it (an offset)
/// when it holds more than one. False when the pile is empty: nothing is drawn.
pub fn stack(
	canvas: &Canvas,
	rect: Rect,
	cards: usize,
	under: (f32, f32),
	back: impl Fn(&Canvas, Rect),
) -> bool {
	if cards > 1 {
		back(canvas, rect.with_offset(under));
	}
	if cards > 0 {
		back(canvas, rect);
	}
	cards > 0
}

/// The place of a pile that holds nothing: a dashed outline.
pub fn empty(canvas: &Canvas, rect: Rect, radius: f32) {
	let line = dashed(theme::line_soft(), 1.0);
	round(|| shape(canvas, rounded(rect, radius), &line));
}

/// How much of a back's width always shows in `overlapped`, and the widest step between two.
const SHOWN: f32 = 0.25;
const STEP: f32 = 0.62;

/// A hand seen from the other side: `count` backs of `ratio` (width over height) from the
/// left of `area`, as tall as it, overlapping more as they get many, and smaller only when
/// even overlapped they do not fit.
pub fn overlapped(area: Rect, count: usize, ratio: f32) -> Vec<Rect> {
	if count == 0 || area.width() <= 0.0 || area.height() <= 0.0 {
		return Vec::new();
	}
	let spread = (count - 1) as f32;
	// The tallest backs that fit with each one showing at least a quarter of its width.
	let mut height = area.height();
	if height * ratio * (1.0 + SHOWN * spread) > area.width() {
		height = area.width() / (ratio * (1.0 + SHOWN * spread));
	}
	let width = height * ratio;
	let step = if spread > 0.0 {
		((area.width() - width) / spread).min(width * STEP)
	} else {
		0.0
	};
	let top = area.center_y() - height / 2.0;
	(0..count)
		.map(|index| Rect::from_xywh(area.left + step * index as f32, top, width, height))
		.collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn backs_overlap_before_they_shrink() {
		let area = Rect::from_xywh(10.0, 0.0, 200.0, 100.0);
		assert!(overlapped(area, 0, 0.7).is_empty());
		// A few: full height, a step of 62% of a back.
		let few = overlapped(area, 3, 0.7);
		assert_eq!(few[0], Rect::from_xywh(10.0, 0.0, 70.0, 100.0));
		assert!((few[1].left - few[0].left - 70.0 * 0.62).abs() < 0.01);
		// Many: still inside the area, each showing a quarter at least, smaller.
		let many = overlapped(area, 30, 0.7);
		let last = many.last().unwrap();
		assert!(last.right <= area.right + 0.01);
		assert!(last.height() < 100.0);
		let step = many[1].left - many[0].left;
		assert!(step >= last.width() * 0.25 - 0.01);
	}
}
