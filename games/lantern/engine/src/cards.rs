//! The cards of Lantern Duel, read from its packs: what a card is, the list a game is played
//! with and the deck both players play.
//!
//! A pack of kind `cards` lists cards (`cards/*.json`), one of kind `decks` holds deck lists
//! (`decks/*.txt`, a line for each card: `4 Lantern Scout`). Several packs of cards add up.

use arbiter_x_kernel::decks;
use arbiter_x_pack::{Manifest, PackKind, PackSource};
use serde::{Deserialize, Serialize};

/// The game's packs name it so (`ruleset`).
pub const RULESET: &str = "lantern";
/// The cards of a deck.
pub const DECK: usize = 30;

/// A card of the list, by its place in it. Every copy of a kind is the same card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Kind(u16);

/// What damage may be aimed at, on the other side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Aim {
	/// An enemy unit.
	Unit,
	/// The other player.
	Player,
	/// Either.
	Any,
}

/// What a spell does, or a unit when it enters the field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Effect {
	/// Deals that much damage to what it is aimed at.
	Damage { amount: u8, aim: Aim },
	/// Its player draws that many cards.
	Draw(u8),
	/// Its player gains that much life, up to the life a game starts with.
	Heal(u8),
}

/// What a kind of card is.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Card {
	/// Its name in the data, the same for good.
	pub id: String,
	pub name: String,
	/// Energy to play it.
	pub cost: u8,
	/// Sacrifice: what playing it takes from its player's Energy maximum.
	#[serde(default)]
	pub sacrifice: u8,
	/// A unit's strength: the damage it deals, and the damage that kills it. 0 for a spell.
	#[serde(default)]
	pub strength: u8,
	/// While a player has a Guard, units cannot attack that player.
	#[serde(default)]
	pub guard: bool,
	/// May attack the turn it is played.
	#[serde(default)]
	pub swift: bool,
	/// A spell does its effect and is discarded; a unit stays on the field.
	#[serde(default)]
	pub spell: bool,
	/// A spell's effect, or what a unit does when it enters the field.
	#[serde(default)]
	pub effect: Option<Effect>,
	/// The card's text, as a player reads it.
	#[serde(default)]
	pub text: String,
}

impl Card {
	/// Why it is not a card of the game, if it is not.
	fn fault(&self) -> Option<&'static str> {
		if self.id.is_empty() || self.name.is_empty() {
			Some("a card has an id and a name")
		} else if self.spell == (self.strength > 0) {
			Some("a unit has a strength, a spell has none")
		} else {
			None
		}
	}
}

/// The cards a game is played with, and its deck.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardList {
	cards: Vec<Card>,
	deck: Vec<Kind>,
}

impl CardList {
	/// The cards of these packs, and why a pack was left out. The deck is the first list that
	/// reads; with none, the cards in turn until there are enough. No card at all is an error.
	pub fn read(packs: &[PackSource]) -> Result<(CardList, Vec<String>), String> {
		let (mut cards, mut troubles) = (Vec::new(), Vec::new());
		let mut lists = Vec::new();
		for pack in packs {
			match pack.manifest::<arbiter_x_pack::Unread>() {
				Ok(Manifest {
					kind: PackKind::Cards,
					..
				}) => match Self::read_cards(pack, &cards) {
					Ok(more) => cards.extend(more),
					Err(error) => troubles.push(error),
				},
				Ok(Manifest {
					kind: PackKind::Decks,
					..
				}) => lists.push(pack),
				Ok(_) => {}
				Err(error) => troubles.push(error),
			}
		}
		if cards.is_empty() {
			let why = troubles.into_iter().next();
			return Err(why.unwrap_or_else(|| "no pack holds a card".into()));
		}
		let mut list = CardList {
			deck: Vec::new(),
			cards,
		};
		for pack in lists {
			for (name, text) in pack.files.range("decks/".to_string()..) {
				if !(name.starts_with("decks/") && name.ends_with(".txt")) {
					continue;
				}
				match list.read_deck(text) {
					Ok(deck) if list.deck.is_empty() => list.deck = deck,
					Ok(_) => {}
					Err(error) => troubles.push(format!("{}/{name}: {error}", pack.label)),
				}
			}
		}
		if list.deck.is_empty() {
			list.deck = list.kinds().cycle().take(DECK).collect();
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

	/// A deck list's cards.
	fn read_deck(&self, text: &str) -> Result<Vec<Kind>, String> {
		let mut deck = Vec::new();
		for line in decks::lines(text, |_| None::<()>) {
			let kind = (self.kinds()).find(|kind| self.card(*kind).name == line.name);
			let kind = kind.ok_or_else(|| format!("no card is named {:?}", line.name))?;
			deck.extend(std::iter::repeat_n(kind, line.count as usize));
		}
		if deck.len() == DECK {
			Ok(deck)
		} else {
			Err(format!("{} cards, a deck has {DECK}", deck.len()))
		}
	}

	pub fn card(&self, kind: Kind) -> &Card {
		&self.cards[usize::from(kind.0)]
	}

	/// The deck both players play, copy by copy.
	pub fn deck(&self) -> &[Kind] {
		&self.deck
	}

	pub fn kinds(&self) -> impl Iterator<Item = Kind> + Clone + use<> {
		// Their count was checked against what a kind holds.
		(0..self.cards.len()).map(|index| Kind(index as u16))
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

	/// A pack of that kind with one file.
	fn pack(kind: &str, name: &str, text: &str) -> PackSource {
		let head = format!(
			r#"{{"format": 3, "kind": "{kind}", "id": "x", "name": "X", "version": "1", "ruleset": "lantern"}}"#
		);
		let files = [("manifest.json", head.as_str()), (name, text)];
		PackSource {
			label: "x".into(),
			files: files.map(|(name, text)| (name.into(), text.into())).into(),
			origin: Origin::Memory,
		}
	}

	fn cards(text: &str) -> PackSource {
		pack("cards", "cards/a.json", text)
	}

	const IMP: &str = r#"[{"id": "imp", "name": "Imp", "cost": 1, "strength": 1}]"#;

	#[test]
	fn the_games_own_packs_read() {
		let packs = arbiter_x_pack::read_packs(&crate::LanternDuel::packs_here()).expect("packs");
		let (list, troubles) = CardList::read(&packs).expect("a list");
		assert_eq!((list.kinds().count(), troubles.len()), (13, 0));
		let scouts = list.named("scout").expect("a card");
		let copies = list.deck().iter().filter(|kind| **kind == scouts).count();
		assert_eq!((list.deck().len(), copies), (DECK, 4));
	}

	#[test]
	fn any_card_list_is_enough_and_more_cards_add_up() {
		let (list, troubles) = CardList::read(&[cards(IMP)]).expect("a list");
		assert_eq!((list.deck().len(), troubles.len()), (DECK, 0), "no deck");
		let ogre = IMP.replace("imp", "ogre").replace("Imp", "Ogre");
		let deck = pack("decks", "decks/a.txt", "20 Ogre\n10 Imp\n");
		let (list, troubles) = CardList::read(&[cards(IMP), deck, cards(&ogre)]).expect("a list");
		assert!(troubles.is_empty(), "{troubles:?}");
		assert_eq!(list.card(list.deck()[0]).name, "Ogre");
	}

	#[test]
	fn what_does_not_read_is_left_out_and_said() {
		for (text, why) in [
			(IMP, "there twice"),
			("[]", "no card in it"),
			(
				r#"[{"id": "a", "name": "A", "cost": 1}]"#,
				"a unit has a strength",
			),
			(
				r#"[{"id": "a", "name": "A", "cost": 1, "strength": 1, "flies": true}]"#,
				"flies",
			),
		] {
			let (list, troubles) = CardList::read(&[cards(IMP), cards(text)]).expect("a list");
			assert_eq!(list.kinds().count(), 1);
			assert!(
				troubles.len() == 1 && troubles[0].contains(why),
				"{troubles:?}"
			);
		}
		for (deck, why) in [("30 Dragon", "Dragon"), ("29 Imp", "29 cards")] {
			let packs = [cards(IMP), pack("decks", "decks/a.txt", deck)];
			let (_, troubles) = CardList::read(&packs).expect("a list");
			assert!(
				troubles.len() == 1 && troubles[0].contains(why),
				"{troubles:?}"
			);
		}
		assert!(CardList::read(&[]).is_err());
	}
}
