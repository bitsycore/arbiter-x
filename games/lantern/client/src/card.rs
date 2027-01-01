//! A card: its face, its back and the light around it. The four types are told apart from afar:
//! each has its color, the shape of its window and the mark at its foot. A unit has an arched
//! door and its strength on a shield, a spell a round eye, a Gear a hexagon and what it adds,
//! a Lantern a lozenge and the turns it burns, as flames.

use std::sync::Arc;

use arbiter_x_kernel_lantern::cards::{Card, Kind, Tier, Type};
use arbiter_x_kit::cache::{ImageCache, key_of};
use arbiter_x_kit::draw::{clip, fill, mix, radial, rounded, shadow, stroke, vertical, with_alpha};
use arbiter_x_kit::para::Set;
use arbiter_x_kit::text::{Align, Look, Text};
use arbiter_x_kit::ui;
use arbiter_x_play_lantern::Library;
use skia_safe::{Canvas, Color, Path, PathBuilder, Point, Rect};

use crate::emblem;
use crate::theme::{CARD_W, GOLD, INK, IVORY, PARCHMENT, PARCHMENT_DEEP, USABLE, card_shape, hue};

/// How many bytes of drawn cards are kept.
const KEPT: usize = 48 << 20;
/// A card narrower than this has no text: its drawing takes the room.
const READABLE: f32 = 100.0;

/// How a card is drawn.
#[derive(Clone, Copy, Default)]
pub struct Shown {
	/// Something can be done with it now.
	pub act: bool,
	/// Nothing can, while others can be used.
	pub dim: bool,
	pub hover: bool,
	/// Picked, attacking or attacked.
	pub picked: bool,
}

/// What a flight shows: a card, or the back of one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
	Front(Kind),
	Back,
}

/// The cards' faces, each drawn once at each size.
pub struct Faces {
	pub library: Arc<Library>,
	pub drawn: ImageCache,
}

impl Faces {
	pub fn new(library: Arc<Library>) -> Faces {
		Faces {
			library,
			drawn: ImageCache::new(KEPT),
		}
	}

	pub fn draw(&self, text: &Text, canvas: &Canvas, rect: Rect, kind: Kind, look: Shown) {
		lit(canvas, rect, look, 0.45);
		let small = rect.width() < READABLE;
		(self.drawn).keyed_when(canvas, rect, 1.0, key_of((kind, small)), |canvas, rect| {
			front(text, canvas, rect, self.library.card(kind), small);
			true
		});
		if look.dim {
			let shade = fill(with_alpha(arbiter_x_kit::theme::table(), 0.5));
			canvas.draw_rrect(card_shape(rect), &shade);
		}
		if look.act && !look.picked {
			usable(canvas, rect, look.hover);
		}
	}

	/// A card to read, as large as `rect`.
	pub fn read(&self, text: &Text, canvas: &Canvas, rect: Rect, kind: Kind) {
		shadow(canvas, card_shape(rect), 30.0, 14.0, 0.7);
		self.draw(text, canvas, rect, kind, Shown::default());
	}

	pub fn back(&self, canvas: &Canvas, rect: Rect, look: Shown) {
		lit(canvas, rect, look, 0.35);
		(self.drawn).keyed_when(canvas, rect, 1.0, key_of("back"), |canvas, rect| {
			back(canvas, rect);
			true
		});
	}

	pub fn face(&self, text: &Text, canvas: &Canvas, rect: Rect, face: Face) {
		match face {
			Face::Front(kind) => self.draw(text, canvas, rect, kind, Shown::default()),
			Face::Back => self.back(canvas, rect, Shown::default()),
		}
	}
}

/// A card's shadow, and the light of its state around it.
fn lit(canvas: &Canvas, rect: Rect, look: Shown, shade: f32) {
	let shape = card_shape(rect);
	shadow(canvas, shape, 8.0, 4.0, shade);
	if look.picked {
		ui::pick_ring(canvas, shape);
	} else if look.hover && !look.act {
		ui::hover_glow(canvas, shape);
	}
}

/// The edge of a card that can be used: a wide green line over the card's own edge, so that no
/// part of it is hidden by the card, and its light around it.
fn usable(canvas: &Canvas, rect: Rect, strong: bool) {
	let shape = card_shape(rect);
	let s = rect.width().min(rect.height()) / CARD_W;
	let wide = s * if strong { 6.0 } else { 5.0 };
	for (out, alpha) in [(4.0, 0.34), (7.0, 0.16)] {
		let light = stroke(with_alpha(USABLE, alpha), wide);
		canvas.draw_rrect(shape.with_outset((out * s, out * s)), &light);
	}
	canvas.draw_rrect(shape.with_outset((s, s)), &stroke(USABLE, wide));
}

/// The window of a type of card, in `area`.
fn window(is: Type, area: Rect) -> Path {
	let mut path = PathBuilder::new();
	let (x, y) = (area.center_x(), area.center_y());
	match is {
		Type::Unit => {
			let spring = area.top + area.height() * 0.45;
			let (left, right) = (x - area.height() * 0.62, x + area.height() * 0.62);
			path.move_to((left, area.bottom));
			path.line_to((left, spring));
			path.cubic_to(
				(left, area.top - 2.0),
				(right, area.top - 2.0),
				(right, spring),
			);
			path.line_to((right, area.bottom));
			path.close();
		}
		Type::Spell => {
			path.add_circle((x, y), area.height() / 2.0, None);
		}
		Type::Gear => {
			let (half, slant) = (area.height() * 0.68, area.height() * 0.28);
			for (at, point) in [
				(x - half, y),
				(x - half + slant, area.top),
				(x + half - slant, area.top),
				(x + half, y),
				(x + half - slant, area.bottom),
				(x - half + slant, area.bottom),
			]
			.into_iter()
			.enumerate()
			{
				if at == 0 {
					path.move_to(point);
				} else {
					path.line_to(point);
				}
			}
			path.close();
		}
		Type::Lantern => {
			let half = area.height() * 0.62;
			path.move_to((x, area.top - 3.0));
			path.line_to((x + half, y));
			path.line_to((x, area.bottom + 3.0));
			path.line_to((x - half, y));
			path.close();
		}
	}
	path.detach()
}

/// The face of `card`; a `small` one has no text and a larger drawing.
fn front(text: &Text, canvas: &Canvas, rect: Rect, card: &Card, small: bool) {
	let s = rect.width() / CARD_W;
	let color = hue(card.is);
	let dark = mix(color, Color::BLACK, 0.62);
	let place = |left: f32, top: f32, width: f32, height: f32| {
		Rect::from_xywh(
			rect.left + left * s,
			rect.top + top * s,
			width * s,
			height * s,
		)
	};
	let at = |x: f32, y: f32| Point::new(rect.left + x * s, rect.top + y * s);
	let shape = card_shape(rect);
	canvas.save();
	clip(canvas, shape);
	canvas.draw_rect(
		rect,
		&vertical(rect, mix(color, IVORY, 0.12), mix(color, dark, 0.55)),
	);

	// ============
	//  The parchment, under the name's band
	let paper = place(6.0, 32.0, 128.0, 158.0);
	let sheet = rounded(paper, 5.0 * s);
	canvas.draw_rrect(sheet, &vertical(paper, PARCHMENT, PARCHMENT_DEEP));

	// ============
	//  The window and its drawing
	let area = if small {
		place(12.0, 40.0, 116.0, 100.0)
	} else {
		place(12.0, 38.0, 116.0, 56.0)
	};
	let hole = window(card.is, area);
	let mut glow = fill(dark);
	let colors = [mix(color, IVORY, 0.3), dark];
	if let Some(shader) = radial(area.center(), area.height() * 0.8, &colors, None) {
		glow.set_shader(shader);
	}
	canvas.draw_path(&hole, &glow);
	let size = area.height() * if card.is == Type::Lantern { 0.7 } else { 0.76 };
	emblem::draw(canvas, emblem::of(card), area.center(), size, dark);
	canvas.draw_path(&hole, &stroke(mix(color, Color::BLACK, 0.35), 3.0 * s));
	canvas.draw_path(&hole, &stroke(GOLD, 1.0 * s));

	// ============
	//  The name, the cost, what is sacrificed
	let name = place(34.0, 4.0, 102.0, 26.0);
	let look = Look::new(if small { 13.5 } else { 12.5 } * s, IVORY);
	text.draw(canvas, &card.name, name, look.bold());
	let coin = at(18.0, 18.0);
	canvas.draw_circle(coin, 14.0 * s, &fill(dark));
	canvas.draw_circle(coin, 14.0 * s, &stroke(GOLD, 1.6 * s));
	let number = place(4.0, 4.0, 28.0, 28.0);
	let look = Look::new(17.0 * s, IVORY).bold().center();
	text.draw(canvas, &card.cost.to_string(), number, look);
	for index in 0..card.sacrifice {
		cracked(canvas, at(18.0, 45.0 + 18.0 * f32::from(index)), 7.0 * s);
	}

	if !small {
		type_line(text, canvas, place(12.0, 97.0, 116.0, 14.0), card, dark);
		let words = place(11.0, 114.0, 118.0, 44.0);
		let set = Set::new(9.9 * s, INK).align(Align::Center).lines(4);
		text.wrap(canvas, &card.text, words, &set);
	}
	foot(text, canvas, card, s, &place, small);
	canvas.restore();
	canvas.draw_rrect(shape, &stroke(mix(color, Color::BLACK, 0.5), 1.4 * s));
	// A rare card has a gold edge.
	if card.tier == Tier::Rare {
		let inner = card_shape(rect.with_inset((2.6 * s, 2.6 * s)));
		canvas.draw_rrect(inner, &stroke(GOLD, 1.8 * s));
	}
}

/// "UNIT" and its pool, over a line.
fn type_line(text: &Text, canvas: &Canvas, row: Rect, card: &Card, ink: Color) {
	let size = row.height() * 0.66;
	let look = Look::new(size, ink).bold();
	text.draw(canvas, &card.is.name().to_uppercase(), row, look);
	let quiet = Look::new(size, with_alpha(INK, 0.7)).right();
	text.draw(canvas, card.tier.name(), row, quiet);
	let y = row.bottom + 0.5;
	let line = stroke(with_alpha(ink, 0.45), row.height() * 0.06);
	canvas.draw_line((row.left, y), (row.right, y), &line);
}

/// One Energy that is lost for good: a cracked coin.
fn cracked(canvas: &Canvas, disc: Point, radius: f32) {
	canvas.draw_circle(disc, radius, &fill(Color::from_rgb(150, 34, 26)));
	canvas.draw_circle(disc, radius, &stroke(INK, radius * 0.16));
	let at = |x: f32, y: f32| Point::new(disc.x + x * radius, disc.y + y * radius);
	let crack = [
		at(0.35, -1.0),
		at(-0.3, -0.25),
		at(0.35, 0.2),
		at(-0.3, 1.0),
	];
	let crack = Path::polygon(&crack, false, None, None);
	canvas.draw_path(&crack, &stroke(PARCHMENT, radius * 0.3));
}

/// What a card is worth, at its foot: a unit's strength, what a Gear adds, how long a Lantern
/// burns; and its keywords.
fn foot(
	text: &Text,
	canvas: &Canvas,
	card: &Card,
	s: f32,
	place: &impl Fn(f32, f32, f32, f32) -> Rect,
	small: bool,
) {
	let words: Vec<&str> = [(card.guard, "Guard"), (card.swift, "Swift")]
		.into_iter()
		.filter_map(|(has, word)| has.then_some(word))
		.collect();
	if !words.is_empty() {
		let chip = place(12.0, 170.0, 26.0 * words.len() as f32 + 18.0, 15.0);
		canvas.draw_rrect(
			rounded(chip, 3.5 * s),
			&fill(mix(hue(card.is), Color::BLACK, 0.4)),
		);
		let look = Look::new(9.5 * s, IVORY).bold().center();
		text.draw(canvas, &words.join(" · ").to_uppercase(), chip, look);
	}
	match card.is {
		Type::Unit => strength(
			text,
			canvas,
			badge_place(place(0.0, 0.0, CARD_W, 196.0)),
			&card.strength.to_string(),
			IVORY,
		),
		Type::Gear => {
			let rect = badge_place(place(0.0, 0.0, CARD_W, 196.0));
			let gem = window(Type::Gear, rect.with_inset((0.0, rect.height() * 0.12)));
			canvas.draw_path(&gem, &fill(mix(hue(Type::Gear), Color::BLACK, 0.55)));
			canvas.draw_path(&gem, &stroke(GOLD, 1.5 * s));
			let look = Look::new(16.0 * s, IVORY).bold().center();
			text.draw(canvas, &format!("+{}", card.strength), rect, look);
		}
		Type::Lantern => {
			let (size, y) = if small { (24.0, 160.0) } else { (17.0, 178.0) };
			let left = CARD_W / 2.0 - f32::from(card.burns.saturating_sub(1)) * size * 0.45;
			for index in 0..card.burns {
				let x = left + f32::from(index) * size * 0.9;
				let at = place(x, y, 0.0, 0.0);
				let (outer, inner) = (Color::from_rgb(220, 84, 24), GOLD);
				emblem::draw_flame(canvas, Point::new(at.left, at.top), size * s, outer, inner);
			}
		}
		Type::Spell => {}
	}
}

/// Where a card at `rect` has its strength.
pub fn badge_place(rect: Rect) -> Rect {
	let s = rect.width() / CARD_W;
	Rect::from_xywh(
		rect.right - 42.0 * s,
		rect.bottom - 42.0 * s,
		36.0 * s,
		38.0 * s,
	)
}

/// A strength on its shield.
pub fn strength(text: &Text, canvas: &Canvas, rect: Rect, number: &str, ink: Color) {
	let steel = mix(hue(Type::Unit), Color::BLACK, 0.5);
	emblem::draw_shield(canvas, rect.with_outset((1.5, 1.5)), GOLD, true);
	emblem::draw_shield(canvas, rect.with_inset((1.0, 1.0)), steel, true);
	let look = Look::new(rect.height() * 0.52, ink).bold().center();
	text.draw(
		canvas,
		number,
		rect.with_offset((0.0, -rect.height() * 0.05)),
		look,
	);
}

/// The back of every card: pale pine that darkens into walnut, around a flame.
fn back(canvas: &Canvas, rect: Rect) {
	let s = rect.width() / CARD_W;
	let (pine, walnut) = (Color::from_rgb(158, 108, 64), Color::from_rgb(54, 28, 24));
	let (wood, line) = (mix(pine, walnut, 0.5), GOLD);
	let shape = card_shape(rect);
	canvas.save();
	clip(canvas, shape);
	canvas.draw_rect(rect, &vertical(rect, pine, walnut));
	let grain = stroke(with_alpha(Color::BLACK, 0.22), 1.0 * s);
	for plank in 1..4 {
		let x = rect.left + rect.width() * plank as f32 / 4.0;
		canvas.draw_line((x, rect.top), (x, rect.bottom), &grain);
	}
	canvas.restore();
	let inner = rounded(rect.with_inset((8.0 * s, 8.0 * s)), 5.0 * s);
	canvas.draw_rrect(inner, &stroke(with_alpha(line, 0.75), 1.6 * s));
	let center = rect.center();
	canvas.draw_circle(center, 34.0 * s, &fill(mix(wood, Color::BLACK, 0.55)));
	canvas.draw_circle(center, 34.0 * s, &stroke(line, 1.8 * s));
	let outer = Color::from_rgb(240, 112, 36);
	emblem::draw_flame(
		canvas,
		center,
		46.0 * s,
		outer,
		Color::from_rgb(255, 226, 140),
	);
	canvas.draw_rrect(shape, &stroke(with_alpha(line, 0.6), 1.2 * s));
}
