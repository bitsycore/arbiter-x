//! The design canvas: every screen is laid out in these units, then scaled to the window.

/// The design height: everything is laid out in these units, then scaled to the window.
pub const HEIGHT: f32 = 900.0;
/// The design width follows the window's shape between these bounds.
pub const MIN_WIDTH: f32 = 1280.0;
pub const MAX_WIDTH: f32 = 2400.0;
/// A window narrower than this shape (portrait: a phone, a narrow window) gets the compact
/// layout: a canvas as wide as the window's shape, down to `PHONE_WIDTH`, with the board in one
/// column (`Layout::compact`).
pub const COMPACT_WIDTH: f32 = 1000.0;
pub const PHONE_WIDTH: f32 = 400.0;
/// The design width for a window of `width`×`height` pixels.
pub fn design_width(width: f32, height: f32) -> f32 {
	let natural = HEIGHT * width / height.max(1.0);
	if natural < COMPACT_WIDTH {
		natural.max(PHONE_WIDTH)
	} else {
		natural.clamp(MIN_WIDTH, MAX_WIDTH)
	}
}

/// True for a design width that gets the compact layout.
pub fn is_compact(width: f32) -> bool {
	width < COMPACT_WIDTH
}
