//! Where the design area goes in a window, and the window's insets as padding.
//!
//! The app draws in design units: a fixed design height and a width that follows the window's
//! shape (`design_width`). A phone's window runs under its status bar, navigation bar and
//! camera cutout ("edge to edge"); their size reaches the app as padding in design units
//! (`Placement::safe`), so its layout keeps controls out of it while backgrounds fill the
//! whole window (`Placement::frame`).

use skia_safe::Rect;

/// What a window's own bars and cutout cover, in pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Insets {
	pub left: f32,
	pub top: f32,
	pub right: f32,
	pub bottom: f32,
}

/// Where the design area goes in a window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
	/// The design width for this window.
	pub design: f32,
	/// Pixels per design unit.
	pub scale: f32,
	/// The design area's top left corner, in pixels.
	pub x: f32,
	pub y: f32,
	/// The whole window, in design units: what backgrounds fill.
	pub frame: Rect,
	/// What the window's own bars cover at the top and bottom, in design units: padding the
	/// layout keeps its controls out of.
	pub safe: (f32, f32),
}

impl Placement {
	/// A point in window pixels, in design units.
	pub fn to_design(&self, x: f32, y: f32) -> (f32, f32) {
		((x - self.x) / self.scale, (y - self.y) / self.scale)
	}
}

/// The design width, the scale and the design area's corner for a window of `width` by
/// `height` pixels, centered, at `design_height` units tall (`design_width` picks the width
/// from the window's size).
pub fn fit(
	width: f32,
	height: f32,
	design_height: f32,
	design_width: impl Fn(f32, f32) -> f32,
) -> (f32, f32, f32, f32) {
	let design = design_width(width, height);
	let scale = (width / design).min(height / design_height);
	(
		design,
		scale,
		(width - design * scale) / 2.0,
		(height - design_height * scale) / 2.0,
	)
}

/// Places the design area in a window of `width` by `height` pixels whose own bars cover
/// `insets`. Upright (a phone), the area fills the whole window and the bars become padding
/// (`Placement::safe`); otherwise it stays inside the safe area, and only the background
/// fills the rest (`Placement::frame`). Upright, the side insets (rounded corners) are
/// ignored.
pub fn place(
	width: f32,
	height: f32,
	insets: Insets,
	design_height: f32,
	design_width: impl Fn(f32, f32) -> f32,
) -> Placement {
	let edge = height > width;
	let (design, scale, x, y) = if edge {
		fit(width, height, design_height, &design_width)
	} else {
		let (design, scale, x, y) = fit(
			width - insets.left - insets.right,
			height - insets.top - insets.bottom,
			design_height,
			&design_width,
		);
		(design, scale, x + insets.left, y + insets.top)
	};
	let safe = if edge {
		let below = height - (y + design_height * scale);
		(
			((insets.top - y) / scale).max(0.0),
			((insets.bottom - below) / scale).max(0.0),
		)
	} else {
		(0.0, 0.0)
	};
	Placement {
		design,
		scale,
		x,
		y,
		frame: Rect::from_ltrb(
			-x / scale,
			-y / scale,
			(width - x) / scale,
			(height - y) / scale,
		),
		safe,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_phone_runs_edge_to_edge_with_its_bars_as_padding() {
		let insets = Insets {
			top: 176.0,
			bottom: 95.0,
			..Insets::default()
		};
		let placed = place(1264.0, 2780.0, insets, 900.0, |w, h| 900.0 * w / h);
		assert!((placed.scale - 2780.0 / 900.0).abs() < 0.01);
		assert!((placed.safe.0 - 176.0 / placed.scale).abs() < 0.01);
		assert!((placed.safe.1 - 95.0 / placed.scale).abs() < 0.01);
		assert!(placed.frame.top <= 0.0 && placed.frame.bottom >= 900.0);
	}

	#[test]
	fn a_wide_window_stays_inside_its_safe_area() {
		let insets = Insets {
			top: 30.0,
			..Insets::default()
		};
		let placed = place(1600.0, 930.0, insets, 900.0, |_, _| 1600.0);
		assert_eq!(placed.safe, (0.0, 0.0));
		assert!(placed.y >= 30.0);
		let (x, y) = placed.to_design(placed.x, placed.y);
		assert!(x.abs() < 0.001 && y.abs() < 0.001);
	}
}
