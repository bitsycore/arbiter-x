//! What some games say together: how many were won, the games in groups, the cards played, what
//! was counted in them. And of one game, the turns that moved its lead and the cards that did
//! most in it. What is counted is the game's.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

/// Games won of games played (a draw is played, not won).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Score {
	pub won: u32,
	pub games: u32,
}

impl Score {
	/// Under this many games a share says nothing: the count alone is told.
	pub const ENOUGH: u32 = 5;

	pub fn add(&mut self, won: bool) {
		self.games += 1;
		self.won += u32::from(won);
	}

	/// The share won, once there are enough games to say one.
	pub fn share(self) -> Option<f32> {
		(self.games >= Score::ENOUGH).then(|| self.won as f32 / self.games as f32)
	}

	/// "60%", or "2 of 4".
	pub fn text(self) -> String {
		match self.share() {
			Some(share) => format!("{:.0}%", share * 100.0),
			None => self.count(),
		}
	}

	/// "12 of 20".
	pub fn count(self) -> String {
		format!("{} of {}", self.won, self.games)
	}
}

/// The victories in a row now, and the most there were.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Streak {
	pub now: u32,
	pub best: u32,
}

impl Streak {
	/// A game, after the ones before it.
	pub fn add(&mut self, won: bool) {
		self.now = if won { self.now + 1 } else { 0 };
		self.best = self.best.max(self.now);
	}
}

/// Groups games by what `key` gives, the most played first; games stay oldest first.
pub fn by<'a, G, K: PartialEq>(games: &[&'a G], key: impl Fn(&'a G) -> K) -> Vec<(K, Vec<&'a G>)> {
	let mut groups: Vec<(K, Vec<&G>)> = Vec::new();
	for game in games {
		let name = key(game);
		match groups.iter_mut().find(|(held, _)| *held == name) {
			Some((_, list)) => list.push(game),
			None => groups.push((name, vec![game])),
		}
	}
	groups.sort_by_key(|(_, list)| std::cmp::Reverse(list.len()));
	groups
}

/// Thirty days, in seconds: what counts as recent.
pub const RECENT: u64 = 30 * 86_400;

/// Whether a game that ended at `finished` is recent at `now` (seconds since 1970).
pub fn recent(finished: u64, now: u64) -> bool {
	finished + RECENT >= now
}

/// Some games together. `S` is what the game counts in one of them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Totals<S> {
	pub score: Score,
	/// The games counted, by whether the player went first.
	pub first: Score,
	pub second: Score,
	pub turns: u32,
	pub streak: Streak,
	/// How many were counted, which `sums` is of.
	pub counted: u32,
	pub sums: S,
}

impl<S> Totals<S> {
	/// A game, after the ones before it.
	pub fn add(&mut self, won: bool, turns: u32) {
		self.score.add(won);
		self.turns += turns;
		self.streak.add(won);
	}

	/// The game just added was counted too: gives the sums, to add its numbers to.
	pub fn count(&mut self, won: bool, first: bool) -> &mut S {
		let score = if first {
			&mut self.first
		} else {
			&mut self.second
		};
		score.add(won);
		self.counted += 1;
		&mut self.sums
	}

	/// `sum` for one counted game.
	pub fn each(&self, sum: u32) -> f32 {
		sum as f32 / self.counted.max(1) as f32
	}
}

/// A card over some games.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardUse<C> {
	pub card: C,
	pub played: u32,
	/// The games it was played in.
	pub score: Score,
}

/// The cards played over some games, the most played first. Of each game: whether it was won,
/// then its cards, each with what it is counted under (the printings of one card share it) and
/// how many times it was played.
pub fn card_uses<'a, K: Eq + Hash, C: Clone + 'a, P>(
	games: impl IntoIterator<Item = (bool, P)>,
) -> Vec<CardUse<C>>
where
	P: IntoIterator<Item = (K, &'a C, u32)>,
{
	let mut uses: Vec<CardUse<C>> = Vec::new();
	let mut place: HashMap<K, usize> = HashMap::new();
	let mut here: HashSet<usize> = HashSet::new();
	for (won, cards) in games {
		here.clear();
		for (name, card, played) in cards {
			let at = *place.entry(name).or_insert_with(|| {
				uses.push(CardUse {
					card: card.clone(),
					played: 0,
					score: Score::default(),
				});
				uses.len() - 1
			});
			uses[at].played += played;
			if here.insert(at) {
				uses[at].score.add(won);
			}
		}
	}
	uses.sort_by_key(|card| std::cmp::Reverse(card.played));
	uses
}

// ==================
// MARK: One game
// ==================

/// The turns that moved the lead most, by their place, the first one the most: `leads` is the
/// lead as each turn ended, and a turn that moved it by less than `least` is one like others.
pub fn turning_points(leads: impl IntoIterator<Item = f32>, least: f32, most: usize) -> Vec<usize> {
	let mut before = 0.0;
	let moved = |lead: f32| (lead - std::mem::replace(&mut before, lead)).abs();
	let moved = leads.into_iter().map(moved).enumerate();
	let mut turns: Vec<(usize, f32)> = moved.filter(|(_, by)| *by >= least).collect();
	turns.sort_by(|one, other| other.1.total_cmp(&one.1));
	turns.truncate(most);
	turns.into_iter().map(|(place, _)| place).collect()
}

/// The cards that did most, at most `most` of them, the best first; one worth 0 did nothing.
pub fn standouts<C>(cards: &[C], most: usize, worth: impl Fn(&C) -> u32) -> Vec<&C> {
	let mut best: Vec<&C> = cards.iter().filter(|card| worth(card) > 0).collect();
	best.sort_by_key(|card| std::cmp::Reverse(worth(card)));
	best.truncate(most);
	best
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_turn_that_moved_the_lead_enough_is_a_turning_point() {
		let leads = [1.0, 1.0, 4.0, 2.0, 2.5];
		assert_eq!(turning_points(leads, 2.0, 3), [2, 3]);
		assert_eq!(turning_points(leads, 1.0, 9), [2, 3, 0]);
		assert_eq!(turning_points(leads, 0.0, 1), [2]);
		assert!(turning_points([], 0.0, 3).is_empty());
	}

	#[test]
	fn a_card_counts_once_a_game() {
		let (one, other) = ("one-a", "one-b");
		let games = [
			(true, vec![("One", &one, 2), ("One", &other, 1)]),
			(false, vec![("Two", &"two", 4), ("One", &other, 2)]),
		];
		let uses = card_uses(games);
		assert_eq!(
			uses,
			[
				CardUse {
					card: "one-a",
					played: 5,
					score: Score { won: 1, games: 2 }
				},
				CardUse {
					card: "two",
					played: 4,
					score: Score { won: 0, games: 1 }
				},
			]
		);
	}

	#[test]
	fn games_are_summed_and_those_counted_apart() {
		let mut totals = Totals::<u32>::default();
		for (won, first) in [(true, Some(true)), (true, None), (false, Some(false))] {
			totals.add(won, 8);
			if let Some(first) = first {
				*totals.count(won, first) += 3;
			}
		}
		assert_eq!(totals.score, Score { won: 2, games: 3 });
		assert_eq!((totals.first.won, totals.second.games), (1, 1));
		assert_eq!((totals.turns, totals.streak.best), (24, 2));
		assert_eq!((totals.counted, totals.each(totals.sums)), (2, 3.0));
	}

	#[test]
	fn the_last_thirty_days_are_recent() {
		assert!(recent(100, 100 + RECENT) && !recent(100, 101 + RECENT));
	}

	#[test]
	fn what_did_nothing_does_not_stand_out() {
		assert_eq!(standouts(&[1, 0, 3, 2], 2, |worth| *worth), [&3, &2]);
	}

	/// A few games are told as a count, never as a share.
	#[test]
	fn few_games_give_no_percentage() {
		assert_eq!(Score { won: 2, games: 4 }.text(), "2 of 4");
		assert_eq!(Score { won: 3, games: 5 }.text(), "60%");
	}

	#[test]
	fn the_largest_group_comes_first() {
		let games = [1, 2, 4, 6];
		let games: Vec<&i32> = games.iter().collect();
		let groups = by(&games, |game| *game % 2 == 0);
		assert_eq!(groups[0], (true, vec![&2, &4, &6]));
		assert_eq!(groups[1], (false, vec![&1]));
	}
}
