//! What happened, as motion: a card flies to its new place, a unit strikes, one that dies
//! breaks. And the spells the other player plays, in a popup that goes away when the player
//! acts.

use std::collections::HashMap;
use std::time::Duration;

use arbiter_x_kernel::{ObjectId, PlayerId};
use arbiter_x_kernel_lantern::cards::{Kind, Type};
use arbiter_x_kernel_lantern::{Event, Held, Target};
use arbiter_x_kit::time::Instant;
use arbiter_x_kit_card::fx::{Effect, Lanes};
use arbiter_x_kit_card::shown::{self, Peek, Strip};
use arbiter_x_kit_card::spent;
use skia_safe::{Canvas, Contains, Point, Rect};

use crate::card::{Face, Shown};
use crate::layout::PAD;
use crate::table::{Drawn, Hit, Spot, Table};
use crate::theme::{CARD_H, CARD_W};

/// How long the cards shown stay open by themselves.
pub(crate) const REVEAL: Duration = Duration::from_millis(3000);
/// A card that died leaves for the discard pile once it has broken.
const BROKEN: Duration = Duration::from_millis(480);

/// Cards the other player showed.
pub(crate) struct Reveal {
	pub title: String,
	pub cards: Vec<Kind>,
	pub peek: Peek,
}

/// Where a flight ends, told apart from the others: those of one lane leave in turn.
#[derive(Clone, Copy, PartialEq)]
enum Lane {
	Hand(PlayerId),
	Discard(PlayerId),
	Wearer(ObjectId),
}

impl Table {
	// ==================
	// MARK: Motion
	// ==================

	/// Where a piece was drawn before a change. A Gear is part of its unit: where it was last
	/// pressed on.
	fn was(&self, before: &Drawn, id: ObjectId) -> Option<Rect> {
		let drawn = before.get(&Spot::Card(id)).map(|(rect, _)| *rect);
		drawn.or_else(|| self.hits.rect_of(&Hit::Piece(id)))
	}

	/// Starts what `events` look like, the table being as it is after them.
	pub(crate) fn plays_out(&mut self, events: &[Event], before: &Drawn) {
		let after: HashMap<Spot, Rect> = (self.places().into_iter())
			.map(|(spot, rect, _)| (spot, rect))
			.collect();
		let card = |id: ObjectId| after.get(&Spot::Card(id)).copied();
		let mut lanes = Lanes::default();
		// The cards that came to a hand whose cards are not seen.
		let mut unseen = self.hidden_hand();
		unseen.retain(|id| !before.contains_key(&Spot::Card(*id)));
		unseen.reverse();
		// Where a target is: a unit that died is where it was.
		let place = |table: &Table, target: Target| match target {
			Target::Player(player) => Some(table.plate(player)),
			Target::Unit(id) => card(id).or_else(|| table.was(before, id)),
		};
		for event in events {
			match *event {
				Event::Drew { player, card: held } => {
					let id = held.map(|held| held.id).or_else(|| unseen.pop());
					let Some((id, to)) = id.and_then(|id| Some((id, card(id)?))) else {
						continue;
					};
					let pile = self.slots(player).pile;
					let face = held.map_or(Face::Back, |held| Face::Front(held.kind));
					let (key, lane) = (Some(Spot::Card(id)), Lane::Hand(player));
					(self.stage).fly(&mut lanes, key, None, pile, lane, to, face);
				}
				Event::Played {
					player,
					card: held,
					target,
				} => {
					// A unit and a Lantern glide to their place by themselves.
					if after.contains_key(&Spot::Card(held.id)) {
						continue;
					}
					if let Some(Target::Unit(on)) = target
						&& self.library.card(held.kind).is == Type::Gear
					{
						if let Some(to) = card(on) {
							self.leaves(&mut lanes, before, held, Lane::Wearer(on), to);
						}
						continue;
					}
					let from = self.was(before, held.id);
					if let (Some(from), Some(to)) =
						(from, target.and_then(|target| place(self, target)))
					{
						self.stage.fx.add(Effect::Aim(from.center()), to);
					}
					self.discarded(&mut lanes, before, player, held);
				}
				Event::Attacked { unit, target, .. } => {
					if let Some(at) = place(self, target) {
						self.stage.strike(Spot::Card(unit), at);
					}
				}
				Event::Damaged { target, amount } if amount > 0 => {
					let on = match target {
						Target::Unit(id) => Spot::Card(id),
						Target::Player(player) => Spot::Plate(player),
					};
					if let Some(at) = place(self, target) {
						let effect = Effect::Damage(amount.into());
						(self.stage.fx).add_on(Some(on), Duration::ZERO, effect, at);
					}
				}
				Event::Shielded { player, broke } => {
					let word = if broke { "Shield breaks" } else { "Safe" };
					let plate = self.plate(player);
					(self.stage.fx).stamp_on(Some(Spot::Plate(player)), word, plate);
				}
				Event::Healed { player, amount } if amount > 0 => {
					let effect = Effect::Gain(amount.into(), "life", None);
					self.stage.fx.add(effect, self.plate(player));
				}
				Event::Mended { card: held, amount } => {
					if let Some(at) = card(held.id) {
						let effect = Effect::Gain(amount.into(), "healed", None);
						let on = Some(Spot::Card(held.id));
						(self.stage.fx).add_on(on, Duration::ZERO, effect, at);
					}
				}
				Event::Burned { player, card: held }
				| Event::WentOut { player, card: held }
				| Event::Dropped { player, card: held } => {
					self.discarded(&mut lanes, before, player, held);
				}
				Event::Died {
					owner,
					card: held,
					gear,
				} => {
					let Some(at) = self.was(before, held.id) else {
						continue;
					};
					let face = Face::Front(held.kind);
					self.stage.fx.add(Effect::Kill(face), at);
					let to = self.slots(owner).discard;
					let from = Rect::from_xywh(
						at.center_x() - to.width() / 2.0,
						at.center_y() - to.height() / 2.0,
						to.width(),
						to.height(),
					);
					for held in std::iter::once(held).chain(gear) {
						let fly = Effect::Fly(from, Face::Front(held.kind));
						self.stage.fx.add_between(None, None, BROKEN, fly, to);
					}
				}
				_ => {}
			}
		}
	}

	/// The card flies from where it was to its owner's discard pile.
	fn discarded(&mut self, lanes: &mut Lanes<Lane>, before: &Drawn, player: PlayerId, held: Held) {
		let to = self.slots(player).discard;
		self.leaves(lanes, before, held, Lane::Discard(player), to);
	}

	/// The card flies from where it was to a place that holds no card of the table.
	fn leaves(
		&mut self,
		lanes: &mut Lanes<Lane>,
		before: &Drawn,
		held: Held,
		lane: Lane,
		to: Rect,
	) {
		if let Some(from) = self.was(before, held.id) {
			let face = Face::Front(held.kind);
			self.stage.fly(lanes, None, None, from, lane, to, face);
		}
	}

	fn hidden_hand(&self) -> Vec<ObjectId> {
		let hand = (self.session.as_ref()).map(|session| &session.state().seat(self.them()).hand);
		hand.into_iter().flatten().map(|held| held.id).collect()
	}

	/// How many cards are still flying to this pile: it does not show them yet.
	pub(crate) fn arriving(&self, pile: Rect) -> usize {
		let flights = self.stage.fx.iter().filter(|playing| {
			matches!(playing.effect, Effect::Fly(..))
				&& playing.rect == pile
				&& !playing.span.done()
		});
		flights.count()
	}

	/// The flights, the cards that break and the numbers over the table.
	pub(crate) fn draw_motion(&self, canvas: &Canvas) {
		if !self.stage.fx.playing() {
			return;
		}
		let places = self.places();
		let place = |spot: &Spot| match spot {
			Spot::Plate(player) => Some(self.plate(*player)),
			Spot::Card(_) => {
				let place = places.iter().find(|(other, ..)| other == spot);
				place.map(|(_, rect, _)| *rect)
			}
		};
		let face = |canvas: &Canvas, rect: Rect, face: &Face| {
			// One that was spent breaks as it lay.
			spent::draw(canvas, rect, CARD_W / CARD_H, |rect| {
				self.faces.face(&self.text, canvas, rect, *face);
			});
		};
		self.stage.draw(&self.text, canvas, place, face);
	}

	// ==================
	// MARK: The cards shown
	// ==================

	/// The spells the other player plays with `events`, over those shown before. A unit, a Gear
	/// or a Lantern is seen on the table.
	pub(crate) fn reveals(&mut self, events: &[Event]) {
		let them = self.them();
		let mut cards = Vec::new();
		for event in events {
			match event {
				// Until their next turn: the eye brings them back.
				Event::TurnStarted { player, .. } if *player == them => self.reveal = None,
				Event::Played { player, card, .. }
					if *player == them && self.library.card(card.kind).is == Type::Spell =>
				{
					cards.push(card.kind);
				}
				_ => {}
			}
		}
		if cards.is_empty() {
			return;
		}
		// Those still open stay before them, for as long.
		if let Some(open) = self.reveal.take().filter(|reveal| reveal.peek.open()) {
			cards.splice(..0, open.cards);
		}
		self.reveal = Some(Reveal {
			title: format!("{} plays", self.rival()),
			cards,
			peek: Peek::new(Instant::now(), REVEAL),
		});
	}

	/// The popup of the cards shown, while it is open: in the middle of the table.
	pub(crate) fn reveal_strip(&self) -> Option<Strip> {
		let reveal = self.reveal.as_ref()?;
		let center = self.center();
		let at = Point::new(center.center_x(), self.middle());
		let wide = center.width() - 2.0 * PAD;
		shown::strip(at, wide, reveal.cards.len(), CARD_W / CARD_H, &reveal.peek)
	}

	/// Whether a press there is on the popup.
	pub(crate) fn reveal_covers(&self, point: Point) -> bool {
		(self.reveal_strip()).is_some_and(|strip| strip.panel.contains(point))
	}

	/// Puts it away: the player acts, or has read it. The eye brings it back.
	pub(crate) fn reveal_away(&mut self) {
		if let Some(reveal) = self.reveal.as_mut().filter(|reveal| reveal.peek.open()) {
			reveal.peek.away();
		}
	}

	pub(crate) fn draw_reveal(&self, canvas: &Canvas) {
		let (Some(reveal), Some(strip)) = (&self.reveal, self.reveal_strip()) else {
			return;
		};
		self.hits.add(strip.panel, Hit::Cover);
		strip.begin(&self.text, canvas, &reveal.title, self.pointer);
		for (kind, rect) in reveal.cards.iter().zip(&strip.cards) {
			let look = Shown {
				hover: self.pointer.is_some_and(|point| rect.contains(point)),
				..Shown::default()
			};
			self.faces.draw(&self.text, canvas, *rect, *kind, look);
			self.readable(*rect, *kind);
		}
		canvas.restore();
	}
}
