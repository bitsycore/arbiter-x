//! # Lantern Duel
//!
//! A small two-player card game on the Arbiter X kernel: the example of how a game plugs in.
//! It implements [`Ruleset`] and nothing else is needed: the kernel gives it strict play,
//! undo, replay, hidden information and bots that search (`bot`). Its cards and its deck are
//! data, read from its packs (`cards`).
//!
//! The rules. Each player has 12 life, three Shields and the same 30-card deck, shuffled, and
//! draws 4 cards (the second player 5). A turn: gain 1 Energy maximum (6 at most) and refill Energy, draw a card
//! (not the first player's first turn), then in any order play cards from hand, attack with
//! units, and end the turn.
//!
//! - A unit costs Energy and stays on its player's field (5 at most). It attacks once a turn,
//!   not the turn it was played (unless Swift): an enemy unit, or the other player.
//! - A unit's strength is the damage it deals and the damage that kills it. Two units that
//!   fight damage each other at once; damage stays.
//! - Some units do something when they enter the field: damage, a card, life.
//! - A spell does what it says and goes to the discard pile. A spell that deals damage says
//!   what it is aimed at: an enemy unit, the other player, or either.
//! - While a player has a Guard, units cannot attack that player: they attack its units. A
//!   spell that says it reaches the player still does.
//! - The first damage a player would take in a turn breaks one of its Shields instead, and
//!   that player takes no damage for the rest of that turn. With no Shield left, damage is
//!   taken.
//! - Sacrifice N: playing the card takes N from its player's Energy maximum, which grows
//!   back one a turn. A player with a smaller maximum cannot play it.
//! - A player at 0 life loses, and so does a player who must draw from an empty deck.
//!
//! One question is ever asked, [`Decision::Turn`], and every legal answer is listed
//! ([`Choice`]): a host only picks from the list.

#![forbid(unsafe_code)]

pub mod bot;
pub mod cards;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arbiter_x_kernel::{
	GameRng, Issue, ObjectId, Pending, PlayerId, Privacy, RuleError, RuleKey, Ruleset,
	TABLETOP_RULE, TableOp, Viewer,
};
use serde::{Deserialize, Serialize};

use cards::{Aim, Card, CardList, DECK, Effect, Kind};

/// Life each player starts with.
pub const LIFE: i32 = 12;
/// Shields each player starts with.
pub const SHIELDS: u8 = 3;
/// Cards in the first player's opening hand; the second player has one more.
pub const OPENING_HAND: usize = 4;
/// The most Energy a player has in a turn.
pub const MAX_ENERGY: u8 = 6;
/// The most units a player has on the field.
pub const FIELD: usize = 5;

/// The rules a decision is answered under.
pub const TURN_RULE: RuleKey = RuleKey("turn.action");
/// The rule a state is checked against.
pub const CARDS_RULE: RuleKey = RuleKey("cards.count");

// ==================
// MARK: State
// ==================

/// One card of a deck, wherever it is. Its id is given once and stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Held {
	pub id: ObjectId,
	pub kind: Kind,
}

/// A unit on the field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct Unit {
	pub card: Held,
	pub damage: u8,
	/// May attack this turn.
	pub ready: bool,
}

/// One player's side.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Seat {
	pub life: i32,
	/// Shields left.
	pub shields: u8,
	/// A Shield broke this turn: no damage is taken until the next one starts.
	pub shielded: bool,
	pub energy: u8,
	pub energy_max: u8,
	/// The top of the deck is its last card.
	pub deck: Vec<Held>,
	pub hand: Vec<Held>,
	pub field: Vec<Unit>,
	pub discard: Vec<Held>,
}

/// How a game ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum End {
	Life,
	EmptyDeck,
	Conceded,
}

/// The whole game.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct State {
	pub seats: [Seat; 2],
	/// Whose turn it is.
	pub turn: PlayerId,
	/// Turns started so far, both players' together.
	pub number: u32,
	/// The turn's start (Energy, the draw) is done.
	started: bool,
	/// Set once the game is over: who won.
	pub over: Option<PlayerId>,
}

impl State {
	pub fn seat(&self, player: PlayerId) -> &Seat {
		&self.seats[player.index()]
	}

	fn seat_mut(&mut self, player: PlayerId) -> &mut Seat {
		&mut self.seats[player.index()]
	}
}

/// The other player.
pub fn other(player: PlayerId) -> PlayerId {
	PlayerId(1 - player.0)
}

// ==================
// MARK: Decisions
// ==================

/// What a game is made from: nothing to choose, both players play the same deck.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Setup;

/// The one question: what the turn's player does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Decision {
	Turn,
}

/// What an attack or a spell aims at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
	Player(PlayerId),
	Unit(ObjectId),
}

/// An answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Choice {
	/// Play a card from hand; one that deals damage names what it is aimed at.
	Play {
		card: ObjectId,
		target: Option<Target>,
	},
	/// Attack with a ready unit.
	Attack {
		unit: ObjectId,
		target: Target,
	},
	EndTurn,
}

/// Something that happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
	TurnStarted {
		player: PlayerId,
		number: u32,
	},
	/// The card is hidden from the other player.
	Drew {
		player: PlayerId,
		card: Option<Held>,
	},
	Played {
		player: PlayerId,
		card: Held,
		target: Option<Target>,
	},
	Attacked {
		player: PlayerId,
		unit: ObjectId,
		target: Target,
	},
	Damaged {
		target: Target,
		amount: u8,
	},
	/// Damage that player did not take: a Shield broke for it (`broke`), or had this turn.
	Shielded {
		player: PlayerId,
		broke: bool,
	},
	Healed {
		player: PlayerId,
		amount: u8,
	},
	Died {
		owner: PlayerId,
		card: Held,
	},
	Won {
		winner: PlayerId,
		how: End,
	},
}

// ==================
// MARK: Views
// ==================

/// A card in a hand: its kind is hidden from the other player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct HandView {
	pub id: ObjectId,
	pub kind: Option<Kind>,
}

/// One side, as a viewer sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SeatView {
	pub life: i32,
	pub shields: u8,
	pub shielded: bool,
	pub energy: u8,
	pub energy_max: u8,
	/// Cards left in the deck (their order is hidden from everyone).
	pub deck: usize,
	pub hand: Vec<HandView>,
	pub field: Vec<Unit>,
	pub discard: Vec<Held>,
}

/// The game, as a viewer sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct View {
	pub seats: [SeatView; 2],
	pub turn: PlayerId,
	pub number: u32,
	pub over: Option<PlayerId>,
}

// ==================
// MARK: Rules
// ==================

/// The rules of Lantern Duel, with the cards it is played with.
#[derive(Debug, Clone)]
pub struct LanternDuel {
	list: Arc<CardList>,
}

impl LanternDuel {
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

	fn finish(state: &mut State, winner: PlayerId, how: End, events: &mut Vec<Event>) {
		if state.over.is_none() {
			state.over = Some(winner);
			events.push(Event::Won { winner, how });
		}
	}

	/// The top card of `player`'s deck to its hand. A player who cannot draw loses.
	fn draw(state: &mut State, player: PlayerId, events: &mut Vec<Event>) {
		if state.over.is_some() {
			return;
		}
		let seat = state.seat_mut(player);
		match seat.deck.pop() {
			Some(card) => {
				seat.hand.push(card);
				events.push(Event::Drew {
					player,
					card: Some(card),
				});
			}
			None => Self::finish(state, other(player), End::EmptyDeck, events),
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
				for seat in &mut state.seats {
					if let Some(unit) = seat.field.iter_mut().find(|unit| unit.card.id == id) {
						unit.damage = unit.damage.saturating_add(amount);
					}
				}
			}
		}
		events.push(Event::Damaged { target, amount });
	}

	/// Units with damage up to their strength die; a player at 0 life loses.
	fn settle(&self, state: &mut State, events: &mut Vec<Event>) {
		for owner in [PlayerId(0), PlayerId(1)] {
			let seat = state.seat_mut(owner);
			let (dead, alive): (Vec<Unit>, Vec<Unit>) = seat
				.field
				.iter()
				.partition(|unit| unit.damage >= self.card(unit.card.kind).strength);
			seat.field = alive;
			for unit in dead {
				seat.discard.push(unit.card);
				events.push(Event::Died {
					owner,
					card: unit.card,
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

	/// What a spell or an entering unit of `player` may aim at on the other side.
	fn targets(state: &State, player: PlayerId, aim: Aim) -> Vec<Target> {
		let enemy = other(player);
		let field = &state.seat(enemy).field;
		let mut targets = Vec::new();
		if aim != Aim::Player {
			targets.extend(field.iter().map(|unit| Target::Unit(unit.card.id)));
		}
		if aim != Aim::Unit {
			targets.push(Target::Player(enemy));
		}
		targets
	}

	/// What `player`'s units may attack: the other side's units, and the other player
	/// unless a Guard stands there.
	fn attack_targets(&self, state: &State, player: PlayerId) -> Vec<Target> {
		let guarded = |unit: &Unit| self.card(unit.card.kind).guard;
		let aim = if state.seat(other(player)).field.iter().any(guarded) {
			Aim::Unit
		} else {
			Aim::Any
		};
		Self::targets(state, player, aim)
	}

	fn strength_of(&self, state: &State, id: ObjectId) -> u8 {
		state
			.seats
			.iter()
			.flat_map(|seat| &seat.field)
			.find(|unit| unit.card.id == id)
			.map_or(0, |unit| self.card(unit.card.kind).strength)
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
		"lantern-duel-2"
	}

	fn setup(
		&self,
		_setup: Setup,
		rng: &mut GameRng,
		_events: &mut Vec<Event>,
	) -> Result<State, Self::SetupError> {
		let mut next = 0;
		let mut seat = |hand: usize| {
			let mut kinds = self.list.deck().to_vec();
			rng.shuffle(&mut kinds);
			// Ids are given after the shuffle: an id says where a card was in its deck, never
			// what it is.
			let mut deck: Vec<Held> = kinds
				.into_iter()
				.map(|kind| {
					next += 1;
					Held {
						id: ObjectId(next),
						kind,
					}
				})
				.collect();
			let hand = deck.split_off(deck.len() - hand);
			Seat {
				life: LIFE,
				shields: SHIELDS,
				shielded: false,
				energy: 0,
				energy_max: 0,
				deck,
				hand,
				field: Vec::new(),
				discard: Vec::new(),
			}
		};
		Ok(State {
			// The second player's fifth card makes up for playing second.
			seats: [seat(OPENING_HAND), seat(OPENING_HAND + 1)],
			turn: PlayerId(0),
			number: 0,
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
				unit.ready = true;
			}
			if state.number > 1 {
				Self::draw(state, player, events);
			}
		}
		match state.over {
			Some(winner) => Pending::GameOver {
				winner: Some(winner),
			},
			None => Pending::Awaiting {
				player: state.turn,
				decision: Decision::Turn,
			},
		}
	}

	fn legal_choices(&self, state: &State, player: PlayerId, _decision: &Decision) -> Vec<Choice> {
		let seat = state.seat(player);
		let mut choices = Vec::new();
		for card in &seat.hand {
			let printed = self.card(card.kind);
			if printed.cost > seat.energy
				|| printed.sacrifice > seat.energy_max
				|| (!printed.spell && seat.field.len() >= FIELD)
			{
				continue;
			}
			// What it is aimed at. A unit whose effect has nothing to aim at is played without.
			let targets = match printed.effect {
				Some(Effect::Damage { aim, .. }) => Self::targets(state, player, aim),
				_ => Vec::new(),
			};
			if targets.is_empty() {
				if !matches!(printed.effect, Some(Effect::Damage { .. })) || !printed.spell {
					choices.push(Choice::Play {
						card: card.id,
						target: None,
					});
				}
				continue;
			}
			for target in targets {
				choices.push(Choice::Play {
					card: card.id,
					target: Some(target),
				});
			}
		}
		let targets = self.attack_targets(state, player);
		for unit in seat.field.iter().filter(|unit| unit.ready) {
			for target in &targets {
				choices.push(Choice::Attack {
					unit: unit.card.id,
					target: *target,
				});
			}
		}
		choices.push(Choice::EndTurn);
		choices
	}

	fn rule_for(&self, _decision: &Decision) -> RuleKey {
		TURN_RULE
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
			Choice::Play { card, target } => {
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
				if printed.spell {
					seat.discard.push(held);
				} else {
					seat.field.push(Unit {
						card: held,
						damage: 0,
						ready: printed.swift,
					});
				}
				match (printed.effect, target) {
					(Some(Effect::Damage { amount, .. }), Some(target)) => {
						Self::damage(state, target, amount, events);
					}
					(Some(Effect::Draw(count)), _) => {
						for _ in 0..count {
							Self::draw(state, player, events);
						}
					}
					(Some(Effect::Heal(amount)), _) => {
						let seat = state.seat_mut(player);
						let gained = amount.min(u8::try_from(LIFE - seat.life).unwrap_or(0));
						seat.life += i32::from(gained);
						events.push(Event::Healed {
							player,
							amount: gained,
						});
					}
					(Some(Effect::Damage { .. }) | None, _) => {}
				}
			}
			Choice::Attack { unit, target } => {
				let strength = self.strength_of(state, unit);
				if let Some(attacker) = state
					.seat_mut(player)
					.field
					.iter_mut()
					.find(|held| held.card.id == unit)
				{
					attacker.ready = false;
				}
				events.push(Event::Attacked {
					player,
					unit,
					target,
				});
				// Two units fight at once: the defender's strength is read before it is hurt.
				let back = match target {
					Target::Unit(defender) => self.strength_of(state, defender),
					Target::Player(_) => 0,
				};
				Self::damage(state, target, strength, events);
				if back > 0 {
					Self::damage(state, Target::Unit(unit), back, events);
				}
			}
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
		let sees = |player: PlayerId| viewer.sees(Privacy::Private(player), 0);
		let seat = |player: PlayerId| {
			let seat = state.seat(player);
			SeatView {
				life: seat.life,
				shields: seat.shields,
				shielded: seat.shielded,
				energy: seat.energy,
				energy_max: seat.energy_max,
				deck: seat.deck.len(),
				hand: seat
					.hand
					.iter()
					.map(|card| HandView {
						id: card.id,
						kind: sees(player).then_some(card.kind),
					})
					.collect(),
				field: seat.field.clone(),
				discard: seat.discard.clone(),
			}
		};
		View {
			seats: [seat(PlayerId(0)), seat(PlayerId(1))],
			turn: state.turn,
			number: state.number,
			over: state.over,
		}
	}

	fn redact(&self, event: &Event, viewer: Viewer) -> Event {
		match *event {
			Event::Drew { player, .. } if !viewer.sees(Privacy::Private(player), 0) => {
				Event::Drew { player, card: None }
			}
			event => event,
		}
	}

	/// The cards `viewer` does not see are dealt again: the other player's hand and deck among
	/// themselves, and the order of its own deck. Ids stay where they are.
	fn imagine(&self, state: &State, viewer: PlayerId, seed: u64) -> Option<State> {
		let mut rng = GameRng::from_seed(seed);
		let mut imagined = state.clone();
		for player in [PlayerId(0), PlayerId(1)] {
			let seat = &mut imagined.seats[player.index()];
			let mut hidden: Vec<&mut Kind> =
				seat.deck.iter_mut().map(|card| &mut card.kind).collect();
			if player != viewer {
				hidden.extend(seat.hand.iter_mut().map(|card| &mut card.kind));
			}
			rng.deal_among(hidden);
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

	/// Each player still has its 30 cards, each id once.
	fn validate(&self, state: &State) -> Vec<Issue> {
		let mut issues = Vec::new();
		let mut ids = Vec::new();
		for (index, seat) in state.seats.iter().enumerate() {
			let cards: Vec<Held> = seat
				.deck
				.iter()
				.chain(&seat.hand)
				.chain(&seat.discard)
				.copied()
				.chain(seat.field.iter().map(|unit| unit.card))
				.collect();
			if cards.len() != DECK {
				issues.push(Issue {
					rule: CARDS_RULE,
					message: format!("P{} has {} cards, not {DECK}", index + 1, cards.len()),
				});
			}
			ids.extend(cards.iter().map(|card| card.id));
		}
		let count = ids.len();
		ids.sort();
		ids.dedup();
		if ids.len() != count {
			issues.push(Issue {
				rule: CARDS_RULE,
				message: "a card id is used twice".into(),
			});
		}
		issues
	}
}

/// This library's name and version, for a page or a report that lists what a program is
/// built from.
pub const fn version_info() -> (&'static str, &'static str) {
	(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
}
