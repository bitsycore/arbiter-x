//! # Lantern Duel
//!
//! A small two-player card game on the Arbiter X kernel: the example of how a game plugs in.
//! It implements [`Ruleset`] and nothing else is needed: the kernel gives it strict play,
//! undo, replay, hidden information and bots that search (`bot`). Its cards are data, read
//! from its packs (`cards`).
//!
//! The rules. There is no deck to build. All the cards of a game are in two pools of 40, Low
//! End and High End, three copies of each card but one. Each game deals them all: each player
//! gets 20 of each pool at random, never more than two copies of a card, in two face-down
//! piles. Each player has 12 life and three Shields. Who plays first is drawn; that player's
//! hand is 2 Low End cards and 2 High End, the other's 4 and 1.
//!
//! A turn: gain 1 Energy maximum (7 at most) and refill Energy, draw a card (not the first
//! turn of the game), then in any order play cards from hand, attack with units, and end the
//! turn. For every card drawn, the player chooses which of its two piles it comes from.
//!
//! - A **unit** costs Energy and stays on its player's field (5 at most). It attacks once a
//!   turn, not the turn it was played (unless Swift): an enemy unit, or the other player.
//!   Its strength is the damage it deals and the damage that kills it. Two units that fight
//!   damage each other at once; damage stays. Some do something when they enter.
//! - A **spell** does what it says and is discarded.
//! - A **Gear** is given to a unit of its player's, which has its strength and its words
//!   until it dies. A unit carries one: a new Gear takes the place of the old.
//! - A **Lantern** burns beside the field for some of its player's turns, then is discarded.
//!   A player has one: a new Lantern takes the place of the old.
//! - While a player has a unit with Guard, units cannot attack that player: they attack its
//!   units. A spell that says it reaches the player still does.
//! - The first damage a player would take in a turn breaks one of its Shields instead, and
//!   that player takes no damage for the rest of that turn. With no Shield left, damage is
//!   taken.
//! - Sacrifice N: playing the card takes N from its player's Energy maximum, which grows
//!   back one a turn. A player with a smaller maximum cannot play it.
//! - A player at 0 life loses, and so does a player who must draw with both piles empty.
//!
//! Two questions are ever asked, [`Decision::Turn`] and [`Decision::Draw`], and every legal
//! answer is listed ([`Choice`]): a host only picks from the list.

#![forbid(unsafe_code)]

pub mod bot;
pub mod cards;
mod rules;

pub use rules::LanternDuel;

use arbiter_x_kernel::{ObjectId, PlayerId, RuleKey};
use serde::{Deserialize, Serialize};

use cards::{Kind, Tier};

/// Life each player starts with, and the most it has.
pub const LIFE: i32 = 12;
/// Shields each player starts with.
pub const SHIELDS: u8 = 3;
/// The first player's opening hand, from each pile (Low End, High End).
pub const OPENING_HAND: [usize; 2] = [2, 2];
/// The second player's: a card more, and smaller ones, make up for playing second.
pub const SECOND_HAND: [usize; 2] = [4, 1];
/// The most Energy a player has in a turn.
pub const MAX_ENERGY: u8 = 7;
/// The most units a player has on the field.
pub const FIELD: usize = 5;

/// The rule an action of a turn is taken under.
pub const TURN_RULE: RuleKey = RuleKey("turn.action");
/// The rule a card is drawn under.
pub const DRAW_RULE: RuleKey = RuleKey("turn.draw");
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
	pub energy: u8,
	pub energy_max: u8,
	/// The Low End pile and the High End one (`Tier::index`); the top is the last card.
	pub piles: [Vec<Held>; 2],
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
	/// Cards the turn's player still has to draw.
	pub draws: u8,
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
	/// Which pile a card is drawn from; `left` are to be drawn, this one counted.
	Draw { left: u8 },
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
	/// Draw from a pile.
	Draw {
		from: Tier,
	},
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
	/// The card is hidden from the other player, who sees which pile it came from.
	Drew {
		player: PlayerId,
		from: Tier,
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

/// A card in a hand: its kind is hidden from the other player, its pool is not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct HandView {
	pub id: ObjectId,
	pub tier: Tier,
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
	/// Cards left in the Low End pile and the High End one: what they are is hidden from
	/// everyone.
	pub piles: [usize; 2],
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
	pub draws: u8,
	pub over: Option<PlayerId>,
}

/// This library's name and version, for a page or a report that lists what a program is
/// built from.
pub const fn version_info() -> (&'static str, &'static str) {
	(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
}
