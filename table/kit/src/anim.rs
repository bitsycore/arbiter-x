//! Motion: easing curves, a critically damped spring, and frame timing.
//!
//! Immediate-mode motion is a function of time: store when something started and read where
//! it is while drawing (`ease_out(t)`), so drawing never mutates and any frame can be skipped.

use std::time::Duration;

use skia_safe::{Canvas, Color, Point, RRect};

/// Fast start, gentle stop (cubic): things arriving.
pub fn ease_out(t: f32) -> f32 {
	let t = t.clamp(0.0, 1.0);
	1.0 - (1.0 - t).powi(3)
}

/// Gentle start, fast end (cubic): things leaving.
pub fn ease_in(t: f32) -> f32 {
	t.clamp(0.0, 1.0).powi(3)
}

/// Gentle at both ends (cubic): things moving from one place to another.
pub fn ease_in_out(t: f32) -> f32 {
	let t = t.clamp(0.0, 1.0);
	if t < 0.5 {
		4.0 * t * t * t
	} else {
		1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
	}
}

/// Where a critically damped spring from 0 to 1 is `seconds` after it was let go, with a
/// time constant of `tau` seconds: no overshoot, fast settle, and it never needs a duration.
pub fn spring(seconds: f32, tau: f32) -> f32 {
	if seconds <= 0.0 {
		return 0.0;
	}
	let x = seconds / tau.max(1e-4);
	1.0 - (1.0 + x) * (-x).exp()
}

/// The progress (0 to 1) of something that lasts `length` and started `elapsed` ago.
pub fn progress(elapsed: Duration, length: Duration) -> f32 {
	if length.is_zero() {
		return 1.0;
	}
	(elapsed.as_secs_f32() / length.as_secs_f32()).clamp(0.0, 1.0)
}

/// Linear interpolation from `a` to `b`.
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
	a + (b - a) * t
}

/// How long a press ripple takes to spread across its shape, in seconds.
pub const RIPPLE_TIME: f32 = 0.35;

/// A press ripple: a circle of `color` spreading from `center` over the pressed `shape` for
/// `seconds` since the press, clipped to the shape, as touch screens show a press. Its alpha
/// eases down a little as it spreads; the host keeps drawing while `seconds < RIPPLE_TIME`.
pub fn ripple(canvas: &Canvas, shape: RRect, center: Point, seconds: f32, color: Color) {
	let bounds = shape.rect();
	let reach = [
		(bounds.left, bounds.top),
		(bounds.right, bounds.top),
		(bounds.left, bounds.bottom),
		(bounds.right, bounds.bottom),
	]
	.iter()
	.map(|(x, y)| (x - center.x).hypot(y - center.y))
	.fold(0.0f32, f32::max);
	let t = ease_out(seconds / RIPPLE_TIME);
	canvas.save();
	canvas.clip_rrect(shape, None, true);
	let alpha = color.a() as f32 / 255.0 * (1.0 - 0.35 * t);
	canvas.draw_circle(
		center,
		reach * (0.25 + 0.75 * t),
		&crate::draw::fill(crate::draw::with_alpha(color.with_a(255), alpha)),
	);
	canvas.restore();
}

/// Frame times over a window of frames: the average drawing time, the average whole frame
/// and the worst one. `add` returns a report every `every` frames.
#[derive(Debug, Clone, Default)]
pub struct FrameStats {
	frames: u32,
	drawn: Duration,
	total: Duration,
	worst: Duration,
}

/// One report of `FrameStats`, in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameReport {
	pub drawn_ms: f32,
	pub total_ms: f32,
	pub worst_ms: f32,
}

impl FrameStats {
	/// Counts a frame that took `drawn` to draw and `total` in all; every `every` frames,
	/// returns the report and starts over.
	pub fn add(&mut self, drawn: Duration, total: Duration, every: u32) -> Option<FrameReport> {
		self.frames += 1;
		self.drawn += drawn;
		self.total += total;
		self.worst = self.worst.max(total);
		if self.frames < every.max(1) {
			return None;
		}
		let frames = self.frames as f32;
		let report = FrameReport {
			drawn_ms: self.drawn.as_secs_f32() * 1000.0 / frames,
			total_ms: self.total.as_secs_f32() * 1000.0 / frames,
			worst_ms: self.worst.as_secs_f32() * 1000.0,
		};
		*self = FrameStats::default();
		Some(report)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn curves_start_at_zero_and_end_at_one() {
		for curve in [ease_out, ease_in, ease_in_out] {
			assert!(curve(0.0).abs() < 1e-5);
			assert!((curve(1.0) - 1.0).abs() < 1e-5);
		}
		assert!(spring(0.0, 0.1) == 0.0 && spring(1.0, 0.1) > 0.99);
	}

	#[test]
	fn frame_stats_report_every_n_frames() {
		let mut stats = FrameStats::default();
		let ms = Duration::from_millis;
		assert!(stats.add(ms(2), ms(4), 2).is_none());
		let report = stats.add(ms(4), ms(8), 2).unwrap();
		assert!((report.drawn_ms - 3.0).abs() < 0.01);
		assert!((report.total_ms - 6.0).abs() < 0.01);
		assert!((report.worst_ms - 8.0).abs() < 0.01);
	}
}
