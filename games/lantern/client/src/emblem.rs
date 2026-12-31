//! The drawings of the cards: one for what each card is for. They are paths in a square of 100
//! around the origin, so a card needs no picture.

use arbiter_x_kernel_lantern::cards::{Aim, Card, Effect, Type};
use arbiter_x_kit::draw::{fill, rounded, stroke};
use skia_safe::{Canvas, Color, Path, PathBuilder, Point, Rect};

use crate::theme::{GOLD, IVORY};

/// What a card's drawing shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Emblem {
	Helm,
	Crown,
	Shield,
	Wing,
	Bow,
	Heart,
	Pages,
	Flame,
	Flames,
	Bolt,
	Snuffed,
	Sword,
	Lantern,
}

/// What stands for `card`, from what it is and does.
pub fn of(card: &Card) -> Emblem {
	let effect = |other: Emblem| match card.effect {
		Some(Effect::Damage {
			aim: Aim::Units, ..
		}) => Emblem::Flames,
		Some(Effect::Damage {
			aim: Aim::Player | Aim::Any,
			..
		}) => Emblem::Bolt,
		Some(Effect::Damage { .. }) => Emblem::Flame,
		Some(Effect::Destroy) => Emblem::Snuffed,
		Some(Effect::Draw(_)) => Emblem::Pages,
		Some(Effect::Heal(_)) => Emblem::Heart,
		None => other,
	};
	match card.is {
		Type::Unit if card.copies == 1 => Emblem::Crown,
		Type::Unit if card.guard => Emblem::Shield,
		Type::Unit if card.swift => Emblem::Wing,
		Type::Unit => match effect(Emblem::Helm) {
			Emblem::Flame => Emblem::Bow,
			other => other,
		},
		Type::Spell => effect(Emblem::Flame),
		Type::Gear if card.guard => Emblem::Shield,
		Type::Gear => Emblem::Sword,
		Type::Lantern => Emblem::Lantern,
	}
}

type Pair = (f32, f32);

fn polygon(points: &[Pair]) -> Path {
	let points: Vec<Point> = points.iter().map(|at| Point::from(*at)).collect();
	Path::polygon(&points, true, None, None)
}

/// A closed shape of curves: each is its two controls and its end.
fn curves(from: Pair, parts: &[[Pair; 3]]) -> Path {
	let mut path = PathBuilder::new();
	path.move_to(from);
	for [one, two, to] in parts {
		path.cubic_to(*one, *two, *to);
	}
	path.close();
	path.detach()
}

/// A flame that stands on the origin's line `y = 44`.
pub fn flame() -> Path {
	curves(
		(2.0, -46.0),
		&[
			[(8.0, -22.0), (32.0, -10.0), (28.0, 18.0)],
			[(25.0, 37.0), (12.0, 44.0), (0.0, 44.0)],
			[(-15.0, 44.0), (-28.0, 34.0), (-28.0, 15.0)],
			[(-28.0, 0.0), (-17.0, -6.0), (-15.0, -21.0)],
			[(-8.0, -14.0), (-5.0, -8.0), (-5.0, -2.0)],
			[(4.0, -14.0), (6.0, -30.0), (2.0, -46.0)],
		],
	)
}

/// A flame with its heart, `size` wide around `at`.
pub fn draw_flame(canvas: &Canvas, at: Point, size: f32, outer: Color, inner: Color) {
	canvas.save();
	canvas.translate(at);
	canvas.scale((size / 100.0, size / 100.0));
	let path = flame();
	canvas.draw_path(&path, &fill(outer));
	canvas.translate((0.0, 19.0));
	canvas.scale((0.55, 0.55));
	canvas.draw_path(&path, &fill(inner));
	canvas.restore();
}

/// A shield's outline.
fn shield() -> Path {
	curves(
		(0.0, -42.0),
		&[
			[(12.0, -34.0), (24.0, -32.0), (34.0, -32.0)],
			[(36.0, 8.0), (24.0, 32.0), (0.0, 44.0)],
			[(-24.0, 32.0), (-36.0, 8.0), (-34.0, -32.0)],
			[(-24.0, -32.0), (-12.0, -34.0), (0.0, -42.0)],
		],
	)
}

/// A Shield in `rect`: whole, or its outline when it is broken.
pub fn draw_shield(canvas: &Canvas, rect: Rect, color: Color, whole: bool) {
	canvas.save();
	canvas.translate(rect.center());
	canvas.scale((rect.width() / 80.0, rect.height() / 90.0));
	let path = shield();
	if whole {
		canvas.draw_path(&path, &fill(color));
		let shade = Color::from_argb(60, 0, 0, 0);
		canvas.draw_path(
			&polygon(&[(0.0, -42.0), (34.0, -32.0), (28.0, 14.0), (0.0, 44.0)]),
			&fill(shade),
		);
	}
	canvas.draw_path(&path, &stroke(color, 5.0));
	canvas.restore();
}

fn lantern(canvas: &Canvas, dark: Color) {
	let iron = fill(IVORY);
	canvas.draw_circle((0.0, -38.0), 9.0, &stroke(IVORY, 4.0));
	canvas.draw_path(
		&polygon(&[(-10.0, -32.0), (10.0, -32.0), (26.0, -18.0), (-26.0, -18.0)]),
		&iron,
	);
	let glass = Rect::from_ltrb(-21.0, -16.0, 21.0, 32.0);
	canvas.draw_rrect(rounded(glass, 5.0), &fill(dark));
	draw_flame(
		canvas,
		Point::new(0.0, 8.0),
		44.0,
		Color::from_rgb(255, 150, 50),
		Color::from_rgb(255, 232, 150),
	);
	canvas.draw_rrect(rounded(glass, 5.0), &stroke(IVORY, 4.0));
	canvas.draw_rect(Rect::from_ltrb(-27.0, 32.0, 27.0, 42.0), &iron);
}

/// Draws `emblem` around `center`, `size` wide; `dark` is the ground it stands on.
pub fn draw(canvas: &Canvas, emblem: Emblem, center: Point, size: f32, dark: Color) {
	canvas.save();
	canvas.translate(center);
	canvas.scale((size / 100.0, size / 100.0));
	let (light, gold) = (fill(IVORY), fill(GOLD));
	let line = |color: Color, width: f32| {
		let mut paint = stroke(color, width);
		paint.set_stroke_cap(skia_safe::PaintCap::Round);
		paint
	};
	match emblem {
		Emblem::Helm => {
			let plume = curves(
				(-4.0, -28.0),
				&[
					[(0.0, -50.0), (30.0, -48.0), (36.0, -22.0)],
					[(24.0, -34.0), (10.0, -32.0), (4.0, -24.0)],
					[(0.0, -24.0), (-2.0, -26.0), (-4.0, -28.0)],
				],
			);
			canvas.draw_path(&plume, &gold);
			let dome = curves(
				(-28.0, 40.0),
				&[
					[(-28.0, 20.0), (-28.0, 4.0), (-28.0, -2.0)],
					[(-28.0, -38.0), (28.0, -38.0), (28.0, -2.0)],
					[(28.0, 4.0), (28.0, 20.0), (28.0, 40.0)],
				],
			);
			canvas.draw_path(&dome, &light);
			canvas.draw_rect(Rect::from_ltrb(-20.0, 0.0, 20.0, 8.0), &fill(dark));
			canvas.draw_rect(Rect::from_ltrb(-3.5, 0.0, 3.5, 40.0), &fill(dark));
		}
		Emblem::Crown => {
			let crown = [
				(-36.0, 30.0),
				(-40.0, -18.0),
				(-18.0, 4.0),
				(0.0, -34.0),
				(18.0, 4.0),
				(40.0, -18.0),
				(36.0, 30.0),
			];
			canvas.draw_path(&polygon(&crown), &gold);
			for (x, y) in [(-40.0, -22.0), (0.0, -38.0), (40.0, -22.0)] {
				canvas.draw_circle((x, y), 6.0, &light);
			}
			canvas.draw_rect(Rect::from_ltrb(-36.0, 18.0, 36.0, 24.0), &fill(dark));
		}
		Emblem::Shield => {
			canvas.draw_path(&shield(), &light);
			canvas.scale((0.76, 0.76));
			canvas.draw_path(&shield(), &fill(dark));
			canvas.scale((1.32, 1.32));
			canvas.draw_rect(Rect::from_ltrb(-4.0, -30.0, 4.0, 34.0), &gold);
			canvas.draw_rect(Rect::from_ltrb(-25.0, -8.0, 25.0, 0.0), &gold);
		}
		Emblem::Wing => {
			for (place, reach) in [44.0, 36.0, 26.0].into_iter().enumerate() {
				let top = -34.0 + place as f32 * 22.0;
				let feather = curves(
					(-34.0, top + 26.0),
					&[
						[(-26.0, top), (4.0, top - 6.0), (reach, top - 6.0)],
						[
							(reach - 6.0, top + 14.0),
							(0.0, top + 22.0),
							(-34.0, top + 26.0),
						],
						[
							(-34.0, top + 26.0),
							(-34.0, top + 26.0),
							(-34.0, top + 26.0),
						],
					],
				);
				canvas.draw_path(&feather, if place == 1 { &gold } else { &light });
			}
		}
		Emblem::Bow => {
			let mut bow = PathBuilder::new();
			bow.move_to((-12.0, -42.0));
			bow.cubic_to((34.0, -28.0), (34.0, 28.0), (-12.0, 42.0));
			canvas.draw_path(&bow.detach(), &line(IVORY, 7.0));
			canvas.draw_line((-12.0, -42.0), (-12.0, 42.0), &line(IVORY, 2.5));
			canvas.draw_line((-38.0, 0.0), (36.0, 0.0), &line(GOLD, 5.0));
			canvas.draw_path(&polygon(&[(48.0, 0.0), (30.0, -11.0), (30.0, 11.0)]), &gold);
		}
		Emblem::Heart => {
			let heart = curves(
				(0.0, 38.0),
				&[
					[(-60.0, 0.0), (-38.0, -46.0), (0.0, -16.0)],
					[(38.0, -46.0), (60.0, 0.0), (0.0, 38.0)],
				],
			);
			canvas.draw_path(&heart, &light);
			canvas.draw_rect(Rect::from_ltrb(-4.5, -12.0, 4.5, 18.0), &fill(dark));
			canvas.draw_rect(Rect::from_ltrb(-15.0, -1.5, 15.0, 7.5), &fill(dark));
		}
		Emblem::Pages => {
			for (angle, color) in [(-14.0, GOLD), (10.0, IVORY)] {
				canvas.save();
				canvas.rotate(angle, None);
				let page = Rect::from_ltrb(-22.0, -34.0, 24.0, 34.0);
				canvas.draw_rrect(rounded(page, 5.0), &fill(color));
				canvas.draw_rrect(rounded(page, 5.0), &stroke(dark, 3.0));
				canvas.restore();
			}
			canvas.rotate(10.0, None);
			for y in [-16.0, -3.0, 10.0] {
				canvas.draw_line((-12.0, y), (14.0, y), &line(dark, 4.0));
			}
		}
		Emblem::Flame => draw_flame(canvas, Point::default(), 100.0, IVORY, GOLD),
		Emblem::Flames => {
			for (x, y, size) in [(-27.0, 14.0, 62.0), (27.0, 14.0, 62.0), (0.0, -4.0, 86.0)] {
				draw_flame(canvas, Point::new(x, y), size, IVORY, GOLD);
			}
		}
		Emblem::Bolt => {
			let bolt = [
				(10.0, -46.0),
				(-26.0, 8.0),
				(-3.0, 8.0),
				(-12.0, 46.0),
				(26.0, -10.0),
				(3.0, -10.0),
			];
			canvas.draw_path(&polygon(&bolt), &gold);
			canvas.draw_path(&polygon(&bolt), &stroke(IVORY, 4.0));
		}
		Emblem::Snuffed => {
			let wax = Rect::from_ltrb(-15.0, 2.0, 15.0, 42.0);
			canvas.draw_rrect(rounded(wax, 4.0), &light);
			canvas.draw_line((0.0, 2.0), (0.0, -8.0), &line(IVORY, 4.0));
			let mut smoke = PathBuilder::new();
			smoke.move_to((0.0, -14.0));
			smoke.cubic_to((-18.0, -22.0), (18.0, -30.0), (0.0, -46.0));
			canvas.draw_path(&smoke.detach(), &line(GOLD, 5.0));
			canvas.draw_line((-32.0, -28.0), (32.0, 32.0), &line(dark, 9.0));
			canvas.draw_line((-32.0, -28.0), (32.0, 32.0), &line(GOLD, 4.0));
		}
		Emblem::Sword => {
			canvas.rotate(38.0, None);
			let blade = [
				(0.0, -50.0),
				(8.0, -38.0),
				(8.0, 16.0),
				(-8.0, 16.0),
				(-8.0, -38.0),
			];
			canvas.draw_path(&polygon(&blade), &light);
			canvas.draw_line((0.0, -34.0), (0.0, 12.0), &line(dark, 2.0));
			canvas.draw_rrect(
				rounded(Rect::from_ltrb(-22.0, 16.0, 22.0, 24.0), 4.0),
				&gold,
			);
			canvas.draw_rect(Rect::from_ltrb(-4.0, 24.0, 4.0, 42.0), &light);
			canvas.draw_circle((0.0, 45.0), 6.0, &gold);
		}
		Emblem::Lantern => lantern(canvas, dark),
	}
	canvas.restore();
}

#[cfg(test)]
mod tests {
	use super::*;
	use arbiter_x_kernel_lantern::LanternDuel;

	/// Every type has a drawing of its own, and most of the list tells its cards apart.
	#[test]
	fn the_cards_have_their_drawings() {
		let rules = LanternDuel::here();
		let list = rules.list();
		let mut seen = std::collections::HashSet::new();
		for kind in list.kinds() {
			let card = list.card(kind);
			seen.insert(of(card));
			assert_eq!(of(card) == Emblem::Lantern, card.is == Type::Lantern);
		}
		assert!(seen.len() >= 11, "{seen:?}");
	}
}
