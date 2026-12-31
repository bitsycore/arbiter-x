//! A bot thinking off the drawing thread: a game's session asks it as soon as the bot must
//! answer and takes the answer when it is there, inside the delay the table waits anyway.
//! It knows no game: a game gives it its ruleset, its bots (`Decider`) and, for a browser,
//! how its games are told and played again (`Replay`).
//!
//! On the desktop and phones the bot has its own thread. A browser's page has one thread:
//! there the question goes to the page's worker (`post`), which holds a second copy of the
//! program and answers with a `Brain`. A worker shares no memory with the page, so the
//! question travels as the game's script (what the game says is enough to play it again),
//! which the brain plays again. Until the worker is there, or when it cannot answer, the bot
//! thinks where it is asked.
//!
//! A question taken back (an undo, a newer question) ends its search at once
//! (`Decider::stop_when`). A bot that stays silent is first told to answer with what it has,
//! then replaced by one that answers where it is asked.

use arbiter_x_kernel::search::{Evaluator, Level, Prior, SearchBot};
use arbiter_x_kernel::{Decider, Engine, JournalEntry, PlayerId, Ruleset, Sim, Viewer};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// How many bots a brain keeps (the two seats, and two more).
const BOTS_KEPT: usize = 4;

/// How long a bot apart may stay silent before it is told to answer with what it has; after
/// as long again, a bot here answers in its place.
const SILENT: std::time::Duration = std::time::Duration::from_secs(20);

/// What a bot's thread is told about the question it has, while it thinks.
#[cfg(not(target_arch = "wasm32"))]
mod told {
	/// Think.
	pub const GO: u8 = 0;
	/// Answer now, with what you have.
	pub const HURRY: u8 = 1;
	/// No answer is wanted.
	pub const DROP: u8 = 2;
}

/// Games the bot cannot tell from the real one, by seed (`Engine::imaginer`).
pub type Worlds<R> = Box<dyn Fn(u64) -> Option<Sim<R>> + Send>;

/// One question for the bot: `at` names it (the journal's length).
pub struct Ask<R: Ruleset, S> {
	pub at: usize,
	pub view: R::View,
	pub legal: Vec<R::Choice>,
	pub worlds: Worlds<R>,
	/// The same question for a bot that shares no memory with the table, when the thinker
	/// wants it (`Thinker::wants_script`).
	pub script: Option<S>,
}

impl<R, S> Ask<R, S>
where
	R: Ruleset + Send + Sync + 'static,
	R::State: Send,
	R::Decision: Send,
{
	/// What `player` is asked now in `game`: what that seat sees and may answer, and worlds
	/// it cannot tell from this one.
	pub fn of(game: &Engine<R>, player: PlayerId, script: Option<S>) -> Ask<R, S> {
		Ask {
			at: game.journal().len(),
			view: game.view(Viewer::Player(player)),
			legal: game.legal_choices(player),
			worlds: Box::new(game.imaginer(player)),
			script,
		}
	}
}

/// Why a bot gave its answer: what the table says of it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Said {
	/// The answer is the next step of a line chosen earlier, not a new search.
	pub planned: bool,
	/// What its line changes in the evaluation, by part.
	pub gains: Vec<(String, i32)>,
	/// The other answers it weighed.
	pub weighed: usize,
	pub nodes: u32,
}

pub struct Answer<C> {
	pub choice: C,
	/// Why, when the bot searched.
	pub why: Option<Said>,
}

/// What the bot answers to the question `question`.
struct Reply {
	question: u64,
	index: usize,
	why: Option<Said>,
}

fn answer<R: Ruleset, S>(bot: &mut dyn Decider<R>, question: u64, ask: &Ask<R, S>) -> Reply {
	let index = bot
		.decide_with(&ask.view, &ask.legal, &ask.worlds)
		.min(ask.legal.len().saturating_sub(1));
	Reply {
		question,
		index,
		why: bot.explain().map(|said| Said {
			planned: said.planned,
			gains: said
				.gains
				.iter()
				.map(|(part, gain)| (part.to_string(), *gain))
				.collect(),
			weighed: said.others.len(),
			nodes: said.nodes,
		}),
	}
}

/// The bot's thread: where its questions go, where its answers come from.
#[cfg(not(target_arch = "wasm32"))]
type Worker<R, S> = (
	std::sync::mpsc::Sender<(Told, u64, Ask<R, S>)>,
	std::sync::mpsc::Receiver<Reply>,
);

/// What the thread is told about one question (`told`).
#[cfg(not(target_arch = "wasm32"))]
type Told = std::sync::Arc<std::sync::atomic::AtomicU8>;

/// Makes the bot again, to answer here when its thread is gone or silent.
#[cfg(not(target_arch = "wasm32"))]
type Remake<R> = Box<dyn Fn() -> Box<dyn Decider<R>> + Send>;

/// A game where it stops: what its player sees, the legal answers and the games that player
/// cannot tell from it.
pub type Position<R> = (<R as Ruleset>::View, Vec<<R as Ruleset>::Choice>, Worlds<R>);

pub struct Thinker<R: Ruleset, S> {
	/// The question asked last, and its answers.
	asked: Option<(usize, Vec<R::Choice>)>,
	/// Its number: how many were asked. `at` alone does not tell it from one taken back as far
	/// in the game.
	question: u64,
	ready: Option<Reply>,
	/// A bot that answers where it is asked.
	here: Option<Box<dyn Decider<R>>>,
	#[cfg(not(target_arch = "wasm32"))]
	worker: Option<Worker<R, S>>,
	/// What the thread is told about the question it has.
	#[cfg(not(target_arch = "wasm32"))]
	told: Option<Told>,
	#[cfg(not(target_arch = "wasm32"))]
	remake: Option<Remake<R>>,
	/// When the question a bot apart has was asked.
	since: Option<crate::time::Instant>,
	/// In a browser, for a bot that thinks apart: its name for the page's worker, and the
	/// bot the worker makes for it (its kind in words, its seed).
	#[cfg(target_arch = "wasm32")]
	far: Option<(u32, String, u64)>,
	/// The question the worker has, kept to answer it here if the worker cannot.
	#[cfg(target_arch = "wasm32")]
	waiting: Option<Ask<R, S>>,
}

impl<R, S> Thinker<R, S>
where
	R: Ruleset + 'static,
	R::View: Send,
	R::Choice: Send,
	S: Serialize + Send + 'static,
{
	/// A bot that answers where it is asked, at once (one that does not search).
	pub fn here(bot: Box<dyn Decider<R>>) -> Thinker<R, S> {
		Thinker {
			asked: None,
			question: 0,
			ready: None,
			here: Some(bot),
			#[cfg(not(target_arch = "wasm32"))]
			worker: None,
			#[cfg(not(target_arch = "wasm32"))]
			told: None,
			#[cfg(not(target_arch = "wasm32"))]
			remake: None,
			since: None,
			#[cfg(target_arch = "wasm32")]
			far: None,
			#[cfg(target_arch = "wasm32")]
			waiting: None,
		}
	}

	/// A bot that thinks apart from the drawing: `make` makes it, on a thread of its own
	/// (here, when the system gives no thread). In a browser it is the page's worker that
	/// answers, as the bot it makes from `label` and `seed` (`Replay::bot`); `make`'s bot
	/// answers until the worker is there, and when it cannot.
	pub fn apart(
		make: impl FnOnce() -> Box<dyn Decider<R>> + Send + Clone + 'static,
		label: String,
		seed: u64,
	) -> Thinker<R, S> {
		#[cfg(target_arch = "wasm32")]
		{
			let mut thinker = Thinker::here(make());
			thinker.far = Some((post::name(), label, seed));
			thinker
		}
		#[cfg(not(target_arch = "wasm32"))]
		{
			let _ = (label, seed);
			use std::sync::atomic::Ordering;
			let (asks, inbox) = std::sync::mpsc::channel::<(Told, u64, Ask<R, S>)>();
			let (outbox, replies) = std::sync::mpsc::channel();
			let made = make.clone();
			let spawned = std::thread::Builder::new()
				.name("bot".into())
				.spawn(move || {
					let mut bot = made();
					while let Ok((told, question, ask)) = inbox.recv() {
						if told.load(Ordering::Relaxed) == told::DROP {
							continue;
						}
						bot.stop_when(std::sync::Arc::new(move || {
							told.load(Ordering::Relaxed) != told::GO
						}));
						if outbox.send(answer(bot.as_mut(), question, &ask)).is_err() {
							break;
						}
					}
				});
			match spawned {
				Ok(_) => Thinker {
					asked: None,
					question: 0,
					ready: None,
					here: None,
					worker: Some((asks, replies)),
					told: None,
					remake: Some(Box::new(move || make.clone()())),
					since: None,
				},
				Err(_) => Thinker::here(make()),
			}
		}
	}

	/// True when the question named `at` was asked (its answer may not be there yet).
	pub fn asked(&self, at: usize) -> bool {
		self.asked.as_ref().is_some_and(|(asked, _)| *asked == at)
	}

	/// Whether a question should come with the game's script: the bot that will answer it
	/// shares no memory with the table (a browser's worker).
	pub fn wants_script(&self) -> bool {
		#[cfg(target_arch = "wasm32")]
		{
			self.far.is_some() && post::on()
		}
		#[cfg(not(target_arch = "wasm32"))]
		false
	}

	/// The question asked is taken back (an undo): no answer is wanted, and a bot that
	/// thinks apart stops its search.
	pub fn cancel(&mut self) {
		self.asked = None;
		self.ready = None;
		self.since = None;
		#[cfg(not(target_arch = "wasm32"))]
		if let Some(told) = self.told.take() {
			told.store(told::DROP, std::sync::atomic::Ordering::Relaxed);
		}
		#[cfg(target_arch = "wasm32")]
		{
			self.waiting = None;
		}
	}

	/// The bot's thread is gone or silent: from now on a bot here answers, and the question
	/// is asked again.
	#[cfg(not(target_arch = "wasm32"))]
	fn replace(&mut self) {
		self.cancel();
		self.worker = None;
		if let Some(remake) = &self.remake {
			self.here = Some(remake());
		}
	}

	pub fn ask(&mut self, ask: Ask<R, S>) {
		self.cancel();
		self.asked = Some((ask.at, ask.legal.clone()));
		self.question += 1;
		#[cfg(target_arch = "wasm32")]
		let Some(ask) = self.send(ask) else {
			return;
		};
		if let Some(bot) = &mut self.here {
			self.ready = Some(answer(bot.as_mut(), self.question, &ask));
			return;
		}
		#[cfg(not(target_arch = "wasm32"))]
		if let Some((asks, _)) = &self.worker {
			let told = Told::default();
			self.told = Some(told.clone());
			self.since = Some(crate::time::Instant::now());
			if asks.send((told, self.question, ask)).is_err() {
				self.replace();
			}
		}
	}

	/// Hands the question to the page's worker when there is one and the question has its
	/// script; else gives it back, to be answered here.
	#[cfg(target_arch = "wasm32")]
	fn send(&mut self, mut ask: Ask<R, S>) -> Option<Ask<R, S>> {
		self.waiting = None;
		let Some((name, bot, seed)) = &self.far else {
			return Some(ask);
		};
		if !post::on() {
			return Some(ask);
		}
		let Some(game) = ask.script.take() else {
			return Some(ask);
		};
		post::ask(&Question {
			thinker: *name,
			bot: bot.clone(),
			bot_seed: *seed,
			at: ask.at,
			question: self.question,
			game,
		});
		self.waiting = Some(ask);
		self.since = Some(crate::time::Instant::now());
		None
	}

	/// Takes the worker's answer to the question it has; when it could not answer (a game it
	/// cannot play again, other cards) or is gone, the bot here answers.
	#[cfg(target_arch = "wasm32")]
	fn receive(&mut self, at: usize) {
		let Some((name, ..)) = &self.far else {
			return;
		};
		if self.waiting.as_ref().is_none_or(|ask| ask.at != at) {
			return;
		}
		let question = self.question;
		match post::verdict(*name, question) {
			Some(Some((index, why))) => {
				self.waiting = None;
				self.ready = Some(Reply {
					question,
					index,
					why,
				});
			}
			// A worker that stays silent no longer holds the game.
			None if post::on() && self.since.is_none_or(|since| since.elapsed() < SILENT) => {}
			_ => {
				if let (Some(ask), Some(bot)) = (self.waiting.take(), &mut self.here) {
					self.ready = Some(answer(bot.as_mut(), question, &ask));
				}
			}
		}
	}

	/// The answer to the question named `at`, once it is there; `wait` stays until it is.
	pub fn answer(&mut self, at: usize, wait: bool) -> Option<Answer<R::Choice>> {
		if !self.asked(at) {
			return None;
		}
		let question = self.question;
		#[cfg(not(target_arch = "wasm32"))]
		if let Some((_, replies)) = &self.worker {
			use std::sync::mpsc::{RecvTimeoutError, TryRecvError};
			// Answers to older questions are dropped.
			let mut gone = false;
			while self
				.ready
				.as_ref()
				.is_none_or(|reply| reply.question != question)
			{
				let next = if wait {
					replies.recv_timeout(SILENT).map_err(|error| {
						gone = error == RecvTimeoutError::Disconnected;
					})
				} else {
					replies.try_recv().map_err(|error| {
						gone = error == TryRecvError::Disconnected;
					})
				};
				match next {
					Ok(reply) => self.ready = Some(reply),
					Err(()) => break,
				}
			}
			if self
				.ready
				.as_ref()
				.is_none_or(|reply| reply.question != question)
			{
				let silent = self.since.map_or(SILENT * 2, |since| since.elapsed());
				if gone || silent >= SILENT * 2 {
					self.replace();
					return None;
				}
				// Silent for long: it answers with what it has.
				if silent >= SILENT
					&& let Some(told) = &self.told
				{
					told.store(told::HURRY, std::sync::atomic::Ordering::Relaxed);
				}
			}
		}
		// A page cannot wait for its worker: the answer is taken on a later frame.
		#[cfg(target_arch = "wasm32")]
		{
			let _ = wait;
			self.receive(at);
		}
		let reply = self.ready.take_if(|reply| reply.question == question)?;
		let (_, legal) = self.asked.take()?;
		self.since = None;
		Some(Answer {
			choice: legal
				.get(reply.index.min(legal.len().saturating_sub(1)))?
				.clone(),
			why: reply.why,
		})
	}
}

/// A thinker let go (a game left, an undo that starts its bot over): its thread stops the
/// search it is in.
impl<R: Ruleset, S> Drop for Thinker<R, S> {
	fn drop(&mut self) {
		#[cfg(not(target_arch = "wasm32"))]
		if let Some(told) = self.told.take() {
			told.store(told::DROP, std::sync::atomic::Ordering::Relaxed);
		}
	}
}

// ==================
// MARK: A bot elsewhere
// ==================

/// A question as it travels: which thinker asks, the bot to answer as, and the game.
#[derive(Serialize, Deserialize)]
struct Question<S> {
	thinker: u32,
	/// The bot's kind, in the game's words.
	bot: String,
	bot_seed: u64,
	at: usize,
	/// Its number among the thinker's.
	#[serde(default)]
	question: u64,
	game: S,
}

/// The answer as it travels back: the place of the answer among the legal ones and why, or
/// none when the question could not be answered there.
#[derive(Serialize, Deserialize)]
struct Verdict {
	thinker: u32,
	at: usize,
	#[serde(default)]
	question: u64,
	answer: Option<(usize, Option<Said>)>,
}

/// A question as text: what a `Thinker` sends in a browser (a game's tests of its `Replay`).
pub fn question_text<S: Serialize>(
	thinker: u32,
	bot: &str,
	seed: u64,
	at: usize,
	game: S,
) -> String {
	serde_json::to_string(&Question {
		thinker,
		bot: bot.to_string(),
		bot_seed: seed,
		at,
		question: 0,
		game,
	})
	.unwrap_or_default()
}

/// The place of the answer a verdict (as text) gives, if it gives one.
pub fn verdict_index(text: &str) -> Option<usize> {
	let verdict: Verdict = serde_json::from_str(text).ok()?;
	verdict.answer.map(|(index, _)| index)
}

/// What a game gives a place that shares no memory with its table: how a question's game is
/// played again there, and the bot a thinker named.
pub trait Replay<R: Ruleset> {
	/// A game as it travels: enough to play it again, and the seat that must answer.
	type Script: DeserializeOwned;

	/// The game `script` tells, where it stops. None when it cannot be played here, ends
	/// elsewhere or asks nothing.
	fn position(&mut self, script: &Self::Script) -> Option<Position<R>>;

	/// The bot a thinker named `label` (`Thinker::apart`), with its seed.
	fn bot(&self, label: &str, seed: u64) -> Option<Box<dyn Decider<R>>>;
}

/// The bots of a place that shares no memory with the table (a browser's worker): it plays
/// each question's game again from its script and answers as the thinker's own bot would.
pub struct Brain<R: Ruleset, P: Replay<R>> {
	replay: P,
	/// A bot for each thinker that asked, the oldest first.
	bots: Vec<(u32, Box<dyn Decider<R>>)>,
}

impl<R: Ruleset, P: Replay<R>> Brain<R, P> {
	pub fn new(replay: P) -> Brain<R, P> {
		Brain {
			replay,
			bots: Vec::new(),
		}
	}

	/// Answers a question (text, as `Thinker` sends it) with a verdict (text); nothing for
	/// text that is no question.
	pub fn think(&mut self, question: &str) -> String {
		let Ok(question) = serde_json::from_str::<Question<P::Script>>(question) else {
			return String::new();
		};
		let verdict = Verdict {
			thinker: question.thinker,
			at: question.at,
			question: question.question,
			answer: self.answer(&question),
		};
		serde_json::to_string(&verdict).unwrap_or_default()
	}

	fn answer(&mut self, question: &Question<P::Script>) -> Option<(usize, Option<Said>)> {
		let (view, legal, worlds) = self.replay.position(&question.game)?;
		if legal.is_empty() {
			return None;
		}
		let ask = Ask::<R, ()> {
			at: question.at,
			view,
			legal,
			worlds,
			script: None,
		};
		if !self.bots.iter().any(|(name, _)| *name == question.thinker) {
			let bot = self.replay.bot(&question.bot, question.bot_seed)?;
			if self.bots.len() >= BOTS_KEPT {
				self.bots.remove(0);
			}
			self.bots.push((question.thinker, bot));
		}
		let (_, bot) = self
			.bots
			.iter_mut()
			.find(|(name, _)| *name == question.thinker)?;
		let reply = answer(bot.as_mut(), question.question, &ask);
		Some((reply.index, reply.why))
	}
}

// ==================
// MARK: A game as it travels
// ==================

/// A game as what it was dealt from (`setup`) and every input so far, and the seat that must
/// answer: played again, it is the game the question is about (`hash` tells that it is).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Script<S, C> {
	pub player: PlayerId,
	pub setup: S,
	pub seed: u64,
	pub journal: Vec<JournalEntry<C>>,
	pub hash: u64,
}

impl<S, C> Script<S, C> {
	/// `game`, dealt from `setup` with `seed`, as `player` is asked in it now.
	pub fn of<R: Ruleset<Choice = C>>(
		game: &Engine<R>,
		player: PlayerId,
		setup: S,
		seed: u64,
	) -> Script<S, C>
	where
		C: Clone,
	{
		Script {
			player,
			setup,
			seed,
			journal: game.journal().to_vec(),
			hash: game.state_hash(),
		}
	}
}

/// Deals a game from what its script says.
pub type Deals<R, S> = Box<dyn Fn(&S, u64) -> Option<Engine<R>>>;

/// Makes the bot a thinker named (`Thinker::apart`), with its seed.
pub type Bots<R> = Box<dyn Fn(&str, u64) -> Option<Box<dyn Decider<R>>>>;

/// Games played again from their scripts: each question's goes on from the one before when that
/// one is its start.
pub struct Replayed<R: Ruleset, S> {
	deals: Deals<R, S>,
	bots: Bots<R>,
	/// The game of the last question, with what made it.
	game: Option<(S, u64, Engine<R>)>,
}

impl<R: Ruleset, S> Replayed<R, S> {
	pub fn new(deals: Deals<R, S>, bots: Bots<R>) -> Replayed<R, S> {
		Replayed {
			deals,
			bots,
			game: None,
		}
	}
}

impl<R, S> Replayed<R, S>
where
	R: Ruleset,
	S: Clone + PartialEq,
{
	/// The game the script tells, played to its end: the one kept when the script goes on
	/// from it, else a new one. None when it cannot be played here, or ends elsewhere.
	fn caught_up(&mut self, script: &Script<S, R::Choice>) -> Option<&Engine<R>> {
		let goes_on = self.game.as_ref().is_some_and(|(setup, seed, game)| {
			*setup == script.setup
				&& *seed == script.seed
				&& script.journal.starts_with(game.journal())
		});
		if !goes_on {
			let game = (self.deals)(&script.setup, script.seed)?;
			self.game = Some((script.setup.clone(), script.seed, game));
		}
		let (_, _, game) = self.game.as_mut()?;
		let done = game.journal().len();
		for entry in &script.journal[done..] {
			crate::journal::apply(game, entry).ok()?;
		}
		(game.state_hash() == script.hash).then_some(&*game)
	}
}

impl<R, S> Replay<R> for Replayed<R, S>
where
	R: Ruleset + Send + Sync,
	R::State: Send,
	R::Decision: Send,
	R::Choice: DeserializeOwned,
	S: Clone + PartialEq + DeserializeOwned,
{
	type Script = Script<S, R::Choice>;

	fn position(&mut self, script: &Self::Script) -> Option<Position<R>> {
		let Some(game) = self.caught_up(script) else {
			self.game = None;
			return None;
		};
		Some((
			game.view(Viewer::Player(script.player)),
			game.legal_choices(script.player),
			Box::new(game.imaginer(script.player)),
		))
	}

	fn bot(&self, label: &str, seed: u64) -> Option<Box<dyn Decider<R>>> {
		(self.bots)(label, seed)
	}
}

// ==================
// MARK: How much it thinks
// ==================

/// The most a phone's bot thinks about one answer.
const PHONE_TIME: std::time::Duration = std::time::Duration::from_millis(150);
/// The most positions a browser's bot looks at for one answer, and the most time it takes
/// (on the page's thread it holds the page meanwhile).
const WEB_NODES: u32 = 1_000;
const WEB_TIME: std::time::Duration = std::time::Duration::from_millis(150);

/// `level` as this device plays it where the table is. A browser's worker plays the level itself:
/// it holds nothing up.
pub fn fitted(mut level: Level) -> Level {
	if crate::host::PHONE {
		level.budget.time = Some(PHONE_TIME);
	}
	if cfg!(target_arch = "wasm32") {
		level.budget.nodes = level.budget.nodes.min(WEB_NODES);
		level.budget.time = Some(WEB_TIME);
	}
	level
}

/// A searching bot that reads its time on this device: a browser has no clock of its own, the
/// page's is given.
pub fn timed<R, E, P>(bot: SearchBot<R, E, P>) -> SearchBot<R, E, P>
where
	R: Ruleset,
	E: Evaluator<R>,
	P: Prior<R>,
{
	bot.timed_by(|| {
		static START: std::sync::OnceLock<crate::time::Instant> = std::sync::OnceLock::new();
		START.get_or_init(crate::time::Instant::now).elapsed()
	})
}

// ==================
// MARK: The page's worker
// ==================

/// The mail between the thinkers of a browser's page and its worker: questions wait here
/// for the page to carry them (`asks`), and it brings the verdicts back (`answered`).
#[cfg(target_arch = "wasm32")]
pub mod post {
	use std::cell::{Cell, RefCell};

	use super::{Question, Said, Verdict};

	/// Verdicts kept at most (those of thinkers that are gone are never taken).
	const KEPT: usize = 16;

	thread_local! {
		static ON: Cell<bool> = const { Cell::new(false) };
		static NAMES: Cell<u32> = const { Cell::new(0) };
		static OUT: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
		static IN: RefCell<Vec<Verdict>> = const { RefCell::new(Vec::new()) };
	}

	/// Whether the page has a worker that answers.
	pub fn on() -> bool {
		ON.get()
	}

	/// The page's worker is ready, or gone: what waited for it is dropped then, and the
	/// thinkers answer where they are.
	pub fn ready(on: bool) {
		ON.set(on);
		if !on {
			OUT.with_borrow_mut(Vec::clear);
			IN.with_borrow_mut(Vec::clear);
		}
	}

	/// A name for a new thinker.
	pub(super) fn name() -> u32 {
		NAMES.set(NAMES.get().wrapping_add(1));
		NAMES.get()
	}

	pub(super) fn ask<S: serde::Serialize>(question: &Question<S>) {
		if let Ok(text) = serde_json::to_string(question) {
			OUT.with_borrow_mut(|out| out.push(text));
		}
	}

	/// The questions to carry to the worker, each once.
	pub fn asks() -> Vec<String> {
		OUT.with_borrow_mut(std::mem::take)
	}

	/// A verdict the worker gave. True when it was one.
	pub fn answered(text: &str) -> bool {
		let Ok(verdict) = serde_json::from_str::<Verdict>(text) else {
			return false;
		};
		IN.with_borrow_mut(|kept| {
			if kept.len() >= KEPT {
				kept.remove(0);
			}
			kept.push(verdict);
		});
		true
	}

	/// The verdict for `thinker`'s question of that number, if it came (its older ones are
	/// dropped): the answer, or none when the worker could not give one.
	#[allow(clippy::type_complexity)]
	pub(super) fn verdict(thinker: u32, question: u64) -> Option<Option<(usize, Option<Said>)>> {
		IN.with_borrow_mut(|kept| {
			let mut found = None;
			kept.retain_mut(|verdict| {
				if verdict.thinker != thinker {
					return true;
				}
				if verdict.question == question {
					found = Some(verdict.answer.take());
				}
				false
			});
			found
		})
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use arbiter_x_kernel::{Pending, Policy, RandomBot};
	use arbiter_x_kernel_lantern::{LanternDuel, Setup};

	/// A bot that always gives the last legal answer.
	struct Last;

	impl Decider<LanternDuel> for Last {
		fn decide(
			&mut self,
			_view: &<LanternDuel as Ruleset>::View,
			legal: &[<LanternDuel as Ruleset>::Choice],
		) -> usize {
			legal.len() - 1
		}
	}

	fn game() -> (Engine<LanternDuel>, PlayerId) {
		let game =
			Engine::new(LanternDuel::here(), Setup, 7, Policy::competitive()).expect("a game");
		let Pending::Awaiting { player, .. } = game.pending() else {
			panic!("a new game asks its first player");
		};
		let player = *player;
		(game, player)
	}

	fn ask(at: usize) -> Ask<LanternDuel, ()> {
		let (game, player) = game();
		Ask {
			at,
			..Ask::of(&game, player, None)
		}
	}

	#[test]
	fn a_question_is_asked_from_one_seat() {
		let (mut game, first) = game();
		let choice = game.legal_choices(first).remove(0);
		game.apply(first, choice).expect("legal");
		let Pending::Awaiting { player, .. } = *game.pending() else {
			panic!("the game goes on");
		};
		let asked = Ask::of(&game, player, Some(3));
		assert_eq!((asked.at, asked.script), (1, Some(3)));
		assert_eq!(asked.legal, game.legal_choices(player));
		let seen = |view| serde_json::to_string(&view).expect("a view in words");
		let view = seen(game.view(Viewer::Player(player)));
		assert_eq!(seen(asked.view), view);
		let world = (asked.worlds)(5).expect("a world");
		let there = world
			.rules()
			.view(world.state(), world.pending(), Viewer::Player(player));
		assert_eq!(seen(there), view);
	}

	/// A bot elsewhere plays the game again from its script, going on from the one it has. A
	/// script that ends elsewhere than it says gets no answer, and the next one is answered.
	#[test]
	fn a_bot_elsewhere_plays_the_game_again_and_answers() {
		let deals =
			|_: &(), seed: u64| Engine::new(LanternDuel::here(), Setup, seed, Policy::solo()).ok();
		let bots = |label: &str, _: u64| {
			(label == "last").then(|| Box::new(Last) as Box<dyn Decider<LanternDuel>>)
		};
		let mut brain = Brain::new(Replayed::new(Box::new(deals), Box::new(bots)));
		let mut game = deals(&(), 7).expect("a game");
		let asked = |game: &Engine<LanternDuel>| {
			let Pending::Awaiting { player, .. } = *game.pending() else {
				panic!("the game goes on");
			};
			(player, Script::of(game, player, (), 7))
		};
		for _ in 0..3 {
			let (player, script) = asked(&game);
			let legal = game.legal_choices(player);
			let text = question_text(1, "last", 9, script.journal.len(), script);
			assert_eq!(verdict_index(&brain.think(&text)), Some(legal.len() - 1));
			game.apply(player, legal[0]).expect("legal");
		}
		let (_, script) = asked(&game);
		let apart = Script {
			hash: script.hash ^ 1,
			..script.clone()
		};
		let mut think = |bot, script| brain.think(&question_text(1, bot, 9, 3, script));
		assert_eq!(verdict_index(&think("last", apart)), None);
		assert!(verdict_index(&think("last", script)).is_some());
		assert_eq!(brain.think("not a question"), "");
	}

	#[test]
	fn a_bot_here_answers_at_once_and_only_the_question_asked() {
		let mut thinker = Thinker::<LanternDuel, ()>::here(Box::new(Last));
		let question = ask(3);
		let last = question.legal.last().cloned();
		thinker.ask(question);
		assert!(thinker.asked(3) && !thinker.asked(2));
		assert!(
			thinker.answer(2, false).is_none(),
			"another question's answer"
		);
		assert_eq!(thinker.answer(3, false).map(|answer| answer.choice), last);
		assert!(
			thinker.answer(3, false).is_none(),
			"an answer is given once"
		);
	}

	#[cfg(not(target_arch = "wasm32"))]
	#[test]
	fn a_bot_apart_answers_the_last_question_asked() {
		let mut thinker = Thinker::<LanternDuel, ()>::apart(
			|| Box::new(RandomBot::new(1)) as Box<dyn Decider<LanternDuel>>,
			"random".into(),
			1,
		);
		assert!(!thinker.wants_script());
		thinker.ask(ask(1));
		let question = ask(2);
		let legal = question.legal.clone();
		thinker.ask(question);
		let answer = thinker.answer(2, true).expect("an answer");
		assert!(legal.contains(&answer.choice));
	}

	/// A bot that thinks until it is told to stop, then gives the first answer.
	#[cfg(not(target_arch = "wasm32"))]
	#[derive(Default)]
	struct Stubborn(Option<arbiter_x_kernel::Stop>);

	#[cfg(not(target_arch = "wasm32"))]
	impl Decider<LanternDuel> for Stubborn {
		fn decide(
			&mut self,
			_view: &<LanternDuel as Ruleset>::View,
			_legal: &[<LanternDuel as Ruleset>::Choice],
		) -> usize {
			while self.0.as_ref().is_some_and(|stop| !stop()) {
				std::thread::sleep(std::time::Duration::from_millis(1));
			}
			0
		}

		fn stop_when(&mut self, stop: arbiter_x_kernel::Stop) {
			self.0 = Some(stop);
		}
	}

	#[cfg(not(target_arch = "wasm32"))]
	#[test]
	fn a_question_taken_back_ends_its_search() {
		let mut thinker = Thinker::<LanternDuel, ()>::apart(
			|| Box::new(Stubborn::default()) as Box<dyn Decider<LanternDuel>>,
			"stubborn".into(),
			1,
		);
		thinker.ask(ask(1));
		std::thread::sleep(std::time::Duration::from_millis(20));
		thinker.cancel();
		assert!(!thinker.asked(1));
		// The thread is free again: it takes the next question, which a newer one ends too.
		thinker.ask(ask(2));
		thinker.ask(ask(3));
		thinker.cancel();
		assert!(thinker.answer(3, false).is_none());
	}

	#[cfg(not(target_arch = "wasm32"))]
	#[test]
	fn a_thinker_let_go_ends_its_search() {
		use std::sync::atomic::{AtomicBool, Ordering};
		static ENDED: AtomicBool = AtomicBool::new(false);
		struct Watched(Stubborn);
		impl Decider<LanternDuel> for Watched {
			fn decide(
				&mut self,
				view: &<LanternDuel as Ruleset>::View,
				legal: &[<LanternDuel as Ruleset>::Choice],
			) -> usize {
				let index = self.0.decide(view, legal);
				ENDED.store(true, Ordering::Relaxed);
				index
			}

			fn stop_when(&mut self, stop: arbiter_x_kernel::Stop) {
				self.0.stop_when(stop);
			}
		}
		let mut thinker = Thinker::<LanternDuel, ()>::apart(
			|| Box::new(Watched(Stubborn::default())) as Box<dyn Decider<LanternDuel>>,
			"watched".into(),
			1,
		);
		thinker.ask(ask(1));
		std::thread::sleep(std::time::Duration::from_millis(50));
		assert!(!ENDED.load(Ordering::Relaxed));
		drop(thinker);
		for _ in 0..200 {
			if ENDED.load(Ordering::Relaxed) {
				return;
			}
			std::thread::sleep(std::time::Duration::from_millis(5));
		}
		panic!("the search went on");
	}

	#[cfg(not(target_arch = "wasm32"))]
	#[test]
	fn a_bot_whose_thread_died_is_replaced_by_one_here() {
		use std::sync::atomic::{AtomicBool, Ordering};
		static FIRST: AtomicBool = AtomicBool::new(true);
		struct Dies;
		impl Decider<LanternDuel> for Dies {
			fn decide(
				&mut self,
				_view: &<LanternDuel as Ruleset>::View,
				_legal: &[<LanternDuel as Ruleset>::Choice],
			) -> usize {
				assert!(!FIRST.swap(false, Ordering::Relaxed), "the first one dies");
				0
			}
		}
		let mut thinker = Thinker::<LanternDuel, ()>::apart(
			|| Box::new(Dies) as Box<dyn Decider<LanternDuel>>,
			"dies".into(),
			1,
		);
		thinker.ask(ask(1));
		assert!(thinker.answer(1, true).is_none());
		assert!(!thinker.asked(1), "the question is asked again");
		let question = ask(1);
		let first = question.legal.first().cloned();
		thinker.ask(question);
		assert_eq!(thinker.answer(1, true).map(|answer| answer.choice), first);
	}

	/// Two questions as far in the game are two questions: the answer to one taken back is not
	/// the other's.
	#[cfg(not(target_arch = "wasm32"))]
	#[test]
	fn the_answer_to_a_question_taken_back_is_not_the_next_ones() {
		/// Gives the first answer to its first question, once it is stopped, then the last.
		#[derive(Default)]
		struct Turns(Stubborn, bool);
		impl Decider<LanternDuel> for Turns {
			fn decide(
				&mut self,
				view: &<LanternDuel as Ruleset>::View,
				legal: &[<LanternDuel as Ruleset>::Choice],
			) -> usize {
				if std::mem::replace(&mut self.1, true) {
					legal.len() - 1
				} else {
					self.0.decide(view, legal)
				}
			}

			fn stop_when(&mut self, stop: arbiter_x_kernel::Stop) {
				self.0.stop_when(stop);
			}
		}
		let mut thinker = Thinker::<LanternDuel, ()>::apart(
			|| Box::new(Turns::default()) as Box<dyn Decider<LanternDuel>>,
			"turns".into(),
			1,
		);
		// A place of the game with a choice to make.
		let (mut game, _) = game();
		let player = loop {
			let Pending::Awaiting { player, .. } = *game.pending() else {
				panic!("the game goes on");
			};
			let mut legal = game.legal_choices(player);
			if legal.len() > 1 {
				break player;
			}
			game.apply(player, legal.remove(0)).expect("legal");
		};
		let at = game.journal().len();
		thinker.ask(Ask::of(&game, player, None));
		std::thread::sleep(std::time::Duration::from_millis(50));
		thinker.cancel();
		let question = Ask::of(&game, player, None);
		let last = question.legal.last().cloned();
		thinker.ask(question);
		assert_eq!(thinker.answer(at, true).map(|answer| answer.choice), last);
	}
}
