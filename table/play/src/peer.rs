//! The other player of a game played in step, on the checks of [`lockstep`]: their choices, an
//! undo one asks of the other, what they say, the two games compared after one of them came
//! back, a seat taken in a game under way, and how the link ends. The engine is the game's own:
//! it is given to every call, and [`Heard`] says what moved, for the game to tell and draw.
//!
//! A game keeps its own messages and says which are these words ([`Speaks`]): what goes over the
//! wire is its to write. What the other one sends is a stranger's. A word that does not fit is
//! left unheard or refused, and one that leaves the two games apart stops this one, which nobody
//! wins.

use arbiter_x_kernel::{
	Engine, JournalEntry, Pending, PlayerId, ProposalKind, ProposalOutcome, Ruleset,
};
use serde::Serialize;

use crate::chat::Chat;
use crate::lockstep::{self, Beside, Refusals, UndoAsk, undo_fits};
use crate::meeting::relay::{Kept, Link, Standing, Talk};

/// What two programs say during a game.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(test, derive(Serialize, serde::Deserialize))]
#[cfg_attr(test, serde(tag = "say", rename_all = "snake_case"))]
pub enum Word<C> {
	/// A choice made, `at` journal entries in; `hash` is the state after it.
	Choice {
		at: usize,
		choice: C,
		hash: u64,
	},
	Concede,
	/// The sender asks to go back to before the entry `to`, asked `at` entries in.
	UndoAsk {
		to: usize,
		at: usize,
	},
	/// Yes: the sender's game went back to `to`, and stands at `hash`.
	UndoAnswer {
		yes: bool,
		to: usize,
		hash: u64,
	},
	Chat {
		text: String,
	},
	/// After one of the two came back: which game the sender is at, how far, and its state.
	Sync {
		game: u64,
		len: usize,
		hash: u64,
	},
	/// The entries a `Sync` that is behind lacks, in parts; the last one has the state after.
	History {
		from: usize,
		entries: Vec<JournalEntry<C>>,
		hash: Option<u64>,
	},
}

/// A game's messages, some of which are the words of a game in step.
pub trait Speaks: Talk {
	type Choice: Serialize;

	fn say(word: Word<Self::Choice>) -> Self;

	/// The word it is; none for a message of another time, which a game under way leaves unheard.
	fn hear(self) -> Option<Word<Self::Choice>>;
}

/// What came from the other player.
pub enum Heard<R: Ruleset> {
	Nothing,
	/// Nothing moved on the table: a line, a question or its answer, how the link stands, the
	/// game stopped.
	Said,
	/// They made the choice that is the journal's entry `at`.
	Choice {
		at: usize,
		events: Vec<R::Event>,
	},
	/// They gave the game up, or left: the journal's entry `at`.
	Conceded {
		at: usize,
		events: Vec<R::Event>,
	},
	/// Both went back to before the entry of this number.
	Back(usize),
	/// The game was played on to where theirs stands. `seat`: this player took a seat in it,
	/// whose choices came too.
	CaughtUp {
		seat: bool,
	},
}

/// Why a game can't go on.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Stop {
	/// The two games are no longer the same.
	Apart(String),
	/// This side's connection is lost for good.
	Lost(String),
	/// The two games never stood the same again after one of them came back.
	NotBack(String),
}

/// How the game stands with the other player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pace {
	Goes,
	/// The two games are compared: nothing is played until they stand the same.
	Syncing,
	/// The other player takes a seat here, and says where their game is once they are ready.
	Seating,
}

/// The other player of a game of two.
pub struct Peer<M: Speaks> {
	/// None once it is let go.
	link: Option<Link<M>>,
	/// What they are called.
	name: String,
	/// This player.
	me: PlayerId,
	/// What the two call this game: its seed.
	game: u64,
	pub chat: Chat,
	ask: Option<UndoAsk>,
	refused: Refusals,
	pace: Pace,
	/// This player took a seat in the other one's game, whose choices they are told, their own
	/// seat's too.
	taking: bool,
	standing: Standing,
	stop: Option<Stop>,
	news: Option<String>,
}

impl<M: Speaks> Peer<M> {
	/// The player `name` at the other end of `link`, for the player `me` of the game `game`.
	pub fn new(link: Link<M>, name: String, me: PlayerId, game: u64) -> Peer<M> {
		Peer {
			link: Some(link),
			name,
			me,
			game,
			chat: Chat::default(),
			ask: None,
			refused: Refusals::default(),
			pace: Pace::Goes,
			taking: false,
			standing: Standing::Up,
			stop: None,
			news: None,
		}
	}

	/// They take a seat of a game under way: nothing is played until they have its choices so
	/// far, which they ask for.
	#[must_use]
	pub fn seated(mut self) -> Peer<M> {
		self.pace = Pace::Seating;
		self
	}

	/// This player's game comes back from its save, over a link asked back from the server.
	#[must_use]
	pub fn rejoined(mut self) -> Peer<M> {
		self.pace = Pace::Syncing;
		self.standing = Standing::Rejoining;
		self
	}

	/// This player takes a seat in their game: they are asked for every choice so far, this
	/// seat's too.
	pub fn take_seat<R: Ruleset<Choice = M::Choice>>(&mut self, game: &Engine<R>) {
		self.taking = true;
		self.sync(game);
	}

	fn them(&self) -> PlayerId {
		PlayerId(1 - self.me.0)
	}

	// ==================
	// MARK: How it stands
	// ==================

	/// The link is there: leaving is told to the other player.
	pub fn linked(&self) -> bool {
		self.link.is_some()
	}

	pub fn link(&mut self) -> Option<&mut Link<M>> {
		self.link.as_mut()
	}

	/// What brings this player back to the game from its save.
	pub fn kept(&self) -> Option<Kept> {
		self.link.as_ref()?.kept()
	}

	/// No answer of this player's is taken now: the game waits for the other one, or is over
	/// for good.
	pub fn waits(&self) -> bool {
		self.stop.is_some()
			|| self.pace != Pace::Goes
			|| matches!(self.ask, Some(UndoAsk::Mine { .. }))
	}

	/// Why nobody can play now, in words.
	pub fn held_up(&self) -> Option<String> {
		let name = &self.name;
		Some(match (&self.stop, self.standing) {
			(Some(Stop::Apart(why)), _) => {
				format!("The two games are no longer the same ({why}): it stops here")
			}
			(Some(Stop::Lost(why)), _) => {
				format!("The connection was lost ({why}): the game can't go on")
			}
			(Some(Stop::NotBack(why)), _) => format!("This game can't be taken up again ({why})"),
			(None, Standing::Rejoining) => "Connection lost: coming back to the game…".into(),
			(None, Standing::Away) => format!("{name} lost the connection: waiting for them…"),
			(None, Standing::Up) if self.pace != Pace::Goes => format!("Catching up with {name}…"),
			(None, Standing::Up) => {
				return matches!(self.ask, Some(UndoAsk::Mine { .. }))
					.then(|| format!("{name} is asked about the undo"));
			}
		})
	}

	/// Something to tell the player once, in words.
	pub fn news(&mut self) -> Option<String> {
		self.news.take()
	}

	// ==================
	// MARK: What goes out
	// ==================

	fn send(&mut self, word: Word<M::Choice>) {
		if let Some(link) = &mut self.link {
			link.send(&M::say(word));
		}
	}

	pub fn say(&mut self, text: &str) {
		if let Some(text) = self.chat.say(text) {
			self.send(Word::Chat { text });
		}
	}

	/// This player made the choice at `at`, which left the game at `hash`.
	pub fn played(&mut self, at: usize, choice: M::Choice, hash: u64) {
		self.refused.clear();
		self.send(Word::Choice { at, choice, hash });
	}

	/// This player gave the game up.
	pub fn conceded(&mut self) {
		self.ask = None;
		self.send(Word::Concede);
	}

	/// The game is no longer the other one's, which is told so: that is not leaving, and nobody
	/// wins.
	pub fn out_of_step(&mut self, why: &str) {
		if let Some(mut link) = self.link.take() {
			link.apart();
		}
		self.stop = Some(Stop::Apart(why.into()));
		self.ask = None;
	}

	// ==================
	// MARK: Undo
	// ==================

	/// Asks the other player to go back to before the choice `to`. False when it can't be asked
	/// now.
	pub fn ask_undo<R: Ruleset<Choice = M::Choice>>(
		&mut self,
		game: &Engine<R>,
		to: usize,
	) -> bool {
		let can = !over(game) && !self.waits() && self.ask.is_none() && self.link.is_some();
		if !can || !game.undo_range().contains(&to) {
			return false;
		}
		self.ask = Some(UndoAsk::Mine { to });
		let at = game.journal().len();
		self.send(Word::UndoAsk { to, at });
		true
	}

	/// Where the other player asks to go back to: before that choice.
	pub fn undo_asked(&self) -> Option<usize> {
		match self.ask {
			Some(UndoAsk::Theirs { to }) => Some(to),
			_ => None,
		}
	}

	/// Answers the undo the other player asked for. They are told whether the game went back,
	/// which is what this says: a yes to a step it can't go back to is a no.
	pub fn answer_undo<R: Ruleset<Choice = M::Choice>>(
		&mut self,
		game: &mut Engine<R>,
		yes: bool,
	) -> bool {
		let Some(to) = self.undo_asked() else {
			return false;
		};
		self.ask = None;
		let yes = yes && !over(game) && self.back(game, to);
		let hash = game.state_hash();
		self.send(Word::UndoAnswer { yes, to, hash });
		yes
	}

	/// Takes the game back to before its entry `to`.
	fn back<R: Ruleset>(&self, game: &mut Engine<R>, to: usize) -> bool {
		let asked = (game.undo_range().contains(&to))
			.then(|| game.propose(self.me, ProposalKind::Undo { to_entry: to }));
		matches!(asked, Some(Ok(ProposalOutcome::Executed)))
	}

	// ==================
	// MARK: What comes in
	// ==================

	/// Takes the next thing the other player said, if any, and plays it in `game`. `fresh`: the
	/// same game at its start.
	pub fn hears<R: Ruleset<Choice = M::Choice>>(
		&mut self,
		game: &mut Engine<R>,
		fresh: impl FnOnce() -> Option<Engine<R>>,
	) -> Heard<R> {
		let Some(link) = &mut self.link else {
			return Heard::Nothing;
		};
		let message = link.poll();
		let (reset, lost, standing) = (link.take_reset(), link.lost.clone(), link.standing());
		let moved = self.standing != standing && lost.is_none();
		self.standing = standing;
		if reset && lost.is_none() && !over(game) {
			self.sync(game);
			if message.is_none() {
				return Heard::Said;
			}
		}
		match (message, lost) {
			(Some(message), _) => match message.hear() {
				Some(word) => self.takes(word, game, fresh),
				None => Heard::Nothing,
			},
			(None, Some(why)) => self.link_ended(&why, game),
			(None, None) if moved => Heard::Said,
			(None, None) => Heard::Nothing,
		}
	}

	fn takes<R: Ruleset<Choice = M::Choice>>(
		&mut self,
		word: Word<M::Choice>,
		game: &mut Engine<R>,
		fresh: impl FnOnce() -> Option<Engine<R>>,
	) -> Heard<R> {
		if let Word::Chat { text } = &word {
			return if self.chat.hear(text) {
				Heard::Said
			} else {
				Heard::Nothing
			};
		}
		// What crossed the game's end on its way says nothing more.
		if over(game) {
			return self.after_the_end(&word, game);
		}
		match word {
			Word::Choice { at, choice, hash } => self.takes_choice((at, choice, hash), game),
			Word::Concede => self.takes_concession(game),
			Word::UndoAsk { to, at } => self.takes_undo((to, at), game),
			Word::UndoAnswer { yes, to, hash } => self.takes_undo_answer(yes, (to, hash), game),
			Word::Sync {
				game: id,
				len,
				hash,
			} => self.takes_sync(id, (len, hash), game, fresh),
			Word::History {
				from,
				entries,
				hash,
			} => self.takes_history((from, &entries), hash, game),
			Word::Chat { .. } => Heard::Nothing,
		}
	}

	/// A game over here, and not for the other player who came back: they are sent its end.
	fn after_the_end<R: Ruleset<Choice = M::Choice>>(
		&mut self,
		word: &Word<M::Choice>,
		game: &Engine<R>,
	) -> Heard<R> {
		if let Word::Sync { game: id, len, .. } = word
			&& *id == self.game
			&& *len < game.journal().len()
		{
			self.send_history(game, *len);
		}
		Heard::Nothing
	}

	fn takes_choice<R: Ruleset<Choice = M::Choice>>(
		&mut self,
		(at, choice, hash): (usize, R::Choice, u64),
		game: &mut Engine<R>,
	) -> Heard<R> {
		if self.pace != Pace::Goes {
			return Heard::Nothing;
		}
		// They moved on: nothing they asked waits for an answer.
		if self.undo_asked().is_some() {
			self.ask = None;
		}
		self.refused.clear();
		match lockstep::hear(game, self.them(), (at, choice, hash)) {
			Ok(events) => Heard::Choice { at, events },
			Err(why) => self.stops(&why),
		}
	}

	fn takes_concession<R: Ruleset>(&mut self, game: &mut Engine<R>) -> Heard<R> {
		let at = game.journal().len();
		match game.concede(self.them()) {
			Ok(events) => {
				self.ask = None;
				Heard::Conceded { at, events }
			}
			Err(_) => Heard::Nothing,
		}
	}

	fn takes_undo<R: Ruleset>(&mut self, (to, at): (usize, usize), game: &Engine<R>) -> Heard<R> {
		let fits = undo_fits(to, at, game.journal().len(), game.undo_range().start);
		if fits && self.ask.is_none() && self.pace == Pace::Goes && !over(game) {
			self.ask = Some(UndoAsk::Theirs { to });
			return Heard::Said;
		}
		if self.refused.answers() {
			self.send(Word::UndoAnswer {
				yes: false,
				to,
				hash: 0,
			});
		}
		Heard::Nothing
	}

	fn takes_undo_answer<R: Ruleset>(
		&mut self,
		yes: bool,
		(to, hash): (usize, u64),
		game: &mut Engine<R>,
	) -> Heard<R> {
		if self.ask != Some(UndoAsk::Mine { to }) {
			return Heard::Nothing;
		}
		self.ask = None;
		if !yes {
			self.news = Some(format!("{} said no to the undo", self.name));
			return Heard::Said;
		}
		if !self.back(game, to) || game.state_hash() != hash {
			return self.stops("the undo left the two games apart");
		}
		Heard::Back(to)
	}

	/// The link is gone: the other player left, and this one wins; or this side's connection is
	/// lost for good, and nobody does.
	fn link_ended<R: Ruleset>(&mut self, why: &str, game: &mut Engine<R>) -> Heard<R> {
		let Some(link) = self.link.take() else {
			return Heard::Nothing;
		};
		self.ask = None;
		if over(game) {
			self.chat.note(&format!("{} left.", self.name));
			return Heard::Said;
		}
		if link.went_apart() {
			return self.stops("the other game said so");
		}
		if link.other_left() {
			self.chat.note(&format!("{} left.", self.name));
			self.news = Some(format!("{} left: you win", self.name));
			self.pace = Pace::Goes;
			return self.takes_concession(game);
		}
		self.stop = Some(if self.pace == Pace::Goes {
			Stop::Lost(why.into())
		} else {
			Stop::NotBack(why.into())
		});
		Heard::Said
	}

	fn stops<R: Ruleset>(&mut self, why: &str) -> Heard<R> {
		self.out_of_step(why);
		Heard::Said
	}

	// ==================
	// MARK: Catching up
	// ==================

	/// One of the two came back: each says where its game is.
	fn sync<R: Ruleset<Choice = M::Choice>>(&mut self, game: &Engine<R>) {
		self.ask = None;
		self.pace = Pace::Syncing;
		self.send(Word::Sync {
			game: self.game,
			len: game.journal().len(),
			hash: game.state_hash(),
		});
	}

	fn synced(&mut self) {
		self.pace = Pace::Goes;
		self.taking = false;
	}

	fn takes_sync<R: Ruleset<Choice = M::Choice>>(
		&mut self,
		id: u64,
		(len, hash): (usize, u64),
		game: &Engine<R>,
		fresh: impl FnOnce() -> Option<Engine<R>>,
	) -> Heard<R> {
		if self.pace == Pace::Goes {
			return Heard::Nothing;
		}
		if id != self.game {
			return self.stops("the other player is at another game");
		}
		match lockstep::compare(game, (len, hash), fresh) {
			// What is missing comes next.
			Ok(Beside::Ahead) => return Heard::Nothing,
			Ok(Beside::Behind) => self.send_history(game, len),
			// Who takes a seat waits for a word, in a game nobody has played yet too.
			Ok(Beside::Same) if self.pace == Pace::Seating => self.send_history(game, len),
			Ok(Beside::Same) => {}
			Err(why) => return self.stops(&why),
		}
		self.synced();
		Heard::Said
	}

	fn send_history<R: Ruleset<Choice = M::Choice>>(&mut self, game: &Engine<R>, from: usize) {
		for (from, entries, hash) in lockstep::parts(game, from) {
			self.send(Word::History {
				from,
				entries,
				hash,
			});
		}
	}

	/// Plays what the other game has and this one lacks. Only a player who took a seat in the
	/// other one's game is told choices of their own.
	fn takes_history<R: Ruleset<Choice = M::Choice>>(
		&mut self,
		part: (usize, &[JournalEntry<R::Choice>]),
		hash: Option<u64>,
		game: &mut Engine<R>,
	) -> Heard<R> {
		if self.pace != Pace::Syncing {
			return self.stops("a catch-up that was not asked");
		}
		let seat = self.taking;
		let mine = (!seat).then_some(self.me);
		if let Err(why) = lockstep::catch_up(game, mine, part, hash) {
			return self.stops(&why);
		}
		if hash.is_none() {
			return Heard::Nothing;
		}
		self.synced();
		Heard::CaughtUp { seat }
	}
}

fn over<R: Ruleset>(game: &Engine<R>) -> bool {
	matches!(game.pending(), Pending::GameOver { .. })
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
	use std::time::{Duration, Instant};

	use arbiter_x_kernel::{Decider, Policy, RandomBot, bot::play};
	use arbiter_x_kernel_lantern::{Choice, LanternDuel, Setup};

	use serde::Deserialize;

	use super::*;
	use crate::meeting::relay::{Host, Join, Limits, Room, test_server_with};

	type Game = Engine<LanternDuel>;

	const SEED: u64 = 3;
	const ME: PlayerId = PlayerId(0);
	const THEM: PlayerId = PlayerId(1);
	/// What each says when it said all it had to.
	const LAST: &str = "that is all";

	/// What two programs of a made-up game say.
	#[derive(Debug, Serialize, Deserialize)]
	#[serde(tag = "say", rename_all = "snake_case")]
	enum Said {
		Own {
			number: u8,
		},
		#[serde(untagged)]
		Word(Word<Choice>),
	}

	impl Talk for Said {
		const VERSION: u32 = 1;
		const PORTS: [u16; 4] = [47_980, 47_981, 47_982, 47_983];
	}

	impl Speaks for Said {
		type Choice = Choice;

		fn say(word: Word<Choice>) -> Said {
			Said::Word(word)
		}

		fn hear(self) -> Option<Word<Choice>> {
			match self {
				Said::Word(word) => Some(word),
				Said::Own { .. } => None,
			}
		}
	}

	fn new() -> Game {
		Engine::new(LanternDuel::here(), Setup, SEED, Policy::solo()).unwrap()
	}

	fn finished() -> Game {
		let mut game = new();
		let bot = |seed| Box::new(RandomBot::new(seed)) as Box<dyn Decider<LanternDuel>>;
		play(&mut game, &mut [bot(1), bot(2)], 100_000).unwrap();
		game
	}

	/// The game at its entry `len`.
	fn at(len: usize) -> Game {
		let mut game = new();
		for entry in &finished().journal()[..len] {
			crate::journal::apply(&mut game, entry).unwrap();
		}
		game
	}

	/// The first place from `from` on where `player` answers.
	fn asks(player: PlayerId, from: usize) -> usize {
		let of = |entry: &JournalEntry<Choice>| matches!(entry, JournalEntry::Choice { player: by, .. } if *by == player);
		from + finished().journal()[from..].iter().position(of).unwrap()
	}

	fn choice(at: usize) -> Choice {
		match finished().journal()[at] {
			JournalEntry::Choice { choice, .. } => choice,
			_ => panic!("no choice at {at}"),
		}
	}

	fn until<T>(mut ask: impl FnMut() -> Option<T>) -> T {
		let started = Instant::now();
		loop {
			if let Some(found) = ask() {
				return found;
			}
			assert!(started.elapsed() < Duration::from_secs(20), "it never came");
			std::thread::sleep(Duration::from_millis(1));
		}
	}

	/// The other player, whose program says what it likes, and this one's game.
	struct Table {
		peer: Peer<Said>,
		game: Game,
		other: Link<Said>,
	}

	/// A game at its entry `len`, on a server that waits `away` for a player who dropped.
	fn table_on(len: usize, away: Duration) -> Table {
		let address = test_server_with(Limits {
			frames_per_second: 100_000,
			away_time: away,
			..Limits::default()
		});
		let id = |digit: &str| digit.repeat(32);
		let mut host = Host::online(&address, &id("a"), &Room::default()).unwrap();
		until(|| {
			assert!(host.poll().is_none());
			(!host.code.is_empty()).then_some(())
		});
		let mut join = Join::online(&address, &host.code, &id("b"), "").unwrap();
		let (mut mine, mut theirs) = (None, None);
		until(|| {
			mine = mine.take().or_else(|| host.poll());
			theirs = theirs.take().or_else(|| join.poll());
			(mine.is_some() && theirs.is_some()).then_some(())
		});
		Table {
			peer: Peer::new(mine.unwrap().unwrap(), "Bo".into(), ME, SEED),
			game: at(len),
			other: theirs.unwrap().unwrap(),
		}
	}

	fn table(len: usize) -> Table {
		table_on(len, Duration::from_secs(60))
	}

	fn named(heard: &Heard<LanternDuel>) -> String {
		match heard {
			Heard::Nothing => "nothing".into(),
			Heard::Said => "said".into(),
			Heard::Choice { at, .. } => format!("choice {at}"),
			Heard::Conceded { at, .. } => format!("conceded {at}"),
			Heard::Back(to) => format!("back {to}"),
			Heard::CaughtUp { seat } => format!("caught up {seat}"),
		}
	}

	impl Table {
		fn hears(&mut self) -> String {
			named(&self.peer.hears(&mut self.game, || Some(new())))
		}

		/// The other program says `words`: what this one made of them, until the last was
		/// read or the link went.
		fn told(&mut self, words: Vec<Word<Choice>>) -> Vec<String> {
			self.peer.chat = Chat::default();
			for word in words {
				self.other.send(&Said::Word(word));
			}
			self.other.send(&Said::Word(chat(LAST)));
			let mut heard = Vec::new();
			until(|| {
				let said = self.hears();
				let ended = self.peer.chat.lines.iter().any(|line| line.text == LAST);
				if !ended && said != "nothing" {
					heard.push(said);
				}
				(ended || !self.peer.linked()).then_some(())
			});
			heard
		}

		/// What this program said until now.
		fn answers(&mut self) -> Vec<Word<Choice>> {
			self.peer.say(LAST);
			let mut said = Vec::new();
			until(|| {
				// What is late goes out as the link is listened to.
				let late = self.peer.link()?.poll();
				assert!(late.is_none(), "{late:?}");
				let Said::Word(word) = self.other.poll()? else {
					return None;
				};
				let last = word == chat(LAST);
				if !last {
					said.push(word);
				}
				last.then_some(())
			});
			said
		}

		/// This side comes back on a new line, and its first word is where its game is.
		fn comes_back(&mut self) {
			self.other.send_raw(r#"{"resume":0,"e":5}"#);
			until(|| (self.hears() == "said").then_some(()));
			assert!(self.peer.pace == Pace::Syncing);
			let len = self.game.journal().len();
			let said = self.answers();
			assert!(
				matches!(said[..], [Word::Sync { game: SEED, len: told, .. }] if told == len),
				"{said:?}"
			);
		}

		/// The game stopped for `why`, still at `len` entries, and nobody won it.
		fn stopped(&mut self, why: &str, len: usize) {
			assert!(!self.peer.linked() && self.peer.waits());
			assert!(!over(&self.game));
			assert_eq!(self.game.journal().len(), len, "{why}");
			let Some(Stop::Apart(said)) = self.peer.stop.as_ref() else {
				panic!("{:?}", self.peer.stop.as_ref());
			};
			assert!(said.contains(why), "{said}");
			let held = self.peer.held_up().unwrap();
			assert!(held.contains("no longer the same"), "{held}");
			until(|| {
				while self.other.poll().is_some() {}
				self.other.lost.is_some().then_some(())
			});
			assert!(self.other.went_apart() && !self.other.other_left());
		}
	}

	fn history(game: &Game, from: usize, to: usize, hash: Option<u64>) -> Word<Choice> {
		let entries = game.journal()[from..to].to_vec();
		Word::History {
			from,
			entries,
			hash,
		}
	}

	fn chat(text: &str) -> Word<Choice> {
		Word::Chat { text: text.into() }
	}

	// ============
	//  Choices

	#[test]
	fn their_choice_is_played_where_it_was_made() {
		let here = asks(THEM, 0);
		let mut table = table(here);
		let word = Word::Choice {
			at: here,
			choice: choice(here),
			hash: at(here + 1).state_hash(),
		};
		assert_eq!(table.told(vec![word]), [format!("choice {here}")]);
		assert_eq!(table.game.state_hash(), at(here + 1).state_hash());
		assert_eq!(table.peer.held_up(), None);
	}

	#[test]
	fn a_choice_that_does_not_fit_stops_the_game() {
		let (theirs, mine) = (asks(THEM, 0), asks(ME, 0));
		let after = |here: usize| at(here + 1).state_hash();
		for (here, place, hash, why, left) in [
			(theirs, theirs + 1, after(theirs), "arrived at step", theirs),
			(theirs, theirs, after(theirs) ^ 1, "differ", theirs + 1),
			// Said to be made by them, where this player answers.
			(mine, mine, after(mine), "", mine),
		] {
			let mut table = table(here);
			let word = Word::Choice {
				at: place,
				choice: choice(here),
				hash,
			};
			assert_eq!(table.told(vec![word]), ["said"]);
			table.stopped(why, left);
			assert_eq!(table.hears(), "nothing");
		}
	}

	#[test]
	fn a_choice_is_not_heard_while_the_games_are_compared() {
		let here = asks(THEM, 0);
		let mut table = table(here);
		table.comes_back();
		let word = Word::Choice {
			at: here,
			choice: choice(here),
			hash: at(here + 1).state_hash(),
		};
		assert!(table.told(vec![word]).is_empty());
		assert_eq!(table.game.journal().len(), here);
		assert!(table.peer.waits() && table.peer.linked());
	}

	// ============
	//  Undo

	#[test]
	fn an_undo_is_asked_and_answered() {
		let mut table = table(10);
		assert!(!table.peer.ask_undo(&table.game, 10), "nothing there yet");
		assert!(table.peer.ask_undo(&table.game, 7));
		assert!(!table.peer.ask_undo(&table.game, 7), "asked once");
		assert!(table.peer.waits() && table.peer.held_up().is_some());
		assert_eq!(table.answers(), [Word::UndoAsk { to: 7, at: 10 }]);
		let answer = |yes, to, hash| Word::UndoAnswer { yes, to, hash };
		assert_eq!(table.told(vec![answer(false, 7, 0)]), ["said"]);
		assert!(table.peer.news().unwrap().contains("Bo said no"));
		assert_eq!((table.peer.news(), table.peer.waits()), (None, false));
		assert!(table.peer.ask_undo(&table.game, 7));
		let went = table.told(vec![answer(true, 7, at(7).state_hash())]);
		assert_eq!(went, ["back 7"]);
		assert_eq!(table.game.journal().len(), 7);
		// The other way.
		table.answers();
		let heard = table.told(vec![Word::UndoAsk { to: 5, at: 7 }]);
		assert_eq!(
			(heard, table.peer.undo_asked()),
			(vec!["said".into()], Some(5))
		);
		assert!(table.peer.answer_undo(&mut table.game, true));
		let hash = at(5).state_hash();
		assert_eq!(table.answers(), [answer(true, 5, hash)]);
		assert_eq!(table.game.state_hash(), hash);
	}

	/// An answer to another question than the one asked, or to none, moves nothing.
	#[test]
	fn an_undo_nobody_asked_is_not_made() {
		let mut table = table(10);
		let yes = |to| Word::UndoAnswer {
			yes: true,
			to,
			hash: at(to).state_hash(),
		};
		assert!(table.told(vec![yes(4)]).is_empty());
		assert!(table.peer.ask_undo(&table.game, 7));
		assert!(table.told(vec![yes(4)]).is_empty());
		assert_eq!(table.game.journal().len(), 10);
		assert!(table.peer.linked() && table.peer.waits());
	}

	#[test]
	fn an_undo_that_leaves_another_game_stops_it() {
		let mut table = table(10);
		assert!(table.peer.ask_undo(&table.game, 7));
		let yes = Word::UndoAnswer {
			yes: true,
			to: 7,
			hash: 1,
		};
		assert_eq!(table.told(vec![yes]), ["said"]);
		table.stopped("the undo left", 7);
	}

	/// Questions that fit no step this game showed are told no, a few times, and none is kept;
	/// neither is a second one, nor one asked while the games are compared.
	#[test]
	fn an_undo_question_that_does_not_fit_is_refused() {
		let ask = |to, at| Word::UndoAsk { to, at };
		let no = |to| Word::UndoAnswer {
			yes: false,
			to,
			hash: 0,
		};
		for strange in [ask(10, 10), ask(usize::MAX, 10), ask(4, 9), ask(4, 11)] {
			let Word::UndoAsk { to, .. } = strange else {
				panic!("a question");
			};
			let mut table = table(10);
			assert!(table.told(vec![strange.clone(); 40]).is_empty());
			assert_eq!(table.peer.undo_asked(), None);
			let refused = vec![no(to); usize::from(lockstep::REFUSALS)];
			assert_eq!(table.answers(), refused);
		}
		let mut table = table(10);
		assert_eq!(table.told(vec![ask(6, 10), ask(4, 10)]), ["said"]);
		assert_eq!(table.peer.undo_asked(), Some(6));
		assert_eq!(table.answers(), [no(4)]);
		table.comes_back();
		assert_eq!(table.peer.undo_asked(), None, "forgotten");
		assert!(table.told(vec![ask(6, 10)]).is_empty());
		assert_eq!(table.answers(), [no(6)]);
	}

	/// A yes to a step this game can't go back to is told as a no.
	#[test]
	fn an_undo_that_can_not_be_made_is_answered_no() {
		let mut table = table(10);
		table.peer.ask = Some(UndoAsk::Theirs { to: usize::MAX });
		assert!(!table.peer.answer_undo(&mut table.game, true));
		let said = table.answers();
		assert!(
			matches!(said[..], [Word::UndoAnswer { yes: false, .. }]),
			"{said:?}"
		);
		assert_eq!(table.game.journal().len(), 10);
		assert!(!table.peer.answer_undo(&mut table.game, true), "asked once");
		assert!(table.answers().is_empty());
	}

	// ============
	//  Chat, and what is no word of a game

	#[test]
	fn what_they_say_is_read_as_a_strangers() {
		let mut table = table(4);
		let heard = table.told(vec![chat("\u{202E}\u{7} "), chat("hi\u{202E}")]);
		assert_eq!(heard, ["said"]);
		assert_eq!(
			(table.peer.chat.unread, table.peer.chat.lines.len()),
			(2, 2)
		);
		assert_eq!(table.peer.chat.lines[0].text, "hi");
		table.other.send(&Said::Own { number: 7 });
		assert!(table.told(Vec::new()).is_empty(), "not of this time");
	}

	// ============
	//  The two games compared

	#[test]
	fn a_game_behind_is_sent_what_it_lacks() {
		let mut table = table(20);
		table.comes_back();
		let behind = Word::Sync {
			game: SEED,
			len: 12,
			hash: at(12).state_hash(),
		};
		assert_eq!(table.told(vec![behind]), ["said"]);
		assert_eq!(
			table.answers(),
			[history(&at(20), 12, 20, Some(at(20).state_hash()))]
		);
		assert!(!table.peer.waits());
	}

	#[test]
	fn a_game_ahead_is_caught_up_with() {
		let here = asks(THEM, 0);
		let mut table = table(here);
		table.comes_back();
		let ahead = at(here + 1);
		let hash = ahead.state_hash();
		let words = vec![
			Word::Sync {
				game: SEED,
				len: here + 1,
				hash,
			},
			history(&ahead, here, here, None),
			history(&ahead, here, here + 1, Some(hash)),
		];
		assert_eq!(table.told(words), ["caught up false"]);
		assert_eq!(table.game.state_hash(), hash);
		assert!(!table.peer.waits() && table.answers().is_empty());
	}

	/// A place nobody asked for is not answered.
	#[test]
	fn a_place_nobody_asked_is_not_answered() {
		let mut table = table(20);
		let sync = Word::Sync {
			game: SEED,
			len: 0,
			hash: new().state_hash(),
		};
		assert!(table.told(vec![sync]).is_empty());
		assert!(table.answers().is_empty() && !table.peer.waits());
	}

	#[test]
	fn a_place_in_another_game_stops_this_one() {
		for (game, len, hash, why) in [
			(SEED + 1, 0, 0, "another game"),
			// A past this game never had, and another game of its length.
			(SEED, 12, 1, "differ"),
			(SEED, 20, 1, "differ"),
		] {
			let mut table = table(20);
			table.comes_back();
			assert_eq!(table.told(vec![Word::Sync { game, len, hash }]), ["said"]);
			table.stopped(why, 20);
		}
	}

	/// What a changed program could make of a catch-up: one that was not asked, one that says
	/// what this player chose, one that goes on without end, one from elsewhere, one that leads
	/// to another game.
	#[test]
	fn a_strange_catch_up_stops_the_game() {
		let mut table = self::table(20);
		assert_eq!(table.told(vec![history(&at(20), 0, 1, None)]), ["said"]);
		table.stopped("not asked", 20);

		let (theirs, mine) = (asks(THEM, 0), asks(ME, 0));
		// Too long for the server too: taken as it would be read.
		let mut table = self::table(theirs);
		table.comes_back();
		let endless = Word::History {
			from: theirs,
			entries: vec![JournalEntry::Concede { player: THEM }; lockstep::ENTRIES + 1],
			hash: None,
		};
		let heard = table.peer.takes(endless, &mut table.game, || None);
		assert_eq!(named(&heard), "said");
		table.stopped("longer than any game", theirs);

		for (here, word, why, left) in [
			(
				mine,
				history(&at(mine + 1), mine, mine + 1, None),
				"choices of yours",
				mine,
			),
			(
				theirs,
				history(&at(theirs + 1), theirs + 1, theirs + 1, None),
				"not asked",
				theirs,
			),
			(
				theirs,
				history(&at(theirs + 1), theirs, theirs + 1, Some(1)),
				"differ",
				theirs + 1,
			),
		] {
			let mut table = self::table(here);
			table.comes_back();
			assert_eq!(table.told(vec![word]), ["said"]);
			table.stopped(why, left);
		}
	}

	/// Only who takes a seat in the other one's game is told their own choices, and once.
	#[test]
	fn a_seat_taken_is_told_its_own_choices() {
		let here = asks(ME, 0) + 1;
		let mut table = table(0);
		table.peer.take_seat(&table.game);
		assert!(matches!(table.answers()[..], [Word::Sync { len: 0, .. }]));
		let hash = at(here).state_hash();
		let heard = table.told(vec![history(&at(here), 0, here, Some(hash))]);
		assert_eq!(heard, ["caught up true"]);
		assert_eq!(table.game.state_hash(), hash);
		// On a new line it is a player as any other.
		let next = asks(ME, here);
		let mut table = Table {
			game: at(next),
			..table
		};
		table.comes_back();
		let heard = table.told(vec![history(&at(next + 1), next, next + 1, None)]);
		assert_eq!(heard, ["said"]);
		table.stopped("choices of yours", next);
	}

	/// The host of a seat plays nothing until the other one said where their game is, and
	/// answers even when there is nothing to send.
	#[test]
	fn a_seat_waits_for_who_takes_it() {
		let mut table = table(0);
		table.peer.pace = Pace::Seating;
		assert!(table.peer.waits() && table.peer.held_up().unwrap().contains("Bo"));
		let hash = new().state_hash();
		assert!(table.told(vec![history(&new(), 0, 0, None)]) == ["said"]);
		table.stopped("not asked", 0);

		let mut table = self::table(0);
		table.peer.pace = Pace::Seating;
		let sync = Word::Sync {
			game: SEED,
			len: 0,
			hash,
		};
		assert_eq!(table.told(vec![sync]), ["said"]);
		assert_eq!(table.answers(), [history(&new(), 0, 0, Some(hash))]);
		assert!(!table.peer.waits());
	}

	// ============
	//  The end

	#[test]
	fn who_gives_up_or_leaves_loses() {
		let won = |table: &Table| table.game.state().over == Some(ME);
		let mut given = table(10);
		given.peer.ask_undo(&given.game, 7);
		assert_eq!(given.told(vec![Word::Concede]), ["conceded 10"]);
		assert!(won(&given) && given.peer.linked());
		assert_eq!(given.peer.held_up(), None, "the undo went with it");

		let Table {
			mut peer,
			mut game,
			other,
		} = table(10);
		drop(other);
		until(|| {
			let heard = peer.hears(&mut game, || Some(new()));
			matches!(heard, Heard::Conceded { at: 10, .. }).then_some(())
		});
		assert_eq!(game.state().over, Some(ME));
		assert!(!peer.linked() && peer.news().unwrap().contains("you win"));
		assert_eq!(peer.stop, None);
	}

	/// This side's connection is gone for good: nobody wins, and nothing is played.
	#[test]
	fn a_connection_lost_for_good_stops_the_game() {
		for back in [false, true] {
			let mut table = table_on(10, Duration::from_millis(200));
			if back {
				table.comes_back();
			}
			table.peer.link().unwrap().cut();
			std::thread::sleep(Duration::from_millis(1200));
			until(|| {
				table.hears();
				table.peer.stop.clone()
			});
			assert!(!over(&table.game) && table.peer.waits() && !table.peer.linked());
			let stop = table.peer.stop.as_ref().unwrap();
			assert_eq!(matches!(stop, Stop::NotBack(_)), back, "{stop:?}");
			assert!(table.peer.held_up().is_some());
		}
	}

	/// Once the game is over, only its end is told, to a game that lacks it.
	#[test]
	fn a_game_over_is_told_and_not_changed() {
		let end = finished();
		let (len, hash) = (end.journal().len(), end.state_hash());
		let mut table = table(0);
		table.game = finished();
		let sync = |game, len| Word::Sync { game, len, hash: 0 };
		let words = vec![
			Word::Concede,
			Word::UndoAsk {
				to: len - 1,
				at: len,
			},
			Word::UndoAnswer {
				yes: true,
				to: 0,
				hash,
			},
			history(&end, 0, 1, None),
			sync(SEED + 1, 0),
			sync(SEED, len),
		];
		assert!(table.told(words).is_empty());
		assert!(table.answers().is_empty() && table.peer.linked());
		assert_eq!(table.game.state_hash(), hash);
		table.peer.ask = Some(UndoAsk::Theirs { to: len - 1 });
		assert!(
			!table.peer.answer_undo(&mut table.game, true),
			"over is over"
		);
		table.answers();
		assert!(table.told(vec![sync(SEED, len - 1)]).is_empty());
		assert_eq!(table.answers(), [history(&end, len - 1, len, Some(hash))]);
	}
}
