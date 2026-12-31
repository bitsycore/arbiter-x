//! A match of several games (a best of three): the games won, the cards already brought, who
//! chooses next, the decks as registered. Kept with a saved game, so a match goes on after
//! the app closed.

use arbiter_x_kernel::{CardId, PlayerId};
use serde::{Deserialize, Serialize};

/// A match of several games, played with decks `D`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Series<D> {
	pub best_of: u8,
	/// Games won, by seat.
	pub wins: [u8; 2],
	/// The cards each seat brought to a game that was won or lost, in a game that asks for
	/// others each time (a battlefield, a stage): not brought again.
	pub used: [Vec<CardId>; 2],
	/// Who lost the last game: they choose who goes first in the next.
	pub loser: Option<PlayerId>,
	/// The last game was drawn: the next is played with the same decks (no sideboarding).
	pub drawn: bool,
	/// The decks the match started with, by seat: sideboarding changes the decks of a game,
	/// never these, and a new match starts from them.
	pub registered: Option<Vec<D>>,
}

impl<D> Series<D> {
	pub fn new(best_of: u8) -> Series<D> {
		Series {
			best_of,
			wins: [0; 2],
			used: [Vec::new(), Vec::new()],
			loser: None,
			drawn: false,
			registered: None,
		}
	}

	/// The match for a best of `games`: none for a single game.
	pub fn of(games: u8) -> Option<Series<D>> {
		(games > 1).then(|| Series::new(games))
	}

	/// Who won the match, once someone has most of its games.
	pub fn winner(&self) -> Option<PlayerId> {
		let needed = self.best_of / 2 + 1;
		(0..2u8)
			.find(|seat| self.wins[usize::from(*seat)] >= needed)
			.map(PlayerId)
	}

	/// A game of the match was played.
	pub fn begun(&self) -> bool {
		self.wins != [0, 0] || self.drawn
	}

	/// A game ended, to which each seat `brought` cards. A draw changes nothing: the next
	/// game has the same ones to choose from.
	pub fn record<'a>(
		&mut self,
		winner: Option<PlayerId>,
		brought: impl IntoIterator<Item = (&'a PlayerId, &'a CardId)>,
	) {
		self.drawn = winner.is_none();
		let Some(winner) = winner else {
			return;
		};
		self.wins[usize::from(winner.0)] += 1;
		self.loser = Some(PlayerId(1 - winner.0));
		for (player, card) in brought {
			self.used[usize::from(player.0)].push(card.clone());
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_best_of_three() {
		assert!(Series::<()>::of(1).is_none());
		let mut series = Series::<()>::of(3).unwrap();
		let (one, two) = (PlayerId(0), PlayerId(1));
		let stage = CardId::new("stage");
		series.record(None, [(&one, &stage)]);
		assert!(series.begun() && series.drawn);
		assert!(series.used[0].is_empty(), "a draw uses nothing");
		series.record(Some(two), [(&one, &stage)]);
		assert_eq!((series.loser, series.winner()), (Some(one), None));
		assert_eq!(series.used[0], [stage]);
		series.record(Some(two), []);
		assert_eq!(series.winner(), Some(two));
	}
}
