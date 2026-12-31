//! Games kept on disk: the one running, those saved to take up later and those finished. A record
//! is the seed and every choice: played again they give the same game.

use std::path::{Path, PathBuf};

use arbiter_x_kernel::{JournalEntry, PlayerId};
use arbiter_x_kernel_lantern::cards::RULESET;
use arbiter_x_kernel_lantern::{Choice, LanternDuel, other};
use arbiter_x_play::meeting::{made, relay, shown_name};
use arbiter_x_play::store::{self, Kept};
use arbiter_x_play::{exported, host};
use serde::{Deserialize, Serialize};

use crate::library::Library;
use crate::session::{LEVELS, Session};
use crate::stats::PEOPLE;

pub type Saved = store::Saved<GameRecord>;

/// This game's files, in the player's folder: apart from those of the other games.
pub fn folder(user_dir: &Path) -> PathBuf {
	user_dir.join(RULESET)
}

/// The rules and the version of the code that plays them.
pub(crate) fn engine() -> String {
	let (_, version) = arbiter_x_kernel_lantern::version_info();
	made(&[(LanternDuel::RULES, version)])
}

/// A game, finished or not: enough to play it again, and what a list of games shows of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameRecord {
	pub version: u32,
	/// When it ended or was saved, in seconds since 1970.
	pub finished: u64,
	/// When it came from a file, for one that did.
	#[serde(default)]
	pub kept: u64,
	pub seed: u64,
	/// The bot's level, by its name; empty for a game with a person.
	pub bot: String,
	/// The other player's name, in a game with a person.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub person: Option<String>,
	/// The player's seat: a guest has the second one.
	#[serde(default)]
	pub seat: u8,
	/// What brings the player back to a game online that goes on.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub online: Option<relay::Kept>,
	pub journal: Vec<JournalEntry<Choice>>,
	/// None while it is not finished.
	pub won: Option<bool>,
	pub turns: u32,
	/// The player's life, then the other one's.
	pub life: [i32; 2],
	/// What it was played with, and the state it stood in: played again, it must stand there.
	pub engine: String,
	pub pack: String,
	pub state_hash: u64,
}

impl Kept for GameRecord {
	const VERSION: u32 = 1;

	fn version(&self) -> u32 {
		self.version
	}

	fn finished(&self) -> u64 {
		self.finished
	}

	fn seed(&self) -> u64 {
		self.seed
	}
}

impl GameRecord {
	/// The game as it stands.
	pub fn of(session: &Session) -> GameRecord {
		let state = session.state();
		let deal = &session.deal;
		GameRecord {
			version: GameRecord::VERSION,
			finished: host::unix_seconds(),
			kept: 0,
			seed: deal.seed,
			bot: match &session.person {
				Some(_) => PEOPLE.into(),
				None => session.level().name.to_string(),
			},
			person: session.person.clone(),
			seat: session.me().0,
			online: session.kept_link(),
			journal: session.journal().to_vec(),
			won: state.over.map(|winner| winner == session.me()),
			turns: state.number,
			life: [session.me(), session.them()].map(|player| state.seat(player).life.max(0)),
			engine: engine(),
			pack: session.library.version.clone(),
			state_hash: session.state_hash(),
		}
	}

	/// What differs between what it was played with and what is here, for a word to the player:
	/// none when nothing does.
	pub fn made_apart(&self, library: &Library) -> Option<String> {
		let mut apart = Vec::new();
		if self.engine != engine() {
			apart.push(format!("rules {}", self.engine));
		}
		if self.pack != library.version {
			apart.push(format!("cards {}", self.pack));
		}
		(!apart.is_empty()).then(|| format!("Played with {}: it may differ", apart.join(", ")))
	}

	/// Why the game played again (`session`) may not be the one that was kept, for a word to
	/// the player: it stands elsewhere, or it was played with other rules or cards.
	pub fn taken_apart(&self, session: &Session) -> Option<String> {
		if session.state_hash() != self.state_hash {
			return Some("The game no longer stands as it was saved".into());
		}
		self.made_apart(&session.library)
	}

	pub fn result(&self) -> &'static str {
		match self.won {
			Some(true) => "Victory",
			Some(false) => "Defeat",
			None => "Unfinished",
		}
	}

	/// "Against Ann", "Against the bot (Hard)".
	pub fn title(&self) -> String {
		match &self.person {
			Some(name) => format!("Against {name}"),
			None => format!("Against the bot ({})", level_name(&self.bot)),
		}
	}

	/// The game as text, to send or keep.
	pub fn exported(&self) -> Result<String, String> {
		let record = GameRecord {
			kept: 0,
			online: None,
			..self.clone()
		};
		exported::write(&record, self.won.is_some())
	}

	/// Reads an exported game as a stranger's file: names cut to plain letters, a journal of a
	/// length a game has, of the two players.
	pub fn imported(text: &str) -> Result<GameRecord, String> {
		let (mut record, finished) = exported::read::<GameRecord>(text)?;
		let players = |entry: &JournalEntry<Choice>| {
			matches!(entry, JournalEntry::Choice { player, .. } | JournalEntry::Concede { player }
				if player.0 < 2)
		};
		if record.journal.len() > exported::ENTRIES
			|| !record.journal.iter().all(players)
			|| finished != record.won.is_some()
			|| record.seat > 1
		{
			return Err("it is not a game of two players".into());
		}
		(record.kept, record.online) = (0, None);
		record.person = record.person.map(|name| shown_name(&name));
		for name in [&mut record.bot, &mut record.engine, &mut record.pack] {
			*name = exported::name(name);
		}
		Ok(record)
	}

	/// Keeps an imported game: with the finished ones, or with those to take up.
	pub fn keep_import(mut self, folder: &Path) -> Result<PathBuf, String> {
		if self.won.is_none() {
			return store::save_as(folder, &self);
		}
		self.kept = host::unix_seconds();
		store::save(folder, &self)
	}
}

/// A level of the bot as a page says it: "Hard".
pub fn level_name(level: &str) -> String {
	let known = LEVELS.iter().find(|known| known.name == level);
	let mut letters = known.map_or("another", |known| known.name).chars();
	let first = letters.next().into_iter().flat_map(char::to_uppercase);
	first.chain(letters).collect()
}

/// The place of `player` in what lists the player `me` first.
pub(crate) fn whose(me: PlayerId, player: PlayerId) -> usize {
	usize::from(player == other(me))
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::session::tests::{finished, played};

	#[test]
	fn a_game_is_taken_up_where_it_was_left() {
		let mut left = played(9);
		assert!(left.undo(), "one taken back is not kept");
		let record = GameRecord::of(&left);
		assert_eq!((record.won, record.result()), (None, "Unfinished"));
		let text = record.exported().expect("text");
		let read = GameRecord::imported(&text).expect("the same game");
		assert_eq!(read, record);
		assert_eq!(read.made_apart(&left.library), None);
		assert_eq!(read.taken_apart(&left), None);
		let older = GameRecord {
			engine: "older".into(),
			..read.clone()
		};
		let said = older.taken_apart(&left).expect("a word");
		assert!(said.contains("older"), "{said}");
		let moved = GameRecord {
			state_hash: !read.state_hash,
			..older
		};
		let said = moved.taken_apart(&left).expect("a word");
		assert!(
			!said.contains("older"),
			"where it stands comes first: {said}"
		);
		let mut again =
			Session::take_up(left.library.clone(), &read, || Err("no one".into())).expect("a game");
		assert_eq!(again.state_hash(), left.state_hash());
		let made = |session: &Session| {
			let steps = session.steps().into_iter().filter(|step| !step.undone);
			steps.collect::<Vec<_>>()
		};
		assert_eq!(made(&again), made(&left));
		assert!(again.my_turn_to_answer() && again.undo());
	}

	#[test]
	fn a_strange_file_is_refused() {
		let record = GameRecord::of(&finished(2));
		let text = record.exported().expect("text");
		assert!(GameRecord::imported("{}").is_err());
		assert!(GameRecord::imported(&text.replace("\"axgame\":1", "\"axgame\":9")).is_err());
		assert!(
			GameRecord::imported(&text.replace("\"finished\":true", "\"finished\":false")).is_err()
		);
		let mut stranger = record.clone();
		stranger.journal.push(JournalEntry::Concede {
			player: PlayerId(7),
		});
		let text = stranger.exported().expect("text");
		assert!(GameRecord::imported(&text).is_err());
		let named = GameRecord {
			bot: "a\u{7}b".into(),
			..record
		};
		let text = named.exported().expect("text");
		assert_eq!(GameRecord::imported(&text).expect("a game").bot, "ab");
	}

	#[test]
	fn a_finished_game_is_watched_both_ways() {
		let played = finished(1);
		let record = GameRecord::of(&played);
		let mut watched = Session::watch(played.library.clone(), &record).expect("a game");
		let total = record.journal.len();
		let replay = watched.replay.as_ref().expect("watched");
		assert!(!replay.ends_apart && replay.at == 0);
		let kinds = |kind| replay.marks.iter().filter(move |mark| mark.kind == kind);
		use arbiter_x_play::timeline::MarkKind;
		assert_eq!(kinds(MarkKind::Turn).count() as u32, record.turns);
		assert_eq!(kinds(MarkKind::End).count(), 1);
		assert!(watched.legal().is_empty() && !watched.my_turn_to_answer());
		watched.seek(total).expect("its end");
		assert_eq!(watched.state_hash(), played.state_hash());
		let said = |session: &Session| session.log().cloned().collect::<Vec<_>>();
		assert_eq!(said(&watched), said(&played));
		watched.seek(total / 2).expect("back");
		assert_eq!(watched.answers(), total / 2);
		assert!(!watched.can_undo() && watched.steps().is_empty());
		assert!(watched.bot_answers(true, true).is_none());
		assert!(watched.concede().is_none());
	}
}
