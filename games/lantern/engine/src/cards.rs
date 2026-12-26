//! The cards of Lantern Duel, written here: the example needs no pack.

use serde::{Deserialize, Serialize};

/// A card of the game. Every copy of a kind is the same card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
	Scout,
	Gatekeeper,
	Rider,
	Giant,
	Spark,
	Insight,
}

/// What a spell does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spell {
	/// Deals that much damage to an enemy unit or to the other player.
	Damage(u8),
	/// Its player draws that many cards.
	Draw(u8),
}

/// What a kind of card is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Card {
	pub name: &'static str,
	/// Energy to play it.
	pub cost: u8,
	/// A unit's strength: the damage it deals, and the damage that kills it. 0 for a spell.
	pub strength: u8,
	/// While a player has a Guard, attacks on that player's side must aim at a Guard.
	pub guard: bool,
	/// May attack the turn it is played.
	pub swift: bool,
	pub spell: Option<Spell>,
	/// The card's text, as a player reads it.
	pub text: &'static str,
}

impl Kind {
	pub const ALL: [Kind; 6] = [
		Kind::Scout,
		Kind::Gatekeeper,
		Kind::Rider,
		Kind::Giant,
		Kind::Spark,
		Kind::Insight,
	];

	pub const fn card(self) -> Card {
		const UNIT: Card = Card {
			name: "",
			cost: 0,
			strength: 0,
			guard: false,
			swift: false,
			spell: None,
			text: "",
		};
		match self {
			Kind::Scout => Card {
				name: "Lantern Scout",
				cost: 1,
				strength: 1,
				..UNIT
			},
			Kind::Gatekeeper => Card {
				name: "Gatekeeper",
				cost: 2,
				strength: 3,
				guard: true,
				text: "Guard: enemies must attack a Guard first.",
				..UNIT
			},
			Kind::Rider => Card {
				name: "Dusk Rider",
				cost: 3,
				strength: 3,
				swift: true,
				text: "Swift: may attack the turn it is played.",
				..UNIT
			},
			Kind::Giant => Card {
				name: "Hill Giant",
				cost: 5,
				strength: 6,
				..UNIT
			},
			Kind::Spark => Card {
				name: "Spark",
				cost: 1,
				spell: Some(Spell::Damage(2)),
				text: "Deal 2 damage to an enemy unit or to the other player.",
				..UNIT
			},
			Kind::Insight => Card {
				name: "Insight",
				cost: 2,
				spell: Some(Spell::Draw(2)),
				text: "Draw 2 cards.",
				..UNIT
			},
		}
	}

	pub const fn is_unit(self) -> bool {
		self.card().spell.is_none()
	}
}

/// The deck both players play: 20 cards.
pub const DECK: [(Kind, usize); 6] = [
	(Kind::Scout, 5),
	(Kind::Gatekeeper, 4),
	(Kind::Rider, 3),
	(Kind::Giant, 2),
	(Kind::Spark, 4),
	(Kind::Insight, 2),
];
