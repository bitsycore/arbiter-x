//! The cards of Lantern Duel, read from its packs: what a card is, and the two pools a game
//! is dealt from.
//!
//! A pack of kind `cards` lists cards (`cards/*.json`). Several packs add up. There is no
//! deck: a card says which pool it is in and how many copies of it are there, and each pool
//! holds [`POOL`] cards, all of them dealt in every game (`LanternDuel::setup`).

use arbiter_x_pack::{PackKind, PackSource};
use serde::{Deserialize, Serialize};

/// The game's packs name it so (`ruleset`).
pub const RULESET: &str = "lantern";
/// The cards of a pool, copies counted.
pub const POOL: usize = 40;
/// The cards of a pool each player is dealt.
pub const SHARE: usize = POOL / 2;
/// The most copies of a card in its pool.
pub const COPIES: u8 = 3;
/// The most copies of a card one player is dealt.
pub const MOST: usize = 2;

/// A card of the list, by its place in it. Every copy of a kind is the same card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Kind(u16);

/// The pool a card is in. The back of a card tells it, so both players know it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
	/// Low End: small cards, played early.
	Low,
	/// High End: strong cards, most of them for later.
	High,
}

impl Tier {
	/// Both, in the order of a player's piles.
	pub const ALL: [Tier; 2] = [Tier::Low, Tier::High];

	/// Its place among a player's piles.
	pub const fn index(self) -> usize {
		self as usize
	}

	pub const fn name(self) -> &'static str {
		match self {
			Tier::Low => "Low End",
			Tier::High => "High End",
		}
	}
}

/// What a card is once it is played.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Type {
	/// Stays on the field and fights.
	Unit,
	/// Does its effect and is discarded.
	Spell,
	/// Is carried by one of its player's units: its strength and its words are added.
	Gear,
	/// Burns beside the field for some of its player's turns. One at a time.
	Lantern,
}

impl Type {
	pub const fn name(self) -> &'static str {
		match self {
			Type::Unit => "Unit",
			Type::Spell => "Spell",
			Type::Gear => "Gear",
			Type::Lantern => "Lantern",
		}
	}
}

/// What damage reaches, on the other side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Aim {
	/// An enemy unit.
	Unit,
	/// The other player.
	Player,
	/// Either.
	Any,
	/// Every enemy unit: nothing is chosen.
	Units,
}

/// What a spell does, a unit when it enters the field, or a Lantern at the start of each of
/// its player's turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Effect {
	/// Deals that much damage to what it is aimed at.
	Damage { amount: u8, aim: Aim },
	/// An enemy unit dies, whatever its strength.
	Destroy,
	/// Its player draws that many cards.
	Draw(u8),
	/// Its player gains that much life, up to the life a game starts with.
	Heal(u8),
}

impl Effect {
	/// What its player chooses for it, if anything.
	pub fn aim(self) -> Option<Aim> {
		match self {
			Effect::Damage {
				aim: Aim::Units, ..
			}
			| Effect::Draw(_)
			| Effect::Heal(_) => None,
			Effect::Damage { aim, .. } => Some(aim),
			Effect::Destroy => Some(Aim::Unit),
		}
	}
}

const fn copies() -> u8 {
	COPIES
}

/// What a kind of card is.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Card {
	/// Its name in the data, the same for good.
	pub id: String,
	pub name: String,
	#[serde(rename = "type")]
	pub is: Type,
	pub tier: Tier,
	/// How many of it are in its pool.
	#[serde(default = "copies")]
	pub copies: u8,
	/// Energy to play it.
	pub cost: u8,
	/// Sacrifice: what playing it takes from its player's Energy maximum.
	#[serde(default)]
	pub sacrifice: u8,
	/// A unit's strength: the damage it deals, and the damage that kills it. What a Gear adds
	/// to the unit that carries it, or a Lantern to each of its player's units.
	#[serde(default)]
	pub strength: u8,
	/// While a player has a unit with Guard, units cannot attack that player.
	#[serde(default)]
	pub guard: bool,
	/// May attack the turn it is played.
	#[serde(default)]
	pub swift: bool,
	/// The turns a Lantern burns.
	#[serde(default)]
	pub burns: u8,
	#[serde(default)]
	pub effect: Option<Effect>,
	/// The card's text, as a player reads it.
	#[serde(default)]
	pub text: String,
}

impl Card {
	/// Why it is not a card of the game, if it is not.
	fn fault(&self) -> Option<&'static str> {
		let words = self.guard || self.swift;
		if self.id.is_empty() || self.name.is_empty() {
			return Some("a card has an id and a name");
		}
		if !(1..=COPIES).contains(&self.copies) {
			return Some("a card has 1 to 3 copies");
		}
		if (self.is == Type::Lantern) != (self.burns > 0) {
			return Some("a Lantern burns for some turns, no other card does");
		}
		match self.is {
			Type::Unit if self.strength == 0 => Some("a unit has a strength"),
			Type::Spell if self.strength > 0 || words => Some("a spell has no strength or word"),
			Type::Spell if self.effect.is_none() => Some("a spell has an effect"),
			Type::Gear if self.effect.is_some() => Some("a Gear has no effect"),
			Type::Gear if self.strength == 0 && !words => Some("a Gear adds something"),
			Type::Lantern if words => Some("a Lantern has no word"),
			Type::Lantern if self.effect.and_then(Effect::aim).is_some() => {
				Some("a Lantern aims at nothing")
			}
			Type::Lantern if self.strength == 0 && self.effect.is_none() => {
				Some("a Lantern does something")
			}
			_ => None,
		}
	}
}

/// The cards a game is played with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardList {
	cards: Vec<Card>,
}

impl CardList {
	/// The cards of these packs, and why a pack was left out. Two whole pools or an error.
	pub fn read(packs: &[PackSource]) -> Result<(CardList, Vec<String>), String> {
		let (mut cards, mut troubles) = (Vec::new(), Vec::new());
		for pack in packs {
			match pack.manifest::<arbiter_x_pack::Unread>() {
				Ok(head) if head.kind == PackKind::Cards => match Self::read_cards(pack, &cards) {
					Ok(more) => cards.extend(more),
					Err(error) => troubles.push(error),
				},
				Ok(_) => {}
				Err(error) => troubles.push(error),
			}
		}
		let list = CardList { cards };
		for tier in Tier::ALL {
			let count = list.pool(tier).count();
			if count != POOL {
				let why = troubles.into_iter().next();
				return Err(why.unwrap_or_else(|| {
					format!("{} has {count} cards, a pool has {POOL}", tier.name())
				}));
			}
		}
		Ok((list, troubles))
	}

	/// The cards of one pack, beside those `known`.
	fn read_cards(pack: &PackSource, known: &[Card]) -> Result<Vec<Card>, String> {
		let mut cards: Vec<Card> = Vec::new();
		for (name, text) in &pack.files {
			let at = |error: &dyn std::fmt::Display| format!("{}/{name}: {error}", pack.label);
			if !name.starts_with("cards/") || arbiter_x_pack::data_stem(name).is_none() {
				continue;
			}
			let read: Vec<Card> = arbiter_x_pack::read(name, text).map_err(|error| at(&error))?;
			for card in read {
				if let Some(fault) = card.fault() {
					return Err(at(&format!("`{}`: {fault}", card.id)));
				}
				let same = |other: &Card| other.id == card.id || other.name == card.name;
				if known.iter().chain(&cards).any(same) {
					return Err(at(&format!("`{}` is there twice", card.id)));
				}
				cards.push(card);
			}
		}
		if known.len() + cards.len() > usize::from(u16::MAX) {
			return Err(format!("{}: too many cards", pack.label));
		}
		if cards.is_empty() {
			return Err(format!("{}: no card in it", pack.label));
		}
		Ok(cards)
	}

	pub fn card(&self, kind: Kind) -> &Card {
		&self.cards[usize::from(kind.0)]
	}

	pub fn kinds(&self) -> impl Iterator<Item = Kind> + Clone + use<> {
		// Their count was checked against what a kind holds.
		(0..self.cards.len()).map(|index| Kind(index as u16))
	}

	/// The kinds of a pool.
	pub fn tier(&self, tier: Tier) -> impl Iterator<Item = Kind> + '_ {
		(self.kinds()).filter(move |kind| self.card(*kind).tier == tier)
	}

	/// The cards of a pool, copy by copy.
	pub fn pool(&self, tier: Tier) -> impl Iterator<Item = Kind> + '_ {
		self.tier(tier)
			.flat_map(|kind| std::iter::repeat_n(kind, usize::from(self.card(kind).copies)))
	}

	/// The card of that id.
	pub fn named(&self, id: &str) -> Option<Kind> {
		self.kinds().find(|kind| self.card(*kind).id == id)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use arbiter_x_pack::Origin;

	/// A pack of cards with one file.
	fn pack(text: &str) -> PackSource {
		let head = r#"{"format": 3, "kind": "cards", "id": "x", "name": "X", "version": "1", "ruleset": "lantern"}"#;
		let files = [("manifest.json", head), ("cards/a.json", text)];
		PackSource {
			label: "x".into(),
			files: files.map(|(name, text)| (name.into(), text.into())).into(),
			origin: Origin::Memory,
		}
	}

	/// Thirteen kinds of three and one of one: a whole pool.
	fn pool(tier: &str) -> String {
		let cards: Vec<String> = (0..14)
			.map(|index| {
				let copies = if index == 13 { 1 } else { 3 };
				format!(
					r#"{{"id": "{tier}{index}", "name": "{tier} {index}", "type": "unit", "tier": "{tier}", "copies": {copies}, "cost": 1, "strength": 1}}"#
				)
			})
			.collect();
		format!("[{}]", cards.join(","))
	}

	#[test]
	fn the_games_own_pack_reads() {
		let packs = arbiter_x_pack::read_packs(&crate::LanternDuel::packs_here()).expect("packs");
		let (list, troubles) = CardList::read(&packs).expect("a list");
		assert_eq!((list.kinds().count(), troubles.len()), (28, 0));
		for tier in Tier::ALL {
			let ones = (list.tier(tier)).filter(|kind| list.card(*kind).copies == 1);
			assert_eq!((list.pool(tier).count(), ones.count()), (POOL, 1));
			// Every type of card is in both pools.
			for is in [Type::Unit, Type::Spell, Type::Gear, Type::Lantern] {
				assert!(list.tier(tier).any(|kind| list.card(kind).is == is));
			}
		}
	}

	#[test]
	fn packs_add_up_to_two_whole_pools() {
		let (low, high) = (pack(&pool("low")), pack(&pool("high")));
		let (list, troubles) = CardList::read(&[low.clone(), high.clone()]).expect("a list");
		assert_eq!((list.kinds().count(), troubles.len()), (28, 0));
		let error = CardList::read(std::slice::from_ref(&low)).unwrap_err();
		assert_eq!(error, "High End has 0 cards, a pool has 40");
		assert!(CardList::read(&[]).is_err());
		// A pack that does not read is left out, and said.
		let (_, troubles) = CardList::read(&[low.clone(), high, low]).expect("a list");
		assert!(troubles[0].contains("there twice"), "{troubles:?}");
	}

	#[test]
	fn what_is_no_card_is_said() {
		let card = |rest: &str| {
			format!(r#"[{{"id": "a", "name": "A", "tier": "low", "cost": 1, "type": {rest}}}]"#)
		};
		for (text, why) in [
			("[]".to_string(), "no card in it"),
			(card(r#""unit""#), "a unit has a strength"),
			(card(r#""unit", "strength": 1, "flies": true"#), "flies"),
			(card(r#""unit", "strength": 1, "copies": 4"#), "copies"),
			(card(r#""unit", "strength": 1, "burns": 2"#), "burns"),
			(card(r#""spell""#), "a spell has an effect"),
			(card(r#""spell", "guard": true"#), "no strength or word"),
			(card(r#""gear""#), "adds something"),
			(card(r#""lantern", "strength": 1"#), "burns"),
			(card(r#""lantern", "burns": 2"#), "does something"),
			(
				card(r#""lantern", "burns": 2, "effect": "destroy""#),
				"aims at nothing",
			),
		] {
			let error = CardList::read(&[pack(&text)]).unwrap_err();
			assert!(error.contains(why), "{error}");
		}
	}
}
