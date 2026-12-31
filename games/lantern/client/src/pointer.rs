//! What the pointer does to the table: a card or a unit held, where it may go, a click.

use arbiter_x_kernel::ObjectId;
use arbiter_x_kernel_lantern::cards::Type;
use arbiter_x_kernel_lantern::{Choice, Unit};
use arbiter_x_kit::input::LONG_PRESS;
use arbiter_x_kit::time::Instant;
use arbiter_x_kit_card::hold::{Drop, Hold};
use arbiter_x_play_lantern::words;
use skia_safe::{Point, Rect};

use crate::table::{Hit, Open, Spot, Table, aimed, subject};

impl Table {
	/// True when a press on it does something.
	pub(crate) fn acts(&self, hit: Hit) -> bool {
		self.legal.iter().any(|choice| match *choice {
			Choice::Draw { from } => hit == Hit::Pile(self.me(), from),
			choice => subject(choice).map(Hit::Piece) == Some(hit),
		})
	}

	/// Whether the attack picked is with this piece or on it.
	pub(crate) fn is_picked(&self, hit: Hit) -> bool {
		self.picked.is_some_and(|choice| match choice {
			Choice::Attack { unit, target } => hit == Hit::Piece(unit) || hit == aimed(target),
			_ => false,
		})
	}

	/// What may be dropped where: a unit and a Lantern on the player's side, a spell anywhere
	/// over the table, one that aims on its target.
	fn drop_for(&self, choice: Choice, held: ObjectId) -> Option<Vec<Drop<Choice>>> {
		let at = |rect: Option<Rect>| rect.map(|rect| Drop::on(rect, choice));
		match choice {
			Choice::Play { card, target } if card == held => match target {
				Some(target) => {
					let hit = aimed(target);
					let on_card = matches!(hit, Hit::Piece(_));
					let rect = self.rect_of(hit)?;
					let drop = if on_card { Drop::on_card } else { Drop::on };
					Some(vec![drop(rect, choice)])
				}
				None => {
					let session = self.session.as_ref()?;
					let kind = words::known(session, card)?;
					let mine = self.field(self.me());
					Some(match session.library.card(kind).is {
						Type::Unit | Type::Gear => vec![Drop::on(mine, choice)],
						Type::Lantern => {
							let slot = self.slots(self.me()).lantern;
							vec![Drop::on_card(slot, choice), Drop::on(mine, choice)]
						}
						Type::Spell => {
							let theirs = self.field(self.them());
							let over =
								Rect::from_ltrb(mine.left, theirs.top, mine.right, mine.bottom);
							vec![Drop::on(over, choice)]
						}
					})
				}
			},
			Choice::Attack { unit, target } if unit == held => {
				at(self.rect_of(aimed(target))).map(|drop| vec![drop])
			}
			_ => None,
		}
	}

	/// What pressing `hit` picks up: the answers that end somewhere on the table.
	pub(crate) fn pick_up(&self, hit: Hit, point: Point) -> Option<(ObjectId, Hold<Choice>)> {
		let Hit::Piece(id) = hit else {
			return None;
		};
		let home = self.hits.rect_of(&hit)?;
		let of = |choice: &&Choice| subject(**choice) == Some(id);
		let choices: Vec<Choice> = self.legal.iter().filter(of).copied().collect();
		let aims = choices.iter().any(|choice| match choice {
			Choice::Play { target, .. } => target.is_some(),
			_ => true,
		});
		let attacks = |choice: &Choice| matches!(choice, Choice::Attack { .. });
		let attacks = choices.iter().any(attacks);
		let drops = choices
			.into_iter()
			.filter_map(|made| self.drop_for(made, id));
		let drops: Vec<Drop<Choice>> = drops.flatten().collect();
		if drops.is_empty() {
			return None;
		}
		let mut hold = Hold::new(home, point, drops).aimed(aims);
		if attacks && self.guarded() {
			// A Guard closes its player to attacks: the plate says why.
			let why = "A Guard is in the way".to_string();
			hold = hold.refusing(vec![(self.plate(self.them()), why)]);
		}
		if self.my_hand().any(|held| held == id) {
			hold = hold.above(self.hand_top() - 8.0);
		}
		Some((id, hold))
	}

	/// Whether a unit with Guard stands on the other side.
	fn guarded(&self) -> bool {
		self.session.as_ref().is_some_and(|session| {
			let field = &session.state().seat(session.them()).field;
			let guard = |unit: &Unit| session.rules().has_guard(unit);
			field.iter().any(guard)
		})
	}

	/// A click on a piece or a pile that is not held.
	pub(crate) fn click(&mut self, hit: Hit) {
		self.ending = false;
		// The attack picked is given by a second click.
		if self.is_picked(hit)
			&& let Some(choice) = self.picked
		{
			self.answer(choice);
			return;
		}
		match hit {
			Hit::Pile(player, from) if player == self.me() => {
				let draw = Choice::Draw { from };
				if self.legal.contains(&draw) {
					self.answer(draw);
				}
			}
			Hit::Discard(player) => self.open = Some(Open::Discard(player)),
			Hit::Piece(_) => self.says_why(hit),
			_ => {}
		}
	}

	/// Why the player's piece there can't be used now, when it can't.
	pub(crate) fn why_not(&self, hit: Hit) -> Option<String> {
		let Hit::Piece(id) = hit else {
			return None;
		};
		if self.acts(hit) {
			return None;
		}
		words::why_not(self.session.as_ref()?, id)
	}

	pub(crate) fn says_why(&mut self, hit: Hit) {
		if let Some(why) = self.why_not(hit) {
			self.input.toast(why);
		}
	}

	pub(crate) fn goes_home(&mut self, id: ObjectId, from: Rect) {
		if !self.still {
			self.stage.moves.glide(Spot::Card(id), from);
		}
	}

	/// The card or unit let go at `point`: where it may go, or home. One not moved is picked up
	/// by the tap, and waits for a second one.
	pub(crate) fn lets_go_of(&mut self, id: ObjectId, mut hold: Hold<Choice>, point: Point) {
		if !hold.active {
			if self.is_picked(Hit::Piece(id)) {
				self.click(Hit::Piece(id));
			} else {
				hold.tap();
				self.picked = None;
				self.held = Some((id, hold));
			}
			return;
		}
		let from = hold.rect();
		if let Some(target) = hold.target_at(point) {
			self.dropped = Some((id, from));
			self.gives(target.what);
			// An attack that waits: the unit goes back to its place.
			if self.dropped.take().is_none() {
				return;
			}
		}
		self.goes_home(id, from);
	}

	/// A finger held on a card shows it whole.
	pub(crate) fn holds_on(&mut self) -> bool {
		let held = |(_, since): &mut (Point, Instant)| since.elapsed() >= LONG_PRESS;
		let Some((at, _)) = self.finger.take_if(held) else {
			return false;
		};
		let reads = matches!(self.open, None | Some(Open::Discard(_) | Open::Log));
		if self.at_setup || !reads || !self.look_at(at) {
			return false;
		}
		(self.held, self.pressed, self.on_reveal) = (None, None, false);
		self.input.cancel_press();
		true
	}
}
