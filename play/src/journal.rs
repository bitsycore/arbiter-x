//! A game's inputs played again: a kept game, a game caught up with.

use arbiter_x_kernel::{Engine, JournalEntry, Ruleset};

/// Plays one input of a kept game again: a choice or a concession. An edit of the table is
/// refused: the record may be a stranger's, and only the rules move a game here.
pub fn apply<R: Ruleset>(
	game: &mut Engine<R>,
	entry: &JournalEntry<R::Choice>,
) -> Result<(), String> {
	match entry {
		JournalEntry::Choice { player, choice } => game
			.apply(*player, choice.clone())
			.map(|_| ())
			.map_err(|error| error.to_string()),
		JournalEntry::Concede { player } => game
			.concede(*player)
			.map(|_| ())
			.map_err(|error| error.to_string()),
		other => Err(format!("not replayable here: {other:?}")),
	}
}

#[cfg(test)]
mod tests {
	use arbiter_x_kernel::{Decider, Enforcement, Engine, Policy, RandomBot, bot::play};
	use arbiter_x_kernel_lantern::{LanternDuel, Setup};

	use super::*;

	#[test]
	fn a_journal_is_played_again_and_no_edit_is() {
		let new = || Engine::new(LanternDuel::here(), Setup, 3, Policy::solo()).unwrap();
		let mut first = new();
		let bot = |seed| Box::new(RandomBot::new(seed)) as Box<dyn Decider<LanternDuel>>;
		play(&mut first, &mut [bot(1), bot(2)], 100_000).unwrap();
		let mut again = new();
		for entry in first.journal() {
			apply(&mut again, entry).unwrap();
		}
		assert_eq!(again.state_hash(), first.state_hash());
		let edit = JournalEntry::Enforcement {
			to: Enforcement::Tabletop,
		};
		assert!(apply(&mut new(), &edit).is_err());
	}
}
