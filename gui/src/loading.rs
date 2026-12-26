//! The loading screen: the window's first frame while the packs are read (a phone copies and
//! opens them on every start, which takes a moment).

use crate::text::Look;
use skia_safe::{Canvas, Rect};

use arbiter_x_kit::draw::fill;

use crate::design::HEIGHT;
use crate::text::Text;
use crate::{fit, theme, ui};

/// Draws the loading screen on a canvas of `width` by `height` pixels: the lit table over the
/// whole window, the name and a line saying what is happening, in the middle.
#[cfg(not(target_arch = "wasm32"))]
pub fn draw(canvas: &Canvas, width: f32, height: f32) {
	let painter = Text::new();
	let (design, scale, x, y) = fit(width, height);
	canvas.clear(theme::TABLE);
	canvas.save();
	canvas.translate((x, y));
	canvas.scale((scale, scale));
	let frame = Rect::from_ltrb(
		-x / scale,
		-y / scale,
		(width - x) / scale,
		(height - y) / scale,
	);
	scene(&painter, canvas, frame, design);
	canvas.restore();
}

/// The loading screen over `frame`, in design units `design` wide: what `draw` shows, for an
/// app that already draws and still waits for something.
pub fn scene(painter: &Text, canvas: &Canvas, frame: Rect, design: f32) {
	ui::background(painter, canvas, frame);
	let middle = HEIGHT / 2.0;
	painter.draw(
		canvas,
		"AxTable",
		Rect::from_xywh(0.0, middle - 60.0, design, 56.0),
		Look::new(theme::TEXT_HERO, theme::INK).display().center(),
	);
	canvas.draw_rect(
		Rect::from_xywh(design / 2.0 - 24.0, middle + 6.0, 48.0, 3.0),
		&fill(theme::ACCENT),
	);
	painter.draw(
		canvas,
		"Loading the cards…",
		Rect::from_xywh(0.0, middle + 22.0, design, 24.0),
		Look::new(theme::TEXT_STRONG, theme::INK_MUTED).center(),
	);
}
