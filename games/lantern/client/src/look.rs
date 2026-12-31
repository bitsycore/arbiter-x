//! A card shown whole over the table or a page: a right click on any card, or a finger held on
//! it. Its picture is beside what is known of it (over it on an upright phone): its line, its
//! text, what its words mean, and how it stands on the table.

use arbiter_x_kernel::{ObjectId, PlayerId};
use arbiter_x_kernel_lantern::cards::{Card, Kind, Type};
use arbiter_x_kit::draw::mix;
use arbiter_x_kit::para::Set;
use arbiter_x_kit::text::Look;
use arbiter_x_kit::theme;
use arbiter_x_kit::widgets::Ui;
use arbiter_x_play_lantern::{Session, words};
use skia_safe::{Contains, Point, Rect};

use crate::table::{Button, Hit, Table};
use crate::theme::{IVORY, hue, tall};

const CARD_W: f32 = 440.0;
const SIDE_W: f32 = 360.0;
const PAD: f32 = 26.0;
/// On an upright phone the words are under the card.
const NARROW_CARD_W: f32 = 270.0;
const NARROW_WORDS_H: f32 = 330.0;

/// The card shown, and the piece of the table it is, if it is one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Looked {
	pub kind: Kind,
	pub piece: Option<ObjectId>,
}

/// "Unit · Low End · 2 energy".
fn line(card: &Card) -> String {
	let mut parts = vec![card.is.name().to_string(), card.tier.name().to_string()];
	parts.push(format!("{} energy", card.cost));
	if card.sacrifice > 0 {
		parts.push(format!("Sacrifice {}", card.sacrifice));
	}
	parts.join(" · ")
}

/// How a piece stands on the table, a line each.
pub(crate) fn standing(session: &Session, id: ObjectId) -> Vec<String> {
	let state = session.state();
	let mut lines = Vec::new();
	for player in [session.me(), session.them()] {
		let seat = state.seat(player);
		if let Some(lit) = seat.lantern.filter(|lit| lit.card.id == id) {
			let turns = if lit.left == 1 { "turn" } else { "turns" };
			lines.push(format!("Burns for {} more {turns}", lit.left));
		}
		let Some(unit) = seat.field.iter().find(|unit| unit.card.id == id) else {
			continue;
		};
		let strength = session.rules().strength(unit, seat.lantern);
		lines.push(format!("Strength now {strength}"));
		if unit.damage > 0 {
			lines.push(format!("{} damage on it", unit.damage));
		}
		if let Some(gear) = unit.gear {
			lines.push(format!("Carries {}", session.library.card(gear.kind).name));
		}
		if !unit.ready {
			lines.push("It has attacked".into());
		} else if unit.fresh && !session.rules().has_swift(unit) {
			lines.push("It came this turn".into());
		}
	}
	lines
}

impl Table {
	/// The card at `point`: a piece of the table the player may know, or one shown there.
	fn card_at(&self, point: Point) -> Option<Looked> {
		let session = self.session.as_ref().filter(|_| !self.at_setup);
		let on_table = session.and_then(|session| {
			let top = |player: PlayerId| {
				let top = session.state().seat(player).discard.last()?;
				Some((top.kind, None))
			};
			match self.hits.at(point) {
				Some(Hit::Piece(id)) => Some((words::known(session, id)?, Some(id))),
				Some(Hit::Discard(player)) => top(player),
				_ => None,
			}
		});
		let (kind, piece) = on_table.or_else(|| {
			let read = self.read.borrow();
			let (kind, _, _) = read.as_ref().filter(|(_, rect, _)| rect.contains(point))?;
			Some((*kind, None))
		})?;
		Some(Looked { kind, piece })
	}

	/// Shows the card at `point` whole. False when there is none.
	pub(crate) fn look_at(&mut self, point: Point) -> bool {
		self.look = self.card_at(point);
		self.look.is_some()
	}

	pub(crate) fn draw_looked(&self, kit: &Ui<Button>) {
		let Some(looked) = &self.look else {
			return;
		};
		let card = self.library.card(looked.kind);
		self.hits.clear();
		self.read.replace(None);
		let narrow = self.compact();
		let width = if narrow { NARROW_CARD_W } else { CARD_W };
		let high = tall(width);
		let (wide, tallest) = if narrow {
			((self.width - 20.0).min(420.0), high + NARROW_WORDS_H + PAD)
		} else {
			(CARD_W + SIDE_W + PAD, high)
		};
		// A short page shows a smaller card.
		let fit = ((self.height - 20.0) / (tallest + 2.0 * PAD)).min(1.0);
		let (width, high) = (width * fit, high * fit);
		let wide = if narrow {
			wide
		} else {
			wide + 2.0 * PAD - CARD_W + width
		};
		let tallest = if narrow {
			high + NARROW_WORDS_H * fit + PAD
		} else {
			high
		};
		let panel = Rect::from_xywh(
			(self.width - wide) / 2.0,
			(self.height - tallest) / 2.0 - PAD,
			wide,
			tallest + 2.0 * PAD,
		);
		// Any press closes it: the table takes it.
		kit.sheet(panel, None);
		let left = if narrow {
			panel.center_x() - width / 2.0
		} else {
			panel.left + PAD
		};
		let face = Rect::from_xywh(left, panel.top + PAD, width, high);
		self.faces.read(kit.text, kit.canvas, face, looked.kind);
		let side = if narrow {
			let (left, right) = (panel.left + PAD, panel.right - PAD);
			Rect::from_ltrb(left, face.bottom + 18.0, right, panel.bottom - 14.0)
		} else {
			let left = face.right + PAD;
			Rect::from_ltrb(left, face.top, panel.right - PAD, face.bottom)
		};
		self.draw_looked_words(kit, side, card, looked.piece);
	}

	fn draw_looked_words(
		&self,
		kit: &Ui<Button>,
		side: Rect,
		card: &Card,
		piece: Option<ObjectId>,
	) {
		let mut top = side.top;
		// A paragraph under the last one.
		let mut put = |words: &str, set: &Set, gap: f32| {
			let high = kit.text.wrapped(words, side.width(), set).height();
			let room = Rect::from_ltrb(side.left, top, side.right, top + high);
			kit.wrap(room, words, set);
			top += high + gap;
		};
		put(&card.name, &Set::new(theme::TEXT_TITLE, theme::ink()), 2.0);
		put(
			&line(card),
			&Set::new(theme::TEXT_BODY, mix(hue(card.is), IVORY, 0.45)),
			14.0,
		);
		if !card.text.is_empty() {
			put(&card.text, &Set::new(theme::TEXT_LEAD, theme::ink()), 14.0);
		}
		let quiet = Set::new(theme::TEXT_HELP, theme::ink_muted());
		for words in meanings(card) {
			put(&words, &quiet, 6.0);
		}
		let session = self.session.as_ref().filter(|_| !self.at_setup);
		let standing = session.zip(piece).map(|(now, id)| standing(now, id));
		if let Some(lines) = standing.filter(|lines| !lines.is_empty()) {
			let set = Set::new(theme::TEXT_HELP, theme::ink_label());
			put("ON THE TABLE", &set, 4.0);
			let set = Set::new(theme::TEXT_BODY, theme::ink());
			for line in lines {
				put(&line, &set, 2.0);
			}
		}
		let why = piece.and_then(|id| self.why_not(Hit::Piece(id)));
		if let Some(why) = why {
			put(&why, &Set::new(theme::TEXT_BODY, theme::ink_muted()), 4.0);
		}
		let foot = Rect::from_ltrb(side.left, side.bottom - 18.0, side.right, side.bottom);
		let look = Look::new(theme::TEXT_HELP, theme::ink_muted());
		kit.text(foot, "A click closes it", look);
	}
}

/// What a card does that its text leaves out.
fn meanings(card: &Card) -> Vec<String> {
	let lantern = (card.is == Type::Lantern).then(|| {
		format!(
			"It burns for {} turns, then goes out. You have one Lantern at a time: a new one takes its place.",
			card.burns
		)
	});
	let gear = (card.is == Type::Gear)
		.then(|| "It goes on a unit of yours. A unit carries one Gear.".to_string());
	let sacrifice = (card.sacrifice > 0).then(|| {
		let lost = card.sacrifice;
		format!("Sacrifice {lost}: your Energy maximum is {lost} smaller from then on.")
	});
	[lantern, gear, sacrifice].into_iter().flatten().collect()
}
