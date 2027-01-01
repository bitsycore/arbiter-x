//! A game with another person: what the shared other player (`arbiter_x_play::peer`) makes of
//! the link, told in this game's log and steps.

use arbiter_x_kernel::Policy;
use arbiter_x_kernel_lantern::{Choice, Event};
use arbiter_x_play::chat::Chat;
use arbiter_x_play::meeting::relay::Kept;
use arbiter_x_play::peer::{self, Peer, Speaks, Word};

use super::*;
use crate::online::{Link, Message};

/// The other player of a game.
pub type Remote = Peer<Message>;

impl Speaks for Message {
	type Choice = Choice;

	fn say(word: Word<Choice>) -> Message {
		match word {
			Word::Choice { at, choice, hash } => Message::Choice { at, choice, hash },
			Word::Concede => Message::Concede,
			Word::UndoAsk { to, at } => Message::UndoAsk { to, at },
			Word::UndoAnswer { yes, to, hash } => Message::UndoAnswer { yes, to, hash },
			Word::Chat { text } => Message::Chat { text },
			Word::Sync { game, len, hash } => Message::Sync { game, len, hash },
			Word::History {
				from,
				entries,
				hash,
			} => Message::History {
				from,
				entries,
				hash,
			},
		}
	}

	fn hear(self) -> Option<Word<Choice>> {
		Some(match self {
			Message::Choice { at, choice, hash } => Word::Choice { at, choice, hash },
			Message::Concede => Word::Concede,
			Message::UndoAsk { to, at } => Word::UndoAsk { to, at },
			Message::UndoAnswer { yes, to, hash } => Word::UndoAnswer { yes, to, hash },
			Message::Chat { text } => Word::Chat { text },
			Message::Sync { game, len, hash } => Word::Sync { game, len, hash },
			Message::History {
				from,
				entries,
				hash,
			} => Word::History {
				from,
				entries,
				hash,
			},
			_ => return None,
		})
	}
}

/// What came from the other player.
#[derive(Debug, PartialEq)]
pub enum Heard {
	Nothing,
	/// Nothing moved on the table: a line, a question, how the link stands.
	Said,
	/// What happened, as the player sees it.
	Moved(Vec<Event>),
	/// The game went back, or was caught up.
	Elsewhere,
}

impl Session {
	/// A new game with a person, over `link`.
	pub fn with_person(library: Arc<Library>, deal: Deal, link: Link, name: String) -> Session {
		let mut session = Session::with(library, deal, Policy::solo());
		session.remote = Some(session.meets(link, name));
		session
	}

	/// A person, called `name`, has the other seat.
	fn meets(&mut self, link: Link, name: String) -> Remote {
		self.bot = None;
		self.redo.clear();
		self.faces(Some(name.clone()));
		Peer::new(link, name, self.me(), self.deal.seed)
	}

	/// This player takes a seat in a game under way: the host is asked for every choice so
	/// far.
	pub(crate) fn take_seat(&mut self) {
		if let Some(remote) = &mut self.remote {
			remote.take_seat(&self.engine);
		}
	}

	/// A person takes the other seat of this game: nothing is played until they have its
	/// choices so far, which they ask for.
	pub(crate) fn host_saved(&mut self, link: Link, name: String) {
		self.remote = Some(self.meets(link, name).seated());
	}

	/// The game with a person this save is of, asked back from the server (`id`: this
	/// player's, `meeting::player_id`).
	pub(super) fn come_back(
		library: Arc<Library>,
		record: &GameRecord,
		kept: &Kept,
		id: &str,
	) -> Result<Session, String> {
		let link = Link::back(kept, id)?;
		let mut session = Session::take_up_alone(library, record)?;
		let name = record.person.clone().unwrap_or_default();
		session.remote = Some(session.meets(link, name).rejoined());
		Ok(session)
	}

	/// Whether a person has the other seat, there or gone.
	pub fn remote(&self) -> bool {
		self.remote.is_some()
	}

	/// The link is there: leaving is told to the other player.
	pub fn linked(&self) -> bool {
		self.remote.as_ref().is_some_and(Peer::linked)
	}

	pub fn chat(&self) -> Option<&Chat> {
		self.remote.as_ref().map(|remote| &remote.chat)
	}

	pub fn read_chat(&mut self) {
		if let Some(remote) = &mut self.remote {
			remote.chat.read();
		}
	}

	pub fn say(&mut self, text: &str) {
		if let Some(remote) = &mut self.remote {
			remote.say(text);
		}
	}

	/// Something to tell the player once.
	pub fn news(&mut self) -> Option<String> {
		self.remote.as_mut()?.news()
	}

	pub(crate) fn kept_link(&self) -> Option<Kept> {
		self.remote.as_ref()?.kept()
	}

	/// The program closes on a game that is kept: the other player waits for this one to come
	/// back.
	pub fn park(&mut self) {
		if !self.over()
			&& let Some(link) = self.remote.as_mut().and_then(Peer::link)
		{
			link.park();
		}
	}

	/// Why nobody can play now, for a game with a person.
	pub fn held_up(&self) -> Option<String> {
		self.remote.as_ref()?.held_up()
	}

	/// No answer of the player's is taken now: the game waits for the other one, or is over
	/// for good.
	pub(super) fn waits(&self) -> bool {
		self.remote.as_ref().is_some_and(Peer::waits)
	}

	// ==================
	// MARK: What goes out
	// ==================

	/// The player is about to answer: an undo asked of them is refused by it.
	pub(super) fn answering(&mut self) {
		self.answer_undo(false);
	}

	/// The player's choice at `at` was made.
	pub(super) fn sends(&mut self, at: usize, choice: Choice) {
		if let Some(remote) = &mut self.remote {
			remote.played(at, choice, self.engine.state_hash());
		}
	}

	pub(super) fn sends_concede(&mut self) {
		if let Some(remote) = &mut self.remote {
			remote.conceded();
		}
	}

	/// Asks the other player to go back to before the choice `at`. False when it can't be
	/// asked now.
	pub fn ask_undo(&mut self, at: usize) -> bool {
		(self.remote.as_mut()).is_some_and(|remote| remote.ask_undo(&self.engine, at))
	}

	/// Where the other player asks to go back to: before that choice.
	pub fn undo_asked(&self) -> Option<usize> {
		self.remote.as_ref()?.undo_asked()
	}

	/// The answer to the undo the other player asked for. True when the game went back.
	pub fn answer_undo(&mut self, yes: bool) -> bool {
		let Some(to) = self.undo_asked() else {
			return false;
		};
		let went =
			(self.remote.as_mut()).is_some_and(|remote| remote.answer_undo(&mut self.engine, yes));
		if went {
			self.went_back(to);
		}
		went
	}

	/// Both players agreed: what is taken back is not kept.
	fn went_back(&mut self, to: usize) {
		self.redo.clear();
		self.log_back(to);
		self.steps.retain(|step| step.at < to);
	}

	// ==================
	// MARK: What comes in
	// ==================

	/// Takes the next thing the other player said, if any.
	pub fn hears(&mut self) -> Heard {
		let Some(remote) = &mut self.remote else {
			return Heard::Nothing;
		};
		let (turn, whose) = (self.engine.state().number, self.engine.state().turn);
		let (rules, seed) = (&self.library.rules, self.deal.seed);
		let fresh = || Some(dealt(rules, seed, Policy::solo()));
		match remote.hears(&mut self.engine, fresh) {
			peer::Heard::Nothing => Heard::Nothing,
			peer::Heard::Said => Heard::Said,
			peer::Heard::Choice { at, events } => {
				let them = self.them();
				Heard::Moved(self.took(at, them, &events, None, (turn, whose)))
			}
			peer::Heard::Conceded { at, events } => Heard::Moved(self.told(at, &events)),
			peer::Heard::Back(to) => {
				self.went_back(to);
				Heard::Elsewhere
			}
			peer::Heard::CaughtUp { .. } => {
				if let Err(why) = self.reads_again()
					&& let Some(remote) = &mut self.remote
				{
					remote.out_of_step(&why);
					return Heard::Said;
				}
				Heard::Elsewhere
			}
		}
	}

	/// The game was played on from the other one's: its words and its steps are read from the
	/// whole of it.
	fn reads_again(&mut self) -> Result<(), String> {
		let journal = self.journal().to_vec();
		let mut again = Session::with(self.library.clone(), self.deal, Policy::solo());
		again.faces(self.person.clone());
		again.bot = None;
		again.plays_through(&journal)?;
		(self.engine, self.steps, self.log) = (again.engine, again.steps, again.log);
		self.redo.clear();
		Ok(())
	}
}

#[cfg(test)]
mod tests;
