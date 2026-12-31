//! Where everything is on the table, for a window of any width.
//!
//! A wide window has a rail at each side: the other player's plate, the log and the player's
//! plate at the left; the menu, the turn and what is asked at the right. Between them, top to
//! bottom: the other hand (backs), its field, the player's field and hand. A Lantern and a
//! discard pile stand left of each field, the Low End and High End piles right of it.
//!
//! An upright phone has no rails: the plates are strips over and under the fields, the piles a
//! row beside them, what is asked is between the two fields and the buttons are at the foot.

use arbiter_x_kernel::{ObjectId, PlayerId};
use arbiter_x_kernel_lantern::cards::Tier;
use arbiter_x_kit_card::chat::BUTTON;
use arbiter_x_kit_card::{hand, spent};
use arbiter_x_table::design::HEIGHT;
use skia_safe::Rect;

use crate::table::{Hit, Spot, Table};
use crate::theme::{RAIL_PAD, RAIL_W, tall};

/// Space between the rails and the table, and between its parts.
pub const PAD: f32 = 12.0;
const GAP: f32 = 10.0;
/// How far down the table is, and the player's hand, under the bar of a watched game.
const UNDER_BAR: f32 = 42.0;
const HAND_UNDER_BAR: f32 = 16.0;
/// The name under a pile.
pub const NAME_H: f32 = 15.0;
/// The plates of the rails.
const PLATE_H: f32 = 150.0;
pub const TURN_H: f32 = 78.0;

/// The heights of a table: a player's own come first, the other one's second.
struct Shape {
	/// How much of the other hand shows under the window's top edge.
	peek: f32,
	field_tops: [f32; 2],
	field_h: f32,
	hand_top: f32,
	hand_w: f32,
	/// The other hand's cards, the units' and those of the piles.
	small_w: f32,
	field_w: f32,
	slot_w: f32,
}

const WIDE: Shape = Shape {
	peek: 42.0,
	field_tops: [354.0, 54.0],
	field_h: 288.0,
	hand_top: 668.0,
	hand_w: 134.0,
	small_w: 78.0,
	field_w: 136.0,
	slot_w: 92.0,
};

const NARROW: Shape = Shape {
	peek: 22.0,
	field_tops: [380.0, 172.0],
	field_h: 134.0,
	hand_top: 604.0,
	hand_w: 104.0,
	small_w: 44.0,
	field_w: 92.0,
	slot_w: 54.0,
};

/// The strips of an upright phone: the two plates, the two rows of piles, what is asked
/// between the fields, the buttons.
const NARROW_PLATES: [f32; 2] = [762.0, 28.0];
const NARROW_PLATE_H: f32 = 58.0;
const NARROW_SLOTS: [f32; 2] = [520.0, 90.0];
const BAND: (f32, f32) = (312.0, 60.0);
const FOOT: (f32, f32) = (832.0, 42.0);

/// Where a player's cards that are in no hand nor field are.
pub struct Slots {
	pub lantern: Rect,
	pub discard: Rect,
	/// The Low End pile and the High End one.
	pub piles: [Rect; 2],
}

impl Slots {
	pub fn pile(&self, tier: Tier) -> Rect {
		self.piles[tier.index()]
	}
}

/// Cards in a row in the middle of `area`, the spent ones on their side.
fn line(area: Rect, ready: impl Iterator<Item = bool>, width: f32) -> Vec<Rect> {
	let card = (width, tall(width));
	let ready: Vec<bool> = ready.collect();
	let widths: Vec<f32> = (ready.iter())
		.map(|ready| spent::size(card, !ready).0)
		.collect();
	let row = hand::row(area, &widths, card.1, GAP);
	(row.into_iter().zip(ready))
		.map(|(slot, ready)| spent::place(slot, card, !ready))
		.collect()
}

impl Table {
	fn shape(&self) -> &'static Shape {
		if self.compact() { &NARROW } else { &WIDE }
	}

	/// The table between the rails.
	pub(crate) fn center(&self) -> Rect {
		let side = if self.compact() { 8.0 } else { RAIL_W + PAD };
		Rect::from_ltrb(side, 0.0, self.width - side, HEIGHT)
	}

	/// What a rail's panels are drawn in: the left one, or the right one.
	pub(crate) fn rail(&self, right: bool) -> Rect {
		let left = if right { self.width - RAIL_W } else { 0.0 };
		Rect::from_xywh(
			left + RAIL_PAD,
			RAIL_PAD,
			RAIL_W - 2.0 * RAIL_PAD,
			HEIGHT - 2.0 * RAIL_PAD,
		)
	}

	/// 0 for this player, 1 for the other one: the place of theirs in a [`Shape`].
	fn seat(&self, player: PlayerId) -> usize {
		usize::from(player != self.me())
	}

	pub(crate) fn plate(&self, player: PlayerId) -> Rect {
		if self.compact() {
			let center = self.center();
			let top = NARROW_PLATES[self.seat(player)];
			let plate = Rect::from_xywh(center.left, top, center.width(), NARROW_PLATE_H);
			// The chat's button is beside the other player's.
			let chat = self
				.session
				.as_ref()
				.is_some_and(|now| now.chat().is_some());
			if chat && player == self.them() {
				return Rect::from_ltrb(
					plate.left,
					plate.top,
					plate.right - BUTTON - 8.0,
					plate.bottom,
				);
			}
			return plate;
		}
		let rail = self.rail(false);
		let top = if player == self.me() {
			rail.bottom - PLATE_H
		} else {
			rail.top
		};
		Rect::from_xywh(rail.left, top, rail.width(), PLATE_H)
	}

	/// `down` when a watched game's bar is over the table; a phone has it between the fields.
	fn lowered(&self, down: f32) -> f32 {
		if self.watching() && !self.compact() {
			down
		} else {
			0.0
		}
	}

	/// Where a player's units stand.
	pub(crate) fn field(&self, player: PlayerId) -> Rect {
		let (shape, center) = (self.shape(), self.center());
		let top = shape.field_tops[self.seat(player)] + self.lowered(UNDER_BAR);
		let side = if self.compact() {
			0.0
		} else {
			shape.slot_w + PAD
		};
		Rect::from_ltrb(
			center.left + side,
			top,
			center.right - side,
			top + shape.field_h,
		)
	}

	pub(crate) fn slots(&self, player: PlayerId) -> Slots {
		let (shape, center) = (self.shape(), self.center());
		let (wide, high) = (shape.slot_w, tall(shape.slot_w));
		let slot = |left: f32, top: f32| Rect::from_xywh(left, top, wide, high);
		if self.compact() {
			let top = NARROW_SLOTS[self.seat(player)];
			let step = wide + GAP;
			return Slots {
				lantern: slot(center.left, top),
				discard: slot(center.left + step, top),
				piles: [
					slot(center.right - wide - step, top),
					slot(center.right - wide, top),
				],
			};
		}
		let field = self.field(player);
		// Under each is its name.
		let (top, foot) = (field.top, field.bottom - high - NAME_H);
		let right = center.right - wide;
		Slots {
			lantern: slot(center.left, top),
			discard: slot(center.left, foot),
			piles: [slot(right, top), slot(right, foot)],
		}
	}

	/// The height between the two fields.
	pub(crate) fn middle(&self) -> f32 {
		(self.field(self.them()).bottom + self.field(self.me()).top) / 2.0
	}

	/// The line over the player's hand.
	pub(crate) fn hand_top(&self) -> f32 {
		self.shape().hand_top + self.lowered(HAND_UNDER_BAR)
	}

	/// What is asked, between the two fields of a phone.
	pub(crate) fn band(&self) -> Rect {
		let center = self.center();
		Rect::from_xywh(center.left, BAND.0, center.width(), BAND.1)
	}

	/// The button of the chat with the other player.
	pub(crate) fn chat_button(&self) -> Rect {
		let (center, top) = if self.compact() {
			(
				self.center(),
				NARROW_PLATES[1] + (NARROW_PLATE_H - BUTTON) / 2.0,
			)
		} else {
			(self.center(), 4.0)
		};
		Rect::from_xywh(center.right - BUTTON, top, BUTTON, BUTTON)
	}

	/// The buttons at the foot of a phone.
	pub(crate) fn foot(&self) -> Rect {
		let center = self.center();
		Rect::from_xywh(center.left, FOOT.0, center.width(), FOOT.1)
	}

	pub(crate) fn my_hand(&self) -> impl Iterator<Item = ObjectId> {
		let session = self.session.as_ref();
		let hand = session.map(|session| &session.state().seat(session.me()).hand);
		hand.into_iter().flatten().map(|held| held.id)
	}

	/// Every card of the table where it rests, but those of the piles.
	pub(crate) fn places(&self) -> Vec<(Spot, Rect, Option<ObjectId>)> {
		let Some(session) = &self.session else {
			return Vec::new();
		};
		let (shape, center) = (self.shape(), self.center());
		let mut places = Vec::new();
		for player in [self.them(), self.me()] {
			let seat = session.state().seat(player);
			let mut card = |id: ObjectId, rect| places.push((Spot::Card(id), rect, Some(id)));
			if let Some(lit) = seat.lantern {
				card(lit.card.id, self.slots(player).lantern);
			}
			let field = self.field(player).with_inset((PAD / 2.0, 0.0));
			let ready = seat.field.iter().map(|unit| unit.ready);
			let row = line(field, ready, shape.field_w);
			for (unit, rect) in seat.field.iter().zip(row) {
				card(unit.card.id, rect);
			}
			let (top, width) = if player == self.me() {
				(self.hand_top(), shape.hand_w)
			} else {
				(shape.peek - tall(shape.small_w), shape.small_w)
			};
			let area = Rect::from_xywh(center.left, top, center.width(), tall(width));
			let row = hand::even_row(area, seat.hand.len(), width, tall(width), 2.0);
			for (held, rect) in seat.hand.iter().zip(row) {
				card(held.id, rect);
			}
		}
		places
	}

	/// Where a target, a player or a unit, is drawn.
	pub(crate) fn rect_of(&self, hit: Hit) -> Option<Rect> {
		match hit {
			Hit::Plate(player) => Some(self.plate(player)),
			_ => self.hits.rect_of(&hit),
		}
	}
}
