//! A game's choices taken back and played again: the last one in reach, and what an undo took
//! back, kept until another choice is made. When a player may ask it, whom it is asked of and
//! what is said of it are the game's.

use std::ops::Range;

use arbiter_x_kernel::{
	Engine, EngineError, JournalEntry, PlayerId, ProposalKind, ProposalOutcome, Ruleset,
};

/// The journal entry of the last choice an undo can reach: `by`'s, or anyone's with none.
/// Undoing to it takes that choice back.
pub fn last_choice<R: Ruleset>(game: &Engine<R>, by: Option<PlayerId>) -> Option<usize> {
	let Range { start, end } = game.undo_range();
	let reached = game.journal()[start..end].iter().rposition(
		|entry| matches!(entry, JournalEntry::Choice { player, .. } if by.is_none_or(|by| by == *player)),
	);
	reached.map(|at| start + at)
}

/// What undo took back, in the order it was played.
#[derive(Debug, Clone, PartialEq)]
pub struct Redo<C>(Vec<JournalEntry<C>>);

impl<C> Default for Redo<C> {
	fn default() -> Self {
		Redo(Vec::new())
	}
}

impl<C: Clone + PartialEq> Redo<C> {
	pub fn is_empty(&self) -> bool {
		self.0.is_empty()
	}

	pub fn clear(&mut self) {
		self.0.clear();
	}

	/// The choice played again next.
	pub fn next(&self) -> Option<(PlayerId, &C)> {
		self.choices().next()
	}

	/// The choices taken back, the next one first.
	pub fn choices(&self) -> impl Iterator<Item = (PlayerId, &C)> {
		self.0.iter().map_while(|entry| match entry {
			JournalEntry::Choice { player, choice } => Some((*player, choice)),
			_ => None,
		})
	}

	/// Takes `game` back to before its entry `to`, and keeps what came after it. A game whose
	/// other players must agree first has not moved, and nothing is kept.
	pub fn back<R: Ruleset<Choice = C>>(
		&mut self,
		game: &mut Engine<R>,
		by: PlayerId,
		to: usize,
	) -> Result<(), EngineError> {
		let taken = game.journal().get(to..).unwrap_or_default().to_vec();
		let asked = game.propose(by, ProposalKind::Undo { to_entry: to })?;
		if matches!(asked, ProposalOutcome::Executed) {
			self.0.splice(..0, taken);
		}
		Ok(())
	}

	/// `player` made `choice`: the same as the next one taken back keeps the rest, another one
	/// drops it.
	pub fn follow(&mut self, player: PlayerId, choice: &C) {
		if self.next() == Some((player, choice)) {
			self.0.remove(0);
		} else {
			self.clear();
		}
	}

	/// Plays the next choice again: what happened, none when there is none. One the game
	/// refuses drops the rest.
	pub fn forward<R: Ruleset<Choice = C>>(
		&mut self,
		game: &mut Engine<R>,
	) -> Result<Option<Vec<R::Event>>, EngineError> {
		let Some((player, choice)) = self.next().map(|(player, choice)| (player, choice.clone()))
		else {
			// Only choices are played again.
			self.clear();
			return Ok(None);
		};
		let events = game.apply(player, choice).inspect_err(|_| self.clear())?;
		self.0.remove(0);
		if self.next().is_none() {
			self.clear();
		}
		Ok(Some(events))
	}
}

#[cfg(test)]
mod tests {
	use arbiter_x_kernel::Policy;
	use arbiter_x_kernel_lantern::{LanternDuel, Setup};

	use super::*;

	type Game = Engine<LanternDuel>;

	/// A game after `steps` choices, the first legal one each time.
	fn game(steps: usize, policy: Policy) -> Game {
		let mut game = Engine::new(LanternDuel::here(), Setup, 5, policy).unwrap();
		for _ in 0..steps {
			let player = asked(&game);
			let choice = game.legal_choices(player).remove(0);
			game.apply(player, choice).unwrap();
		}
		game
	}

	fn asked(game: &Game) -> PlayerId {
		match game.pending() {
			arbiter_x_kernel::Pending::Awaiting { player, .. } => *player,
			arbiter_x_kernel::Pending::GameOver { .. } => panic!("over"),
		}
	}

	#[test]
	fn what_was_taken_back_is_played_again() {
		let mut game = game(12, Policy::solo());
		let (journal, hash) = (game.journal().to_vec(), game.state_hash());
		assert_eq!(last_choice(&game, None), Some(11));
		let mut redo = Redo::default();
		// Back twice: the second one's entries come before the first's.
		for by in [None, Some(PlayerId(0))] {
			let to = last_choice(&game, by).unwrap();
			redo.back(&mut game, PlayerId(0), to).unwrap();
			assert_eq!(game.journal(), &journal[..to]);
			assert_eq!(redo.choices().count(), journal.len() - to);
		}
		assert_eq!(redo.next().unwrap().0, PlayerId(0));
		// The same choice made by hand keeps the rest.
		let (player, choice) = redo.next().map(|(by, choice)| (by, *choice)).unwrap();
		game.apply(player, choice).unwrap();
		redo.follow(player, &choice);
		while redo.forward(&mut game).unwrap().is_some() {}
		assert!(redo.is_empty());
		assert_eq!((game.journal(), game.state_hash()), (&journal[..], hash));
		// Another one drops it.
		redo.back(&mut game, PlayerId(0), 4).unwrap();
		redo.follow(PlayerId(9), &choice);
		assert!(redo.is_empty());
	}

	#[test]
	fn a_refused_choice_ends_the_redo() {
		let mut game = game(8, Policy::solo());
		let mut redo = Redo::default();
		redo.back(&mut game, PlayerId(0), 3).unwrap();
		// The game went elsewhere without the redo being told.
		let player = asked(&game);
		game.concede(player).unwrap();
		assert!(redo.forward(&mut game).is_err());
		assert!(redo.is_empty());
		assert!(redo.back(&mut game, PlayerId(0), 99).is_err());
	}

	#[test]
	fn a_game_that_asks_the_others_keeps_nothing() {
		let mut game = game(6, Policy::casual());
		let mut redo = Redo::default();
		redo.back(&mut game, PlayerId(0), 2).unwrap();
		assert_eq!(game.journal().len(), 6);
		assert!(redo.is_empty());
	}
}
