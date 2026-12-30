//! Words on a screen: titles, section heads, banners, tooltips.

use super::*;

/// A panel's title: the display face centered at the top of `rect`, over an `ornament`.
/// Returns where the panel's contents start.
pub fn panel_title(painter: &Text, canvas: &Canvas, rect: Rect, title: &str) -> f32 {
	painter.draw(
		canvas,
		title,
		Rect::from_xywh(rect.left, rect.top + 16.0, rect.width(), 30.0),
		Look::new(theme::TEXT_TITLE, theme::ink())
			.display()
			.center(),
	);
	ornament(
		canvas,
		rect.center_x(),
		rect.top + 56.0,
		(rect.width() * 0.6).min(220.0),
	);
	rect.top + 72.0
}

/// A section title: an upper-case label with a hairline under it, from `x` at `y` over
/// `width`. Returns the y below it.
pub fn section(painter: &Text, canvas: &Canvas, x: f32, y: f32, width: f32, title: &str) -> f32 {
	painter.label(
		canvas,
		title,
		x,
		y + 14.0,
		theme::TYPE_LABEL + 2.0,
		theme::ink_label(),
	);
	// The rule is the frame's metal, fading toward its end.
	let metal = with_alpha(theme::frame(), 0.8);
	let mut line = paint::stroke(metal, theme::LINE_HAIR_W);
	if let Some(shader) = crate::draw::linear(
		Point::new(x, y),
		Point::new(x + width, y),
		&[metal, metal.with_a(20)],
		None,
	) {
		line.set_shader(shader);
	}
	canvas.draw_line((x, y + 22.0), (x + width, y + 22.0), &line);
	y + 34.0
}

/// A small floating label: `text` in `look` on a panel-colored box with a soft edge and a
/// shadow (a tooltip, what a held card's drop does).
pub fn label_box(painter: &Text, canvas: &Canvas, rect: Rect, text: &str, look: Look) {
	let shape = paint::rounded(rect, theme::RADIUS_BUTTON_SMALL);
	shadow(canvas, shape, 8.0, 4.0, 0.4);
	crate::draw::shape(canvas, shape, &paint::fill(theme::panel()));
	crate::draw::shape(canvas, shape, &paint::stroke(theme::line_soft(), 1.0));
	painter.draw(canvas, text, rect, look);
}

/// A small label near a point, kept inside `bounds`.
pub fn tooltip(painter: &Text, canvas: &Canvas, at: Point, text: &str, bounds: Rect) {
	let size = theme::TEXT_NOTE;
	let width = painter.width(text, size, crate::text::Face::Bold) + 22.0;
	let rect = Rect::from_xywh(
		(at.x - width / 2.0).within(bounds.left + 4.0, bounds.right - width - 4.0),
		(at.y - 36.0).max(bounds.top + 4.0),
		width,
		28.0,
	);
	label_box(
		painter,
		canvas,
		rect,
		text,
		Look::new(size, theme::ink()).bold().center(),
	);
}

/// How long the pointer rests on a button before its tooltip shows.
pub const TIP_REST: std::time::Duration = std::time::Duration::from_millis(500);

/// A button's tooltip: just above it, or under it when there is no room.
pub fn tip(painter: &Text, canvas: &Canvas, anchor: Rect, text: &str, bounds: Rect) {
	// A tooltip sits 36 above its point and is 28 high.
	let y = if anchor.top - 36.0 >= bounds.top + 4.0 {
		anchor.top
	} else {
		anchor.bottom + 44.0
	};
	tooltip(
		painter,
		canvas,
		Point::new(anchor.center_x(), y),
		text,
		bounds,
	);
}

/// A large title in the display face.
pub fn title(painter: &Text, canvas: &Canvas, text: &str, x: f32, y: f32, size: f32) {
	painter.draw_at(canvas, text, x, y, Look::new(size, theme::ink()).display());
}

/// A banner across a rect: a floating panel with centered text in the display face.
pub fn banner(painter: &Text, canvas: &Canvas, rect: Rect, text: &str, size: f32) {
	let shape = paint::rounded(rect, theme::RADIUS_BUTTON_SMALL);
	shadow(canvas, shape, 10.0, 5.0, 0.45);
	crate::draw::shape(canvas, shape, &paint::fill(theme::panel()));
	crate::draw::shape(canvas, shape, &paint::stroke(theme::line_soft(), 1.0));
	painter.draw(
		canvas,
		text,
		rect.with_inset((12.0, 0.0)),
		Look::new(size, theme::ink()).bold().center(),
	);
}

/// Clamping that never panics: when the range is empty (a panel wider than the screen), the low
/// end wins.
pub trait Within {
	fn within(self, low: f32, high: f32) -> f32;
}

impl Within for f32 {
	fn within(self, low: f32, high: f32) -> f32 {
		self.min(high).max(low)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use skia_safe::{Contains, surfaces};

	const BOUNDS: Rect = Rect {
		left: 40.0,
		top: 30.0,
		right: 360.0,
		bottom: 270.0,
	};

	/// The box of what `draw` leaves opaque on a clear surface: a tooltip's own box, without
	/// its shadow.
	fn opaque(draw: impl FnOnce(&Canvas)) -> Rect {
		let (width, height) = (400, 300);
		let mut surface = surfaces::raster_n32_premul((width, height)).expect("a surface");
		draw(surface.canvas());
		let pixels = surface.peek_pixels().expect("pixels");
		let mut found = Rect::new_empty();
		for y in 0..height {
			for x in 0..width {
				if pixels.get_color((x, y)).a() == 255 {
					found.join(Rect::from_xywh(x as f32, y as f32, 1.0, 1.0));
				}
			}
		}
		assert!(!found.is_empty(), "nothing was drawn");
		found
	}

	#[test]
	fn a_tooltip_stays_inside_its_bounds() {
		let text = Text::new();
		// At each corner, and past the left and the right edge.
		for at in [
			(BOUNDS.left, BOUNDS.top),
			(BOUNDS.right, BOUNDS.top),
			(BOUNDS.left, BOUNDS.bottom),
			(BOUNDS.right, BOUNDS.bottom),
			(BOUNDS.left - 80.0, 150.0),
			(BOUNDS.right + 80.0, 150.0),
		] {
			let drawn = opaque(|canvas| tooltip(&text, canvas, at.into(), "A label", BOUNDS));
			assert!(BOUNDS.contains(drawn), "{at:?}: {drawn:?}");
		}
	}

	#[test]
	fn a_tip_goes_above_its_button_or_under_it() {
		let text = Text::new();
		let tipped = |anchor: Rect| opaque(|canvas| tip(&text, canvas, anchor, "A label", BOUNDS));
		// Room above: just over the button, centered on it.
		let anchor = Rect::from_xywh(160.0, 150.0, 80.0, 30.0);
		let drawn = tipped(anchor);
		assert!(drawn.bottom <= anchor.top && BOUNDS.contains(drawn));
		assert!((drawn.center_x() - anchor.center_x()).abs() <= 1.0);
		// None above: under it. At the right edge it is pushed back inside.
		let anchor = Rect::from_xywh(300.0, BOUNDS.top + 6.0, 60.0, 30.0);
		let drawn = tipped(anchor);
		assert!(
			drawn.top >= anchor.bottom && BOUNDS.contains(drawn),
			"{drawn:?}"
		);
	}
}
