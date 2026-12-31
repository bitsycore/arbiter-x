//! A finished game watched again: its journal, how much of it is played, and whether it goes on
//! by itself. What is said of each step, and whose eyes see it, are the game's.

use std::time::Duration;

use arbiter_x_kernel::{Engine, JournalEntry, PlayerId, Policy, ProposalKind, Ruleset};

use crate::journal;
use crate::time::Instant;
use crate::timeline::{Mark, next_turn};

/// The speeds, one after the other.
pub const SPEEDS: [u32; 5] = [1, 2, 4, 8, 16];
/// The shortest time between two steps at the first speed.
const SHORTEST: Duration = Duration::from_millis(60);
/// Steps played at once, at most: a frame that came late does not skip a turn.
const AT_ONCE: usize = 8;

/// A game being watched.
pub struct Replay<C> {
	pub journal: Vec<JournalEntry<C>>,
	/// Entries of the journal played so far.
	pub at: usize,
	/// It goes on by itself, `speed` steps where a bot takes one.
	pub playing: bool,
	pub speed: u32,
	pub marks: Vec<Mark>,
	/// Played through, it did not reach the state kept with it (another engine or card pack).
	pub ends_apart: bool,
	last_step: Instant,
}

/// A watched game keeps an undo point for every step, so going back is a jump, not a rebuild.
pub fn policy() -> Policy {
	Policy {
		max_history: 1 << 20,
		..Policy::solo()
	}
}

impl<C: Clone> Replay<C> {
	/// A game whose whole `journal` is played.
	pub fn played(journal: Vec<JournalEntry<C>>, marks: Vec<Mark>, ends_apart: bool) -> Replay<C> {
		Replay {
			at: journal.len(),
			journal,
			playing: false,
			speed: SPEEDS[0],
			marks,
			ends_apart,
			last_step: Instant::now(),
		}
	}

	pub fn ended(&self) -> bool {
		self.at >= self.journal.len()
	}

	/// Where the next turn begins, or the one before.
	pub fn next_turn(&self, forward: bool) -> usize {
		next_turn(&self.marks, self.at, forward, self.journal.len())
	}

	/// The next speed, after the last one the first.
	pub fn cycle_speed(&mut self) {
		let now = SPEEDS.iter().position(|speed| *speed == self.speed);
		self.speed = SPEEDS[now.map_or(0, |place| (place + 1) % SPEEDS.len())];
	}

	/// Starts or stops: whether it must first go back to its start, having ended.
	pub fn toggle(&mut self) -> bool {
		self.playing = !self.playing;
		self.last_step = Instant::now();
		self.playing && self.ended()
	}

	/// Where it goes now by itself, a step each `pace` at the first speed; none when it is not
	/// time yet, or something holds it.
	pub fn due(&mut self, pace: Duration, hold: bool) -> Option<usize> {
		if !self.playing || hold {
			self.last_step = Instant::now();
			return None;
		}
		let step = pace.max(SHORTEST) / self.speed.max(1);
		let elapsed = self.last_step.elapsed();
		if elapsed < step {
			return None;
		}
		self.last_step = Instant::now();
		let steps = (elapsed.as_secs_f32() / step.as_secs_f32()) as usize;
		Some(self.at + steps.clamp(1, AT_ONCE))
	}

	/// Takes `game` back to after `to` entries: by an undo when it is in reach, else as the game
	/// `again` makes, at its start. `at` says which.
	pub fn back<R: Ruleset<Choice = C>>(
		&mut self,
		game: &mut Engine<R>,
		to: usize,
		again: impl FnOnce() -> Result<Engine<R>, String>,
	) -> Result<(), String> {
		let by = game.pending().player().unwrap_or(PlayerId(0));
		let undone = to >= game.undo_range().start
			&& game
				.propose(by, ProposalKind::Undo { to_entry: to })
				.is_ok()
			&& game.journal().len() == to;
		if undone {
			self.at = to;
		} else {
			*game = again()?;
			self.at = 0;
		}
		Ok(())
	}

	/// Plays the next entry: what happened, none at the end. One the game refuses stops it.
	pub fn forward<R: Ruleset<Choice = C>>(
		&mut self,
		game: &mut Engine<R>,
	) -> Result<Option<Vec<R::Event>>, String> {
		let Some(entry) = self.journal.get(self.at) else {
			self.playing = false;
			return Ok(None);
		};
		let events = journal::apply(game, entry).inspect_err(|_| self.playing = false)?;
		self.at += 1;
		if self.ended() {
			self.playing = false;
		}
		Ok(Some(events))
	}
}

#[cfg(test)]
mod tests {
	use arbiter_x_kernel::{Decider, RandomBot, bot::play};
	use arbiter_x_kernel_lantern::{LanternDuel, Setup};

	use super::*;

	/// A game goes to any of its steps and back, by undo or from its start, and stands there as
	/// it did.
	#[test]
	fn a_game_is_watched_both_ways() {
		let new = |policy: Policy| {
			Ok::<_, String>(Engine::new(LanternDuel::here(), Setup, 5, policy).unwrap())
		};
		let mut game = new(policy()).unwrap();
		let bot = |seed| Box::new(RandomBot::new(seed)) as Box<dyn Decider<LanternDuel>>;
		play(&mut game, &mut [bot(1), bot(2)], 100_000).unwrap();
		let journal = game.journal().to_vec();
		let total = journal.len();
		let mut stood = vec![new(policy()).unwrap().state_hash()];
		let mut again = new(policy()).unwrap();
		let mut replay = Replay::played(journal, Vec::new(), false);
		replay.at = 0;
		while replay.forward(&mut again).unwrap().is_some() {
			stood.push(again.state_hash());
		}
		assert!(replay.ended() && stood.len() == total + 1);
		assert_eq!(again.state_hash(), game.state_hash());
		for to in [total / 2, 3, 0] {
			let from_start = || Err("not needed".to_string());
			replay.back(&mut again, to, from_start).unwrap();
			assert_eq!((replay.at, again.state_hash()), (to, stood[to]));
		}
		// Without a history to undo, from its start.
		let mut short = new(Policy {
			max_history: 0,
			..Policy::solo()
		})
		.unwrap();
		while replay.forward(&mut short).unwrap().is_some() {}
		replay.back(&mut short, 4, || new(policy())).unwrap();
		assert_eq!((replay.at, short.state_hash()), (0, stood[0]));
		replay.forward(&mut short).unwrap();
		assert_eq!(short.state_hash(), stood[1]);
	}

	#[test]
	fn it_goes_on_by_itself_until_it_is_held() {
		let entry = JournalEntry::<u8>::Concede {
			player: PlayerId(0),
		};
		let mut replay = Replay::played(vec![entry; 4], Vec::new(), false);
		assert!(replay.toggle(), "from the start again");
		replay.at = 0;
		assert_eq!(replay.due(Duration::from_secs(60), false), None);
		std::thread::sleep(Duration::from_millis(70));
		assert_eq!(replay.due(Duration::ZERO, true), None, "held");
		std::thread::sleep(Duration::from_millis(70));
		assert_eq!(replay.due(Duration::ZERO, false), Some(1));
		assert!(!replay.toggle());
		assert_eq!(replay.due(Duration::ZERO, false), None);
		for speed in [2, 4, 8, 16, 1] {
			replay.cycle_speed();
			assert_eq!(replay.speed, speed);
		}
	}
}
