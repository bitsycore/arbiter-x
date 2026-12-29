//! The design canvas: every screen is laid out in these units, then scaled to the window.

pub use arbiter_x_kit::place::{Canvas, Classes, SizeClass};

/// A table's design height: it is laid out in these units, then scaled to fit the window.
pub const HEIGHT: f32 = 900.0;
/// The design width follows the window's shape between these bounds.
pub const MIN_WIDTH: f32 = 1280.0;
pub const MAX_WIDTH: f32 = 2400.0;
/// A canvas narrower than this (upright: a phone, a tablet, a narrow window) gets the
/// compact layout, one column as wide as the window's shape, down to `PHONE_WIDTH`: every
/// width class under `SizeClass::Expanded`.
pub const COMPACT_WIDTH: f32 = arbiter_x_kit::place::WIDTH_EXPANDED;
pub const PHONE_WIDTH: f32 = 400.0;
/// The shortest canvas a page's wide layout gets (a phone on its side, a short window):
/// under a table's height, a page scrolls or drops what does not fit.
pub const SHORT_HEIGHT: f32 = 560.0;
/// The tallest canvas a page gets: past it, a larger window shows the page larger.
pub const MAX_HEIGHT: f32 = 2000.0;

/// A table's canvas: one height, scaled to fit, whatever the screen's density.
pub const TABLE: Canvas =
	Canvas::fixed(HEIGHT, (MIN_WIDTH, MAX_WIDTH)).narrow(COMPACT_WIDTH, PHONE_WIDTH);

/// A table's canvas that bends its height where `TABLE` leaves a bar, for a table laid out
/// from its height (`Client::set_size`): up to `tallest` in a window narrower than the
/// least width (between the two layouts, a very tall phone), down to `shortest` in one
/// wider than the most (a short wide window, a phone on its side).
pub const fn table(shortest: f32, tallest: f32) -> Canvas {
	Canvas::fitted((shortest, HEIGHT, tallest), (MIN_WIDTH, MAX_WIDTH))
		.narrow(COMPACT_WIDTH, PHONE_WIDTH)
}

/// A page's canvas (a menu, a list, a form) at the player's UI size: a unit is a
/// density-independent pixel times `size`, so a larger window shows more of the page, never
/// less than a table's width; a short window shows less of it, down to `SHORT_HEIGHT`.
pub const fn pages(size: f32) -> Canvas {
	Canvas {
		min: (MIN_WIDTH, HEIGHT),
		max: (MAX_WIDTH, MAX_HEIGHT),
		narrow: None,
		size,
		fit: None,
		low: None,
	}
	.narrow(COMPACT_WIDTH, PHONE_WIDTH)
	.short(SHORT_HEIGHT)
}

/// True for a design width that gets the compact layout.
pub fn is_compact(width: f32) -> bool {
	SizeClass::of_width(width) < SizeClass::Expanded
}
