//! # Lantern Duel
//!
//! A small two-player card game on the Arbiter X kernel: the example of how a game plugs in.
//! It implements [`Ruleset`] and nothing else is needed: the kernel gives it strict play,
//! undo, replay, hidden information and bots that search (`bot`). Its cards are data, read
//! from its packs (`cards`).
//!
//! The rules. There is no deck to build. The 80 cards of a game are 14 common cards, four copies
//! of each, and 8 rare ones, three of each. Each game deals them all: each player gets 28
//! common cards and 12 rare ones at random, never more than three copies of a common card nor
//! two of a rare one, shuffled into one
//! face-down pile of 40. Each player has 12 life and three Shields. Who plays first is drawn.
//! Each starts with 4 cards.
//!
//! A turn: heal all its player's units, gain 1 Energy maximum (7 at most) and refill Energy, draw a
//! card (not the first turn of the game), then in any order play cards from hand, attack with
//! units, and end the turn.
//!
//! A player with fewer units than the other as its turn starts has 1 more Energy that turn: a
//! field that is behind can catch up.
//!
//! - A **unit** costs Energy and stays on its player's field (5 at most). It attacks once a
//!   turn, not the turn it was played (unless Swift): an enemy unit, or the other player.
//!   Its strength is the damage it deals and the damage that kills it. Two units that fight
//!   damage each other at once. Damage stays until its player's next turn starts. Some do
//!   something when they enter.
//! - A **spell** does what it says and is discarded.
//! - A **Gear** is given to a unit of its player's, which has its strength and its words
//!   until it dies. A unit carries one: a new Gear takes the place of the old.
//! - A **Lantern** burns beside the field for some of its player's turns, then is discarded.
//!   A player has one: a new Lantern takes the place of the old.
//! - While a player has a unit with Guard, units cannot attack that player: they attack its
//!   units. A spell that says it reaches the player still does.
//! - The first damage a player would take in a turn breaks one of its Shields instead, and
//!   that player takes no damage for the rest of that turn and draws a card. With no Shield
//!   left, damage is taken.
//! - Sacrifice N: playing the card takes N from its player's Energy maximum, which grows
//!   back one a turn. A player with a smaller maximum cannot play it.
//! - A player at 0 life loses, and so does a player who must draw from an empty pile.
//!
//! One question is ever asked, [`Decision::Turn`], and every legal answer is listed
//! ([`Choice`]): a host only picks from the list.

#![forbid(unsafe_code)]

pub mod bot;
pub mod cards;
mod rules;

pub use rules::LanternDuel;

use arbiter_x_kernel::{ObjectId, PlayerId, RuleKey};
use serde::{Deserialize, Serialize};

use cards::Kind;

/// Life each player starts with, and the most it has.
pub const LIFE: i32 = 12;
/// Shields each player starts with.
pub const SHIELDS: u8 = 3;
/// The cards each player starts with.
pub const OPENING_HAND: usize = 4;
/// The most Energy a player has in a turn.
pub const MAX_ENERGY: u8 = 7;
/// The most units a player has on the field.
pub const FIELD: usize = 5;

/// The rule an action of a turn is taken under.
pub const TURN_RULE: RuleKey = RuleKey("turn.action");
/// The rule a state is checked against.
pub const CARDS_RULE: RuleKey = RuleKey("cards.count");

// ==================
// MARK: State
// ==================

/// One card of a game, wherever it is. Its id is given once and stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Held {
	pub id: ObjectId,
	pub kind: Kind,
}

/// A unit on the field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct Unit {
	pub card: Held,
	/// Damage taken since its player's last turn started.
	pub damage: u8,
	/// The Gear it carries.
	pub gear: Option<Held>,
	/// It has not attacked this turn.
	pub ready: bool,
	/// It entered the field this turn: only Swift lets it attack.
	pub fresh: bool,
}

/// A Lantern that burns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct Lit {
	pub card: Held,
	/// Its player's turns it still burns for.
	pub left: u8,
}

/// One player's side.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Seat {
	pub life: i32,
	/// Shields left.
	pub shields: u8,
	/// A Shield broke this turn: no damage is taken until the next one starts.
	pub shielded: bool,
	/// Energy left this turn: one more than the maximum when it started with fewer units.
	pub energy: u8,
	pub energy_max: u8,
	/// The cards it draws, face down; the top is the last one.
	pub pile: Vec<Held>,
	pub hand: Vec<Held>,
	pub field: Vec<Unit>,
	pub lantern: Option<Lit>,
	pub discard: Vec<Held>,
}

/// How a game ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum End {
	Life,
	NoCards,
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
	/// The turn's start (Energy, the Lantern, the draw) is done.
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

/// What a game is made from: nothing to choose, the pools are dealt.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Setup;

/// What the turn's player is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Decision {
	/// What it does next.
	Turn,
}

/// What an attack, a spell or a Gear aims at.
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
	/// Play a card from hand; one that aims names what at, a Gear the unit that carries it.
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
	/// That player has fewer units as its turn starts: 1 more Energy for this turn.
	Rallied {
		player: PlayerId,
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
	/// A unit lost the damage it had, as its player's turn started.
	Mended {
		card: Held,
		amount: u8,
	},
	/// A Lantern does its effect at the start of its player's turn.
	Burned {
		player: PlayerId,
		card: Held,
	},
	/// A Lantern has burned its turns, or another took its place.
	WentOut {
		player: PlayerId,
		card: Held,
	},
	/// A Gear left the unit that carried it: another took its place.
	Dropped {
		player: PlayerId,
		card: Held,
	},
	Died {
		owner: PlayerId,
		card: Held,
		gear: Option<Held>,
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
	/// Cards left in its pile: what they are is hidden from everyone.
	pub pile: usize,
	pub hand: Vec<HandView>,
	pub field: Vec<Unit>,
	pub lantern: Option<Lit>,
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

/// This library's name and version, for a page or a report that lists what a program is
/// built from.
pub const fn version_info() -> (&'static str, &'static str) {
	(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
}
