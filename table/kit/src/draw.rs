//! Small drawing helpers on Skia: paints, rounded rects, gradients and shadows.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::Hasher;

use skia_safe::gradient::{Colors, Gradient, Interpolation, shaders};
use skia_safe::{
	BlurStyle, Canvas, Color, Color4f, MaskFilter, Paint, PaintStyle, Path, Point, RRect, Rect,
	Shader, TileMode,
};

use crate::theme;

/// A gradient along the line `from`..`to`: `stops` places each color (0 to 1), evenly spread
/// without them. The one place that names Skia's gradient call.
///
/// A button's faces and edges ask for the same gradients at every frame: the last ones made
/// are kept (`GRADIENTS_KEPT`), so a frame that changes nothing makes none.
pub fn linear(from: Point, to: Point, colors: &[Color], stops: Option<&[f32]>) -> Option<Shader> {
	let mut hasher = std::collections::hash_map::DefaultHasher::new();
	for part in [from.x, from.y, to.x, to.y] {
		hasher.write_u32(part.to_bits());
	}
	for color in colors {
		hasher.write(&[color.a(), color.r(), color.g(), color.b()]);
	}
	for stop in stops.unwrap_or_default() {
		hasher.write_u32(stop.to_bits());
	}
	hasher.write_usize(colors.len());
	let key = hasher.finish();
	GRADIENTS.with_borrow_mut(|kept| {
		if let Some(shader) = kept.get(&key) {
			return Some(shader.clone());
		}
		let colors = colors4(colors);
		let shader = shaders::linear_gradient((from, to), &gradient(&colors, stops), None)?;
		if kept.len() >= GRADIENTS_KEPT {
			kept.clear();
		}
		kept.insert(key, shader.clone());
		Some(shader)
	})
}

/// How many gradients are kept: a screen's widgets ask for a few hundred at most, and what
/// moves asks for new ones at every frame, so the list is emptied when it is full.
const GRADIENTS_KEPT: usize = 1024;

thread_local! {
	static GRADIENTS: RefCell<HashMap<u64, Shader>> = RefCell::new(HashMap::new());
}

/// Lets go of the kept gradients (`cache::forget_thread`).
pub(crate) fn forget_gradients() {
	GRADIENTS.with_borrow_mut(HashMap::clear);
}

/// A gradient from `center` out to `radius`.
pub fn radial(
	center: Point,
	radius: f32,
	colors: &[Color],
	stops: Option<&[f32]>,
) -> Option<Shader> {
	let colors = colors4(colors);
	shaders::radial_gradient((center, radius), &gradient(&colors, stops), None)
}

fn colors4(colors: &[Color]) -> Vec<Color4f> {
	colors.iter().copied().map(Color4f::from).collect()
}

/// Skia's description of a gradient: its colors, where each one is, nothing past its ends.
fn gradient<'a>(colors: &'a [Color4f], stops: Option<&'a [f32]>) -> Gradient<'a> {
	Gradient::new(
		Colors::new(colors, stops, TileMode::Clamp, None),
		Interpolation::default(),
	)
}

/// `color` with its alpha multiplied by `alpha` (0 to 1).
pub fn with_alpha(color: Color, alpha: f32) -> Color {
	color.with_a((alpha.clamp(0.0, 1.0) * color.a() as f32) as u8)
}

/// `from` on its way to `to`: at `t` of it, 0 to 1.
pub fn mix(from: Color, to: Color, t: f32) -> Color {
	let t = t.clamp(0.0, 1.0);
	let part = |from: u8, to: u8| (f32::from(from) + (f32::from(to) - f32::from(from)) * t) as u8;
	Color::from_argb(
		part(from.a(), to.a()),
		part(from.r(), to.r()),
		part(from.g(), to.g()),
		part(from.b(), to.b()),
	)
}

/// An anti-aliased fill of one color.
pub fn fill(color: Color) -> Paint {
	let mut paint = Paint::default();
	paint.set_anti_alias(true).set_color(color);
	paint
}

/// An anti-aliased stroke of one color and `width`.
pub fn stroke(color: Color, width: f32) -> Paint {
	let mut paint = fill(color);
	paint.set_style(PaintStyle::Stroke).set_stroke_width(width);
	paint
}

/// A rectangle with all four corners rounded by `radius`.
pub fn rounded(rect: Rect, radius: f32) -> RRect {
	RRect::new_rect_xy(rect, radius, radius)
}

thread_local! {
	/// Corners are round whatever the theme (`round`).
	static ROUND: Cell<bool> = const { Cell::new(false) };
}

/// What `draw` draws has round corners whatever the theme: a printed card keeps the outline of
/// its picture, its light and its shadow with it.
pub fn round<T>(draw: impl FnOnce() -> T) -> T {
	/// Puts the corners back, also when a drawing panics.
	struct Back(bool);
	impl Drop for Back {
		fn drop(&mut self) {
			ROUND.set(self.0);
		}
	}
	let _back = Back(ROUND.replace(true));
	draw()
}

/// Whether corners are round now, by the theme or by `round`.
pub(crate) fn rounds() -> bool {
	ROUND.get() || matches!(theme::material().corners, theme::Corners::Round)
}

/// The most of a shape's height or width a cut corner takes.
const CUT_MOST: f32 = 0.35;

/// The outline of `shape` where the theme in use cuts its corners (`theme::Corners`): none
/// where it rounds them, inside `round`, or for a shape with square corners.
pub fn cut_outline(shape: &RRect) -> Option<Path> {
	if rounds() {
		return None;
	}
	let theme::Corners::Cut { which, scale } = theme::material().corners else {
		return None;
	};
	let rect = *shape.rect();
	let cut = (shape.simple_radii().x * scale).min(rect.width().min(rect.height()) * CUT_MOST);
	if cut < 0.5 {
		return None;
	}
	let (l, t, r, b) = (rect.left, rect.top, rect.right, rect.bottom);
	// Clockwise from the top left: each corner, and where its cut starts and ends.
	let corners = [
		((l, t), (l, t + cut), (l + cut, t)),
		((r, t), (r - cut, t), (r, t + cut)),
		((r, b), (r, b - cut), (r - cut, b)),
		((l, b), (l + cut, b), (l, b - cut)),
	];
	let mut points = [Point::default(); 8];
	let mut count = 0;
	for ((corner, from, to), cut) in corners.into_iter().zip(which) {
		for point in if cut { [from, to] } else { [corner, corner] } {
			points[count] = point.into();
			count += 1;
		}
	}
	Some(Path::polygon(&points, true, None, None))
}

/// Draws a shape with rounded corners, or with the theme's cut ones: what a panel, a button or
/// a mark is drawn with, never `Canvas::draw_rrect`.
pub fn shape(canvas: &Canvas, shape: RRect, paint: &Paint) {
	match cut_outline(&shape) {
		Some(path) => canvas.draw_path(&path, paint),
		None => canvas.draw_rrect(shape, paint),
	};
}

/// Keeps what is drawn from here inside `shape`, with the theme's corners.
pub fn clip(canvas: &Canvas, shape: RRect) {
	match cut_outline(&shape) {
		Some(path) => canvas.clip_path(&path, None, true),
		None => canvas.clip_rrect(shape, None, true),
	};
}

/// Keeps what is drawn from here outside `shape`, with the theme's corners.
pub fn clip_out(canvas: &Canvas, shape: RRect) {
	let out = skia_safe::ClipOp::Difference;
	match cut_outline(&shape) {
		Some(path) => canvas.clip_path(&path, out, true),
		None => canvas.clip_rrect(shape, out, true),
	};
}

/// A paint that runs from `top` to `bottom` down `rect`.
pub fn vertical(rect: Rect, top: Color, bottom: Color) -> Paint {
	let mut paint = Paint::default();
	paint.set_anti_alias(true);
	if let Some(shader) = linear(
		Point::new(rect.left, rect.top),
		Point::new(rect.left, rect.bottom),
		&[top, bottom],
		None,
	) {
		paint.set_shader(shader);
	} else {
		paint.set_color(top);
	}
	paint
}

/// A soft black shadow under `shape`, `offset` down, blurred by `blur`, at `alpha`. A blur
/// costs on the CPU: draw shadows inside a cached image when they repeat (`cache`).
pub fn shadow(canvas: &Canvas, shape: RRect, blur: f32, offset: f32, alpha: f32) {
	let mut paint = Paint::default();
	paint
		.set_anti_alias(true)
		.set_color(Color::from_argb((alpha * 255.0) as u8, 0, 0, 0));
	paint.set_mask_filter(MaskFilter::blur(BlurStyle::Normal, blur, None));
	self::shape(canvas, shape.with_offset((0.0, offset)), &paint);
}

/// Fades what is drawn from here to the canvas's `restore`, as one picture (its parts do not
/// show through one another). Only `bounds` is kept: a layer costs its size at every frame,
/// so it is given what is drawn and no more. Fully shown, nothing is set aside at all.
pub fn fade(canvas: &Canvas, bounds: Rect, alpha: f32) {
	if alpha >= 1.0 {
		canvas.save();
	} else {
		canvas.save_layer_alpha_f(bounds, alpha.max(0.0));
	}
}

/// The canvas's scale when it only scales, moves and turns (no skew, no perspective, the same
/// both ways): what a cached image must be drawn at to stay sharp.
pub fn similarity_scale(canvas: &Canvas) -> Option<f32> {
	let m = canvas.local_to_device_as_3x3();
	if m.has_perspective() {
		return None;
	}
	let (a, b, c, d) = (m.scale_x(), m.skew_y(), m.skew_x(), m.scale_y());
	let sx = (a * a + b * b).sqrt();
	let sy = (c * c + d * d).sqrt();
	let square = (a * c + b * d).abs() <= 0.001 * sx * sy;
	(sx > 0.0 && (sx - sy).abs() <= 0.001 * sx && square).then_some(sx)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::theme::{Corners, MIDNIGHT_GOLD, Material, PLAQUE, Theme};

	static CUT: Theme = Theme {
		material: Material {
			corners: Corners::Cut {
				which: [true, false, true, false],
				scale: 1.5,
			},
			..PLAQUE
		},
		..MIDNIGHT_GOLD
	};

	/// Whether each corner of a square of 40 is drawn, clockwise from the top left.
	fn corners() -> [bool; 4] {
		let mut surface = skia_safe::surfaces::raster_n32_premul((40, 40)).unwrap();
		let square = rounded(Rect::from_wh(40.0, 40.0), 8.0);
		shape(surface.canvas(), square, &fill(Color::WHITE));
		let image = surface.image_snapshot();
		let pixels = image.peek_pixels().unwrap();
		[(1, 1), (38, 1), (38, 38), (1, 38)].map(|at| pixels.get_color(at).a() > 128)
	}

	#[test]
	fn a_theme_rounds_its_corners_or_cuts_the_ones_it_says() {
		let square = rounded(Rect::from_wh(40.0, 40.0), 8.0);
		assert!(cut_outline(&square).is_none(), "round by default");
		assert_eq!(corners(), [false; 4]);
		crate::theme::set(&CUT);
		let cut = cut_outline(&square).expect("cut");
		assert_eq!(*cut.bounds(), Rect::from_wh(40.0, 40.0));
		assert_eq!(corners(), [false, true, false, true]);
		round(|| {
			assert!(cut_outline(&square).is_none(), "a card stays round");
			assert_eq!(corners(), [false; 4]);
		});
		assert_eq!(corners(), [false, true, false, true], "and only it");
		let flat = rounded(Rect::from_wh(40.0, 40.0), 0.0);
		assert!(cut_outline(&flat).is_none(), "a square stays one");
		crate::theme::set(&MIDNIGHT_GOLD);
	}
}
