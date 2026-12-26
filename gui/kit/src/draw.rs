//! Small drawing helpers on Skia: paints, rounded rects, gradients and shadows.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hasher;

use skia_safe::gradient::{Colors, Gradient, Interpolation, shaders};
use skia_safe::{
	BlurStyle, Canvas, Color, Color4f, MaskFilter, Paint, PaintStyle, Point, RRect, Rect, Shader,
	TileMode,
};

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
	canvas.draw_rrect(shape.with_offset((0.0, offset)), &paint);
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
