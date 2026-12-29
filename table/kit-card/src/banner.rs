//! A word across the table when something begins ("Your turn"): a band slides in, holds and
//! fades, and the table dims under it.

use std::time::Duration;

use arbiter_x_kit::draw::{fill, stroke, with_alpha};
use arbiter_x_kit::text::{Look, Text};
use arbiter_x_kit::theme;
use skia_safe::{Canvas, Color, Rect};

/// The band's times: sliding in, staying, fading.
pub const IN: Duration = Duration::from_millis(200);
pub const HOLD: Duration = Duration::from_millis(900);
pub const OUT: Duration = Duration::from_millis(300);
/// How long a banner shows in all.
pub const TIME: Duration = Duration::from_millis(1400);
/// How dark the table gets under it (0 to 1).
const DIM: f32 = 0.2;
/// The band's height, and how far it slides as it comes.
const BAND_H: f32 = 88.0;
const SLIDE: f32 = 40.0;

/// How visible the banner is (0 to 1) and how far from its place, `elapsed` after it began;
/// none once it is over.
pub fn phase(elapsed: Duration) -> Option<(f32, f32)> {
	if elapsed >= TIME {
		return None;
	}
	let (elapsed, enter, hold, leave) = (
		elapsed.as_secs_f32(),
		IN.as_secs_f32(),
		HOLD.as_secs_f32(),
		OUT.as_secs_f32(),
	);
	if elapsed < enter {
		let t = elapsed / enter;
		Some((t, (1.0 - t) * SLIDE))
	} else if elapsed < enter + hold {
		Some((1.0, 0.0))
	} else {
		Some(((1.0 - (elapsed - enter - hold) / leave).max(0.0), 0.0))
	}
}

/// Draws `text` across `play`, the band centered on `middle`, `elapsed` after it began.
/// False once it is over.
pub fn draw(
	painter: &Text,
	canvas: &Canvas,
	play: Rect,
	middle: f32,
	text: &str,
	elapsed: Duration,
) -> bool {
	let Some((alpha, slide)) = phase(elapsed) else {
		return false;
	};
	canvas.draw_rect(
		play,
		&fill(Color::from_argb((255.0 * DIM * alpha) as u8, 0, 0, 0)),
	);
	let band = Rect::from_xywh(
		play.left,
		middle - BAND_H / 2.0 + slide,
		play.width(),
		BAND_H,
	);
	canvas.save_layer_alpha_f(band.with_outset((8.0, 8.0)), alpha);
	canvas.draw_rect(band, &fill(with_alpha(theme::panel(), 0.94)));
	for y in [band.top, band.bottom] {
		canvas.draw_line(
			(band.left, y),
			(band.right, y),
			&stroke(theme::line_soft(), theme::LINE_HAIR_W),
		);
	}
	painter.draw(
		canvas,
		text,
		band,
		Look::new(theme::TYPE_DISPLAY * 1.2, theme::ink())
			.display()
			.center(),
	);
	canvas.restore();
	true
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_banner_comes_holds_and_goes() {
		assert_eq!(TIME, IN + HOLD + OUT);
		assert_eq!(phase(Duration::ZERO), Some((0.0, SLIDE)));
		assert_eq!(phase(Duration::from_millis(500)), Some((1.0, 0.0)));
		let (alpha, slide) = phase(Duration::from_millis(1250)).unwrap();
		assert!((alpha - 0.5).abs() < 0.01 && slide == 0.0);
		assert_eq!(phase(TIME), None);
	}
}
