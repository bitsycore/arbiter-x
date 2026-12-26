//! Where the design area goes in a window, and the window's insets as padding.
//!
//! The app draws in design units. Each screen says the canvas it wants (`Canvas`): a card table
//! one height, scaled to fit; a menu a range, so a unit stays a density-independent pixel
//! times the player's UI size and a larger window shows more. What the canvas is like is
//! named by its size classes (`SizeClass`). A phone's window runs under its status bar, navigation bar and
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
	/// The design width for this window, and its height.
	pub design: f32,
	pub height: f32,
	/// Pixels per design unit.
	pub scale: f32,
	/// Density-independent pixels per design unit: under the canvas's `size`, the window
	/// could not give the player's UI size (a screen laid out for more room than it has).
	pub zoom: f32,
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

	/// The design area's size classes.
	pub fn classes(&self) -> Classes {
		Classes::of(self.design, self.height)
	}
}

/// How wide or tall a canvas is, in three steps: what a layout chooses its shape from, in
/// place of a width or a height of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SizeClass {
	/// An upright phone's width, a phone on its side's height.
	Compact,
	/// An upright tablet's width, a small window's: one column still, with room in a row.
	Medium,
	/// Room for columns side by side, or one more row.
	Expanded,
}

/// A canvas narrower than this, in units, is compact; from `WIDTH_EXPANDED`, expanded.
pub const WIDTH_MEDIUM: f32 = 600.0;
pub const WIDTH_EXPANDED: f32 = 1000.0;
/// A canvas shorter than this, in units, is compact; from `HEIGHT_EXPANDED`, expanded.
pub const HEIGHT_MEDIUM: f32 = 800.0;
pub const HEIGHT_EXPANDED: f32 = 1100.0;

impl SizeClass {
	pub fn of_width(units: f32) -> SizeClass {
		SizeClass::of(units, WIDTH_MEDIUM, WIDTH_EXPANDED)
	}

	pub fn of_height(units: f32) -> SizeClass {
		SizeClass::of(units, HEIGHT_MEDIUM, HEIGHT_EXPANDED)
	}

	fn of(units: f32, medium: f32, expanded: f32) -> SizeClass {
		if units < medium {
			SizeClass::Compact
		} else if units < expanded {
			SizeClass::Medium
		} else {
			SizeClass::Expanded
		}
	}

	/// One of three values, by class: `pick(1, 2, 3)` columns.
	pub fn pick<T>(self, compact: T, medium: T, expanded: T) -> T {
		match self {
			SizeClass::Compact => compact,
			SizeClass::Medium => medium,
			SizeClass::Expanded => expanded,
		}
	}
}

/// A canvas's two size classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Classes {
	pub width: SizeClass,
	pub height: SizeClass,
}

impl Classes {
	pub fn of(width: f32, height: f32) -> Classes {
		Classes {
			width: SizeClass::of_width(width),
			height: SizeClass::of_height(height),
		}
	}
}

/// The canvas a screen asks for, in design units. A unit is `size` density-independent
/// pixels when the window lets it; the bounds say how far the window may bend that: never
/// less canvas than `min` (the scale goes down: a screen laid out for it always fits),
/// never more than `max` in both directions at once (the scale goes up: a large screen
/// shows more, then larger). A screen that scales to fit, as a card table does, gives one
/// height for both.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Canvas {
	/// The least width and height.
	pub min: (f32, f32),
	/// The most width and height.
	pub max: (f32, f32),
	/// The upright layout, when the screen has one.
	pub narrow: Option<Narrow>,
	/// The player's UI size: 1 is a unit for a density-independent pixel.
	pub size: f32,
	/// A canvas scaled to fit: this many units fill the window's height, whatever the
	/// screen's density and `size`, as far as the bounds allow.
	pub fit: Option<f32>,
	/// The low layout, when the screen has one.
	pub low: Option<Low>,
}

/// A canvas's low layout (a phone on its side): a window lower than `below`
/// density-independent pixels, and wide enough for it, gets a canvas `height` units tall
/// and between `width`'s two ends wide, scaled to fit its height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Low {
	pub below: f32,
	pub height: f32,
	pub width: (f32, f32),
}

/// A canvas's upright layout: a canvas that would be narrower than `below` keeps its own
/// width, down to `least`'s, and is never shorter than `least`'s height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Narrow {
	pub below: f32,
	pub least: (f32, f32),
}

impl Canvas {
	/// A canvas always `height` units tall, between two widths: it scales to fit.
	pub const fn fixed(height: f32, width: (f32, f32)) -> Canvas {
		Canvas {
			min: (width.0, height),
			max: (width.1, height),
			narrow: None,
			size: 1.0,
			fit: Some(height),
			low: None,
		}
	}

	/// A canvas scaled to fit as `fixed` is, `height.1` units tall, that bends its height
	/// where a fixed one would leave a bar: taller, up to `height.2`, in a window narrower
	/// than its least width, and shorter, down to `height.0`, in one wider than its most.
	pub const fn fitted(height: (f32, f32, f32), width: (f32, f32)) -> Canvas {
		Canvas {
			min: (width.0, height.0),
			max: (width.1, height.2),
			narrow: None,
			size: 1.0,
			fit: Some(height.1),
			low: None,
		}
	}

	/// With a low layout, `height` units tall and `width` wide, for a window lower than
	/// `below` density-independent pixels.
	pub const fn low(mut self, below: f32, height: f32, width: (f32, f32)) -> Canvas {
		self.low = Some(Low {
			below,
			height,
			width,
		});
		self
	}

	/// With an upright layout for a canvas narrower than `below`, down to `least` wide and
	/// never shorter than this canvas's least height (a fitted canvas's own height).
	pub const fn narrow(mut self, below: f32, least: f32) -> Canvas {
		let height = match self.fit {
			Some(height) => height,
			None => self.min.1,
		};
		self.narrow = Some(Narrow {
			below,
			least: (least, height),
		});
		self
	}

	/// With a wide layout that may be as short as `least` units (a phone on its side, a
	/// short window): the screen scrolls or drops what does not fit, in place of being
	/// shown smaller. An upright layout set before keeps its own least height.
	pub const fn short(mut self, least: f32) -> Canvas {
		self.min.1 = least;
		self
	}

	/// At the player's UI size.
	pub const fn sized(mut self, size: f32) -> Canvas {
		self.size = size;
		self
	}

	/// Pixels per unit in a window of `width` by `height` pixels where a unit would be
	/// `unit` pixels, with `least` as the least canvas.
	fn scale(&self, width: f32, height: f32, unit: f32, least: (f32, f32)) -> f32 {
		let most = (height / least.1).min(width / least.0);
		let fewest = (height / self.max.1).max(width / self.max.0).min(most);
		unit.clamp(fewest, most)
	}
}

/// The design width and height, the scale and the design area's corner for a window of
/// `width` by `height` pixels, centered, where a density-independent pixel is `density`
/// pixels.
pub fn fit(width: f32, height: f32, density: f32, canvas: &Canvas) -> (f32, f32, f32, f32, f32) {
	let (width, height) = (width.max(1.0), height.max(1.0));
	if let Some(low) = canvas.low
		&& height < low.below * density
		&& width * low.height >= height * low.width.0
	{
		let scale = height / low.height;
		let design = (width / scale).min(low.width.1);
		return (
			design,
			low.height,
			scale,
			(width - design * scale) / 2.0,
			0.0,
		);
	}
	let unit = match canvas.fit {
		Some(units) => height / units,
		None => (density * canvas.size).max(0.01),
	};
	let wide = || canvas.scale(width, height, unit, canvas.min);
	let scale = match canvas.narrow {
		Some(narrow) => {
			let upright = canvas.scale(width, height, unit, narrow.least);
			if width / upright < narrow.below {
				upright
			} else {
				wide()
			}
		}
		None => wide(),
	};
	let design = (width / scale).min(canvas.max.0);
	let tall = (height / scale).min(canvas.max.1);
	(
		design,
		tall,
		scale,
		(width - design * scale) / 2.0,
		(height - tall * scale) / 2.0,
	)
}

/// Places the design area in a window of `width` by `height` pixels whose own bars cover
/// `insets`. Upright (a phone), the area fills the whole window and the bars become padding
/// (`Placement::safe`); otherwise it stays inside the safe area, and only the background
/// fills the rest (`Placement::frame`). Upright, the side insets (rounded corners) are
/// ignored.
pub fn place(width: f32, height: f32, insets: Insets, density: f32, canvas: &Canvas) -> Placement {
	let edge = height > width;
	let (design, tall, scale, x, y) = if edge {
		fit(width, height, density, canvas)
	} else {
		let (design, tall, scale, x, y) = fit(
			width - insets.left - insets.right,
			height - insets.top - insets.bottom,
			density,
			canvas,
		);
		(design, tall, scale, x + insets.left, y + insets.top)
	};
	let safe = if edge {
		let below = height - (y + tall * scale);
		(
			((insets.top - y) / scale).max(0.0),
			((insets.bottom - below) / scale).max(0.0),
		)
	} else {
		(0.0, 0.0)
	};
	Placement {
		design,
		height: tall,
		scale,
		zoom: scale / density.max(0.01),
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

	/// A card table: 900 units tall, scaled to fit, upright under 1000 units wide.
	const TABLE: Canvas = Canvas::fixed(900.0, (1280.0, 2400.0)).narrow(1000.0, 400.0);
	/// A menu: it follows the window between its bounds.
	const PAGES: Canvas = Canvas {
		min: (1280.0, 900.0),
		max: (2400.0, 2000.0),
		narrow: None,
		size: 1.0,
		fit: None,
		low: None,
	}
	.narrow(1000.0, 400.0);

	#[test]
	fn a_phone_runs_edge_to_edge_with_its_bars_as_padding() {
		let insets = Insets {
			top: 176.0,
			bottom: 95.0,
			..Insets::default()
		};
		let placed = place(1264.0, 2780.0, insets, 3.0, &TABLE);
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
		let placed = place(1600.0, 930.0, insets, 1.0, &TABLE);
		assert_eq!(placed.safe, (0.0, 0.0));
		assert!(placed.y >= 30.0);
		let (x, y) = placed.to_design(placed.x, placed.y);
		assert!(x.abs() < 0.001 && y.abs() < 0.001);
	}

	#[test]
	fn a_table_scales_to_fit_whatever_the_density() {
		let near = |a: f32, b: f32| (a - b).abs() < 0.01;
		for density in [0.5, 1.0, 3.0] {
			let (design, tall, scale, ..) = fit(1920.0, 1080.0, density, &TABLE);
			assert!(near(design, 1600.0) && near(tall, 900.0) && near(scale, 1.2));
			// Upright: its own width; too narrow for anything: the least one.
			assert!(near(fit(500.0, 1000.0, density, &TABLE).0, 450.0));
			assert!(near(fit(300.0, 1000.0, density, &TABLE).0, 400.0));
			// Between the two layouts, the wide one at its least width.
			assert!(near(fit(1200.0, 1000.0, density, &TABLE).0, 1280.0));
		}
	}

	#[test]
	fn a_fitted_table_takes_the_height_a_narrow_window_leaves() {
		let table = Canvas::fitted((780.0, 900.0, 1200.0), (1280.0, 2400.0)).narrow(1000.0, 400.0);
		let near = |a: f32, b: f32| (a - b).abs() < 0.01;
		for density in [1.0, 2.5] {
			// A wide window: as a fixed table.
			let (design, tall, scale, ..) = fit(1920.0, 1080.0, density, &table);
			assert!(near(design, 1600.0) && near(tall, 900.0) && near(scale, 1.2));
			// Between the two layouts: the least width, and the height the window has.
			let (design, tall, _, x, y) = fit(1032.0, 900.0, density, &table);
			assert!(near(design, 1280.0) && near(tall, 900.0 * 1280.0 / 1032.0));
			assert!(near(x, 0.0) && near(y, 0.0));
			// A very tall phone: the least width, taller than a table.
			let (design, tall, ..) = fit(360.0, 900.0, density, &table);
			assert!(near(design, 400.0) && near(tall, 1000.0));
			// A window wider than the widest table: shorter, larger, and no bar until
			// the shortest one.
			let (design, tall, _, x, _) = fit(2000.0, 700.0, density, &table);
			assert!(near(design, 2400.0) && near(tall, 840.0) && near(x, 0.0));
			let (design, tall, scale, x, _) = fit(1600.0, 500.0, density, &table);
			assert!(near(design, 2400.0) && near(tall, 780.0) && near(scale, 500.0 / 780.0));
			assert!(x > 0.0);
		}
	}

	#[test]
	fn a_menu_follows_the_window_between_its_bounds() {
		// A unit is a pixel: a larger window shows more.
		let (design, tall, scale, x, y) = fit(1920.0, 1080.0, 1.0, &PAGES);
		assert_eq!((design, tall, scale, x, y), (1920.0, 1080.0, 1.0, 0.0, 0.0));
		// A small window never shows less than the least canvas: the scale goes down.
		let (design, tall, scale, ..) = fit(1280.0, 720.0, 1.0, &PAGES);
		assert_eq!((design, tall, scale), (1600.0, 900.0, 0.8));
		// A very large one shows the most canvas, larger.
		let (design, _, scale, ..) = fit(3840.0, 2160.0, 1.0, &PAGES);
		assert_eq!((design, scale), (2400.0, 1.6));
		// A dense screen, and a larger UI size, show less of it, larger.
		assert_eq!(fit(3840.0, 2160.0, 2.0, &PAGES).2, 2.0);
		assert_eq!(fit(2560.0, 1440.0, 1.0, &PAGES.sized(1.25)).2, 1.25);
		// No bar between the two layouts: the wide one takes the height the window has.
		let (design, tall, _, x, y) = fit(1100.0, 1400.0, 1.0, &PAGES);
		assert_eq!(design, 1280.0);
		assert!(tall > 1600.0 && x.abs() < 0.01 && y.abs() < 0.01);
		// Upright: the window's own width and height.
		assert_eq!(fit(412.0, 915.0, 1.0, &PAGES).0, 412.0);
		assert_eq!(fit(412.0, 915.0, 1.0, &PAGES).1, 915.0);
	}

	#[test]
	fn a_short_window_gets_a_shorter_canvas_not_a_smaller_one() {
		let pages = PAGES.short(560.0);
		// A phone on its side: the least width, and the height that leaves.
		let (design, tall, scale, ..) = fit(800.0, 360.0, 1.0, &pages);
		assert_eq!((design, tall, scale), (1280.0, 576.0, 0.625));
		assert_eq!(fit(800.0, 360.0, 1.0, &PAGES).2, 0.4);
		// A short window: a unit stays a pixel.
		assert_eq!(fit(1600.0, 600.0, 1.0, &pages).2, 1.0);
		// Upright, and between the two layouts: as without it.
		for (width, height) in [(412.0, 915.0), (900.0, 700.0), (1100.0, 1400.0)] {
			assert_eq!(
				fit(width, height, 1.0, &pages),
				fit(width, height, 1.0, &PAGES)
			);
		}
	}

	#[test]
	fn a_phone_on_its_side_gets_the_low_layout() {
		let table = TABLE.low(520.0, 500.0, (900.0, 1500.0));
		// 800 by 360 density-independent pixels, at two densities.
		for density in [1.0, 3.0] {
			let (design, tall, scale, x, y) =
				fit(800.0 * density, 360.0 * density, density, &table);
			assert_eq!((tall, scale), (500.0, 0.72 * density));
			assert!((design - 1111.11).abs() < 0.01 && x.abs() < 0.01 && y == 0.0);
		}
		// A window as low on a desktop but too narrow for it, and taller ones: the table
		// as it was.
		for (width, height) in [(600.0, 400.0), (1600.0, 900.0), (800.0, 600.0)] {
			assert_eq!(
				fit(width, height, 1.0, &table),
				fit(width, height, 1.0, &TABLE)
			);
		}
		// A dense screen's window is not low for its pixels.
		assert_eq!(fit(1600.0, 720.0, 2.0, &table).1, 500.0);
		assert_eq!(fit(1600.0, 720.0, 1.0, &table).1, 900.0);
	}

	#[test]
	fn size_classes_name_a_canvas() {
		let classes = Classes::of(412.0, 915.0);
		assert_eq!(
			(classes.width, classes.height),
			(SizeClass::Compact, SizeClass::Medium)
		);
		assert_eq!(SizeClass::of_width(1280.0), SizeClass::Expanded);
		assert_eq!(SizeClass::of_width(768.0).pick(1, 2, 3), 2);
		assert!(SizeClass::Medium < SizeClass::Expanded);
	}
}
