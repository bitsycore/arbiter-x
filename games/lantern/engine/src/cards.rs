//! The cards of Lantern Duel, written here: the example needs no pack.

use serde::{Deserialize, Serialize};

/// A card of the game. Every copy of a kind is the same card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
	Scout,
	Gatekeeper,
	Lamplighter,
	Rider,
	Archer,
	Keeper,
	Giant,
	Warden,
	Spark,
	Firebolt,
	Lightning,
	Insight,
	Bargain,
}

/// What damage may be aimed at, on the other side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aim {
	/// An enemy unit.
	Unit,
	/// The other player.
	Player,
	/// Either.
	Any,
}

/// What a spell does, or a unit when it enters the field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
	/// Deals that much damage to what it is aimed at.
	Damage { amount: u8, aim: Aim },
	/// Its player draws that many cards.
	Draw(u8),
	/// Its player gains that much life, up to the life a game starts with.
	Heal(u8),
}

/// What a kind of card is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Card {
	pub name: &'static str,
	/// Energy to play it.
	pub cost: u8,
	/// Sacrifice: what playing it takes from its player's Energy maximum.
	pub sacrifice: u8,
	/// A unit's strength: the damage it deals, and the damage that kills it. 0 for a spell.
	pub strength: u8,
	/// While a player has a Guard, that player is not attacked and no spell is aimed at it.
	pub guard: bool,
	/// May attack the turn it is played.
	pub swift: bool,
	/// A spell does its effect and is discarded; a unit stays on the field.
	pub spell: bool,
	/// A spell's effect, or what a unit does when it enters the field.
	pub effect: Option<Effect>,
	/// The card's text, as a player reads it.
	pub text: &'static str,
}

impl Kind {
	pub const ALL: [Kind; 13] = [
		Kind::Scout,
		Kind::Gatekeeper,
		Kind::Lamplighter,
		Kind::Rider,
		Kind::Archer,
		Kind::Keeper,
		Kind::Giant,
		Kind::Warden,
		Kind::Spark,
		Kind::Firebolt,
		Kind::Lightning,
		Kind::Insight,
		Kind::Bargain,
	];

	pub const fn card(self) -> Card {
		const UNIT: Card = Card {
			name: "",
			cost: 0,
			sacrifice: 0,
			strength: 0,
			guard: false,
			swift: false,
			spell: false,
			effect: None,
			text: "",
		};
		const SPELL: Card = Card {
			spell: true,
			..UNIT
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
				text: "Guard: no attack and no spell is aimed at you.",
				..UNIT
			},
			Kind::Lamplighter => Card {
				name: "Lamplighter",
				cost: 2,
				strength: 2,
				effect: Some(Effect::Draw(1)),
				text: "When it enters, draw a card.",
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
			Kind::Archer => Card {
				name: "Ember Archer",
				cost: 3,
				strength: 2,
				effect: Some(Effect::Damage {
					amount: 2,
					aim: Aim::Unit,
				}),
				text: "When it enters, deal 2 damage to an enemy unit.",
				..UNIT
			},
			Kind::Keeper => Card {
				name: "Hearth Keeper",
				cost: 3,
				strength: 3,
				effect: Some(Effect::Heal(2)),
				text: "When it enters, gain 2 life.",
				..UNIT
			},
			Kind::Giant => Card {
				name: "Hill Giant",
				cost: 5,
				strength: 6,
				..UNIT
			},
			Kind::Warden => Card {
				name: "Stone Warden",
				cost: 3,
				sacrifice: 2,
				strength: 7,
				guard: true,
				text: "Sacrifice 2. Guard: no attack and no spell is aimed at you.",
				..UNIT
			},
			Kind::Spark => Card {
				name: "Spark",
				cost: 1,
				effect: Some(Effect::Damage {
					amount: 2,
					aim: Aim::Unit,
				}),
				text: "Deal 2 damage to an enemy unit.",
				..SPELL
			},
			Kind::Firebolt => Card {
				name: "Firebolt",
				cost: 3,
				effect: Some(Effect::Damage {
					amount: 3,
					aim: Aim::Player,
				}),
				text: "Deal 3 damage to the other player.",
				..SPELL
			},
			Kind::Lightning => Card {
				name: "Lightning",
				cost: 4,
				effect: Some(Effect::Damage {
					amount: 4,
					aim: Aim::Any,
				}),
				text: "Deal 4 damage to an enemy unit or to the other player.",
				..SPELL
			},
			Kind::Insight => Card {
				name: "Insight",
				cost: 2,
				effect: Some(Effect::Draw(2)),
				text: "Draw 2 cards.",
				..SPELL
			},
			Kind::Bargain => Card {
				name: "Dark Bargain",
				cost: 1,
				sacrifice: 1,
				effect: Some(Effect::Draw(3)),
				text: "Sacrifice 1. Draw 3 cards.",
				..SPELL
			},
		}
	}

	pub const fn is_unit(self) -> bool {
		!self.card().spell
	}
}

/// The deck both players play: 30 cards.
pub const DECK: [(Kind, usize); 13] = [
	(Kind::Scout, 4),
	(Kind::Gatekeeper, 3),
	(Kind::Lamplighter, 3),
	(Kind::Rider, 2),
	(Kind::Archer, 3),
	(Kind::Keeper, 2),
	(Kind::Giant, 2),
	(Kind::Warden, 2),
	(Kind::Spark, 3),
	(Kind::Firebolt, 2),
	(Kind::Lightning, 1),
	(Kind::Insight, 2),
	(Kind::Bargain, 1),
];
