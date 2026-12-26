//! The design canvas: every screen is laid out in these units, then scaled to the window.

pub use ax_kit::place::{Canvas, Classes, SizeClass};

/// A table's design height: it is laid out in these units, then scaled to fit the window.
pub const HEIGHT: f32 = 900.0;
/// The design width follows the window's shape between these bounds.
pub const MIN_WIDTH: f32 = 1280.0;
pub const MAX_WIDTH: f32 = 2400.0;
/// A canvas narrower than this (portrait: a phone, a narrow window) gets the compact
/// layout, as wide as the window's shape, down to `PHONE_WIDTH` (`SizeClass::Compact`).
pub const COMPACT_WIDTH: f32 = ax_kit::place::WIDTH_MEDIUM;
pub const PHONE_WIDTH: f32 = 400.0;
/// The tallest canvas a page gets: past it, a larger window shows the page larger.
pub const MAX_HEIGHT: f32 = 2000.0;

/// A table's canvas: one height, scaled to fit, whatever the screen's density.
pub const TABLE: Canvas =
	Canvas::fixed(HEIGHT, (MIN_WIDTH, MAX_WIDTH)).narrow(COMPACT_WIDTH, PHONE_WIDTH);

/// A table's canvas that also takes the height a window leaves when its width is the least
/// one (a window between the two layouts, a very tall phone), up to `tallest`: for a table
/// laid out from its height (`Client::set_size`), no bar is left above and below.
pub const fn table(tallest: f32) -> Canvas {
	Canvas::fitted((HEIGHT, tallest), (MIN_WIDTH, MAX_WIDTH)).narrow(COMPACT_WIDTH, PHONE_WIDTH)
}

/// A page's canvas (a menu, a list, a form) at the player's UI size: a unit is a
/// density-independent pixel times `size`, so a larger window shows more of the page, never
/// less than a table's canvas.
pub const fn pages(size: f32) -> Canvas {
	Canvas {
		min: (MIN_WIDTH, HEIGHT),
		max: (MAX_WIDTH, MAX_HEIGHT),
		narrow: Some((COMPACT_WIDTH, PHONE_WIDTH)),
		size,
	}
}

/// True for a design width that gets the compact layout.
pub fn is_compact(width: f32) -> bool {
	SizeClass::of_width(width) == SizeClass::Compact
}
