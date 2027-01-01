//! Two clients that play the same game: each plays the choices of both, and only the choices go
//! between them, each with the place it was made at and the state after it. What the other one
//! says is a stranger's word: nothing is believed that the rules, the place or the state deny.
//! A game's messages are its own; these are the checks behind them.

use arbiter_x_kernel::{Engine, JournalEntry, PlayerId, Ruleset};

use crate::journal;

/// The most a part of a catch-up weighs, in bytes: well under what a server passes.
const PART: usize = 24_000;
/// The most entries a game is caught up to: far more than a game has.
pub const ENTRIES: usize = 20_000;
/// The undo questions refused in a row that get an answer.
pub const REFUSALS: u8 = 3;

const APART: &str = "the two games differ";

/// Plays the choice the other player made `at` entries in, with the state it left them at. What
/// happened, or why the two games are no longer the same.
pub fn hear<R: Ruleset>(
	game: &mut Engine<R>,
	them: PlayerId,
	(at, choice, hash): (usize, R::Choice, u64),
) -> Result<Vec<R::Event>, String> {
	let journal = game.journal().len();
	if at != journal {
		return Err(format!("step {at} arrived at step {journal}"));
	}
	let events = game
		.apply(them, choice)
		.map_err(|error| error.to_string())?;
	if game.state_hash() != hash {
		return Err(APART.into());
	}
	Ok(events)
}

// ==================
// MARK: Undo
// ==================

/// An undo that waits for an answer, back to the entry `to`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndoAsk {
	/// This player asked.
	Mine { to: usize },
	/// The other player asked.
	Theirs { to: usize },
}

/// Whether an undo the other player asks for can be kept for an answer: asked `at` the step
/// this game shows them (`shown`), back `to` a step they have seen that may still be undone
/// (from `floor`).
pub fn undo_fits(to: usize, at: usize, shown: usize, floor: usize) -> bool {
	at == shown && (floor..shown).contains(&to)
}

/// How many undo questions in a row were refused with no word to the player.
#[derive(Debug, Clone, Copy, Default)]
pub struct Refusals(u8);

impl Refusals {
	/// One more is refused: whether it is told so. After a few, a flood of questions is left
	/// unanswered until the game moves, so that it does not spend this side's own messages.
	pub fn answers(&mut self) -> bool {
		let told = self.0 < REFUSALS;
		self.0 = self.0.saturating_add(1);
		told
	}

	pub fn clear(&mut self) {
		self.0 = 0;
	}
}

// ==================
// MARK: Catching up
// ==================

/// The state a game had after its first `len` entries, played again in `fresh`, the same game at
/// its start.
pub fn hash_at<R: Ruleset>(
	mut fresh: Engine<R>,
	entries: &[JournalEntry<R::Choice>],
	len: usize,
) -> Option<u64> {
	for entry in entries.get(..len)? {
		journal::apply(&mut fresh, entry).ok()?;
	}
	Some(fresh.state_hash())
}

/// Where the other player's game stands beside this one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Beside {
	Same,
	/// It has entries this one lacks: they come next.
	Ahead,
	/// It lacks the last entries of this one.
	Behind,
}

/// Compares the two games after one of them came back: theirs has `len` entries and the state
/// `hash`. One that is behind must be this one's past, told by `fresh`: an undo only one of the
/// two heard of leaves a shorter game that is another game.
pub fn compare<R: Ruleset>(
	game: &Engine<R>,
	(len, hash): (usize, u64),
	fresh: impl FnOnce() -> Option<Engine<R>>,
) -> Result<Beside, String> {
	let mine = game.journal().len();
	let (beside, same) = match len.cmp(&mine) {
		std::cmp::Ordering::Greater => return Ok(Beside::Ahead),
		std::cmp::Ordering::Equal => (Beside::Same, game.state_hash() == hash),
		std::cmp::Ordering::Less => {
			let past = fresh().and_then(|fresh| hash_at(fresh, game.journal(), len));
			(Beside::Behind, past == Some(hash))
		}
	};
	if same { Ok(beside) } else { Err(APART.into()) }
}

/// A part of a catch-up: from which entry, its entries, and the state after the last part.
pub type Part<C> = (usize, Vec<JournalEntry<C>>, Option<u64>);

/// The journal of `game` from the entry `from`, in parts that fit a frame: one at least, which
/// may be empty.
pub fn parts<R: Ruleset>(game: &Engine<R>, from: usize) -> Vec<Part<R::Choice>>
where
	JournalEntry<R::Choice>: serde::Serialize,
{
	let mut parts = vec![(from, Vec::new(), None)];
	let mut size = 0;
	for (at, entry) in game.journal().iter().enumerate().skip(from) {
		let weight = serde_json::to_string(entry).map_or(0, |text| text.len());
		if size + weight > PART && size > 0 {
			parts.push((at, Vec::new(), None));
			size = 0;
		}
		size += weight;
		if let Some((_, part, _)) = parts.last_mut() {
			part.push(entry.clone());
		}
	}
	if let Some((.., after)) = parts.last_mut() {
		*after = Some(game.state_hash());
	}
	parts
}

/// Plays a part of a catch-up. `mine`: this player, whose choices are not taken from the other
/// one's word (none for a player who takes a seat in a game under way, and has made none).
/// `hash`: the state after the last part.
pub fn catch_up<R: Ruleset>(
	game: &mut Engine<R>,
	mine: Option<PlayerId>,
	(from, entries): (usize, &[JournalEntry<R::Choice>]),
	hash: Option<u64>,
) -> Result<(), String> {
	if from != game.journal().len() {
		return Err("a catch-up that was not asked".into());
	}
	if from + entries.len() > ENTRIES {
		return Err("a catch-up longer than any game".into());
	}
	for entry in entries {
		let player = match entry {
			JournalEntry::Choice { player, .. } | JournalEntry::Concede { player } => *player,
			_ => return Err("a catch-up with more than choices".into()),
		};
		if Some(player) == mine {
			return Err("a catch-up with choices of yours".into());
		}
		journal::apply(game, entry)?;
	}
	match hash {
		Some(hash) if hash != game.state_hash() => Err(APART.into()),
		_ => Ok(()),
	}
}

#[cfg(test)]
mod tests {
	use arbiter_x_kernel::{Decider, Enforcement, Policy, RandomBot, bot::play};
	use arbiter_x_kernel_lantern::{LanternDuel, Setup};

	use super::*;

	fn new() -> Engine<LanternDuel> {
		Engine::new(LanternDuel::here(), Setup, 3, Policy::solo()).unwrap()
	}

	fn played() -> Engine<LanternDuel> {
		let mut game = new();
		let bot = |seed| Box::new(RandomBot::new(seed)) as Box<dyn Decider<LanternDuel>>;
		play(&mut game, &mut [bot(1), bot(2)], 100_000).unwrap();
		game
	}

	#[test]
	fn a_choice_is_heard_only_where_it_was_made() {
		let theirs = played();
		let JournalEntry::Choice { player, choice } = theirs.journal()[0].clone() else {
			panic!("a choice first");
		};
		let mut after = new();
		after.apply(player, choice).unwrap();
		let hash = after.state_hash();
		let mut mine = new();
		assert!(hear(&mut mine, player, (1, choice, hash)).is_err());
		let other = PlayerId(1 - player.0);
		assert!(hear(&mut mine, other, (0, choice, hash)).is_err());
		assert!(mine.journal().is_empty(), "nothing was played");
		assert!(hear(&mut mine, player, (0, choice, hash)).is_ok());
		let apart = hear(&mut new(), player, (0, choice, hash ^ 1));
		assert_eq!(apart.unwrap_err(), APART);
	}

	/// An undo is kept for an answer only back to a step the other player has seen.
	#[test]
	fn an_undo_past_what_was_shown_is_refused() {
		assert!(undo_fits(9, 10, 10, 4) && undo_fits(4, 10, 10, 4));
		for (to, at) in [(10, 10), (11, 10), (usize::MAX, 10), (3, 10), (9, 12)] {
			assert!(!undo_fits(to, at, 10, 4), "{to} at {at}");
		}
		assert!(!undo_fits(0, 0, 0, 0));
		let mut refusals = Refusals::default();
		let told = (0..1000).filter(|_| refusals.answers()).count();
		assert_eq!(told, usize::from(REFUSALS));
		refusals.clear();
		assert!(refusals.answers());
	}

	#[test]
	fn a_game_is_caught_up_in_parts() {
		let theirs = played();
		let len = theirs.journal().len();
		let hash = theirs.state_hash();
		let mut mine = new();
		let start = mine.state_hash();
		assert_eq!(
			compare(&theirs, (0, start), || Some(new())),
			Ok(Beside::Behind)
		);
		assert!(compare(&theirs, (0, start ^ 1), || Some(new())).is_err());
		assert_eq!(compare(&mine, (len, hash), || None), Ok(Beside::Ahead));
		for (from, part, after) in parts(&theirs, 0) {
			catch_up(&mut mine, None, (from, &part), after).unwrap();
		}
		assert_eq!(compare(&mine, (len, hash), || None), Ok(Beside::Same));
		let nothing = [(len, Vec::new(), Some(hash))];
		assert_eq!(parts(&theirs, len), nothing, "one at least");
		assert!(catch_up(&mut mine, None, (len, &[]), Some(hash)).is_ok());
		assert!(catch_up(&mut mine, None, (len, &[]), Some(hash ^ 1)).is_err());
	}

	/// What a changed client could make of a catch-up.
	#[test]
	fn a_strange_catch_up_is_refused() {
		let theirs = played();
		let refused = |mine, from, entries: &[_]| {
			catch_up(&mut new(), mine, (from, entries), None).unwrap_err()
		};
		let entries = theirs.journal();
		assert!(refused(None, 1, &entries[..1]).contains("not asked"));
		let concede = JournalEntry::Concede {
			player: PlayerId(0),
		};
		let long = vec![concede.clone(); ENTRIES + 1];
		assert!(refused(None, 0, &long).contains("longer than any game"));
		assert!(refused(Some(PlayerId(0)), 0, &[concede]).contains("yours"));
		let edit = JournalEntry::Enforcement {
			to: Enforcement::Tabletop,
		};
		assert!(refused(None, 0, &[edit]).contains("more than choices"));
	}
}
