//! Marks of a card table, drawn in code: a die, crossed swords, the score as a row of
//! diamonds, a medallion, the tray cards rest in, the chip on what was picked, and the icon
//! of each kind of question.

use arbiter_x_kit::draw as paint;
use arbiter_x_kit::draw::with_alpha;
use arbiter_x_kit::text::{Look, Text};
use arbiter_x_kit::theme;
use arbiter_x_kit::ui::*;
use skia_safe::{Canvas, Color, Point, RRect, Rect};

/// A tray on the table (a row of cards with no mat of its own): sunk a little, darker than
/// the ground under it, in a hairline as the mats have.
pub fn tray(canvas: &Canvas, rect: Rect) {
	let shape = paint::rounded(rect, crate::sizes::RADIUS_MAT);
	arbiter_x_kit::draw::shape(canvas, shape, &paint::fill(crate::theme::tray_fill()));
	let shade = Rect::from_ltrb(rect.left, rect.top, rect.right, rect.top + 12.0);
	canvas.save();
	arbiter_x_kit::draw::clip(canvas, shape);
	canvas.draw_rect(
		shade,
		&paint::vertical(shade, theme::edge_shade(), theme::edge_shade().with_a(0)),
	);
	canvas.restore();
	arbiter_x_kit::draw::shape(
		canvas,
		shape,
		&paint::stroke(crate::theme::line_mat(), theme::LINE_HAIR_W),
	);
}

/// A die `size` across, its `face` (1 to 6) in ivory pips on `color`, turned `angle` degrees.
pub fn die(canvas: &Canvas, center: Point, size: f32, face: u8, color: Color, angle: f32) {
	canvas.save();
	canvas.rotate(angle, Some(center));
	let rect = Rect::from_xywh(center.x - size / 2.0, center.y - size / 2.0, size, size);
	let shape = paint::rounded(rect, size * 0.2);
	shadow(canvas, shape, size * 0.12, size * 0.06, 0.55);
	arbiter_x_kit::draw::shape(canvas, shape, &paint::fill(color));
	arbiter_x_kit::draw::shape(
		canvas,
		shape.with_inset((1.0, 1.0)),
		&paint::stroke(lighter(color, 0.25), 2.0),
	);
	let step = size * 0.25;
	let pips: &[(f32, f32)] = match face {
		1 => &[(0.0, 0.0)],
		2 => &[(-1.0, -1.0), (1.0, 1.0)],
		3 => &[(-1.0, -1.0), (0.0, 0.0), (1.0, 1.0)],
		4 => &[(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)],
		5 => &[
			(-1.0, -1.0),
			(1.0, -1.0),
			(0.0, 0.0),
			(-1.0, 1.0),
			(1.0, 1.0),
		],
		_ => &[
			(-1.0, -1.0),
			(1.0, -1.0),
			(-1.0, 0.0),
			(1.0, 0.0),
			(-1.0, 1.0),
			(1.0, 1.0),
		],
	};
	for (x, y) in pips {
		canvas.draw_circle(
			Point::new(center.x + x * step, center.y + y * step),
			size * 0.085,
			&paint::fill(theme::ink()),
		);
	}
	canvas.restore();
}

/// A medallion: a dark disc in a double ring of the frame's metal, with a number in the
/// display face (a player's score).
pub fn medallion(painter: &Text, canvas: &Canvas, center: Point, radius: f32, text: &str) {
	canvas.draw_circle(
		Point::new(center.x, center.y + 2.0),
		radius + 0.5,
		&paint::fill(crate::theme::SHADOW_REST),
	);
	let disc = Rect::from_xywh(
		center.x - radius,
		center.y - radius,
		radius * 2.0,
		radius * 2.0,
	);
	let mut face = paint::vertical(disc, lighter(theme::rail(), 0.1), theme::rail());
	face.set_anti_alias(true);
	canvas.draw_circle(center, radius, &face);
	canvas.draw_circle(
		center,
		radius - 0.75,
		&paint::stroke(theme::frame().with_a(255), 1.5),
	);
	canvas.draw_circle(
		center,
		radius - 4.0,
		&paint::stroke(
			with_alpha(theme::frame(), theme::PLAQUE_LINE),
			theme::LINE_HAIR_W,
		),
	);
	painter.draw(
		canvas,
		text,
		disc,
		Look::new(radius * 1.05, theme::ink()).display().center(),
	);
}

/// How wide `picked_chip` draws `text`.
pub fn picked_chip_width(painter: &Text, text: &str, scale: f32) -> f32 {
	painter.label_width(&text.to_uppercase(), 10.5 * scale) + 32.0 * scale
}

/// A chip on a card or place already picked: ivory, with a check and what happens to it.
pub fn picked_chip(painter: &Text, canvas: &Canvas, text: &str, top: Point, scale: f32) -> Rect {
	let size = 10.5 * scale;
	// Written in capitals already, it is drawn as it is.
	let label = if text.chars().any(char::is_lowercase) {
		std::borrow::Cow::Owned(text.to_uppercase())
	} else {
		std::borrow::Cow::Borrowed(text)
	};
	let icon = 12.0 * scale;
	let width = painter.label_width(&label, size) + 20.0 * scale + icon;
	let pill = Rect::from_xywh(top.x - width / 2.0, top.y, width, 19.0 * scale);
	let shape = paint::rounded(pill, pill.height() / 2.0);
	shadow(canvas, shape, 6.0, 2.0, 0.5);
	arbiter_x_kit::draw::shape(canvas, shape, &paint::fill(theme::ink()));
	let c = Point::new(pill.left + 8.0 * scale + icon / 2.0, pill.center_y());
	let check = skia_safe::Path::polygon(
		&[
			Point::new(c.x - 0.4 * icon, c.y),
			Point::new(c.x - 0.1 * icon, c.y + 0.3 * icon),
			Point::new(c.x + 0.42 * icon, c.y - 0.32 * icon),
		],
		false,
		None,
		None,
	);
	let mut stroke = paint::stroke(theme::ink_on_ivory(), 1.8 * scale);
	stroke.set_stroke_cap(skia_safe::paint::Cap::Round);
	stroke.set_stroke_join(skia_safe::paint::Join::Round);
	canvas.draw_path(&check, &stroke);
	painter.draw(
		canvas,
		&label,
		Rect::from_ltrb(
			pill.left + 10.0 * scale + icon,
			pill.top,
			pill.right - 6.0 * scale,
			pill.bottom,
		),
		Look::new(size, theme::ink_on_ivory()).bold().center(),
	);
	pill
}

/// Two crossed swords (a showdown), `size` tall around `center`, in `color`; each sword is
/// edged in `edge` so the one on top reads where they cross.
pub fn crossed_swords(canvas: &Canvas, center: Point, size: f32, color: Color, edge: Color) {
	let sword = |degrees: f32| {
		let u = size;
		let mut path = skia_safe::PathBuilder::new();
		// The blade, pointed at the top.
		path.move_to((0.0, -0.52 * u));
		path.line_to((0.055 * u, -0.40 * u));
		path.line_to((0.055 * u, 0.16 * u));
		path.line_to((-0.055 * u, 0.16 * u));
		path.line_to((-0.055 * u, -0.40 * u));
		path.close();
		// The guard, the grip and the pommel.
		path.add_rect(
			Rect::from_ltrb(-0.19 * u, 0.16 * u, 0.19 * u, 0.225 * u),
			None,
			None,
		);
		path.add_rect(
			Rect::from_ltrb(-0.04 * u, 0.225 * u, 0.04 * u, 0.40 * u),
			None,
			None,
		);
		path.add_circle((0.0, 0.445 * u), 0.06 * u, None);
		let path = path.detach();
		canvas.save();
		canvas.translate((center.x, center.y));
		canvas.rotate(degrees, None);
		canvas.draw_path(&path, &paint::stroke(edge, (0.07 * u).max(1.0)));
		canvas.draw_path(&path, &paint::fill(color));
		canvas.restore();
	};
	sword(-45.0);
	sword(45.0);
}

/// What a question or a popup asks, as a small drawn icon, so each kind of ask is told apart
/// at a glance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskIcon {
	/// A showdown or a fight: crossed swords.
	Swords,
	/// An ability or a trigger: a lightning bolt.
	Bolt,
	/// A card played: a card with a spark.
	Play,
	/// Choose a target: a reticle.
	Target,
	/// Choose a place: a pin.
	Place,
	/// Discard: a card going down.
	Discard,
	/// Take a card (a dig): a card coming up.
	Take,
	/// Choose between answers: a fork of two arrows.
	Choice,
	/// Pay: a gem.
	Pay,
	/// Assign combat damage: a burst.
	Damage,
}

/// The corners of the damage icon's burst.
const BURST: usize = 16;

/// Draws `icon`, `size` tall around `center`.
pub fn ask_icon(
	canvas: &Canvas,
	icon: AskIcon,
	center: Point,
	size: f32,
	color: Color,
	back: Color,
) {
	let u = size;
	let line = paint::stroke(color, (0.09 * u).max(1.2));
	let at = |x: f32, y: f32| Point::new(center.x + x * u, center.y + y * u);
	// No icon has more corners than the burst.
	let polygon = |points: &[(f32, f32)]| {
		let mut corners = [Point::default(); BURST];
		let count = points.len().min(BURST);
		for (corner, (x, y)) in corners.iter_mut().zip(points) {
			*corner = at(*x, *y);
		}
		skia_safe::Path::polygon(&corners[..count], true, None, None)
	};
	let card = |dx: f32, dy: f32| {
		Rect::from_xywh(
			center.x + (dx - 0.2) * u,
			center.y + (dy - 0.28) * u,
			0.4 * u,
			0.56 * u,
		)
	};
	let arrow = |x: f32, from: f32, to: f32| {
		canvas.draw_line(at(x, from), at(x, to), &line);
		let dir = if to > from { 1.0 } else { -1.0 };
		canvas.draw_path(
			&polygon(&[
				(x - 0.13, to - 0.1 * dir),
				(x + 0.13, to - 0.1 * dir),
				(x, to + 0.08 * dir),
			]),
			&paint::fill(color),
		);
	};
	match icon {
		AskIcon::Swords => crossed_swords(canvas, center, u, color, back),
		AskIcon::Bolt => {
			canvas.draw_path(
				&polygon(&[
					(0.08, -0.48),
					(-0.24, 0.06),
					(-0.02, 0.06),
					(-0.1, 0.48),
					(0.24, -0.08),
					(0.02, -0.08),
				]),
				&paint::fill(color),
			);
		}
		AskIcon::Play => {
			arbiter_x_kit::draw::shape(canvas, paint::rounded(card(-0.06, 0.04), 0.05 * u), &line);
			canvas.draw_path(
				&polygon(&[
					(0.28, -0.46),
					(0.33, -0.33),
					(0.46, -0.28),
					(0.33, -0.23),
					(0.28, -0.1),
					(0.23, -0.23),
					(0.1, -0.28),
					(0.23, -0.33),
				]),
				&paint::fill(color),
			);
		}
		AskIcon::Target => {
			canvas.draw_circle(center, 0.32 * u, &line);
			canvas.draw_circle(center, 0.07 * u, &paint::fill(color));
			for (x0, y0, x1, y1) in [
				(0.0, -0.5, 0.0, -0.2),
				(0.0, 0.2, 0.0, 0.5),
				(-0.5, 0.0, -0.2, 0.0),
				(0.2, 0.0, 0.5, 0.0),
			] {
				canvas.draw_line(at(x0, y0), at(x1, y1), &line);
			}
		}
		AskIcon::Place => {
			let mut path = skia_safe::PathBuilder::new();
			path.move_to(at(0.0, 0.48));
			path.cubic_to(at(-0.12, 0.2), at(-0.32, 0.02), at(-0.32, -0.16));
			path.cubic_to(at(-0.32, -0.36), at(-0.17, -0.48), at(0.0, -0.48));
			path.cubic_to(at(0.17, -0.48), at(0.32, -0.36), at(0.32, -0.16));
			path.cubic_to(at(0.32, 0.02), at(0.12, 0.2), at(0.0, 0.48));
			path.close();
			canvas.draw_path(&path.detach(), &paint::fill(color));
			canvas.draw_circle(at(0.0, -0.16), 0.11 * u, &paint::fill(back));
		}
		AskIcon::Discard => {
			arbiter_x_kit::draw::shape(canvas, paint::rounded(card(-0.14, -0.06), 0.05 * u), &line);
			arrow(0.3, -0.3, 0.32);
		}
		AskIcon::Take => {
			arbiter_x_kit::draw::shape(canvas, paint::rounded(card(-0.14, 0.06), 0.05 * u), &line);
			arrow(0.3, 0.32, -0.3);
		}
		AskIcon::Choice => {
			canvas.draw_line(at(0.0, 0.46), at(0.0, 0.04), &line);
			canvas.draw_line(at(0.0, 0.04), at(-0.3, -0.3), &line);
			canvas.draw_line(at(0.0, 0.04), at(0.3, -0.3), &line);
			canvas.draw_path(
				&polygon(&[(-0.42, -0.44), (-0.18, -0.38), (-0.36, -0.2)]),
				&paint::fill(color),
			);
			canvas.draw_path(
				&polygon(&[(0.42, -0.44), (0.18, -0.38), (0.36, -0.2)]),
				&paint::fill(color),
			);
		}
		AskIcon::Pay => {
			canvas.draw_path(
				&polygon(&[(0.0, -0.46), (0.36, 0.0), (0.0, 0.46), (-0.36, 0.0)]),
				&paint::fill(color),
			);
			canvas.draw_path(
				&polygon(&[(0.0, -0.22), (0.17, 0.0), (0.0, 0.22), (-0.17, 0.0)]),
				&paint::fill(back),
			);
		}
		AskIcon::Damage => {
			let points: [(f32, f32); BURST] = std::array::from_fn(|index| {
				let angle = index as f32 * std::f32::consts::PI / 8.0;
				let radius = if index % 2 == 0 { 0.48 } else { 0.22 };
				(angle.sin() * radius, -angle.cos() * radius)
			});
			canvas.draw_path(&polygon(&points), &paint::fill(color));
		}
	}
}

/// An icon on a round disc: the panel color, an ivory edge.
pub fn ask_badge(canvas: &Canvas, icon: AskIcon, center: Point, radius: f32) {
	canvas.draw_circle(
		Point::new(center.x, center.y + 2.0),
		radius + 1.0,
		&paint::fill(crate::theme::SHADOW_HOVER),
	);
	canvas.draw_circle(center, radius, &paint::fill(theme::panel()));
	canvas.draw_circle(center, radius - 0.75, &paint::stroke(theme::ink(), 1.5));
	ask_icon(
		canvas,
		icon,
		center,
		radius * 1.3,
		theme::ink(),
		theme::panel(),
	);
}

/// One ring of `calling_ring`, from its start to the next's.
const RING_EVERY: f32 = 2.4;
/// The part of that time it spreads; it rests for the other.
const RING_SPREADS: f32 = 0.6;
/// How far past its shape it goes.
const RING_REACH: f32 = 13.0;

/// How far a ring is out of its shape and how strong, `seconds` after it began calling
/// (`None`: a still one, for a table without animations).
fn ring_at(seconds: Option<f32>) -> (f32, f32) {
	let Some(seconds) = seconds else {
		return (4.0, 0.6);
	};
	let t = (seconds % RING_EVERY / RING_EVERY / RING_SPREADS).min(1.0);
	(RING_REACH * (1.0 - (1.0 - t).powi(2)), 0.85 * (1.0 - t))
}

/// The game waits for its player here: a gold ring spreads from `shape` and fades, again and
/// again, `seconds` after it began (`None`: a still ring).
pub fn calling_ring(canvas: &Canvas, shape: RRect, seconds: Option<f32>) {
	let (out, alpha) = ring_at(seconds);
	if alpha > 0.0 {
		arbiter_x_kit::draw::shape(
			canvas,
			shape.with_outset((out, out)),
			&paint::stroke(with_alpha(theme::accent(), alpha), 2.0),
		);
	}
}

/// The score as a row of diamonds from `left` around `center_y`, one per point to win (at
/// most 12), filled up to `points`; returns the right edge.
pub fn points_track(
	canvas: &Canvas,
	left: f32,
	center_y: f32,
	points: u32,
	victory: u32,
	size: f32,
) -> f32 {
	let count = victory.clamp(1, 12) as usize;
	let gap = size * 0.3;
	let half = size / 2.0;
	// One diamond, drawn at each point's place.
	let diamond = skia_safe::Path::polygon(
		&[
			Point::new(0.0, -half),
			Point::new(half * 0.8, 0.0),
			Point::new(0.0, half),
			Point::new(-half * 0.8, 0.0),
		],
		true,
		None,
		None,
	);
	let (full, empty) = (
		paint::fill(theme::ink()),
		paint::stroke(with_alpha(theme::ink(), 0.35), 1.2),
	);
	for index in 0..count {
		let cx = left + half + index as f32 * (size + gap);
		canvas.save();
		canvas.translate((cx, center_y));
		canvas.draw_path(
			&diamond,
			if index < points as usize {
				&full
			} else {
				&empty
			},
		);
		canvas.restore();
	}
	left + count as f32 * (size + gap) - gap
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The ring starts on its shape, goes out as it fades, rests, then starts again; without
	/// animations it stands still and shows.
	#[test]
	fn a_calling_ring_spreads_fades_and_starts_again() {
		let spreads = RING_EVERY * RING_SPREADS;
		let (start, half) = (ring_at(Some(0.0)), ring_at(Some(spreads / 2.0)));
		assert_eq!(start.0, 0.0);
		assert!(half.0 > start.0 && half.1 < start.1 && half.1 > 0.0);
		assert_eq!(ring_at(Some(spreads + 0.1)).1, 0.0, "it rests");
		assert!(ring_at(Some(RING_EVERY + 0.01)).1 > 0.8, "and starts again");
		assert!(ring_at(None).1 > 0.0);
	}
}
