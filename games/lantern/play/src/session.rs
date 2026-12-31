//! A game against a bot or a person, or one that is over, watched.

use std::sync::Arc;

use arbiter_x_kernel::search::Level;
use arbiter_x_kernel::{Engine, JournalEntry, Pending, PlayerId, Policy, Viewer};
use arbiter_x_kernel_lantern::bot::{EASY, HARD, bot};
use arbiter_x_kernel_lantern::cards::Tier;
use arbiter_x_kernel_lantern::{Choice, Decision, Event, LanternDuel, Setup, State, View, other};
use arbiter_x_play::replay;
use arbiter_x_play::thinker::{self, Ask, Brain, Replayed, Thinker, fitted, timed};
use arbiter_x_play::timeline::{Mark, MarkKind};
use arbiter_x_play::undo::Redo;

use crate::library::Library;
use crate::record::GameRecord;
use crate::words::{self, Line, Weight};

mod remote;

pub use remote::Heard;
use remote::Remote;

/// The bot's levels, the easiest first.
pub const LEVELS: [Level; 2] = [EASY, HARD];

/// Lines of the log kept.
const LOG_KEPT: usize = 1_000;

/// A finished game being watched.
pub type Replay = replay::Replay<Choice>;

/// What a game is dealt from: the seed says all of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Deal {
	/// The bot's level, by its place in [`LEVELS`].
	pub level: usize,
	pub seed: u64,
	/// The player's seat: the guest of a person has the second one.
	pub seat: PlayerId,
}

impl Deal {
	pub fn of(start: Start) -> Deal {
		Deal {
			level: start.level.min(LEVELS.len() - 1),
			seed: start.seed,
			seat: PlayerId(0),
		}
	}

	/// What a kept game was dealt from. A level that is gone is the first one.
	fn again(record: &GameRecord) -> Deal {
		let level = LEVELS.iter().position(|level| level.name == record.bot);
		Deal {
			level: level.unwrap_or(0),
			seed: record.seed,
			seat: PlayerId(record.seat.min(1)),
		}
	}
}

/// A new game with these cards.
pub(crate) fn dealt(rules: &LanternDuel, seed: u64, policy: Policy) -> Engine<LanternDuel> {
	match Engine::new(rules.clone(), Setup, seed, policy) {
		Ok(engine) => engine,
		Err(never) => match never {},
	}
}

/// How a game is started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Start {
	/// The bot's level, by its place in [`LEVELS`].
	pub level: usize,
	pub seed: u64,
}

/// A choice of the game: one to go back to, or one undo took back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
	/// Its place in the game.
	pub at: usize,
	pub label: String,
	/// The player gave it: a choice made for them is not a step.
	pub mine: bool,
	pub undone: bool,
	/// The turn it was made in, and whose turn it was.
	pub turn: u32,
	pub whose: PlayerId,
}

pub struct Session {
	pub library: Arc<Library>,
	pub deal: Deal,
	engine: Engine<LanternDuel>,
	/// None in a game with a person.
	bot: Option<Bot>,
	/// The name of the person who has the other seat.
	pub person: Option<String>,
	remote: Option<Remote>,
	/// The choices worth a step, the oldest first; those undo took back are past the
	/// journal's end, where they were.
	steps: Vec<Step>,
	redo: Redo<Choice>,
	/// Who goes first, and the log's lines of it and of the first turn, which begins before
	/// anything is answered.
	first: PlayerId,
	began: [Line; 2],
	/// What happened, each line with the choice it came from.
	log: Vec<(usize, Line)>,
	/// It is watched: nobody answers.
	pub replay: Option<Replay>,
}

/// A game as it travels to a browser's worker: its seed deals it.
type Script = thinker::Script<(), Choice>;

/// The bot of the other seat, thinking beside the program.
type Bot = Thinker<LanternDuel, Script>;

/// The bot of a game with `at` answers. Its worlds are its own: the game's seed tells nothing
/// of them.
fn thinker(library: &Library, deal: &Deal, at: usize) -> Bot {
	let level = LEVELS[deal.level];
	let seed = deal.seed ^ 0xb07 ^ at as u64;
	let rules = library.rules.clone();
	let make = move || Box::new(timed(bot(&rules, fitted(level), seed))) as _;
	Thinker::apart(make, level.name.into(), seed)
}

/// The bots of a browser's worker, which shares no memory with the page: a question's text in, an
/// answer's out ([`arbiter_x_play::thinker`]).
pub fn brain(library: &Library) -> impl FnMut(&str) -> String + use<> {
	let (cards, rules) = (library.rules.clone(), library.rules.clone());
	let deals = move |(): &(), seed: u64| Some(dealt(&cards, seed, Policy::solo()));
	let bots = move |label: &str, seed: u64| {
		let level = LEVELS.iter().find(|level| level.name == label)?;
		Some(Box::new(timed(bot(&rules, *level, seed))) as _)
	};
	let mut brain = Brain::new(Replayed::new(Box::new(deals), Box::new(bots)));
	move |question| brain.think(question)
}

impl Session {
	pub fn new(library: Arc<Library>, start: Start) -> Session {
		Session::with(library, Deal::of(start), Policy::solo())
	}

	/// The game of `deal` at its start.
	fn with(library: Arc<Library>, deal: Deal, policy: Policy) -> Session {
		let engine = dealt(&library.rules, deal.seed, policy);
		let first = engine.state().turn;
		let seat = deal.seat;
		Session {
			bot: Some(thinker(&library, &deal, 0)),
			person: None,
			remote: None,
			library,
			deal,
			engine,
			steps: Vec::new(),
			redo: Redo::default(),
			first,
			began: words::first(None, first == seat, first),
			log: Vec::new(),
			replay: None,
		}
	}

	/// The other seat is a person's, or the bot's.
	fn faces(&mut self, person: Option<String>) {
		self.began = words::first(person.as_deref(), self.first == self.me(), self.first);
		self.person = person;
	}

	/// The player's seat, and the other one.
	pub fn me(&self) -> PlayerId {
		self.deal.seat
	}

	pub fn them(&self) -> PlayerId {
		other(self.deal.seat)
	}

	/// Who goes first.
	pub fn first(&self) -> PlayerId {
		self.first
	}

	/// The kept game where it stood: against the bot, or with the person it was with, whose
	/// server is asked for the seat this player (`id`) left. One with a person who is out of
	/// reach goes on with a bot in their seat.
	pub fn take_up(
		library: Arc<Library>,
		record: &GameRecord,
		id: impl FnOnce() -> Result<String, String>,
	) -> Result<Session, String> {
		match &record.online {
			Some(kept) => Session::come_back(library, record, kept, &id()?),
			None => Session::take_up_alone(library, record),
		}
	}

	pub(crate) fn take_up_alone(
		library: Arc<Library>,
		record: &GameRecord,
	) -> Result<Session, String> {
		let mut session = Session::with(library, Deal::again(record), Policy::solo());
		session.plays_through(&record.journal)?;
		session.ask_again();
		Ok(session)
	}

	/// Plays a journal from the start.
	fn plays_through(&mut self, journal: &[JournalEntry<Choice>]) -> Result<(), String> {
		for (at, entry) in journal.iter().enumerate() {
			let done = match entry {
				JournalEntry::Choice { player, choice } => self.apply(*player, *choice),
				JournalEntry::Concede { player } => {
					let events = self.engine.concede(*player).ok();
					events.map(|events| self.told(at, &events))
				}
				_ => None,
			};
			done.ok_or_else(|| format!("it no longer plays from step {}", at + 1))?;
		}
		Ok(())
	}

	/// A finished game to watch, at its start. It is played once to its end, for its timeline.
	pub fn watch(library: Arc<Library>, record: &GameRecord) -> Result<Session, String> {
		let mut session = Session::with(library, Deal::again(record), replay::policy());
		session.bot = None;
		session.faces(record.person.clone());
		let mut marks = vec![Mark {
			at: 0,
			kind: MarkKind::Turn,
			mine: Some(session.first == session.me()),
			label: session.began[1].said.text.clone(),
		}];
		let mut replay = Replay::played(record.journal.clone(), Vec::new(), false);
		replay.at = 0;
		while let Some(events) = replay.forward(&mut session.engine)? {
			session.told(replay.at - 1, &events);
			session.mark(replay.at, &mut marks);
		}
		let ends_apart = session.state_hash() != record.state_hash;
		session.replay = Some(Replay::played(replay.journal, marks, ends_apart));
		session.seek(0)?;
		Ok(session)
	}

	/// What the timeline marks of the last choice played, after `at` of them.
	fn mark(&self, at: usize, marks: &mut Vec<Mark>) {
		let mut lost: Vec<String> = Vec::new();
		for (_, line) in self.log.iter().filter(|(of, _)| of + 1 == at) {
			let said = line.said.text.clone();
			let (kind, player) = match line.weight {
				Weight::Turn(player) => (MarkKind::Turn, player),
				Weight::Fight(player) => (MarkKind::Fight, player),
				Weight::Strong(player) => (MarkKind::Score, player),
				Weight::Won(player) => (MarkKind::End, player),
				Weight::Lost => {
					lost.push(said);
					continue;
				}
				_ => continue,
			};
			marks.push(Mark {
				at,
				kind,
				mine: Some(player == self.me()),
				label: said,
			});
		}
		if let Some(first) = lost.first() {
			marks.push(Mark {
				at,
				kind: MarkKind::Kill,
				mine: None,
				label: if lost.len() == 1 {
					first.clone()
				} else {
					format!("{} units died", lost.len())
				},
			});
		}
	}

	pub fn watched(&self) -> bool {
		self.replay.is_some()
	}

	/// The watched game goes to after `to` of its choices.
	pub fn seek(&mut self, to: usize) -> Result<(), String> {
		let Some(mut replay) = self.replay.take() else {
			return Ok(());
		};
		let went = self.go(&mut replay, to);
		self.replay = Some(replay);
		went
	}

	fn go(&mut self, replay: &mut Replay, to: usize) -> Result<(), String> {
		let to = to.min(replay.journal.len());
		if to < replay.at {
			let again = || Ok(dealt(&self.library.rules, self.deal.seed, replay::policy()));
			replay.back(&mut self.engine, to, again)?;
			let at = replay.at;
			self.log.retain(|(of, _)| *of < at);
		}
		while replay.at < to {
			let at = replay.at;
			let Some(events) = replay.forward(&mut self.engine)? else {
				break;
			};
			self.told(at, &events);
		}
		Ok(())
	}

	pub fn levels() -> &'static [Level] {
		&LEVELS
	}

	/// The bot's.
	pub fn level(&self) -> &'static Level {
		&LEVELS[self.deal.level]
	}

	pub fn rules(&self) -> &LanternDuel {
		self.engine.rules()
	}

	/// The whole game: what the player may not see is in it. A screen draws [`Session::view`].
	pub fn state(&self) -> &State {
		self.engine.state()
	}

	/// The game as the player sees it.
	pub fn view(&self) -> View {
		self.engine.view(Viewer::Player(self.me()))
	}

	/// What is asked now, and of whom.
	pub fn asked(&self) -> Option<(PlayerId, &Decision)> {
		match self.engine.pending() {
			Pending::Awaiting { player, decision } => Some((*player, decision)),
			Pending::GameOver { .. } => None,
		}
	}

	pub fn my_turn_to_answer(&self) -> bool {
		!self.watched()
			&& !self.waits()
			&& self.asked().is_some_and(|(player, _)| player == self.me())
	}

	pub fn over(&self) -> bool {
		self.asked().is_none()
	}

	/// How many answers were given.
	pub fn answers(&self) -> usize {
		self.engine.journal().len()
	}

	pub fn journal(&self) -> &[JournalEntry<Choice>] {
		self.engine.journal()
	}

	pub fn state_hash(&self) -> u64 {
		self.engine.state_hash()
	}

	/// What the rules let the player answer now.
	pub fn legal(&self) -> Vec<Choice> {
		if self.my_turn_to_answer() {
			self.engine.legal_choices(self.me())
		} else {
			Vec::new()
		}
	}

	/// The player's answer. What happened, as the player sees it; none when it is not legal.
	/// It is told to the person they play with.
	pub fn answer(&mut self, choice: Choice) -> Option<Vec<Event>> {
		if !self.my_turn_to_answer() {
			return None;
		}
		self.answering();
		let at = self.answers();
		let events = self.apply(self.me(), choice)?;
		self.sends(at, choice);
		Some(events)
	}

	/// The player gives the game up. What happened; none when it is over already.
	pub fn concede(&mut self) -> Option<Vec<Event>> {
		if self.watched() {
			return None;
		}
		let at = self.answers();
		let events = self.engine.concede(self.me()).ok()?;
		self.sends_concede();
		if let Some(bot) = &mut self.bot {
			bot.cancel();
		}
		self.redo.clear();
		self.steps.retain(|step| step.at < at);
		Some(self.told(at, &events))
	}

	fn apply(&mut self, player: PlayerId, choice: Choice) -> Option<Vec<Event>> {
		let at = self.answers();
		let label = (player == self.me()).then(|| words::step(self, choice));
		let (turn, whose) = (self.state().number, self.state().turn);
		let events = self.engine.apply(player, choice).ok()?;
		self.redo.follow(player, &choice);
		Some(self.took(at, player, &events, label, (turn, whose)))
	}

	/// The choice `at` of `player` was played in the turn `turn` of `whose`: its lines in the
	/// log, and its step.
	fn took(
		&mut self,
		at: usize,
		player: PlayerId,
		events: &[Event],
		label: Option<String>,
		(turn, whose): (u32, PlayerId),
	) -> Vec<Event> {
		let events = self.told(at, events);
		// The other one's is told by what it did; one that shows nothing is no step.
		let label = label.or_else(|| {
			let mut lines = self.log.iter().filter(|(of, _)| *of == at);
			let (_, line) = lines.find(|(_, line)| line.weight != Weight::Back)?;
			let said = match line.weight {
				Weight::Turn(_) => format!("{} ended the turn", words::who(self, player)),
				_ => line.said.text.clone(),
			};
			(player == self.them()).then_some(said)
		});
		let gone = self.redo.is_empty();
		(self.steps).retain(|step| step.at < at || step.at > at && !gone);
		if let Some(label) = label {
			let place = self.steps.partition_point(|step| step.at < at);
			let step = Step {
				at,
				label,
				mine: player == self.me(),
				undone: false,
				turn,
				whose,
			};
			self.steps.insert(place, step);
		}
		events
	}

	/// What happened at the choice `at` as the player sees it, told in the log.
	fn told(&mut self, at: usize, events: &[Event]) -> Vec<Event> {
		let events = self.engine.events_for(events, Viewer::Player(self.me()));
		let lines = words::events(self, &events);
		self.log.extend(lines.into_iter().map(|line| (at, line)));
		let extra = self.log.len().saturating_sub(LOG_KEPT);
		self.log.drain(..extra);
		events
	}

	/// What happened, the oldest line first: who goes first, then what was answered.
	pub fn log(&self) -> impl Iterator<Item = &Line> {
		self.began
			.iter()
			.chain(self.log.iter().map(|(_, line)| line))
	}

	// ==================
	// MARK: Undo
	// ==================

	/// The choices in reach of undo and those it took back, the newest first.
	pub fn steps(&self) -> Vec<Step> {
		if self.watched() {
			return Vec::new();
		}
		let range = self.engine.undo_range();
		let reached = self.steps.iter().rev();
		reached
			.filter(|step| step.at >= range.start)
			.map(|step| Step {
				undone: step.at >= range.end,
				..step.clone()
			})
			.collect()
	}

	/// The player's last choice, when undo can take it back: not once the game is over.
	fn last_given(&self) -> Option<usize> {
		let range = self.engine.undo_range();
		let mut given = self.steps.iter().rev().filter(|step| step.mine);
		let last = given.find(|step| range.contains(&step.at))?;
		(!self.over() && !self.watched()).then_some(last.at)
	}

	pub fn can_undo(&self) -> bool {
		self.last_given().is_some()
	}

	pub fn can_redo(&self) -> bool {
		self.remote.is_none() && !self.redo.is_empty()
	}

	/// The place of the player's last choice, for an undo to ask of a person.
	pub fn last_choice(&self) -> Option<usize> {
		self.last_given()
	}

	/// Back to the player's last choice. False when there is none to take back.
	pub fn undo(&mut self) -> bool {
		self.last_given().is_some_and(|at| self.go_back(at))
	}

	/// Back to before the choice `at`. False when it is not in reach.
	pub fn go_back(&mut self, at: usize) -> bool {
		let alone = !self.over() && !self.watched() && self.remote.is_none();
		if !alone || !self.engine.undo_range().contains(&at) || !self.takes_back(at) {
			return false;
		}
		self.ask_again();
		true
	}

	fn takes_back(&mut self, at: usize) -> bool {
		if self
			.redo
			.back(&mut self.engine, self.deal.seat, at)
			.is_err()
		{
			return false;
		}
		self.log.retain(|(of, _)| *of < at);
		self.log.push((at, words::taken_back()));
		true
	}

	/// Plays again the player's next choice and what followed it. False when undo took
	/// nothing back.
	pub fn redo(&mut self) -> bool {
		self.go_forward(self.answers())
	}

	/// Plays again what undo took back, the choice `to` with it, up to the player's next one.
	pub fn go_forward(&mut self, to: usize) -> bool {
		let from = self.answers();
		self.log
			.retain(|(of, line)| *of != from || line.weight != Weight::Back);
		loop {
			let at = self.answers();
			let mine = |step: &Step| step.at == at && step.mine;
			if at > to && self.steps.iter().any(mine) {
				break;
			}
			match self.redo.forward(&mut self.engine) {
				Ok(Some(events)) => self.told(at, &events),
				Ok(None) => break,
				Err(_) => {
					self.steps.retain(|step| step.at < at);
					break;
				}
			};
		}
		self.ask_again();
		self.answers() > from
	}

	/// The bot forgets what it was asked: a question is named by its place in the game, and
	/// that place has another one now.
	fn ask_again(&mut self) {
		if let Some(bot) = &mut self.bot {
			bot.cancel();
			self.bot = Some(thinker(
				&self.library,
				&self.deal,
				self.engine.journal().len(),
			));
		}
	}

	/// What a player of plain habits would answer: a stand-in for the player, where nobody
	/// plays (a screenshot, a test).
	pub fn habit(&self) -> Option<Choice> {
		let legal = self.legal();
		// The rules list what is played first, then the attacks, then the turn's end.
		let high = self.state().seat(self.me()).energy_max >= 4;
		let from = if high { Tier::High } else { Tier::Low };
		let draw = Choice::Draw { from };
		if legal.contains(&draw) {
			Some(draw)
		} else {
			legal.first().copied()
		}
	}

	/// The bot is asked as soon as it must answer, on its own thread, and its answer is taken
	/// when it is there and `now` says so (`wait`: stays until it is there). What happened.
	pub fn bot_answers(&mut self, now: bool, wait: bool) -> Option<Vec<Event>> {
		let them = self.them();
		if self.watched() || self.asked().is_none_or(|(player, _)| player != them) {
			return None;
		}
		let at = self.answers();
		let bot = self.bot.as_mut()?;
		if !bot.asked(at) {
			let script =
				(bot.wants_script()).then(|| Script::of(&self.engine, them, (), self.deal.seed));
			bot.ask(Ask::of(&self.engine, them, script));
		}
		if !now {
			return None;
		}
		let answer = bot.answer(at, wait)?;
		self.apply(them, answer.choice)
	}
}

#[cfg(test)]
pub(crate) mod tests;
