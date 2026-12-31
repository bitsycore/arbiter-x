//! A game with another person: the choices of both going over the link, the undo one asks of
//! the other, the chat, and the two games compared after one of them came back.

use arbiter_x_kernel::{JournalEntry, Policy};
use arbiter_x_kernel_lantern::{Choice, Event};
use arbiter_x_play::chat::Chat;
use arbiter_x_play::lockstep::{self, Beside, Refusals, UndoAsk, undo_fits};
use arbiter_x_play::meeting::relay::{Kept, Standing};

use super::*;
use crate::online::{Link, Message};

/// How the game stands with the other player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pace {
	Goes,
	/// The two games are compared: nothing is played until they stand the same.
	Syncing,
	/// The other player takes a seat here, and says where their game is once they are ready.
	Seating,
}

/// The other player of a game.
pub struct Remote {
	/// None once it is let go.
	link: Option<Link>,
	pub chat: Chat,
	ask: Option<UndoAsk>,
	refused: Refusals,
	pace: Pace,
	/// This player took a seat in the other one's game, whose choices they are told, their own
	/// seat's too.
	taking: bool,
	standing: Standing,
	/// Why the game can't go on.
	ended: Option<String>,
	/// To tell the player once.
	news: Option<String>,
}

impl Remote {
	fn new(link: Link) -> Remote {
		Remote {
			link: Some(link),
			chat: Chat::default(),
			ask: None,
			refused: Refusals::default(),
			pace: Pace::Goes,
			taking: false,
			standing: Standing::Up,
			ended: None,
			news: None,
		}
	}

	fn send(&mut self, message: &Message) {
		if let Some(link) = &mut self.link {
			link.send(message);
		}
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
		session.meets(link, name);
		session
	}

	fn meets(&mut self, link: Link, name: String) {
		self.bot = None;
		self.redo.clear();
		self.faces(Some(name));
		self.remote = Some(Remote::new(link));
	}

	/// This player takes a seat in a game under way: the host is asked for every choice so
	/// far.
	pub(crate) fn take_seat(&mut self) {
		if let Some(remote) = &mut self.remote {
			remote.taking = true;
		}
		self.sync_start();
	}

	/// A person takes the other seat of this game: nothing is played until they have its
	/// choices so far, which they ask for.
	pub(crate) fn host_saved(&mut self, link: Link, name: String) {
		self.meets(link, name);
		if let Some(remote) = &mut self.remote {
			remote.pace = Pace::Seating;
		}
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
		session.host_saved(link, record.person.clone().unwrap_or_default());
		if let Some(remote) = &mut session.remote {
			remote.pace = Pace::Syncing;
			remote.standing = Standing::Rejoining;
		}
		Ok(session)
	}

	/// Whether a person has the other seat, there or gone.
	pub fn remote(&self) -> bool {
		self.remote.is_some()
	}

	/// The link is there: leaving is told to the other player.
	pub fn linked(&self) -> bool {
		(self.remote.as_ref()).is_some_and(|remote| remote.link.is_some())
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
		if let Some(remote) = &mut self.remote
			&& let Some(text) = remote.chat.say(text)
		{
			remote.send(&Message::Chat { text });
		}
	}

	/// Something to tell the player once.
	pub fn news(&mut self) -> Option<String> {
		self.remote.as_mut()?.news.take()
	}

	pub(crate) fn kept_link(&self) -> Option<Kept> {
		self.remote.as_ref()?.link.as_ref()?.kept()
	}

	/// The program closes on a game that is kept: the other player waits for this one to come
	/// back.
	pub fn park(&mut self) {
		if !self.over()
			&& let Some(link) = (self.remote.as_mut()).and_then(|remote| remote.link.as_mut())
		{
			link.park();
		}
	}

	/// Why nobody can play now, for a game with a person.
	pub fn held_up(&self) -> Option<String> {
		let remote = self.remote.as_ref()?;
		let name = self.person.as_deref().unwrap_or("the other player");
		if let Some(why) = &remote.ended {
			return Some(why.clone());
		}
		match remote.standing {
			Standing::Rejoining => return Some("Connection lost: coming back to the game…".into()),
			Standing::Away => {
				return Some(format!("{name} lost the connection: waiting for them…"));
			}
			Standing::Up => {}
		}
		if remote.pace != Pace::Goes {
			return Some(format!("Catching up with {name}…"));
		}
		matches!(remote.ask, Some(UndoAsk::Mine { .. }))
			.then(|| format!("{name} is asked about the undo"))
	}

	/// No answer of the player's is taken now: the game waits for the other one, or is over
	/// for good.
	pub(super) fn waits(&self) -> bool {
		self.remote.as_ref().is_some_and(|remote| {
			remote.ended.is_some()
				|| remote.pace != Pace::Goes
				|| matches!(remote.ask, Some(UndoAsk::Mine { .. }))
		})
	}

	// ==================
	// MARK: What goes out
	// ==================

	/// The player is about to answer: an undo asked of them is refused by it.
	pub(super) fn answering(&mut self) {
		if self.undo_asked().is_some() {
			self.answer_undo(false);
		}
	}

	/// The player's choice at `at` was made.
	pub(super) fn sends(&mut self, at: usize, choice: Choice) {
		let hash = self.state_hash();
		if let Some(remote) = &mut self.remote {
			remote.refused.clear();
			remote.send(&Message::Choice { at, choice, hash });
		}
	}

	pub(super) fn sends_concede(&mut self) {
		if let Some(remote) = &mut self.remote {
			remote.ask = None;
			remote.send(&Message::Concede);
		}
	}

	/// Asks the other player to go back to before the choice `at`. False when it can't be
	/// asked now.
	pub fn ask_undo(&mut self, at: usize) -> bool {
		let len = self.answers();
		let fits = !self.over() && !self.waits() && self.engine.undo_range().contains(&at);
		let Some(remote) = self.remote.as_mut().filter(|_| fits) else {
			return false;
		};
		if remote.ask.is_some() || remote.link.is_none() {
			return false;
		}
		remote.ask = Some(UndoAsk::Mine { to: at });
		remote.send(&Message::UndoAsk { to: at, at: len });
		true
	}

	/// Where the other player asks to go back to: before that choice.
	pub fn undo_asked(&self) -> Option<usize> {
		match self.remote.as_ref()?.ask {
			Some(UndoAsk::Theirs { to }) => Some(to),
			_ => None,
		}
	}

	/// The answer to the undo the other player asked for. True when the game went back.
	pub fn answer_undo(&mut self, yes: bool) -> bool {
		let Some(to) = self.undo_asked() else {
			return false;
		};
		let went = yes && self.back_to(to);
		let hash = self.state_hash();
		if let Some(remote) = &mut self.remote {
			remote.ask = None;
			remote.send(&Message::UndoAnswer {
				yes: went,
				to,
				hash,
			});
		}
		went
	}

	/// Both players agreed: what is taken back is not kept.
	fn back_to(&mut self, to: usize) -> bool {
		if !self.engine.undo_range().contains(&to) || !self.takes_back(to) {
			return false;
		}
		self.redo.clear();
		self.steps.retain(|step| step.at < to);
		true
	}

	// ==================
	// MARK: What comes in
	// ==================

	/// Takes the next thing the other player said, if any.
	pub fn hears(&mut self) -> Heard {
		let Some(remote) = &mut self.remote else {
			return Heard::Nothing;
		};
		let Some(link) = &mut remote.link else {
			return Heard::Nothing;
		};
		let message = link.poll();
		let reset = link.take_reset();
		let lost = link.lost.clone();
		let standing = link.standing();
		let moved = remote.standing != standing && lost.is_none();
		remote.standing = standing;
		if reset && lost.is_none() && !self.over() {
			self.sync_start();
			if message.is_none() {
				return Heard::Said;
			}
		}
		match (message, lost) {
			(Some(message), _) => self.takes(message),
			(None, Some(why)) => self.link_ended(&why),
			(None, None) if moved => Heard::Said,
			(None, None) => Heard::Nothing,
		}
	}

	fn takes(&mut self, message: Message) -> Heard {
		if let Message::Chat { text } = &message {
			let heard = (self.remote.as_mut()).is_some_and(|remote| remote.chat.hear(text));
			return if heard { Heard::Said } else { Heard::Nothing };
		}
		// What crossed the game's end on its way says nothing more.
		if self.over() {
			return self.after_the_end(&message);
		}
		match message {
			Message::Choice { at, choice, hash } => self.takes_choice(at, choice, hash),
			Message::Concede => {
				let at = self.answers();
				let them = self.them();
				match self.engine.concede(them) {
					Ok(events) => Heard::Moved(self.told(at, &events)),
					Err(_) => Heard::Nothing,
				}
			}
			Message::UndoAsk { to, at } => {
				let (shown, floor) = (self.answers(), self.engine.undo_range().start);
				let Some(remote) = &mut self.remote else {
					return Heard::Nothing;
				};
				if undo_fits(to, at, shown, floor)
					&& remote.ask.is_none()
					&& remote.pace == Pace::Goes
				{
					remote.ask = Some(UndoAsk::Theirs { to });
					return Heard::Said;
				}
				if remote.refused.answers() {
					remote.send(&Message::UndoAnswer {
						yes: false,
						to,
						hash: 0,
					});
				}
				Heard::Nothing
			}
			Message::UndoAnswer { yes, to, hash } => self.takes_undo_answer(yes, to, hash),
			Message::Sync { game, len, hash } => self.takes_sync(game, (len, hash)),
			Message::History {
				from,
				entries,
				hash,
			} => match self.takes_history(from, &entries, hash) {
				Ok(true) => Heard::Elsewhere,
				Ok(false) => Heard::Nothing,
				Err(why) => self.out_of_step(&why),
			},
			_ => Heard::Nothing,
		}
	}

	/// A game over here, and not for the other player who came back: they are sent its end.
	fn after_the_end(&mut self, message: &Message) -> Heard {
		if let Message::Sync { game, len, .. } = message
			&& *game == self.deal.seed
			&& *len < self.answers()
		{
			self.send_history(*len);
		}
		Heard::Nothing
	}

	fn takes_choice(&mut self, at: usize, choice: Choice, hash: u64) -> Heard {
		let them = self.them();
		if let Some(remote) = &mut self.remote {
			if remote.pace != Pace::Goes {
				return Heard::Nothing;
			}
			// They moved on: nothing they asked waits for an answer.
			if matches!(remote.ask, Some(UndoAsk::Theirs { .. })) {
				remote.ask = None;
			}
			remote.refused.clear();
		}
		let (turn, whose) = (self.state().number, self.state().turn);
		match lockstep::hear(&mut self.engine, them, (at, choice, hash)) {
			Ok(events) => Heard::Moved(self.took(at, them, &events, None, (turn, whose))),
			Err(why) => self.out_of_step(&why),
		}
	}

	fn takes_undo_answer(&mut self, yes: bool, to: usize, hash: u64) -> Heard {
		let name = self.person.clone().unwrap_or_default();
		let Some(remote) = &mut self.remote else {
			return Heard::Nothing;
		};
		if remote.ask != Some(UndoAsk::Mine { to }) {
			return Heard::Nothing;
		}
		remote.ask = None;
		if !yes {
			remote.news = Some(format!("{name} said no to the undo"));
			return Heard::Said;
		}
		if !self.back_to(to) || self.state_hash() != hash {
			return self.out_of_step("the undo left the two games apart");
		}
		Heard::Elsewhere
	}

	/// The link is gone: the other player left, and this one wins; or this side's connection
	/// is lost for good, and nobody does.
	fn link_ended(&mut self, why: &str) -> Heard {
		let them = self.them();
		let over = self.over();
		let name = self.person.clone().unwrap_or_default();
		let Some(remote) = &mut self.remote else {
			return Heard::Nothing;
		};
		let Some(link) = remote.link.take() else {
			return Heard::Nothing;
		};
		remote.ask = None;
		if over {
			remote.chat.note(&format!("{name} left."));
			return Heard::Said;
		}
		if link.went_apart() {
			return self.out_of_step("the other game said so");
		}
		if link.other_left() {
			remote.chat.note(&format!("{name} left."));
			remote.news = Some(format!("{name} left: you win"));
			remote.pace = Pace::Goes;
			let at = self.answers();
			let events = self.engine.concede(them).unwrap_or_default();
			return Heard::Moved(self.told(at, &events));
		}
		remote.ended = Some(if remote.pace != Pace::Goes {
			format!("This game can't be taken up again ({why})")
		} else {
			format!("The connection was lost ({why}): the game can't go on")
		});
		Heard::Said
	}

	/// The two games no longer agree: the other one is told so, which is not leaving, and
	/// nobody wins.
	fn out_of_step(&mut self, why: &str) -> Heard {
		if let Some(remote) = &mut self.remote {
			remote.ended = Some(format!(
				"The two games are no longer the same ({why}): it stops here"
			));
			if let Some(mut link) = remote.link.take() {
				link.apart();
			}
			remote.ask = None;
		}
		Heard::Said
	}

	// ==================
	// MARK: Catching up
	// ==================

	/// One of the two came back: each says where its game is.
	fn sync_start(&mut self) {
		let (game, len, hash) = (self.deal.seed, self.answers(), self.state_hash());
		if let Some(remote) = &mut self.remote {
			remote.ask = None;
			remote.pace = Pace::Syncing;
			remote.send(&Message::Sync { game, len, hash });
		}
	}

	fn synced(&mut self) {
		if let Some(remote) = &mut self.remote {
			remote.pace = Pace::Goes;
			remote.taking = false;
		}
	}

	fn takes_sync(&mut self, game: u64, (len, hash): (usize, u64)) -> Heard {
		let pace = self
			.remote
			.as_ref()
			.map_or(Pace::Goes, |remote| remote.pace);
		if pace == Pace::Goes {
			return Heard::Nothing;
		}
		if game != self.deal.seed {
			return self.out_of_step("the other player is at another game");
		}
		let fresh = || Some(dealt(&self.library.rules, self.deal.seed, Policy::solo()));
		match lockstep::compare(&self.engine, (len, hash), fresh) {
			// What is missing comes next.
			Ok(Beside::Ahead) => return Heard::Nothing,
			Ok(Beside::Behind) => self.send_history(len),
			// Who takes a seat waits for a word, in a game nobody has played yet too.
			Ok(Beside::Same) if pace == Pace::Seating => self.send_history(len),
			Ok(Beside::Same) => {}
			Err(why) => return self.out_of_step(&why),
		}
		self.synced();
		Heard::Said
	}

	fn send_history(&mut self, from: usize) {
		let hash = self.state_hash();
		let parts = lockstep::parts(&self.engine, from);
		let last = parts.len() - 1;
		let Some(remote) = &mut self.remote else {
			return;
		};
		for (index, (from, entries)) in parts.into_iter().enumerate() {
			remote.send(&Message::History {
				from,
				entries,
				hash: (index == last).then_some(hash),
			});
		}
	}

	/// Plays what the other game has and this one lacks; true once all of it came. Only a
	/// player who took a seat in the other one's game is told choices of their own.
	fn takes_history(
		&mut self,
		from: usize,
		entries: &[JournalEntry<Choice>],
		hash: Option<u64>,
	) -> Result<bool, String> {
		let remote = self.remote.as_ref();
		let Some(remote) = remote.filter(|remote| remote.pace == Pace::Syncing) else {
			return Err("a catch-up that was not asked".into());
		};
		let (taking, me) = (remote.taking, self.me());
		let mine = (!taking).then_some(me);
		lockstep::catch_up(&mut self.engine, mine, (from, entries), hash)?;
		if hash.is_none() {
			return Ok(false);
		}
		// The words and the steps of what came are read from the whole game.
		let journal = self.journal().to_vec();
		let mut again = Session::with(self.library.clone(), self.deal, Policy::solo());
		again.faces(self.person.clone());
		again.bot = None;
		again.plays_through(&journal)?;
		(self.engine, self.steps, self.log) = (again.engine, again.steps, again.log);
		self.redo.clear();
		self.synced();
		Ok(true)
	}
}

#[cfg(test)]
mod tests;
