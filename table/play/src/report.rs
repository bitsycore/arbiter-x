//! The bug report a player writes, below its page: their words, the game it is about, and its
//! way to the server of online games, which keeps it. What the game's records are and what goes
//! with the words are the client's.

use arbiter_x_relay_client::{REPORT_MAX, Report, ReportFile};

use crate::store::Saved;

/// The longest text, in characters.
pub const TEXT_MAX: usize = 4000;

/// Where a game a report may be about was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum From {
	/// The one on the table, or left there.
	Table,
	/// Saved to be taken up later.
	Save,
	Finished,
}

/// A game a report may be about.
#[derive(Debug, Clone)]
pub struct Game<R> {
	pub from: From,
	pub record: R,
	/// It is over, or it is watched again.
	pub over: bool,
}

/// The report being written. Its games are those there were as its page opened: one that ends
/// meanwhile does not move the one chosen.
pub struct Form<R> {
	pub text: String,
	pub games: Vec<Game<R>>,
	/// The game it is about, by its place among them.
	pub about: Option<usize>,
	/// Why it was not sent, until it is sent again or its page opens again.
	pub trouble: String,
	on_way: Option<Report>,
}

impl<R> Default for Form<R> {
	fn default() -> Form<R> {
		Form {
			text: String::new(),
			games: Vec::new(),
			about: None,
			trouble: String::new(),
			on_way: None,
		}
	}
}

impl<R> Form<R> {
	/// Its page opens: with the game on the `table` chosen when the player comes from there.
	/// What was written before and not sent is still there.
	pub fn opens(
		&mut self,
		table: Option<(R, bool)>,
		from_table: bool,
		saves: impl IntoIterator<Item = Saved<R>>,
		finished: impl IntoIterator<Item = Saved<R>>,
	) {
		let game = |from, over| {
			move |saved: Saved<R>| Game {
				from,
				record: saved.record,
				over,
			}
		};
		self.about = (from_table && table.is_some()).then_some(0);
		let table = table.map(|(record, over)| Game {
			from: From::Table,
			record,
			over,
		});
		self.games = (table.into_iter())
			.chain(saves.into_iter().map(game(From::Save, false)))
			.chain(finished.into_iter().map(game(From::Finished, true)))
			.collect();
		self.trouble.clear();
	}

	/// What it may be about, in the order it is listed: the game on the table, none, the others.
	pub fn choices(&self) -> impl ExactSizeIterator<Item = Option<usize>> + use<R> {
		let first = usize::from((self.games.first()).is_some_and(|game| game.from == From::Table));
		(0..self.games.len() + 1).map(move |place| match place.cmp(&first) {
			std::cmp::Ordering::Less => Some(place),
			std::cmp::Ordering::Equal => None,
			std::cmp::Ordering::Greater => Some(place - 1),
		})
	}

	/// The game chosen.
	pub fn game(&self) -> Option<&Game<R>> {
		self.games.get(self.about?)
	}

	pub fn sending(&self) -> bool {
		self.on_way.is_some()
	}

	/// Whether there is something to send, and nothing on its way.
	pub fn ready(&self) -> bool {
		!self.sending() && !self.text.trim().is_empty()
	}

	/// Sends it to the server at `address`, once: `poll` gives the answer. `files` are made
	/// only if it is sent. False when it could not leave (`trouble`), or was not ready.
	pub fn send(
		&mut self,
		address: Result<String, String>,
		files: impl FnOnce(&Form<R>) -> Result<Vec<ReportFile>, String>,
	) -> bool {
		if !self.ready() {
			return false;
		}
		self.trouble.clear();
		let sent = address.and_then(|address| {
			let files = files(self)?;
			if files.iter().map(|(_, text)| text.len()).sum::<usize>() > REPORT_MAX {
				return Err("this game is too long to be sent".into());
			}
			Report::send(&address, &files)
		});
		match sent {
			Ok(report) => self.on_way = Some(report),
			Err(why) => self.fails(&why),
		}
		self.sending()
	}

	/// Whether the server took it, once it answers: the words then go; else they stay, to be
	/// sent again, and `trouble` says why.
	pub fn poll(&mut self) -> Option<bool> {
		let answer = self.on_way.as_mut()?.poll()?;
		self.on_way = None;
		match &answer {
			Ok(()) => self.text.clear(),
			Err(why) => self.fails(why),
		}
		Some(answer.is_ok())
	}

	fn fails(&mut self, why: &str) {
		self.trouble = format!("Report not sent: {why}");
	}
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
	use super::*;
	use crate::time::Instant;
	use std::time::Duration;

	fn saved(record: &'static str) -> Saved<&'static str> {
		Saved {
			record,
			path: std::path::PathBuf::new(),
		}
	}

	#[test]
	fn the_game_on_the_table_is_chosen_from_there_only() {
		let mut form = Form::default();
		let rest = || ([saved("kept")], [saved("won"), saved("lost")]);
		let (saves, finished) = rest();
		form.opens(Some(("now", false)), true, saves, finished);
		assert_eq!(form.game().map(|game| game.record), Some("now"));
		let listed: Vec<_> = form.choices().collect();
		assert_eq!(listed, [Some(0), None, Some(1), Some(2), Some(3)]);
		let over: Vec<bool> = form.games.iter().map(|game| game.over).collect();
		assert_eq!(over, [false, false, true, true]);
		let (saves, finished) = rest();
		form.opens(Some(("left", false)), false, saves, finished);
		assert!(form.game().is_none());
		let (saves, finished) = rest();
		form.opens(None, true, saves, finished);
		assert!(form.game().is_none());
		let listed: Vec<_> = form.choices().collect();
		assert_eq!(listed, [None, Some(0), Some(1), Some(2)]);
		form.opens(None, true, [], []);
		assert_eq!(form.choices().collect::<Vec<_>>(), [None]);
	}

	#[test]
	fn what_is_not_sent_is_kept_and_says_why() {
		let mut form = Form::<()>::default();
		let words = |form: &Form<()>| Ok(vec![("message.txt", form.text.clone())]);
		let address = "ws://127.0.0.1:1".to_string();
		assert!(!form.send(Ok(address.clone()), words), "nothing written");
		assert!(form.trouble.is_empty());
		form.text = "It stopped".into();
		assert!(!form.send(Err("no server".into()), words));
		assert_eq!(form.trouble, "Report not sent: no server");
		let long = |_: &Form<()>| Ok(vec![("game.axgame", "a".repeat(REPORT_MAX + 1))]);
		assert!(!form.send(Ok(address.clone()), long));
		assert!(form.trouble.contains("too long"), "{}", form.trouble);
		// Nobody answers there.
		assert!(form.send(Ok(address.clone()), words) && form.trouble.is_empty());
		assert!(!form.send(Ok(address), words), "not twice");
		let started = Instant::now();
		let took = loop {
			if let Some(took) = form.poll() {
				break took;
			}
			assert!(started.elapsed() < Duration::from_secs(10), "no answer");
			std::thread::sleep(Duration::from_millis(5));
		};
		assert!(!took && !form.sending());
		assert!(form.trouble.starts_with("Report not sent: "));
		assert_eq!(form.text, "It stopped");
	}
}
