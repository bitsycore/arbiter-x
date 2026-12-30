//! Building blocks of card text that any card game shares: whose objects (`Side`), a number
//! within bounds (`Bounds`), conditions joined by not / all / any (`Logic`), and a card's name
//! as lists compare it (`normalize_name`). A ruleset
//! supplies its own atoms (what a single check looks at) and evaluates them; these types only
//! carry the shape, so card data reads the same in every game.

use serde::{Deserialize, Serialize};

use crate::PlayerId;

/// Whose objects, from a player's point of view ("friendly", "enemy", or either).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
	#[default]
	Any,
	Friendly,
	Enemy,
}

impl Side {
	/// An object controlled by `controller` fits, seen by `player`.
	pub fn fits(self, controller: PlayerId, player: PlayerId) -> bool {
		match self {
			Side::Any => true,
			Side::Enemy => controller != player,
			Side::Friendly => controller == player,
		}
	}
}

/// "N or more", "N or fewer", "exactly N": a number between optional bounds (both inclusive).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Bounds {
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub min: Option<u32>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub max: Option<u32>,
}

impl Bounds {
	pub const fn at_least(min: u32) -> Self {
		Bounds {
			min: Some(min),
			max: None,
		}
	}

	pub const fn at_most(max: u32) -> Self {
		Bounds {
			min: None,
			max: Some(max),
		}
	}

	pub const fn exactly(amount: u32) -> Self {
		Bounds {
			min: Some(amount),
			max: Some(amount),
		}
	}

	pub fn contains(self, amount: u32) -> bool {
		self.min.is_none_or(|min| amount >= min) && self.max.is_none_or(|max| amount <= max)
	}
}

/// A condition built from a game's checks `A`: one check, its opposite, all of several, or any
/// of several. In card data a check as written, or `{ not: … }`, `{ all: [ … ] }`,
/// `{ any: [ … ] }`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Logic<A> {
	Not { not: Box<Logic<A>> },
	All { all: Vec<Logic<A>> },
	Any { any: Vec<Logic<A>> },
	Is(A),
}

impl<A> Logic<A> {
	/// Whether it holds, given how one check is evaluated.
	pub fn eval(&self, check: &mut impl FnMut(&A) -> bool) -> bool {
		match self {
			Logic::Not { not } => !not.eval(check),
			Logic::All { all } => all.iter().all(|logic| logic.eval(check)),
			Logic::Any { any } => any.iter().any(|logic| logic.eval(check)),
			Logic::Is(atom) => check(atom),
		}
	}

	/// Every check it contains, in order.
	pub fn atoms(&self) -> Vec<&A> {
		match self {
			Logic::Not { not } => not.atoms(),
			Logic::All { all: list } | Logic::Any { any: list } => {
				list.iter().flat_map(Logic::atoms).collect()
			}
			Logic::Is(atom) => vec![atom],
		}
	}

	/// The check itself, when it is a single one.
	pub fn atom(&self) -> Option<&A> {
		match self {
			Logic::Is(atom) => Some(atom),
			_ => None,
		}
	}

	/// All of `self` and `other` (flattened when `self` is already an `all`).
	pub fn and(self, other: Logic<A>) -> Logic<A> {
		match self {
			Logic::All { mut all } => {
				all.push(other);
				Logic::All { all }
			}
			first => Logic::All {
				all: vec![first, other],
			},
		}
	}
}

impl<A> From<A> for Logic<A> {
	fn from(atom: A) -> Self {
		Logic::Is(atom)
	}
}

/// The opposite (`!condition`); a double negation cancels out.
impl<A> std::ops::Not for Logic<A> {
	type Output = Logic<A>;

	fn not(self) -> Logic<A> {
		match self {
			Logic::Not { not } => *not,
			other => Logic::Not {
				not: Box::new(other),
			},
		}
	}
}

/// Normalizes a card name so deck lists and card data agree: lower case, straight
/// apostrophes, single spaces, plain letters (`é` = `e`), `Scout - Lantern Bearer` = `Scout, Lantern Bearer`, printing
/// suffixes dropped.
pub fn normalize_name(name: &str) -> String {
	let mut name = name
		.split_whitespace()
		.collect::<Vec<_>>()
		.join(" ")
		.replace(['’', '‘'], "'")
		.replace(" - ", ", ");
	while name.ends_with(')') {
		match name.rfind(" (") {
			Some(index) => name.truncate(index),
			None => break,
		}
	}
	name.to_lowercase().chars().map(plain_letter).collect()
}

/// A lower case letter of a western European language without its accent, any other as it is.
fn plain_letter(letter: char) -> char {
	match letter {
		'à'..='å' => 'a',
		'ç' => 'c',
		'è'..='ë' => 'e',
		'ì'..='ï' => 'i',
		'ñ' => 'n',
		'ò'..='ö' | 'ø' => 'o',
		'ù'..='ü' => 'u',
		'ý' | 'ÿ' => 'y',
		_ => letter,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn names_agree_however_they_are_written() {
		for name in ["Scout’s Lamp, Old", " scout's  LAMP - Old (12/90) (Foil)"] {
			assert_eq!(normalize_name(name), "scout's lamp, old");
		}
		assert_eq!(normalize_name("El Capitán, ÉLÉMENS"), "el capitan, elemens");
	}

	#[test]
	fn bounds_and_logic() {
		assert!(Bounds::at_least(2).contains(2));
		assert!(!Bounds::at_most(1).contains(2));
		assert!(Bounds::exactly(3).contains(3));
		let logic: Logic<u32> = Logic::from(1).and(!Logic::from(2));
		assert!(logic.eval(&mut |atom| *atom == 1));
		assert!(!logic.eval(&mut |_| true));
		assert_eq!(logic.atoms(), vec![&1, &2]);
		assert_eq!(!!Logic::from(5), Logic::Is(5));
	}
}
