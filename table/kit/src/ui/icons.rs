//! Small drawn icons.

use super::*;

/// A left chevron centered on `center` (Back buttons).
pub fn chevron_left(canvas: &Canvas, center: Point, size: f32, color: Color) {
	let mut path = skia_safe::PathBuilder::new();
	path.move_to((center.x + size * 0.3, center.y - size * 0.55));
	path.line_to((center.x - size * 0.3, center.y));
	path.line_to((center.x + size * 0.3, center.y + size * 0.55));
	let mut line = paint::stroke(color, (size * 0.18).max(1.6));
	line.set_stroke_cap(skia_safe::paint::Cap::Round);
	line.set_stroke_join(skia_safe::paint::Join::Round);
	canvas.draw_path(&path.detach(), &line);
}

/// A right chevron centered on `center`.
pub fn chevron_right(canvas: &Canvas, center: Point, size: f32, color: Color) {
	canvas.save();
	canvas.translate((center.x * 2.0, 0.0));
	canvas.scale((-1.0, 1.0));
	chevron_left(canvas, center, size, color);
	canvas.restore();
}

/// The mark of a row that is one answer among several: an accent bar on its left and a
/// chevron on its right, full under the pointer.
pub fn answer_mark(canvas: &Canvas, rect: Rect, hover: bool) {
	let color = paint::with_alpha(theme::accent(), if hover { 1.0 } else { 0.55 });
	let bar = Rect::from_xywh(rect.left + 6.0, rect.top + 7.0, 3.0, rect.height() - 14.0);
	crate::draw::shape(canvas, paint::rounded(bar, 1.5), &paint::fill(color));
	chevron_right(
		canvas,
		Point::new(rect.right - 16.0, rect.center_y()),
		10.0,
		color,
	);
	if hover {
		crate::draw::shape(
			canvas,
			paint::rounded(rect, theme::RADIUS_BUTTON_SMALL),
			&paint::stroke(color, 1.5),
		);
	}
}

/// An X, `size` across around `center` (close).
pub fn cross_icon(canvas: &Canvas, center: Point, size: f32, color: Color) {
	let arm = size / 2.0;
	let mut line = paint::stroke(color, (size * 0.135).max(1.6));
	line.set_stroke_cap(skia_safe::paint::Cap::Round);
	canvas.draw_line(
		(center.x - arm, center.y - arm),
		(center.x + arm, center.y + arm),
		&line,
	);
	canvas.draw_line(
		(center.x + arm, center.y - arm),
		(center.x - arm, center.y + arm),
		&line,
	);
}

thread_local! {
	/// `chevron_down`'s two shapes around the origin (closed, open), made once.
	static CHEVRONS: [skia_safe::Path; 2] = [2.5f32, -2.5].map(|tip| {
		let mut path = skia_safe::PathBuilder::new();
		path.move_to((-5.0, -tip));
		path.line_to((0.0, tip));
		path.line_to((5.0, -tip));
		path.detach()
	});
}

/// A small chevron pointing down (up when `open`), ten wide around `center`.
pub fn chevron_down(canvas: &Canvas, center: Point, open: bool, color: Color) {
	let mut line = paint::stroke(color, 1.6);
	line.set_stroke_cap(skia_safe::paint::Cap::Round);
	line.set_stroke_join(skia_safe::paint::Join::Round);
	CHEVRONS.with(|chevrons| {
		canvas.save();
		canvas.translate((center.x, center.y));
		canvas.draw_path(&chevrons[usize::from(open)], &line);
		canvas.restore();
	});
}

/// A speech bubble (the chat's icon), `size` wide, centered on `center`.
pub fn speech_bubble(canvas: &Canvas, center: Point, size: f32, color: Color) {
	let body = Rect::from_xywh(
		center.x - size / 2.0,
		center.y - size * 0.42,
		size,
		size * 0.68,
	);
	let mut path = skia_safe::PathBuilder::new();
	path.add_rrect(paint::rounded(body, size * 0.22), None, None);
	let mut tail = skia_safe::PathBuilder::new();
	tail.move_to((body.left + size * 0.22, body.bottom - 1.0));
	tail.line_to((body.left + size * 0.16, body.bottom + size * 0.24));
	tail.line_to((body.left + size * 0.46, body.bottom - 1.0));
	tail.close();
	let mut line = paint::stroke(color, (size * 0.09).max(1.5));
	line.set_stroke_join(skia_safe::paint::Join::Round);
	canvas.draw_path(&path.detach(), &line);
	canvas.draw_path(&tail.detach(), &paint::fill(color));
	for dot in 0..3 {
		canvas.draw_circle(
			(center.x + (dot as f32 - 1.0) * size * 0.22, body.center_y()),
			size * 0.06,
			&paint::fill(color),
		);
	}
}

/// An eye, `size` across around `center`; `slashed` crosses it out (hide).
pub fn eye_icon(canvas: &Canvas, center: Point, size: f32, color: Color, slashed: bool) {
	let half = size / 2.0;
	let mut stroke = paint::stroke(color, (size * 0.09).max(1.4));
	stroke.set_stroke_cap(skia_safe::paint::Cap::Round);
	let mut path = skia_safe::PathBuilder::new();
	path.move_to(center - Point::new(half, 0.0));
	path.quad_to(
		center - Point::new(0.0, half * 1.1),
		center + Point::new(half, 0.0),
	);
	path.quad_to(
		center + Point::new(0.0, half * 1.1),
		center - Point::new(half, 0.0),
	);
	path.close();
	canvas.draw_path(&path.detach(), &stroke);
	canvas.draw_circle(center, size * 0.17, &paint::fill(color));
	if slashed {
		let reach = Point::new(half * 0.85, half * 0.85);
		canvas.draw_line(center - reach, center + reach, &stroke);
	}
}

/// A clock (the history of decisions): a ring and two hands, `size` across.
pub fn clock_icon(canvas: &Canvas, center: Point, size: f32, color: Color) {
	let r = size / 2.0;
	let mut line = paint::stroke(color, 1.6);
	line.set_stroke_cap(skia_safe::PaintCap::Round);
	canvas.draw_circle(center, r, &line);
	canvas.draw_line(center, Point::new(center.x, center.y - r * 0.6), &line);
	canvas.draw_line(
		center,
		Point::new(center.x + r * 0.45, center.y + r * 0.2),
		&line,
	);
}

/// A list (the log): three lines, a dot before each, `size` across.
pub fn list_icon(canvas: &Canvas, center: Point, size: f32, color: Color) {
	let mut line = paint::stroke(color, 1.6);
	line.set_stroke_cap(skia_safe::PaintCap::Round);
	let (left, right) = (center.x - size / 2.0, center.x + size / 2.0);
	for row in [-1.0, 0.0, 1.0] {
		let y = center.y + row * size * 0.32;
		canvas.draw_circle(Point::new(left + 1.2, y), 1.2, &paint::fill(color));
		canvas.draw_line(
			Point::new(left + size * 0.3, y),
			Point::new(right, y),
			&line,
		);
	}
}

/// A curved arrow for Undo (turning back to the left) or Redo (`forward`, mirrored), `size`
/// across around `center`.
pub fn history_arrow(canvas: &Canvas, center: Point, size: f32, color: Color, forward: bool) {
	canvas.save();
	canvas.translate((center.x, center.y));
	if forward {
		canvas.scale((-1.0, 1.0));
	}
	let r = size * 0.38;
	let oval = Rect::from_xywh(-r, -r + size * 0.08, r * 2.0, r * 2.0);
	let mut stroke = paint::stroke(color, (size * 0.13).max(1.4));
	stroke.set_stroke_cap(skia_safe::paint::Cap::Round);
	canvas.draw_arc(oval, 150.0, 240.0, false, &stroke);
	// The head at the arc's left end, pointing along the way back.
	let angle = 150f32.to_radians();
	let at = Point::new(
		oval.center_x() + r * angle.cos(),
		oval.center_y() + r * angle.sin(),
	);
	let way = Point::new(angle.sin(), -angle.cos());
	let normal = Point::new(-way.y, way.x);
	let head = size * 0.3;
	let mut path = skia_safe::PathBuilder::new();
	path.move_to(at + way * head);
	path.line_to(at - way * (head * 0.25) + normal * (head * 0.7));
	path.line_to(at - way * (head * 0.25) - normal * (head * 0.7));
	path.close();
	canvas.draw_path(&path.detach(), &paint::fill(color));
	canvas.restore();
}

/// A chevron over a bar (minimize), `size` tall around `center`.
pub fn minimize_icon(canvas: &Canvas, center: Point, size: f32, color: Color) {
	let u = size;
	let mut stroke = paint::stroke(color, (0.11 * u).max(1.6));
	stroke.set_stroke_cap(skia_safe::paint::Cap::Round);
	stroke.set_stroke_join(skia_safe::paint::Join::Round);
	let at = |x: f32, y: f32| Point::new(center.x + x * u, center.y + y * u);
	let chevron = skia_safe::Path::polygon(
		&[at(-0.32, -0.22), at(0.0, 0.08), at(0.32, -0.22)],
		false,
		None,
		None,
	);
	canvas.draw_path(&chevron, &stroke);
	canvas.draw_line(at(-0.36, 0.34), at(0.36, 0.34), &stroke);
}
