//! Deck building, as optional helpers: reading a deck list, counting copies, a ban list, a
//! sideboard's swaps. The kernel uses none of it. A game writes its own check, calls what fits
//! and adds its own rules; a number of cards is a [`Bounds`](crate::vocab::Bounds).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::vocab::normalize_name;

/// The most copies a line of a deck list may ask for: a pasted list cannot ask for a deck
/// that fills the memory.
pub const LINE_MOST: u32 = 999;

/// A line of a deck list: how many of a card, under which section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line<'a, S> {
	/// None before the first section.
	pub section: Option<S>,
	pub count: u32,
	pub name: &'a str,
}

/// The cards of a deck list written one per line: `3 Name`, `3x Name`, or `Name` alone for
/// one. `section` says which part of the deck a line opens (it is given the line in lower case,
/// without its colon), none for a card. Empty lines and `#` comments are skipped; a number over
/// [`LINE_MOST`] is read as part of the name.
pub fn lines<'a, S: Clone>(text: &'a str, section: impl Fn(&str) -> Option<S>) -> Vec<Line<'a, S>> {
	let mut current = None;
	let mut found = Vec::new();
	for line in text.lines().map(str::trim) {
		if line.is_empty() || line.starts_with('#') {
			continue;
		}
		if let Some(next) = section(&line.trim_end_matches(':').to_lowercase()) {
			current = Some(next);
			continue;
		}
		let counted = line.split_once(' ').and_then(|(count, name)| {
			let count = count.trim_end_matches(['x', 'X']).parse::<u32>().ok()?;
			(count <= LINE_MOST).then_some((count, name.trim_start()))
		});
		let (count, name) = counted.unwrap_or((1, line));
		found.push(Line {
			section: current.clone(),
			count,
			name,
		});
	}
	found
}

/// What a deck holds more copies of than it may, with how many it holds, in order. `cards`
/// gives, for each copy, what makes two copies the same card (its name) and the most a deck
/// may hold of it (none: any number).
pub fn over_limit<K: Ord>(cards: impl IntoIterator<Item = (K, Option<u32>)>) -> Vec<(K, u32)> {
	let mut copies: BTreeMap<K, (u32, Option<u32>)> = BTreeMap::new();
	for (card, most) in cards {
		copies.entry(card).or_insert((0, most)).0 += 1;
	}
	copies
		.into_iter()
		.filter(|(_, (count, most))| most.is_some_and(|most| *count > most))
		.map(|(card, (count, _))| (card, count))
		.collect()
}

/// The names a format forbids, compared as [`normalize_name`] writes them. Empty: no ban list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BanList {
	#[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
	banned: BTreeSet<String>,
}

impl BanList {
	/// A ban list written as a Markdown list: each line starting with `- ` names one card, the
	/// other lines are ignored.
	pub fn read(text: &str) -> BanList {
		BanList {
			banned: text
				.lines()
				.filter_map(|line| line.strip_prefix("- "))
				.map(normalize_name)
				.filter(|name| !name.is_empty())
				.collect(),
		}
	}

	pub fn holds(&self, name: &str) -> bool {
		!self.banned.is_empty() && self.banned.contains(&normalize_name(name))
	}

	/// The names of `other` too.
	pub fn extend(&mut self, other: BanList) {
		self.banned.extend(other.banned);
	}

	pub fn len(&self) -> usize {
		self.banned.len()
	}

	pub fn is_empty(&self) -> bool {
		self.banned.is_empty()
	}
}

/// A copy of `out` leaves `main` for `side`, and a copy of `into` comes in its place. False,
/// and nothing changed, if one of them is not there.
pub fn swap<C: PartialEq>(main: &mut [C], side: &mut [C], out: &C, into: &C) -> bool {
	let (Some(from), Some(to)) = (
		main.iter().position(|card| card == out),
		side.iter().position(|card| card == into),
	) else {
		return false;
	};
	core::mem::swap(&mut main[from], &mut side[to]);
	true
}

/// The same cards, copies counted, in any order.
pub fn same_cards<'a, C: Ord + 'a>(
	one: impl IntoIterator<Item = &'a C>,
	two: impl IntoIterator<Item = &'a C>,
) -> bool {
	let mut one: Vec<&C> = one.into_iter().collect();
	let mut two: Vec<&C> = two.into_iter().collect();
	one.sort_unstable();
	two.sort_unstable();
	one == two
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_list_is_read_line_by_line() {
		let text = "Lonely\n# a comment\n\nMain Deck:\n3 Lamp\n2x  Old Lamp\n4X Wick\n7Lamps of Oil\nSIDE\n1 Lamp\n";
		let read = lines(text, |header| {
			["main deck", "side"]
				.iter()
				.position(|each| *each == header)
		});
		let read: Vec<_> = read
			.iter()
			.map(|line| (line.section, line.count, line.name))
			.collect();
		assert_eq!(
			read,
			[
				(None, 1, "Lonely"),
				(Some(0), 3, "Lamp"),
				(Some(0), 2, "Old Lamp"),
				(Some(0), 4, "Wick"),
				(Some(0), 1, "7Lamps of Oil"),
				(Some(1), 1, "Lamp"),
			]
		);
	}

	#[test]
	fn a_count_no_deck_could_hold_is_part_of_the_name() {
		for text in ["99999999999 Lamp", "1000 Lamp"] {
			let read = lines(text, |_| None::<()>);
			assert_eq!((read[0].count, read[0].name), (1, text));
		}
		assert_eq!(lines("999 Lamp", |_| None::<()>)[0].count, LINE_MOST);
	}

	#[test]
	fn copies_over_their_own_limit_are_all_found() {
		let deck = [
			("b", 4, Some(3)),
			("a", 2, Some(1)),
			("c", 9, None),
			("d", 3, Some(3)),
		]
		.into_iter()
		.flat_map(|(name, count, most)| std::iter::repeat_n((name, most), count));
		assert_eq!(over_limit(deck), [("a", 2), ("b", 4)]);
	}

	#[test]
	fn a_ban_list_names_every_writing_of_a_card() {
		let mut list = BanList::read("# Banned\n\nText.\n- Scout\u{2019}s  Lamp\n- \n");
		assert_eq!(list.len(), 1);
		assert!(list.holds("SCOUT'S LAMP (12/90)"));
		assert!(!list.holds("Text."));
		list.extend(BanList::read("- Wick"));
		assert!(list.holds("wick") && !BanList::default().holds(""));
	}

	#[test]
	fn a_swap_keeps_the_cards() {
		let (mut main, mut side) = (vec![1, 1, 2], vec![3]);
		assert!(!swap(&mut main, &mut side, &1, &9));
		assert!(swap(&mut main, &mut side, &1, &3));
		assert_eq!((&main, &side), (&vec![3, 1, 2], &vec![1]));
		assert!(same_cards(main.iter().chain(&side), &[1, 1, 2, 3]));
		assert!(!same_cards(&main, &[1, 2, 2]));
	}
}
