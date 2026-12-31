//! Cards outside a game: a grid of them to go through, a deck as rows, what its cards cost. A
//! game draws the faces and says what a click does.

use arbiter_x_kit::draw::{clip, fill, linear, rounded, shape, stroke, with_alpha};
use arbiter_x_kit::layout::{Area, Grid};
use arbiter_x_kit::text::{Face, Look, Text};
use arbiter_x_kit::widgets::Ui;
use arbiter_x_kit::{theme, ui};
use skia_safe::{Canvas, Color, Point, Rect};

/// The strip right of what scrolls, for its bar.
const BAR: f32 = 11.0;
/// How far a card's badge hangs under it: a row just out of view still shows it.
const HANGS: f32 = 24.0;
/// The room after the last row of a grid.
const TAIL: f32 = 24.0;

// ==================
// MARK: A grid
// ==================

/// `count` cells of `cell` (width, height) in rows that scroll in `view`, `gap` between them, the
/// first row `lead` under its top. `draw` draws one at its place; only those in view are asked.
/// `ahead` is told first those worth making ready: in view, then a screen below, then the row
/// above.
pub fn gallery<H: Clone + PartialEq>(
	kit: &Ui<H>,
	hit: H,
	(view, lead): (Rect, f32),
	(cell, gap): ((f32, f32), (f32, f32)),
	count: usize,
	ahead: impl FnOnce(&mut dyn Iterator<Item = usize>),
	mut draw: impl FnMut(usize, Rect),
) {
	let grid = Grid::new(view.trim(0.0, lead, 0.0, 0.0), cell, gap);
	let columns = grid.columns();
	let port = Rect::from_ltrb(view.left, view.top, view.right + BAR, view.bottom);
	kit.scroll(hit, port, grid.height(count) + lead + TAIL, |_| {
		let seen = kit.view();
		let rows = rows_ahead(
			count.div_ceil(columns),
			seen.top - port.top,
			seen.height(),
			cell.1 + gap.1,
		);
		ahead(&mut rows.flat_map(|row| {
			let from = (row * columns).min(count);
			from..(from + columns).min(count)
		}));
		for place in grid.shown(count, seen.top - HANGS, seen.bottom) {
			draw(place, grid.cell(place));
		}
	});
}

/// The rows of a grid of `rows` rows `row_h` high, scrolled by `offset` in a view `view_h`
/// high, whose art is decoded ahead, in order: those in view, a screenful below, one above.
fn rows_ahead(rows: usize, offset: f32, view_h: f32, row_h: f32) -> impl Iterator<Item = usize> {
	let row_h = row_h.max(1.0);
	let first = (offset / row_h).floor().max(0.0) as usize;
	let shown = (view_h / row_h).ceil() as usize + 1;
	let below = (first + shown * 2).min(rows);
	(first.min(below)..below).chain(first.checked_sub(1))
}

/// How many copies of a card a deck has, on the lower edge of the card at `rect`.
pub fn copies(text: &Text, canvas: &Canvas, rect: Rect, count: usize) {
	let pill = Rect::from_xywh(rect.center_x() - 24.0, rect.bottom - 4.0, 48.0, 24.0);
	shape(canvas, rounded(pill, 12.0), &fill(theme::ink()));
	text.draw(
		canvas,
		&format!("×{count}"),
		pill,
		Look::new(theme::TEXT_BODY, theme::ink_on_ivory())
			.bold()
			.center(),
	);
}

// ==================
// MARK: A deck
// ==================

/// A row of a deck.
pub enum Line<'a, C> {
	/// A part of the deck: its title, how many cards it holds of how many (`"3/40"`), and
	/// whether it is complete.
	Section {
		title: &'a str,
		count: String,
		full: bool,
	},
	/// The cards of one kind follow, so many of them.
	Kind {
		label: &'a str,
		copies: usize,
	},
	Card(C),
}

pub const TILE_H: f32 = 34.0;
const TILE_GAP: f32 = 3.0;

/// A deck as rows that scroll in `area`; `card` draws a card's row, most often over a [`tile`].
pub fn deck<H: Clone + PartialEq, C>(
	kit: &Ui<H>,
	hit: H,
	area: Rect,
	lines: &[Line<C>],
	card: impl Fn(Rect, &C),
) {
	let step = TILE_H + TILE_GAP;
	let port = Rect::from_ltrb(area.left, area.top, area.right + BAR, area.bottom);
	let bold = |size, ink| Look::new(size, ink).bold();
	let text = kit.text;
	kit.scroll(hit, port, lines.len() as f32 * step - TILE_GAP, |_| {
		for (place, line) in lines.iter().enumerate() {
			let top = area.top + place as f32 * step;
			let rect = Rect::from_xywh(area.left, top, area.width(), TILE_H);
			if !kit.visible(rect) {
				continue;
			}
			match line {
				Line::Section { title, count, full } => {
					let row = rect.with_inset((4.0, 0.0));
					let ink = if *full {
						theme::good()
					} else {
						theme::ink_muted()
					};
					text.draw(
						kit.canvas,
						title,
						row,
						bold(theme::TEXT_STRONG, theme::ink()),
					);
					text.draw(kit.canvas, count, row, bold(theme::TEXT_BODY, ink).right());
				}
				Line::Kind { label, copies } => {
					let row = rect.with_inset((14.0, 0.0));
					let label = label.to_uppercase();
					let look = bold(theme::TEXT_HELP, theme::ink_muted());
					text.draw(kit.canvas, &label, row, look);
					let after = text.width(&label, theme::TEXT_HELP, Face::Bold) + 8.0;
					let look = bold(theme::TEXT_HELP, theme::ink_disabled());
					let row = row.trim(after, 0.0, 0.0, 0.0);
					text.draw(kit.canvas, &copies.to_string(), row, look);
				}
				Line::Card(each) => card(rect, each),
			}
		}
	});
}

/// The ground of a card's row in a deck: its color at the left edge, its picture (`art` draws it
/// over a place) faded in at the right, a frame that lights under the pointer.
pub fn tile(canvas: &Canvas, rect: Rect, color: Color, hover: bool, art: impl FnOnce(Rect)) {
	let round = rounded(rect, 6.0);
	canvas.save();
	clip(canvas, round);
	canvas.draw_rect(rect, &fill(theme::card_body()));
	let strip = Rect::from_ltrb(
		rect.left + rect.width() * 0.4,
		rect.top,
		rect.right,
		rect.bottom,
	);
	art(strip);
	let mut fade = fill(theme::card_body());
	let to = Point::new(strip.left + strip.width() * 0.6, 0.0);
	let colors = [theme::card_body(), with_alpha(theme::card_body(), 0.0)];
	if let Some(shader) = linear(Point::new(strip.left, 0.0), to, &colors, None) {
		fade.set_shader(shader);
	}
	canvas.draw_rect(strip, &fade);
	let edge = Rect::from_xywh(rect.left, rect.top, 4.0, rect.height());
	canvas.draw_rect(edge, &fill(color));
	canvas.restore();
	let line = if hover {
		stroke(theme::ink_muted(), 1.5)
	} else {
		stroke(theme::line_soft(), 1.0)
	};
	shape(canvas, round, &line);
}

/// The copies at the right end of a card's row, from two up.
pub fn tile_copies(text: &Text, canvas: &Canvas, rect: Rect, count: usize) {
	if count > 1 {
		let pill = Rect::from_xywh(
			rect.right - 32.0,
			rect.top + 6.0,
			26.0,
			rect.height() - 12.0,
		);
		ui::count_pill(text, canvas, pill, &count.to_string());
	}
}

/// How many cards cost 0 to 6, then 7 and more, as bars.
pub fn curve(text: &Text, canvas: &Canvas, area: Rect, curve: &[usize; 8]) {
	let max = curve.iter().copied().max().unwrap_or(1).max(1) as f32;
	let bar_w = area.width() / 8.0;
	for (cost, count) in curve.iter().enumerate() {
		let height = (area.height() - 18.0) * *count as f32 / max;
		let bar = Rect::from_xywh(
			area.left + cost as f32 * bar_w + 3.0,
			area.bottom - 16.0 - height,
			bar_w - 6.0,
			height.max(2.0),
		);
		shape(canvas, rounded(bar, 3.0), &fill(theme::ink_muted()));
		if *count > 0 && height > 14.0 {
			let look = Look::new(theme::TEXT_S, theme::ink_on_ivory());
			let top = Rect::from_xywh(bar.left, bar.top, bar.width(), 14.0);
			text.draw(canvas, &count.to_string(), top, look.bold().center());
		}
		let under = Rect::from_xywh(bar.left, area.bottom - 14.0, bar.width(), 14.0);
		let look = Look::new(theme::TEXT_S, theme::ink_muted()).center();
		text.draw(canvas, cost_label(cost), under, look);
	}
}

/// A cost as the curve and a filter write it: the last one is 7 and more.
pub fn cost_label(cost: usize) -> &'static str {
	["0", "1", "2", "3", "4", "5", "6", "7+"][cost.min(7)]
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The rows decoded ahead: those in view, a screenful below, then the one above.
	#[test]
	fn rows_ahead_cover_the_view_and_the_next_screen() {
		let rows: Vec<usize> = rows_ahead(20, 0.0, 600.0, 250.0).collect();
		assert_eq!(rows, [0, 1, 2, 3, 4, 5, 6, 7]);
		let rows: Vec<usize> = rows_ahead(20, 1000.0, 600.0, 250.0).collect();
		assert_eq!(rows, [4, 5, 6, 7, 8, 9, 10, 11, 3]);
		let rows: Vec<usize> = rows_ahead(5, 1000.0, 600.0, 250.0).collect();
		assert_eq!(rows, [4, 3]);
	}
}
