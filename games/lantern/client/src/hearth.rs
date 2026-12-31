//! The fireplace: a mantel, its stones and a fire, drawn in any room it is given.

use arbiter_x_kit::draw::{fill, mix, radial, rounded, shadow, stroke, vertical, with_alpha};
use arbiter_x_kit::ui;
use skia_safe::{Canvas, Color, Path, PathBuilder, Point, Rect};

use crate::emblem::flame;

const STONE: Color = Color::from_rgb(92, 78, 68);
const BEAM: Color = Color::from_rgb(112, 68, 38);
/// The moment the fire is drawn at when nothing moves, in seconds.
pub const AT_REST: f32 = 3.0;

/// The opening: a low arch.
fn mouth(area: Rect) -> Path {
	let spring = area.top + area.height() * 0.38;
	let mut path = PathBuilder::new();
	path.move_to((area.left, area.bottom));
	path.line_to((area.left, spring));
	path.cubic_to(
		(area.left, area.top - area.height() * 0.1),
		(area.right, area.top - area.height() * 0.1),
		(area.right, spring),
	);
	path.line_to((area.right, area.bottom));
	path.close();
	path.detach()
}

/// The stones around the opening, in rows that do not line up.
fn stones(canvas: &Canvas, wall: Rect) {
	canvas.draw_rect(wall, &fill(mix(STONE, Color::BLACK, 0.6)));
	let rows = 9;
	let high = wall.height() / rows as f32;
	let wide = high * 2.1;
	for row in 0..rows {
		let mut left = wall.left - if row % 2 == 0 { 0.0 } else { wide / 2.0 };
		let mut column = 0;
		while left < wall.right {
			let stone = Rect::from_ltrb(
				left.max(wall.left) + 1.5,
				wall.top + row as f32 * high + 1.5,
				(left + wide).min(wall.right) - 1.5,
				wall.top + (row + 1) as f32 * high - 1.5,
			);
			let tone = ((row * 7 + column * 13) % 10) as f32 / 10.0;
			let color = mix(STONE, Color::from_rgb(132, 92, 68), tone * 0.55);
			if stone.width() > 2.0 {
				let paint = vertical(
					stone,
					mix(color, Color::WHITE, 0.08),
					mix(color, Color::BLACK, 0.3),
				);
				canvas.draw_rrect(rounded(stone, high * 0.16), &paint);
			}
			left += wide;
			column += 1;
		}
	}
}

/// Draws the fireplace in `room`, its fire `seconds` into its life; `sparks` rise from it.
pub fn draw(canvas: &Canvas, room: Rect, seconds: f32, sparks: usize) {
	let mantel = Rect::from_xywh(room.left, room.top, room.width(), room.height() * 0.1);
	let wall = Rect::from_ltrb(
		room.left + room.width() * 0.04,
		mantel.bottom,
		room.right - room.width() * 0.04,
		room.bottom,
	);
	stones(canvas, wall);
	let inside = Rect::from_ltrb(
		wall.left + wall.width() * 0.17,
		wall.top + wall.height() * 0.2,
		wall.right - wall.width() * 0.17,
		wall.bottom,
	);
	let hole = mouth(inside);
	canvas.save();
	canvas.clip_path(&hole, None, true);
	canvas.draw_rect(
		inside.with_outset((4.0, 30.0)),
		&fill(Color::from_rgb(18, 8, 5)),
	);
	let heart = Point::new(inside.center_x(), inside.bottom - inside.height() * 0.2);
	// The light of the fire breathes.
	let breath = 1.0 + 0.05 * (seconds * 5.1).sin() + 0.03 * (seconds * 8.7).sin();
	let colors = [
		Color::from_argb(235, 255, 146, 48),
		Color::from_argb(120, 190, 56, 14),
		Color::from_argb(0, 90, 20, 4),
	];
	if let Some(shader) = radial(heart, inside.width() * 0.62 * breath, &colors, None) {
		let mut glow = fill(Color::WHITE);
		glow.set_shader(shader);
		canvas.draw_rect(inside.with_outset((4.0, 30.0)), &glow);
	}
	fire(canvas, inside, seconds);
	logs(canvas, inside);
	ui::embers(canvas, inside, seconds * 1.6, sparks);
	canvas.restore();
	canvas.draw_path(
		&hole,
		&stroke(Color::from_rgb(38, 26, 20), room.width() * 0.012),
	);
	shadow(canvas, rounded(mantel, 4.0), 12.0, 6.0, 0.6);
	canvas.draw_rrect(
		rounded(mantel, 4.0),
		&vertical(
			mantel,
			mix(BEAM, Color::WHITE, 0.14),
			mix(BEAM, Color::BLACK, 0.45),
		),
	);
	let line = stroke(with_alpha(Color::BLACK, 0.3), 1.0);
	for part in [0.35, 0.62] {
		let y = mantel.top + mantel.height() * part;
		canvas.draw_line((mantel.left + 6.0, y), (mantel.right - 6.0, y), &line);
	}
}

/// Its flames, the far ones first: each sways and stretches at its own pace.
fn fire(canvas: &Canvas, inside: Rect, seconds: f32) {
	let path = flame();
	let layers = [
		(Color::from_rgb(196, 54, 16), 1.0),
		(Color::from_rgb(250, 124, 28), 0.72),
		(Color::from_rgb(255, 214, 112), 0.42),
	];
	for (color, size) in layers {
		for (place, (x, tall)) in [(-0.25, 0.5), (0.24, 0.56), (-0.02, 0.74)]
			.into_iter()
			.enumerate()
		{
			let own = place as f32 * 1.9 + size;
			let sway =
				(seconds * 3.1 + own).sin() * 0.045 + (seconds * 7.3 + own * 2.0).sin() * 0.02;
			let reach = 1.0 + 0.07 * (seconds * 5.3 + own * 1.3).sin();
			let high = inside.height() * tall * size;
			canvas.save();
			canvas.translate((
				inside.center_x() + inside.width() * x,
				inside.bottom - inside.height() * 0.13,
			));
			canvas.skew((sway * 3.0, 0.0));
			canvas.scale((high / 90.0, high * reach / 90.0));
			// It stands on its foot.
			canvas.translate((0.0, -44.0));
			canvas.draw_path(&path, &fill(color));
			canvas.restore();
		}
	}
}

fn logs(canvas: &Canvas, inside: Rect) {
	let thick = inside.height() * 0.12;
	let bark = Color::from_rgb(74, 42, 24);
	for (angle, x, y) in [(-7.0, -0.05, 0.6), (6.0, 0.04, 1.5)] {
		let center = Point::new(
			inside.center_x() + inside.width() * x,
			inside.bottom - thick * y,
		);
		canvas.save();
		canvas.translate(center);
		canvas.rotate(angle, None);
		let half = inside.width() * 0.36;
		let log = Rect::from_ltrb(-half, -thick / 2.0, half, thick / 2.0);
		let paint = vertical(
			log,
			mix(bark, Color::from_rgb(255, 130, 50), 0.35),
			mix(bark, Color::BLACK, 0.4),
		);
		canvas.draw_rrect(rounded(log, thick / 2.0), &paint);
		let end = Point::new(half - thick * 0.45, 0.0);
		canvas.draw_circle(end, thick * 0.42, &fill(Color::from_rgb(190, 134, 82)));
		canvas.draw_circle(
			end,
			thick * 0.22,
			&stroke(Color::from_rgb(128, 82, 48), 1.2),
		);
		canvas.restore();
	}
}
