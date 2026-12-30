//! The controls drawn at a value: a checkbox, a switch, a slider's track, a bar of
//! progress, a spinner. `widgets::Ui` draws them as they are touched.

use std::cell::RefCell;

use super::*;
use crate::anim;
use crate::layout::Area;

/// The wash over what is disabled, on its `shape`.
pub fn wash(canvas: &Canvas, shape: RRect) {
	crate::draw::shape(
		canvas,
		shape,
		&paint::fill(with_alpha(theme::table(), 0.55)),
	);
}

thread_local! {
	/// A checkbox's check from its box's corner, kept for the size last drawn.
	static CHECK: RefCell<Option<((u32, u32), skia_safe::Path)>> = const { RefCell::new(None) };
}

/// A switch's size.
pub const SWITCH: (f32, f32) = (46.0, 26.0);

/// A checkbox in `rect`: sunk and empty, or the ivory face with its check.
pub fn checkbox(canvas: &Canvas, rect: Rect, on: bool, state: State) {
	let shape = paint::rounded(rect, 5.0);
	if on {
		selected_face(canvas, rect, 5.0);
		let mut check = paint::stroke(theme::ink_on_ivory(), 2.2);
		check.set_stroke_cap(skia_safe::PaintCap::Round);
		check.set_stroke_join(skia_safe::PaintJoin::Round);
		let (w, h) = (rect.width(), rect.height());
		let size = (w.to_bits(), h.to_bits());
		CHECK.with_borrow_mut(|kept| {
			let (_, path) = kept
				.take()
				.filter(|(of, _)| *of == size)
				.unwrap_or_else(|| {
					let mut path = skia_safe::PathBuilder::new();
					path.move_to((w * 0.24, h * 0.52));
					path.line_to((w * 0.43, h * 0.71));
					path.line_to((w * 0.77, h * 0.30));
					(size, path.detach())
				});
			canvas.save();
			canvas.translate((rect.left, rect.top));
			canvas.draw_path(&path, &check);
			canvas.restore();
			*kept = Some((size, path));
		});
	} else {
		crate::draw::shape(canvas, shape, &paint::fill(theme::rail()));
		let line = if state.hover {
			theme::frame().with_a(255)
		} else {
			theme::line_button()
		};
		crate::draw::shape(canvas, shape, &paint::stroke(line, 1.2));
	}
	if state.disabled {
		wash(canvas, shape);
	}
}

/// A switch in `rect` with its knob at `t` (0: off, at the left; 1: on).
pub fn switch(canvas: &Canvas, rect: Rect, t: f32, state: State) {
	let t = t.clamp(0.0, 1.0);
	let shape = paint::rounded(rect, rect.height() / 2.0);
	crate::draw::shape(canvas, shape, &paint::fill(theme::rail()));
	crate::draw::shape(
		canvas,
		shape,
		&paint::fill(paint::with_alpha(theme::frame().with_a(255), 0.75 * t)),
	);
	let line = if state.hover {
		theme::frame().with_a(255)
	} else {
		theme::line_button()
	};
	crate::draw::shape(canvas, shape, &paint::stroke(line, 1.0));
	let radius = rect.height() / 2.0 - 3.0;
	let x = anim::lerp(rect.left + 3.0 + radius, rect.right - 3.0 - radius, t);
	let center = Point::new(x, rect.center_y());
	canvas.draw_circle(
		Point::new(x, center.y + 1.5),
		radius + 0.5,
		&paint::fill(theme::shade_knob()),
	);
	let knob = Rect::from_xywh(x - radius, center.y - radius, radius * 2.0, radius * 2.0);
	let ink = anim::lerp(0.72, 1.0, t);
	let face = Color::from_rgb(
		(theme::ink().r() as f32 * ink) as u8,
		(theme::ink().g() as f32 * ink) as u8,
		(theme::ink().b() as f32 * ink) as u8,
	);
	let mut fill = paint::vertical(knob, face, darker(face, 0.18));
	fill.set_anti_alias(true);
	canvas.draw_circle(center, radius, &fill);
	if state.disabled {
		wash(canvas, shape);
	}
}

/// A plain slider in `rect` at `t` (0 to 1): a groove filled up to its knob. Returns the
/// track, where the pointer's x maps to a value.
pub fn slider(canvas: &Canvas, rect: Rect, t: f32, active: bool, disabled: bool) -> Rect {
	let cy = rect.center_y();
	let track = Rect::from_ltrb(rect.left + 9.0, cy - 1.5, rect.right - 9.0, cy + 1.5);
	let x = track.left + t.clamp(0.0, 1.0) * track.width();
	let groove = track.with_outset((1.0, 1.5));
	crate::draw::shape(
		canvas,
		paint::rounded(groove, 3.0),
		&paint::fill(theme::rail()),
	);
	crate::draw::shape(
		canvas,
		paint::rounded(groove, 3.0),
		&paint::stroke(theme::line_soft(), theme::LINE_HAIR_W),
	);
	let ink = if disabled {
		theme::ink_disabled()
	} else {
		theme::ink()
	};
	crate::draw::shape(
		canvas,
		paint::rounded(Rect::from_ltrb(track.left, track.top, x, track.bottom), 1.5),
		&paint::fill(if disabled {
			theme::line_button()
		} else {
			theme::frame().with_a(255)
		}),
	);
	let radius = if active { 8.5 } else { 7.5 };
	canvas.draw_circle(
		Point::new(x, cy + 1.5),
		radius + 0.5,
		&paint::fill(theme::shade_knob()),
	);
	let knob = Rect::from_xywh(x - radius, cy - radius, radius * 2.0, radius * 2.0);
	let mut face = paint::vertical(knob, ink, darker(ink, 0.18));
	face.set_anti_alias(true);
	canvas.draw_circle(Point::new(x, cy), radius, &face);
	canvas.draw_circle(
		Point::new(x, cy),
		radius,
		&paint::stroke(theme::frame().with_a(255), 1.2),
	);
	track
}

/// A bar in `rect` filled to `t`; with none, a part of it travels (at `seconds`).
pub fn progress(canvas: &Canvas, rect: Rect, t: Option<f32>, seconds: f32) {
	let radius = rect.height() / 2.0;
	let shape = paint::rounded(rect, radius);
	crate::draw::shape(canvas, shape, &paint::fill(theme::rail()));
	crate::draw::shape(
		canvas,
		shape,
		&paint::stroke(theme::line_soft(), theme::LINE_HAIR_W),
	);
	let inner = rect.with_inset((1.5, 1.5));
	let filled = match t {
		Some(t) => inner.left_strip(inner.width() * t.clamp(0.0, 1.0)),
		None => {
			// A third of the bar goes from end to end and back.
			let part = inner.width() / 3.0;
			let turn = (seconds * 0.7).fract();
			let at = anim::ease_in_out(if turn < 0.5 {
				turn * 2.0
			} else {
				2.0 - turn * 2.0
			});
			Rect::from_xywh(
				inner.left + at * (inner.width() - part),
				inner.top,
				part,
				inner.height(),
			)
		}
	};
	if filled.width() > 0.5 {
		canvas.save();
		crate::draw::clip(canvas, shape);
		crate::draw::shape(
			canvas,
			paint::rounded(filled, radius),
			&paint::vertical(filled, theme::frame_light(), theme::frame().with_a(255)),
		);
		canvas.restore();
	}
}

/// A wheel that turns: three quarters of a ring, at `seconds`.
pub fn spinner(canvas: &Canvas, center: Point, radius: f32, seconds: f32) {
	let ring = Rect::from_xywh(
		center.x - radius,
		center.y - radius,
		radius * 2.0,
		radius * 2.0,
	);
	let width = (radius * 0.24).max(2.0);
	canvas.draw_circle(center, radius, &paint::stroke(theme::line_soft(), width));
	let mut arc = paint::stroke(theme::ink(), width);
	arc.set_stroke_cap(skia_safe::PaintCap::Round);
	canvas.draw_arc(ring, seconds * 300.0 % 360.0, 100.0, false, &arc);
}
