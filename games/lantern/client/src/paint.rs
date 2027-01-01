//! The table's drawing: the fields, the piles, the cards. The rails and what is over the table
//! are in `panels`.

use arbiter_x_kernel::{ObjectId, PlayerId};
use arbiter_x_kernel_lantern::cards::Kind;
use arbiter_x_kernel_lantern::{Choice, Held, Lit, Seat, State, Target, Unit};
use arbiter_x_kit::draw::{fade, fill, mix, round, rounded, shape, stroke, with_alpha};
use arbiter_x_kit::text::Look;
use arbiter_x_kit::time::Instant;
use arbiter_x_kit::widgets::Ui;
use arbiter_x_kit::{theme, ui};
use arbiter_x_kit_card::fx::arrow_to;
use arbiter_x_kit_card::hand::{self, Hand};
use arbiter_x_kit_card::{banner, piles, shown, spent};
use arbiter_x_play_lantern::{Session, words};
use arbiter_x_table::design::HEIGHT;
use skia_safe::{Canvas, Color, Contains, Rect};

use crate::card::{self, Shown};
use crate::emblem::{self, Emblem};
use crate::layout::NAME_H;
use crate::table::{Hit, Open, Spot, Table, aimed};
use crate::theme::{CARD_H, CARD_W, GOLD, INK, PARCHMENT, READ_W, card_shape, tall};

/// The Gear a unit carries: its strip, for a card of the usual width.
const GEAR_H: f32 = 24.0;
/// A card's type and text are not read on one narrower.
const READABLE_W: f32 = 100.0;

/// How much lower a card that can't be played is in the hand.
const SUNK: f32 = 16.0;
const SUNK_NARROW: f32 = 5.0;

impl Table {
	pub(crate) fn paint(&self, canvas: &Canvas) {
		self.hits.clear();
		self.input.begin();
		let before = self.read.take();
		let Some(session) = self.session.as_ref().filter(|_| !self.at_setup) else {
			self.draw_page(canvas);
			return;
		};
		let kit = Ui::new(canvas, &self.text, &self.input, self.frame);
		ui::background(&self.text, canvas, self.frame);
		let state = session.state();
		for player in [self.them(), self.me()] {
			self.draw_field(canvas, state, player);
			self.draw_slots(canvas, state.seat(player), player);
		}
		self.draw_rails(&kit, session);
		self.draw_cards(canvas, session);
		self.draw_attack(canvas);
		self.draw_motion(canvas);
		self.draw_moments(canvas);
		if !self.shows_result() {
			self.draw_chat(&kit, session);
		}
		self.draw_timeline(&kit, session);
		self.draw_held_up(&kit, session);
		match self.open {
			Some(Open::Discard(player)) => self.draw_discard(&kit, state.seat(player), player),
			Some(Open::Log) => self.draw_log_sheet(&kit, session),
			_ => {}
		}
		if let Some(winner) = state.over.filter(|_| self.shows_result()) {
			self.draw_over(&kit, session, winner);
			self.draw_chat(&kit, session);
		} else if session.undo_asked().is_some() {
			self.draw_undo_asked(&kit, session);
		} else if self.open == Some(Open::Pause) {
			self.draw_pause(&kit, session);
		} else if self.open == Some(Open::History) {
			self.draw_history(&kit, session);
		}
		self.draw_looked(&kit);
		kit.finish();
		self.draw_held(canvas, session);
		self.draw_reading(canvas, before);
	}

	// ==================
	// MARK: A card to read
	// ==================

	/// The card at `rect` is shown to be read while the pointer is on it.
	pub(crate) fn readable(&self, rect: Rect, kind: Kind) {
		if self.pointer.is_some_and(|point| rect.contains(point)) {
			self.reads(rect, kind);
		}
	}

	fn reads(&self, rect: Rect, kind: Kind) {
		self.read.replace(Some((kind, rect, Instant::now())));
	}

	/// The card pointed at, large, beside where it is; `before`: the one of the last frame,
	/// whose time goes on when it is the same.
	fn draw_reading(&self, canvas: &Canvas, before: Option<(Kind, Rect, Instant)>) {
		if self.held.as_ref().is_some_and(|(_, hold)| hold.active) {
			self.read.replace(None);
			return;
		}
		if let (Some(now), Some(before)) = (self.read.borrow_mut().as_mut(), before)
			&& now.0 == before.0
		{
			now.2 = before.2;
		}
		// A narrow table has no room for it: a finger held on a card shows it whole.
		if self.compact() {
			return;
		}
		let Some((kind, at)) = self.reading() else {
			return;
		};
		let size = (READ_W, tall(READ_W));
		let room = Rect::from_ltrb(8.0, 12.0, self.width - 8.0, HEIGHT - 12.0);
		let top = self.hand_top();
		let rect = if at.top >= top {
			shown::above(at, top, size, 32.0, room)
		} else {
			shown::beside(at, size, 16.0, room)
		};
		self.faces.read(&self.text, canvas, rect, kind);
	}

	// ==================
	// MARK: The places
	// ==================

	fn draw_field(&self, canvas: &Canvas, state: &State, player: PlayerId) {
		let field = self.field(player);
		let color = self.side(player);
		let frame = rounded(field, 14.0);
		// A rug under the cards.
		shape(
			canvas,
			frame,
			&fill(with_alpha(mix(color, Color::BLACK, 0.62), 0.42)),
		);
		let on_turn = state.turn == player && state.over.is_none();
		let line = if on_turn { 0.6 } else { 0.22 };
		shape(canvas, frame, &stroke(with_alpha(color, line), 1.2));
		let inner = rounded(field.with_inset((6.0, 6.0)), 9.0);
		shape(canvas, inner, &stroke(with_alpha(color, line * 0.35), 1.0));
		if state.seat(player).field.is_empty() {
			let label = if player == self.me() {
				"Your field".to_string()
			} else {
				format!("{}'s field", self.rival())
			};
			let look = Look::new(theme::TEXT_NOTE, with_alpha(color, 0.5))
				.display()
				.center();
			self.text.draw(canvas, &label, field, look);
		}
	}

	/// The discard pile, the pile and the place of the Lantern. The Lantern itself is a
	/// card of the table.
	fn draw_slots(&self, canvas: &Canvas, seat: &Seat, player: PlayerId) {
		let slots = self.slots(player);
		let radius = card_shape(slots.discard).simple_radii().x;
		let empty = |rect: Rect, emblem: Emblem| {
			piles::empty(canvas, rect, radius);
			canvas.save_layer_alpha_f(rect, 0.22);
			emblem::draw(
				canvas,
				emblem,
				rect.center(),
				rect.width() * 0.6,
				theme::table(),
			);
			canvas.restore();
		};
		if seat.lantern.is_none() {
			empty(slots.lantern, Emblem::Lantern);
			self.name(canvas, slots.lantern, "Lantern");
		}
		// ============
		//  Discarded, the last one on top
		let hit = Hit::Discard(player);
		self.hits.add(slots.discard, hit);
		// A card on its way there is not on it yet.
		let there = seat.discard.len();
		let there = there.saturating_sub(self.arriving(slots.discard));
		if let Some(top) = seat.discard[..there].last() {
			let look = Shown {
				hover: self.hover == Some(hit),
				..Shown::default()
			};
			(self.faces).draw(&self.text, canvas, slots.discard, top.kind, look);
			if self.compact() {
				self.corner_count(canvas, slots.discard, &there.to_string());
			}
		} else {
			piles::empty(canvas, slots.discard, radius);
		}
		let name = match there {
			0 => "Discard".to_string(),
			there => format!("Discard · {there}"),
		};
		self.name(canvas, slots.discard, &name);
		// ============
		//  The pile
		let (rect, left) = (slots.pile, seat.pile.len());
		let back = |canvas: &Canvas, rect: Rect| self.faces.back(canvas, rect, Shown::default());
		if piles::stack(canvas, rect, left, (3.0, 3.0), back) {
			self.count(canvas, rect, &left.to_string());
		} else {
			piles::empty(canvas, rect, radius);
		}
		self.name(canvas, rect, "Pile");
	}

	/// A number at the foot of a pile.
	fn count(&self, canvas: &Canvas, rect: Rect, count: &str) {
		let pill = Rect::from_xywh(rect.center_x() - 17.0, rect.bottom - 26.0, 34.0, 20.0);
		ui::count_pill(&self.text, canvas, pill, count);
	}

	/// A number in the corner of a card of a phone's piles, beside the one the card has.
	fn corner_count(&self, canvas: &Canvas, rect: Rect, count: &str) {
		let pill = Rect::from_xywh(rect.left + 3.0, rect.bottom - 22.0, 26.0, 18.0);
		ui::count_pill(&self.text, canvas, pill, count);
	}

	/// What a pile is, under it: a phone has no room for it.
	fn name(&self, canvas: &Canvas, rect: Rect, name: &str) {
		if !self.compact() {
			let (left, wide) = (rect.left - 5.0, rect.width() + 10.0);
			let under = Rect::from_xywh(left, rect.bottom + 2.0, wide, NAME_H - 2.0);
			let look = Look::new(theme::TEXT_XS, theme::ink_muted()).center();
			self.text.draw(canvas, name, under, look);
		}
	}

	// ==================
	// MARK: The cards
	// ==================

	fn draw_cards(&self, canvas: &Canvas, session: &Session) {
		let state = session.state();
		let places = self.places();
		let rect_of = |id: ObjectId| {
			let spot = Spot::Card(id);
			let place = places.iter().find(|(other, ..)| *other == spot);
			place.map_or_else(Rect::default, |(_, rest, _)| self.stage.rect(spot, *rest))
		};
		let look = |id: ObjectId| {
			let hit = Hit::Piece(id);
			Shown {
				act: self.acts(hit),
				dim: false,
				hover: self.hover == Some(hit),
				picked: self.is_picked(hit),
			}
		};
		for player in [self.them(), self.me()] {
			let seat = state.seat(player);
			if let Some(Lit { card, left }) = seat.lantern {
				let rect = rect_of(card.id);
				self.draw_piece(canvas, card, rect, look(card.id));
				if self.compact() {
					self.corner_count(canvas, rect, &left.to_string());
				}
				let turns = if left == 1 { "turn" } else { "turns" };
				self.name(canvas, rect, &format!("{left} {turns} left"));
			}
			for unit in &seat.field {
				let rect = rect_of(unit.card.id);
				if self.stage.waiting(Spot::Card(unit.card.id)) {
					continue;
				}
				self.draw_piece(canvas, unit.card, rect, look(unit.card.id));
				self.draw_unit_state(canvas, session, unit, seat.lantern, rect);
			}
			self.draw_hand(canvas, seat, player, &rect_of, &look);
		}
	}

	/// What a unit is now, over its card: its Gear, its strength when it is not the printed one,
	/// and the damage it has.
	fn draw_unit_state(
		&self,
		canvas: &Canvas,
		session: &Session,
		unit: &Unit,
		lantern: Option<Lit>,
		rect: Rect,
	) {
		let rules = session.rules();
		if let Some(gear) = unit.gear {
			self.draw_gear(canvas, gear, rect);
		}
		let printed = self.library.card(unit.card.kind).strength;
		let strength = rules.strength(unit, lantern);
		let upright = rect.height() > rect.width();
		let size = rect.width().min(rect.height()) / CARD_W;
		// On a card that lies, its corner is at the left: the badge stands there, upright, over
		// the printed one.
		let badge = |left: bool, grown: f32| {
			let (wide, high) = (36.0 * size * grown, 38.0 * size * grown);
			let edge = 24.0 * size;
			let x = if left {
				rect.left + edge
			} else {
				rect.right - edge
			};
			let y = rect.bottom - 23.0 * size;
			Rect::from_xywh(x - wide / 2.0, y - high / 2.0, wide, high)
		};
		if strength != printed || !upright {
			let ink = if strength > printed {
				theme::good()
			} else {
				theme::ink()
			};
			let place = badge(!upright, if upright { 1.0 } else { 1.16 });
			card::strength(&self.text, canvas, place, &strength.to_string(), ink);
		}
		if unit.damage > 0 {
			let place = badge(upright, 1.0).center();
			let radius = 16.0 * size.max(0.8);
			canvas.draw_circle(place, radius, &fill(theme::damage()));
			canvas.draw_circle(place, radius, &stroke(theme::table(), 1.5));
			let word = format!("−{}", unit.damage);
			let look = Look::new(radius * 1.05, theme::ink()).bold().center();
			let room = Rect::from_ltrb(
				place.x - radius,
				place.y - radius,
				place.x + radius,
				place.y + radius,
			);
			self.text.draw(canvas, &word, room, look);
		}
	}

	/// The Gear a unit carries: a strip of parchment across its card.
	fn draw_gear(&self, canvas: &Canvas, gear: Held, on: Rect) {
		let size = on.width().min(on.height()) / CARD_W;
		let high = (GEAR_H * size).max(16.0);
		let top = on.bottom - 46.0 * size - high;
		let strip = Rect::from_xywh(on.left - 4.0, top, on.width() + 8.0, high);
		let hit = Hit::Piece(gear.id);
		self.hits.add(strip, hit);
		let hover = self.hover == Some(hit);
		let printed = self.library.card(gear.kind);
		let frame = rounded(strip, 5.0);
		let green = crate::theme::hue(printed.is);
		shape(canvas, frame, &fill(PARCHMENT));
		let edge = if hover {
			GOLD
		} else {
			mix(green, Color::BLACK, 0.2)
		};
		shape(canvas, frame, &stroke(edge, 2.0));
		let mark = Rect::from_xywh(strip.left, strip.top, high, high);
		shape(
			canvas,
			rounded(mark, 5.0),
			&fill(mix(green, Color::BLACK, 0.35)),
		);
		let dark = mix(green, Color::BLACK, 0.35);
		emblem::draw(canvas, emblem::of(printed), mark.center(), high * 0.8, dark);
		let said = if on.width() < READABLE_W {
			format!("+{}", printed.strength)
		} else {
			format!("+{} {}", printed.strength, printed.name)
		};
		let room = Rect::from_ltrb(mark.right + 4.0, strip.top, strip.right - 4.0, strip.bottom);
		let look = Look::new(theme::TEXT_XS, INK).bold();
		self.text.draw(canvas, &said, room, look);
		if hover {
			self.reads(strip, gear.kind);
		}
	}

	fn draw_hand(
		&self,
		canvas: &Canvas,
		seat: &Seat,
		player: PlayerId,
		rect_of: &impl Fn(ObjectId) -> Rect,
		look: &impl Fn(ObjectId) -> Shown,
	) {
		if player != self.me() {
			let there = seat.hand.iter();
			for held in there.filter(|held| !self.stage.waiting(Spot::Card(held.id))) {
				(self.faces).back(canvas, rect_of(held.id), Shown::default());
			}
			return;
		}
		let held = self.held.as_ref().filter(|(_, hold)| hold.active);
		let pointed = seat.hand.iter().map(|card| card.id);
		let pointed = pointed
			.into_iter()
			.find(|id| self.hover == Some(Hit::Piece(*id)));
		let hand = Hand {
			fan: held.is_none(),
			lifted: pointed,
			held: held.map(|(id, _)| *id),
		};
		let count = seat.hand.len();
		// On the player's turn, the cards that can't be played are dark, lower, and behind the
		// others.
		let back = |id: ObjectId| self.in_turn() && !self.acts(Hit::Piece(id));
		let sunk = if self.compact() { SUNK_NARROW } else { SUNK };
		let mut cards = seat.hand.clone();
		cards.sort_by_key(|card| !back(card.id));
		let rect_of = |id: ObjectId| {
			let down = if back(id) { sunk } else { 0.0 };
			rect_of(id).with_offset((0.0, down))
		};
		// A card is pressed where it shows at rest.
		for card in &cards {
			self.hits.add(rect_of(card.id), Hit::Piece(card.id));
		}
		for card in hand.order(&cards, |card| card.id) {
			if self.stage.waiting(Spot::Card(card.id)) {
				continue;
			}
			let place = seat.hand.iter().position(|other| other.id == card.id);
			let rect = rect_of(card.id);
			let pose = hand.pose(card.id, place.unwrap_or(0), count);
			canvas.save();
			hand::turn(canvas, rect, pose);
			if pose == hand::Pose::Lifted {
				hand::lifted_shadow(canvas, rect);
			}
			let alpha = hand.alpha(card.id, self.stage.alpha(Spot::Card(card.id)));
			if alpha < 1.0 {
				fade(canvas, rect.with_outset((20.0, 20.0)), alpha);
			}
			let look = Shown {
				dim: back(card.id) && pose != hand::Pose::Lifted,
				..look(card.id)
			};
			(self.faces).draw(&self.text, canvas, rect, card.kind, look);
			if alpha < 1.0 {
				canvas.restore();
			}
			canvas.restore();
			if pose == hand::Pose::Lifted {
				self.reads(rect, card.kind);
			}
		}
	}

	/// A card everyone sees, with its hit; it lies on its side when it is spent, and turns as
	/// its place does.
	fn draw_piece(&self, canvas: &Canvas, card: Held, rect: Rect, look: Shown) {
		self.hits.add(rect, Hit::Piece(card.id));
		let alpha = self.stage.alpha(Spot::Card(card.id));
		let ratio = CARD_W / CARD_H;
		let lying = spent::turn(rect, ratio) > 0.5;
		spent::draw(canvas, rect, ratio, |upright| {
			let layer = alpha < 1.0;
			if layer {
				fade(canvas, upright.with_outset((20.0, 20.0)), alpha);
			}
			self.faces
				.draw(&self.text, canvas, upright, card.kind, look);
			if lying && !look.act && !look.hover {
				let shade = fill(with_alpha(theme::table(), 0.42));
				round(|| shape(canvas, card_shape(upright), &shade));
			}
			if layer {
				canvas.restore();
			}
		});
		if look.hover {
			self.reads(rect, card.kind);
		}
	}

	/// The attack picked, as an arrow.
	fn draw_attack(&self, canvas: &Canvas) {
		if let Some(Choice::Attack { unit, target }) = self.picked
			&& let Some(from) = self.hits.rect_of(&Hit::Piece(unit))
			&& let Some(to) = self.rect_of(aimed(target))
		{
			arrow_to(canvas, from.center(), to, theme::accent());
		}
	}

	/// What is shown a moment: a turn that begins, the spells the other player played.
	fn draw_moments(&self, canvas: &Canvas) {
		let center = self.center();
		if let Some((player, since)) = self.banner {
			let word = if player == self.me() {
				"Your turn".to_string()
			} else {
				format!("{}'s turn", self.rival())
			};
			let area = Rect::from_ltrb(center.left - 12.0, 0.0, center.right + 12.0, HEIGHT);
			let middle = self.middle();
			banner::draw(&self.text, canvas, area, middle, &word, since.elapsed());
		}
		self.draw_reveal(canvas);
	}

	/// The card or the unit held by the pointer, where it may go and what that does.
	fn draw_held(&self, canvas: &Canvas, session: &Session) {
		let Some((id, hold)) = self.held.as_ref().filter(|(_, hold)| hold.active) else {
			return;
		};
		let Some(kind) = words::known(session, *id) else {
			return;
		};
		hold.draw_drops(canvas);
		if !hold.tapped {
			hold.draw_card(canvas, |canvas, rect| {
				(self.faces).draw(&self.text, canvas, rect, kind, Shown::default());
			});
		}
		hold.draw_label(&self.text, canvas, self.width, |drop| {
			self.said_of(session, drop.what)
		});
	}

	/// An answer in words, with the strength of both units when it is a fight.
	pub(crate) fn said_of(&self, session: &Session, choice: Choice) -> String {
		let said = words::choice(session, choice);
		let Choice::Attack {
			unit,
			target: Target::Unit(rival),
		} = choice
		else {
			return said;
		};
		let strength = |id: ObjectId| {
			[self.me(), self.them()].into_iter().find_map(|player| {
				let seat = session.state().seat(player);
				let unit = seat.field.iter().find(|unit| unit.card.id == id)?;
				let now = session.rules().strength(unit, seat.lantern);
				Some(match unit.damage {
					0 => now.to_string(),
					damage => format!("{now} (−{damage})"),
				})
			})
		};
		match (strength(unit), strength(rival)) {
			(Some(own), Some(theirs)) => format!("{said} · {own} against {theirs}"),
			_ => said,
		}
	}
}
