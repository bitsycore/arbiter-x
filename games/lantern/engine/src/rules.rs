//! The rules of Lantern Duel, as the kernel asks for them (`Ruleset`).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arbiter_x_kernel::{
	GameRng, Issue, ObjectId, Pending, PlayerId, Privacy, RuleError, RuleKey, Ruleset,
	TABLETOP_RULE, TableOp, Viewer,
};

use crate::cards::{Aim, COPIES, Card, CardList, Effect, Kind, MOST, POOL, SHARE, Tier, Type};
use crate::{
	CARDS_RULE, Choice, DRAW_RULE, Decision, End, Event, FIELD, HandView, Held, LIFE, Lit,
	MAX_ENERGY, OPENING_HAND, SECOND_HAND, SHIELDS, Seat, SeatView, Setup, State, TURN_RULE,
	Target, Unit, View, other,
};

/// The rules of Lantern Duel, with the cards it is played with.
#[derive(Debug, Clone)]
pub struct LanternDuel {
	list: Arc<CardList>,
}

impl LanternDuel {
	/// The rules' own name and version: another one is another game.
	pub const RULES: &str = "lantern-duel-3";

	pub fn new(list: CardList) -> LanternDuel {
		LanternDuel {
			list: Arc::new(list),
		}
	}

	/// Where this crate's own packs are, in the folder it was built in.
	pub fn packs_here() -> PathBuf {
		Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/packs")
	}

	/// The game with the packs of the folder it was built in: for tests.
	pub fn here() -> LanternDuel {
		let packs = arbiter_x_pack::read_packs(&Self::packs_here());
		let list = packs.and_then(|packs| CardList::read(&packs));
		LanternDuel::new(list.expect("the packs of games/lantern").0)
	}

	/// The cards of the game.
	pub fn list(&self) -> &CardList {
		&self.list
	}

	pub fn card(&self, kind: Kind) -> &Card {
		self.list.card(kind)
	}

	// ==================
	// MARK: What a unit is worth now
	// ==================

	/// What a unit's own card and its Gear say, one after the other.
	fn cards_of(&self, unit: &Unit) -> impl Iterator<Item = &Card> {
		std::iter::once(unit.card)
			.chain(unit.gear)
			.map(|held| self.card(held.kind))
	}

	/// A unit's strength, with its Gear and its player's Lantern.
	pub fn strength(&self, unit: &Unit, lantern: Option<Lit>) -> u8 {
		let lit = lantern.map_or(0, |lit| self.card(lit.card.kind).strength);
		self.cards_of(unit)
			.fold(lit, |sum, card| sum.saturating_add(card.strength))
	}

	pub fn has_guard(&self, unit: &Unit) -> bool {
		self.cards_of(unit).any(|card| card.guard)
	}

	pub fn has_swift(&self, unit: &Unit) -> bool {
		self.cards_of(unit).any(|card| card.swift)
	}

	/// It may attack, on its player's turn.
	pub fn can_attack(&self, unit: &Unit) -> bool {
		unit.ready && (!unit.fresh || self.has_swift(unit))
	}

	fn strength_of(&self, state: &State, id: ObjectId) -> u8 {
		let find = |seat: &Seat| {
			let unit = seat.field.iter().find(|unit| unit.card.id == id)?;
			Some(self.strength(unit, seat.lantern))
		};
		state.seats.iter().find_map(find).unwrap_or(0)
	}

	// ==================
	// MARK: What is allowed
	// ==================

	/// What `player` may aim at on the other side.
	fn targets(state: &State, player: PlayerId, aim: Aim) -> Vec<Target> {
		let enemy = other(player);
		let mut targets = Vec::new();
		if matches!(aim, Aim::Unit | Aim::Any | Aim::Units) {
			targets.extend(units(state, enemy));
		}
		if matches!(aim, Aim::Player | Aim::Any) {
			targets.push(Target::Player(enemy));
		}
		targets
	}

	/// What `player`'s units may attack: the other side's units, and the other player
	/// unless a Guard stands there.
	fn attack_targets(&self, state: &State, player: PlayerId) -> Vec<Target> {
		let field = &state.seat(other(player)).field;
		let aim = if field.iter().any(|unit| self.has_guard(unit)) {
			Aim::Unit
		} else {
			Aim::Any
		};
		Self::targets(state, player, aim)
	}

	/// Each way `player` may play a card of its hand (what it is aimed at, if anything), or
	/// why it cannot.
	fn plays(
		&self,
		state: &State,
		player: PlayerId,
		kind: Kind,
	) -> Result<Vec<Option<Target>>, &'static str> {
		let (seat, card) = (state.seat(player), self.card(kind));
		if card.cost > seat.energy {
			return Err("Not enough Energy");
		}
		if card.sacrifice > seat.energy_max {
			return Err("Your Energy maximum is smaller than its Sacrifice");
		}
		if card.is == Type::Unit && seat.field.len() >= FIELD {
			return Err("Your field is full");
		}
		if card.is == Type::Gear {
			let carriers: Vec<_> = units(state, player).map(Some).collect();
			return if carriers.is_empty() {
				Err("You have no unit to carry it")
			} else {
				Ok(carriers)
			};
		}
		// A unit enters even when its effect has nothing to reach; a spell would be lost.
		let hurts = match card.effect {
			Some(Effect::Damage { aim, .. }) => Some(aim),
			Some(Effect::Destroy) => Some(Aim::Unit),
			_ => None,
		};
		let reached = hurts.map(|aim| Self::targets(state, player, aim));
		if card.is == Type::Spell && reached.as_ref().is_some_and(Vec::is_empty) {
			return Err("There is no enemy unit");
		}
		match reached {
			Some(targets) if !targets.is_empty() && card.effect.and_then(Effect::aim).is_some() => {
				Ok(targets.into_iter().map(Some).collect())
			}
			_ => Ok(vec![None]),
		}
	}

	/// Why `player` cannot play a card of its hand now, if it cannot.
	pub fn why_not(&self, state: &State, player: PlayerId, card: ObjectId) -> Option<&'static str> {
		let held = (state.seat(player).hand.iter()).find(|held| held.id == card)?;
		if state.over.is_some() {
			return Some("The game is over");
		}
		if state.turn != player {
			return Some("It is not your turn");
		}
		if state.draws > 0 {
			return Some("Draw a card first");
		}
		self.plays(state, player, held.kind).err()
	}

	// ==================
	// MARK: What happens
	// ==================

	fn finish(state: &mut State, winner: PlayerId, how: End, events: &mut Vec<Event>) {
		if state.over.is_none() {
			state.over = Some(winner);
			events.push(Event::Won { winner, how });
		}
	}

	/// The top card of a pile of `player`'s to its hand.
	fn draw(state: &mut State, player: PlayerId, from: Tier, events: &mut Vec<Event>) {
		let seat = state.seat_mut(player);
		if let Some(card) = seat.piles[from.index()].pop() {
			seat.hand.push(card);
			events.push(Event::Drew {
				player,
				from,
				card: Some(card),
			});
		}
	}

	/// The cards the turn's player still has to draw, as far as there is no choice: a pile
	/// that is empty leaves the other. A player with none to draw from loses.
	fn draw_forced(state: &mut State, events: &mut Vec<Event>) {
		let player = state.turn;
		while state.draws > 0 && state.over.is_none() {
			let mut left = state.seat(player).piles.iter().map(|pile| !pile.is_empty());
			let from = match (left.next(), left.next()) {
				(Some(true), Some(true)) => return,
				(Some(true), _) => Tier::Low,
				(_, Some(true)) => Tier::High,
				_ => {
					Self::finish(state, other(player), End::NoCards, events);
					return;
				}
			};
			state.draws -= 1;
			Self::draw(state, player, from, events);
		}
	}

	fn damage(state: &mut State, target: Target, amount: u8, events: &mut Vec<Event>) {
		match target {
			Target::Player(player) => {
				let seat = state.seat_mut(player);
				let broke = !seat.shielded && seat.shields > 0;
				if broke {
					seat.shields -= 1;
					seat.shielded = true;
				}
				if seat.shielded {
					events.push(Event::Shielded { player, broke });
					return;
				}
				seat.life -= i32::from(amount);
			}
			Target::Unit(id) => {
				let mut units = state.seats.iter_mut().flat_map(|seat| &mut seat.field);
				if let Some(unit) = units.find(|unit| unit.card.id == id) {
					unit.damage = unit.damage.saturating_add(amount);
				}
			}
		}
		events.push(Event::Damaged { target, amount });
	}

	/// An effect of `player`'s, the turn's player.
	fn act(
		state: &mut State,
		player: PlayerId,
		effect: Effect,
		target: Option<Target>,
		events: &mut Vec<Event>,
	) {
		match (effect, target) {
			(
				Effect::Damage {
					amount,
					aim: Aim::Units,
				},
				_,
			) => {
				for unit in Self::targets(state, player, Aim::Units) {
					Self::damage(state, unit, amount, events);
				}
			}
			(Effect::Damage { amount, .. }, Some(target)) => {
				Self::damage(state, target, amount, events);
			}
			(Effect::Destroy, Some(Target::Unit(id))) => {
				let field = &mut state.seat_mut(other(player)).field;
				if let Some(unit) = field.iter_mut().find(|unit| unit.card.id == id) {
					unit.damage = u8::MAX;
				}
			}
			// It entered with nothing to aim at.
			(Effect::Damage { .. } | Effect::Destroy, _) => {}
			(Effect::Draw(count), _) => state.draws = state.draws.saturating_add(count),
			(Effect::Heal(amount), _) => {
				let seat = state.seat_mut(player);
				let gained = amount.min(u8::try_from(LIFE - seat.life).unwrap_or(0));
				seat.life += i32::from(gained);
				events.push(Event::Healed {
					player,
					amount: gained,
				});
			}
		}
	}

	/// A card of the hand goes where its type says, then does its effect.
	fn play(
		&self,
		state: &mut State,
		player: PlayerId,
		card: ObjectId,
		target: Option<Target>,
		events: &mut Vec<Event>,
	) {
		let seat = state.seat_mut(player);
		let Some(position) = seat.hand.iter().position(|held| held.id == card) else {
			return;
		};
		let held = seat.hand.remove(position);
		let printed = self.card(held.kind);
		seat.energy -= printed.cost;
		seat.energy_max = seat.energy_max.saturating_sub(printed.sacrifice);
		events.push(Event::Played {
			player,
			card: held,
			target,
		});
		match printed.is {
			Type::Spell => seat.discard.push(held),
			Type::Unit => seat.field.push(Unit {
				card: held,
				damage: 0,
				gear: None,
				ready: true,
				fresh: true,
			}),
			Type::Gear => {
				let unit =
					(seat.field.iter_mut()).find(|unit| Some(Target::Unit(unit.card.id)) == target);
				if let Some(old) = unit.and_then(|unit| unit.gear.replace(held)) {
					seat.discard.push(old);
					events.push(Event::Dropped { player, card: old });
				}
			}
			// What it does is for the start of a turn.
			Type::Lantern => {
				let lit = Lit {
					card: held,
					left: printed.burns,
				};
				if let Some(old) = seat.lantern.replace(lit) {
					seat.discard.push(old.card);
					let card = old.card;
					events.push(Event::WentOut { player, card });
				}
				return;
			}
		}
		if let Some(effect) = printed.effect {
			Self::act(state, player, effect, target, events);
		}
	}

	fn attack(
		&self,
		state: &mut State,
		player: PlayerId,
		unit: ObjectId,
		target: Target,
		events: &mut Vec<Event>,
	) {
		// Two units fight at once: both strengths are read before either is hurt.
		let strength = self.strength_of(state, unit);
		let back = match target {
			Target::Unit(defender) => self.strength_of(state, defender),
			Target::Player(_) => 0,
		};
		let field = &mut state.seat_mut(player).field;
		if let Some(attacker) = field.iter_mut().find(|held| held.card.id == unit) {
			attacker.ready = false;
		}
		events.push(Event::Attacked {
			player,
			unit,
			target,
		});
		Self::damage(state, target, strength, events);
		if back > 0 {
			Self::damage(state, Target::Unit(unit), back, events);
		}
	}

	/// The start of a turn: Energy, units ready, the Lantern, then a card to draw.
	fn start(&self, state: &mut State, events: &mut Vec<Event>) {
		let player = state.turn;
		state.started = true;
		state.number += 1;
		events.push(Event::TurnStarted {
			player,
			number: state.number,
		});
		for seat in &mut state.seats {
			seat.shielded = false;
		}
		let seat = state.seat_mut(player);
		seat.energy_max = (seat.energy_max + 1).min(MAX_ENERGY);
		seat.energy = seat.energy_max;
		for unit in &mut seat.field {
			(unit.ready, unit.fresh) = (true, false);
		}
		if state.number > 1 {
			state.draws = 1;
		}
		let Some(lit) = state.seat(player).lantern else {
			return;
		};
		if let Some(effect) = self.card(lit.card.kind).effect {
			let card = lit.card;
			events.push(Event::Burned { player, card });
			Self::act(state, player, effect, None, events);
		}
		let seat = state.seat_mut(player);
		if lit.left > 1 {
			seat.lantern = Some(Lit {
				left: lit.left - 1,
				..lit
			});
		} else {
			seat.lantern = None;
			seat.discard.push(lit.card);
			let card = lit.card;
			events.push(Event::WentOut { player, card });
		}
	}

	/// Units with damage up to their strength die; a player at 0 life loses.
	fn settle(&self, state: &mut State, events: &mut Vec<Event>) {
		for owner in [PlayerId(0), PlayerId(1)] {
			let seat = state.seat_mut(owner);
			let lantern = seat.lantern;
			let (dead, alive): (Vec<Unit>, Vec<Unit>) =
				(seat.field.iter()).partition(|unit| unit.damage >= self.strength(unit, lantern));
			seat.field = alive;
			for unit in dead {
				seat.discard.push(unit.card);
				seat.discard.extend(unit.gear);
				events.push(Event::Died {
					owner,
					card: unit.card,
					gear: unit.gear,
				});
			}
		}
		// The player whose turn it is wins a game both would lose: only its own cards act.
		let turn = state.turn;
		for loser in [other(turn), turn] {
			if state.seat(loser).life <= 0 {
				Self::finish(state, other(loser), End::Life, events);
			}
		}
	}

	// ==================
	// MARK: The deal
	// ==================

	/// A pool split between two players, at random: each gets one of the three copies of a
	/// card, the third ones and the cards that are not there three times go to either.
	fn split(&self, tier: Tier, rng: &mut GameRng) -> [Vec<Kind>; 2] {
		let mut each = Vec::new();
		let mut spare = Vec::new();
		for kind in self.list.tier(tier) {
			let copies = self.card(kind).copies;
			if copies == COPIES {
				each.push(kind);
				spare.push(kind);
			} else {
				spare.extend(std::iter::repeat_n(kind, usize::from(copies)));
			}
		}
		rng.shuffle(&mut spare);
		let second = spare.split_off(spare.len() / 2);
		[spare, second].map(|spare| {
			let mut pile = each.clone();
			pile.extend(spare);
			rng.shuffle(&mut pile);
			pile
		})
	}

	/// The cards of `state` that `viewer` does not see, dealt again as the rules may have
	/// dealt them, for one pool.
	fn imagine_tier(&self, state: &mut State, viewer: PlayerId, tier: Tier, rng: &mut GameRng) {
		let of_tier = |held: &Held| self.card(held.kind).tier == tier;
		// What each player is seen to have.
		let seen = [PlayerId(0), PlayerId(1)].map(|player| {
			let seat = state.seat(player);
			let hand = (seat.hand.iter()).filter(|_| player == viewer);
			let shown = seat.shown().chain(hand.copied());
			shown
				.filter(of_tier)
				.map(|held| held.kind)
				.collect::<Vec<_>>()
		});
		let count = |cards: &[Kind], kind| cards.iter().filter(|card| **card == kind).count();
		// Both have at least one of a card there three times; the others may be anyone's.
		let mut hidden = [Vec::new(), Vec::new()];
		let mut spare = Vec::new();
		for kind in self.list.tier(tier) {
			let copies = self.card(kind).copies;
			let mut left =
				usize::from(copies) - (seen.iter().map(|cards| count(cards, kind))).sum::<usize>();
			if copies == COPIES {
				for (cards, hidden) in seen.iter().zip(&mut hidden) {
					if count(cards, kind) == 0 {
						hidden.push(kind);
						left -= 1;
					}
				}
			}
			spare.extend(std::iter::repeat_n(kind, left));
		}
		rng.shuffle(&mut spare);
		for (index, mut kinds) in hidden.into_iter().enumerate() {
			let player = PlayerId(index as u8);
			let seat = &mut state.seats[index];
			let mut places: Vec<&mut Held> = seat.piles[tier.index()].iter_mut().collect();
			if player != viewer {
				places.extend(seat.hand.iter_mut().filter(|held| of_tier(held)));
			}
			let more = places.len().saturating_sub(kinds.len()).min(spare.len());
			kinds.extend(spare.drain(..more));
			rng.shuffle(&mut kinds);
			for (place, kind) in places.into_iter().zip(kinds) {
				place.kind = kind;
			}
		}
	}
}

/// A player's units, as targets.
fn units(state: &State, player: PlayerId) -> impl Iterator<Item = Target> + '_ {
	(state.seat(player).field.iter()).map(|unit| Target::Unit(unit.card.id))
}

impl Seat {
	/// Its cards everyone sees: on the field, burning, discarded.
	fn shown(&self) -> impl Iterator<Item = Held> + '_ {
		(self.field.iter())
			.flat_map(|unit| std::iter::once(unit.card).chain(unit.gear))
			.chain(self.lantern.map(|lit| lit.card))
			.chain(self.discard.iter().copied())
	}

	/// All its cards, wherever they are.
	pub fn cards(&self) -> impl Iterator<Item = Held> + '_ {
		let hidden = self.piles.iter().flatten().chain(&self.hand);
		self.shown().chain(hidden.copied())
	}
}

impl Ruleset for LanternDuel {
	type Setup = Setup;
	type State = State;
	type Decision = Decision;
	type Choice = Choice;
	type Event = Event;
	type View = View;
	type SetupError = std::convert::Infallible;

	fn game_name(&self) -> &'static str {
		"lantern-duel"
	}

	fn ruleset_id(&self) -> &str {
		Self::RULES
	}

	fn setup(
		&self,
		_setup: Setup,
		rng: &mut GameRng,
		_events: &mut Vec<Event>,
	) -> Result<State, Self::SetupError> {
		let first = PlayerId(rng.below(2) as u8);
		let [low, high] = Tier::ALL.map(|tier| self.split(tier, rng));
		let mut next = 0;
		let mut dealt = low.into_iter().zip(high);
		let seats = [PlayerId(0), PlayerId(1)].map(|player| {
			let (low, high) = dealt.next().unwrap_or_default();
			// Ids are given after the shuffle: an id says where a card was in its pile, never
			// what it is.
			let mut piles = [low, high].map(|pile| {
				let held = |kind| {
					next += 1;
					Held {
						id: ObjectId(next),
						kind,
					}
				};
				pile.into_iter().map(held).collect::<Vec<Held>>()
			});
			let mut hand = Vec::new();
			let counts = if player == first {
				OPENING_HAND
			} else {
				SECOND_HAND
			};
			for (pile, count) in piles.iter_mut().zip(counts) {
				hand.extend(pile.split_off(pile.len().saturating_sub(count)));
			}
			Seat {
				life: LIFE,
				shields: SHIELDS,
				shielded: false,
				energy: 0,
				energy_max: 0,
				piles,
				hand,
				field: Vec::new(),
				lantern: None,
				discard: Vec::new(),
			}
		});
		Ok(State {
			seats,
			turn: first,
			number: 0,
			draws: 0,
			started: false,
			over: None,
		})
	}

	fn advance(
		&self,
		state: &mut State,
		_rng: &mut GameRng,
		events: &mut Vec<Event>,
	) -> Pending<Decision> {
		if state.over.is_none() && !state.started {
			self.start(state, events);
			self.settle(state, events);
		}
		Self::draw_forced(state, events);
		match state.over {
			Some(winner) => Pending::GameOver {
				winner: Some(winner),
			},
			None => Pending::Awaiting {
				player: state.turn,
				decision: match state.draws {
					0 => Decision::Turn,
					left => Decision::Draw { left },
				},
			},
		}
	}

	fn legal_choices(&self, state: &State, player: PlayerId, decision: &Decision) -> Vec<Choice> {
		if matches!(decision, Decision::Draw { .. }) {
			return Tier::ALL.map(|from| Choice::Draw { from }).to_vec();
		}
		let seat = state.seat(player);
		let mut choices = Vec::new();
		for held in &seat.hand {
			let plays = self.plays(state, player, held.kind).unwrap_or_default();
			let card = held.id;
			choices.extend(
				plays
					.into_iter()
					.map(|target| Choice::Play { card, target }),
			);
		}
		let targets = self.attack_targets(state, player);
		for unit in seat.field.iter().filter(|unit| self.can_attack(unit)) {
			let unit = unit.card.id;
			choices.extend((targets.iter()).map(|&target| Choice::Attack { unit, target }));
		}
		choices.push(Choice::EndTurn);
		choices
	}

	fn rule_for(&self, decision: &Decision) -> RuleKey {
		match decision {
			Decision::Turn => TURN_RULE,
			Decision::Draw { .. } => DRAW_RULE,
		}
	}

	fn apply_choice(
		&self,
		state: &mut State,
		_rng: &mut GameRng,
		player: PlayerId,
		choice: Choice,
		events: &mut Vec<Event>,
	) {
		match choice {
			Choice::Draw { from } => {
				state.draws = state.draws.saturating_sub(1);
				Self::draw(state, player, from, events);
			}
			Choice::Play { card, target } => self.play(state, player, card, target, events),
			Choice::Attack { unit, target } => self.attack(state, player, unit, target, events),
			Choice::EndTurn => {
				state.turn = other(player);
				state.started = false;
			}
		}
		self.settle(state, events);
	}

	fn concede(
		&self,
		state: &mut State,
		_rng: &mut GameRng,
		player: PlayerId,
		events: &mut Vec<Event>,
	) -> Result<(), RuleError> {
		if state.over.is_some() {
			return Err(RuleError::GameOver);
		}
		Self::finish(state, other(player), End::Conceded, events);
		Ok(())
	}

	fn active_players(&self, _state: &State) -> Vec<PlayerId> {
		vec![PlayerId(0), PlayerId(1)]
	}

	fn view(&self, state: &State, _pending: &Pending<Decision>, viewer: Viewer) -> View {
		let seat = |player: PlayerId| {
			let seat = state.seat(player);
			let sees = viewer.sees(Privacy::Private(player), 0);
			let hand = seat.hand.iter().map(|card| HandView {
				id: card.id,
				tier: self.card(card.kind).tier,
				kind: sees.then_some(card.kind),
			});
			SeatView {
				life: seat.life,
				shields: seat.shields,
				shielded: seat.shielded,
				energy: seat.energy,
				energy_max: seat.energy_max,
				piles: [seat.piles[0].len(), seat.piles[1].len()],
				hand: hand.collect(),
				field: seat.field.clone(),
				lantern: seat.lantern,
				discard: seat.discard.clone(),
			}
		};
		View {
			seats: [seat(PlayerId(0)), seat(PlayerId(1))],
			turn: state.turn,
			number: state.number,
			draws: state.draws,
			over: state.over,
		}
	}

	fn redact(&self, event: &Event, viewer: Viewer) -> Event {
		match *event {
			Event::Drew { player, from, .. } if !viewer.sees(Privacy::Private(player), 0) => {
				Event::Drew {
					player,
					from,
					card: None,
				}
			}
			event => event,
		}
	}

	/// The cards `viewer` does not see are dealt again: the other player's hand and the four
	/// piles, pool by pool, each player with what the deal gives. Ids stay where they are.
	fn imagine(&self, state: &State, viewer: PlayerId, seed: u64) -> Option<State> {
		let mut rng = GameRng::from_seed(seed);
		let mut imagined = state.clone();
		for tier in Tier::ALL {
			self.imagine_tier(&mut imagined, viewer, tier, &mut rng);
		}
		Some(imagined)
	}

	fn apply_table_op(
		&self,
		_state: &mut State,
		_rng: &mut GameRng,
		_player: PlayerId,
		_op: &TableOp,
		_events: &mut Vec<Event>,
	) -> Result<(), RuleError> {
		Err(RuleError::Illegal {
			rule: TABLETOP_RULE,
			reason: "Lantern Duel has no table edits".into(),
		})
	}

	/// Each player still has its share of each pool, each id once, and the two together the
	/// whole pools.
	fn validate(&self, state: &State) -> Vec<Issue> {
		let mut faults = Vec::new();
		let hands = [PlayerId(0), PlayerId(1)].map(|player| {
			let mut kinds: Vec<Kind> = state.seat(player).cards().map(|held| held.kind).collect();
			kinds.sort_unstable();
			kinds
		});
		for (index, kinds) in hands.iter().enumerate() {
			let name = format!("P{}", index + 1);
			for tier in Tier::ALL {
				let count = (kinds.iter())
					.filter(|kind| self.card(**kind).tier == tier)
					.count();
				if count != SHARE {
					faults.push(format!("{name} has {count} {} cards", tier.name()));
				}
			}
			if kinds
				.chunk_by(|a, b| a == b)
				.any(|copies| copies.len() > MOST)
			{
				faults.push(format!("{name} has a card more than {MOST} times"));
			}
		}
		let mut all = hands.concat();
		all.sort_unstable();
		let mut pools: Vec<Kind> = Tier::ALL
			.map(|tier| self.list.pool(tier))
			.into_iter()
			.flatten()
			.collect();
		pools.sort_unstable();
		if all != pools {
			faults.push("the cards are not those of the two pools".into());
		}
		let mut ids: Vec<ObjectId> = (state.seats.iter())
			.flat_map(Seat::cards)
			.map(|held| held.id)
			.collect();
		ids.sort();
		ids.dedup();
		if ids.len() != 2 * POOL {
			faults.push("a card id is used twice".into());
		}
		let issue = |message| Issue {
			rule: CARDS_RULE,
			message,
		};
		faults.into_iter().map(issue).collect()
	}
}
