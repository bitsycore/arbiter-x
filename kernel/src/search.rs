//! Finding a good line of play, for any game: a search over the turn, an evaluation of where a
//! line ends, and a bot built on both.
//!
//! A game gives three things:
//! - an [`Evaluator`]: how good a state is for a player, and where a line of play ends;
//! - a [`Prior`]: which answers to try first (and what the other players are taken to answer);
//! - [`Ruleset::imagine`]: states a player cannot tell from the real one, what it may not see
//!   drawn again. The host hands them to the bot ([`Decider::decide_with`]).
//!
//! [`turn_search`] follows the deciding player's answers from a [`Sim`] until its turn ends,
//! the widest tree its [`Budget`] allows, and scores each end; a line that does not reach the
//! end of the turn has no score. It is *anytime*: the first pass follows the prior alone, each
//! later pass tries one more answer per decision, and what was found is kept when the budget
//! runs out. [`SearchBot`] is a [`Decider`] that searches on
//! a few worlds, plays the answer best on average, follows its line while the game matches it
//! and can say why ([`Explanation`]).
//!
//! Scores are whole numbers and nothing here reads a clock unless a budget asks for it: with a
//! budget in nodes, the same seed gives the same game on every platform.

use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::time::Duration;

use crate::{Decider, GameRng, Pending, PlayerId, QuickHasher, Ruleset, Sim};

/// The score of a won game; a win reached sooner scores more. A lost one scores its opposite,
/// more or less what its last state is worth (a quarter of it at most).
pub const WIN: i32 = 1_000_000;

/// How good a state is for a player.
pub trait Evaluator<R: Ruleset> {
	/// The higher the better for `player`. Far below [`WIN`].
	fn score(&self, state: &R::State, player: PlayerId) -> i32;

	/// The score by named part (points, board, cards…), for explanations. Their sum is the
	/// score; none given: a bot explains with its line only.
	fn terms(&self, _state: &R::State, _player: PlayerId) -> Vec<(&'static str, i32)> {
		Vec::new()
	}

	/// A number that changes when a line of play ends: the turn's number.
	fn turn(&self, state: &R::State) -> u64;
}

/// Which answers to try first.
pub trait Prior<R: Ruleset> {
	/// Indexes in `legal`, the most promising first; answers left out are never tried. `me` is
	/// the player searching and `player` the one asked: when they differ, the first index is
	/// what `player` is taken to answer. Never empty.
	fn order(
		&self,
		state: &R::State,
		me: PlayerId,
		player: PlayerId,
		decision: &R::Decision,
		legal: &[R::Choice],
	) -> Vec<usize>;

	/// The index of what `player` is taken to answer in the turns that follow a line (where
	/// every player plays): its own first answer.
	fn reply(
		&self,
		state: &R::State,
		player: PlayerId,
		decision: &R::Decision,
		legal: &[R::Choice],
	) -> usize {
		self.order(state, player, player, decision, legal)
			.first()
			.copied()
			.unwrap_or(0)
	}
}

/// The answers as the rules list them.
pub struct AsListed;

impl<R: Ruleset> Prior<R> for AsListed {
	fn order(
		&self,
		_: &R::State,
		_: PlayerId,
		_: PlayerId,
		_: &R::Decision,
		legal: &[R::Choice],
	) -> Vec<usize> {
		(0..legal.len()).collect()
	}
}

/// How much a search may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
	/// Answers applied, all passes together.
	pub nodes: u32,
	/// Time, when playing against a person, read on the bot's clock (`SearchBot::timed_by`;
	/// with none, as in a browser by default, nodes only).
	pub time: Option<std::time::Duration>,
	/// The most answers tried at one decision.
	pub widest: u32,
	/// The most decisions of the searching player in one line.
	pub deepest: u32,
}

impl Budget {
	pub const fn nodes(nodes: u32) -> Self {
		Budget {
			nodes,
			time: None,
			widest: u32::MAX,
			deepest: 64,
		}
	}

	/// That many answers, no more than `widest` of them at one decision and `deepest`
	/// decisions in one line.
	pub const fn within(nodes: u32, widest: u32, deepest: u32) -> Self {
		Budget {
			nodes,
			time: None,
			widest,
			deepest,
		}
	}
}

/// One answer in a line of play.
pub type Step<R> = (PlayerId, <R as Ruleset>::Choice);

/// What a search found.
pub struct Found<R: Ruleset> {
	/// The root's answers in the order they were tried.
	pub order: Vec<usize>,
	/// By answer at the root: the best score a line starting with it reached.
	pub scores: Vec<Option<i32>>,
	/// By answer at the root: that line, the answer first.
	pub lines: Vec<Option<Vec<Step<R>>>>,
	/// When a bot weighs them again (`SearchBot`): the different states lines ended in, the best
	/// score first, each with the first line that reached it.
	pub ends: Vec<(i32, Vec<Step<R>>)>,
	pub nodes: u32,
	/// Every line was followed to its end, every answer tried: the result is exact for this
	/// world and this evaluation.
	pub complete: bool,
}

impl<R: Ruleset> Found<R> {
	/// The best answer at the root (the earliest tried among equals).
	pub fn best(&self) -> Option<usize> {
		let mut best: Option<(usize, i32)> = None;
		for index in &self.order {
			if let Some(score) = self.scores[*index]
				&& best.is_none_or(|(_, held)| score > held)
			{
				best = Some((*index, score));
			}
		}
		best.map(|(index, _)| index)
	}
}

fn state_key<R: Ruleset>(state: &R::State) -> u64 {
	crate::prof!("search.state_key");
	let mut hasher = QuickHasher::new();
	state.hash(&mut hasher);
	hasher.finish()
}

/// What a state asks the searching player: the question, its legal answers and the order the
/// prior tries them in.
struct Asked<R: Ruleset> {
	decision: R::Decision,
	legal: Vec<R::Choice>,
	order: Vec<usize>,
}

/// By state (`state_key`), what it asks one searching player.
type AskedTable<R> = HashMap<u64, Rc<Asked<R>>>;

/// The most states a bot keeps what they ask for, from one search to the next.
const ASKED_KEPT: usize = 1 << 16;

struct Search<'a, R: Ruleset> {
	me: PlayerId,
	turn: u64,
	evaluator: &'a dyn Evaluator<R>,
	prior: &'a dyn Prior<R>,
	budget: Budget,
	nodes: u32,
	/// When the time is over, and four times that, by the clock: the search ends there even
	/// with no line.
	deadline: Option<(Clock, Duration, Duration)>,
	late: bool,
	/// The answer is no longer wanted, or four budgets of time went by: nothing more is tried.
	over: bool,
	stop: Option<&'a (dyn Fn() -> bool + Send + Sync)>,
	/// No line reached its end yet.
	free: bool,
	/// A line was cut (budget, depth) or an answer left untried in this pass.
	cut: bool,
	/// By state, in this pass: the best score from there and its line.
	known: HashMap<u64, (i32, Vec<Step<R>>)>,
	/// By state, over every pass: a later pass meets the states of the passes before it, and
	/// a search those of the searches before it when its caller keeps the table.
	asked: &'a mut AskedTable<R>,
	/// The states of the line being followed, the root first.
	path: Vec<u64>,
	/// The answers of the line being followed.
	steps: Vec<Step<R>>,
	/// The ends of lines are kept (`ends`, and their states in `ended`).
	keep_ends: bool,
	ends: Vec<(i32, Vec<Step<R>>)>,
	ended: HashSet<u64>,
}

impl<R: Ruleset> Search<'_, R> {
	fn spent(&mut self) -> bool {
		if self.over {
			return true;
		}
		if self.nodes.is_multiple_of(16) {
			if self.stop.is_some_and(|stop| stop()) {
				self.over = true;
				return true;
			}
			if let Some((clock, deadline, last)) = self.deadline {
				let now = clock();
				if now >= last {
					self.over = true;
					return true;
				}
				self.late |= now >= deadline;
			}
		}
		// Until a first line reached its end, the search goes on (four budgets at most, of
		// nodes and of time): it does not come back empty-handed for a few nodes.
		if self.free && self.nodes < self.budget.nodes.saturating_mul(4) {
			return false;
		}
		self.late || self.nodes >= self.budget.nodes
	}

	/// A line ended in `state` with `score`.
	fn ended(&mut self, state: &R::State, score: i32) {
		if self.keep_ends && self.ended.insert(state_key::<R>(state)) {
			self.ends.push((score, self.steps.clone()));
		}
	}

	/// What `sim`, in the state of `key`, asks the searching player. None: the game is over.
	fn asked(&mut self, sim: &Sim<R>, key: u64) -> Option<Rc<Asked<R>>> {
		let Pending::Awaiting { decision, .. } = sim.pending() else {
			return None;
		};
		if let Some(held) = self.asked.get(&key)
			&& held.decision == *decision
		{
			debug_assert!(
				held.legal == sim.legal(),
				"legal answers not read from the state"
			);
			debug_assert!(
				held.order
					== self
						.prior
						.order(sim.state(), self.me, self.me, decision, &held.legal),
				"a prior's order not read from the state"
			);
			return Some(held.clone());
		}
		let legal = sim.legal();
		let order = self
			.prior
			.order(sim.state(), self.me, self.me, decision, &legal);
		let asked = Rc::new(Asked {
			decision: decision.clone(),
			legal,
			order,
		});
		self.asked.insert(key, asked.clone());
		Some(asked)
	}

	/// The best score from `sim` for the searching player, trying `width` answers at each of
	/// its decisions, and the line that reaches it. None: no line tried from here reaches the
	/// end of the turn (cut by the budget, or leading back to a state already on the line).
	fn value(&mut self, sim: Sim<R>, width: u32, depth: u32) -> Option<(i32, Vec<Step<R>>)> {
		let held = self.steps.len();
		let value = self.value_from(sim, width, depth);
		self.steps.truncate(held);
		value
	}

	fn value_from(
		&mut self,
		mut sim: Sim<R>,
		width: u32,
		depth: u32,
	) -> Option<(i32, Vec<Step<R>>)> {
		let mut line = Vec::new();
		// The other players answer as the prior says.
		loop {
			match sim.pending() {
				Pending::GameOver { winner } => {
					let far = depth.min(1000) as i32;
					let score = match winner {
						Some(winner) if *winner == self.me => WIN - far,
						// Lost lines are told apart by what they leave, as any other line is:
						// by how many answers they take, the longest would be played (each
						// unit sent alone to its death).
						Some(_) => {
							let left = self.evaluator.score(sim.state(), self.me);
							left.clamp(-WIN / 4, WIN / 4) - WIN
						}
						None => 0,
					};
					self.ended(sim.state(), score);
					return Some((score, line));
				}
				Pending::Awaiting { player, decision } => {
					if self.evaluator.turn(sim.state()) != self.turn {
						let score = self.evaluator.score(sim.state(), self.me);
						self.ended(sim.state(), score);
						return Some((score, line));
					}
					if *player == self.me {
						break;
					}
					if self.spent() {
						self.cut = true;
						return None;
					}
					let player = *player;
					let legal = sim.legal();
					let order = self
						.prior
						.order(sim.state(), self.me, player, decision, &legal);
					let choice = legal[order.first().copied().unwrap_or(0)].clone();
					self.nodes += 1;
					line.push((player, choice.clone()));
					if self.keep_ends {
						self.steps.push((player, choice.clone()));
					}
					sim.apply(choice);
				}
			}
		}
		// A line that does not reach its end has no score: where it stops is not comparable
		// with where a turn ends (what the other players do next is not in it yet).
		if depth >= self.budget.deepest || self.spent() {
			self.cut = true;
			return None;
		}
		let key = state_key::<R>(sim.state());
		// A state already on this line: an answer that only undoes another (a play started,
		// then cancelled) leads nowhere.
		if self.path.contains(&key) {
			return None;
		}
		if let Some((score, rest)) = self.known.get(&key) {
			line.extend(rest.iter().cloned());
			return Some((*score, line));
		}
		let asked = self.asked(&sim, key)?;
		let (legal, order) = (&asked.legal, &asked.order);
		if order.len() as u64 > width as u64 {
			self.cut = true;
		}
		let tried = order.len().min(width as usize).max(1);
		let mut best: Option<(i32, Vec<Step<R>>)> = None;
		let mut sim = Some(sim);
		for (place, index) in order.iter().take(tried).enumerate() {
			if best.is_some() && self.spent() {
				self.cut = true;
				break;
			}
			let Some(mut next) = (if place + 1 == tried {
				sim.take()
			} else {
				sim.as_ref().map(Sim::fork)
			}) else {
				break;
			};
			let choice = legal[*index].clone();
			self.nodes += 1;
			next.apply(choice.clone());
			self.path.push(key);
			if self.keep_ends {
				self.steps.push((self.me, choice.clone()));
			}
			let below = self.value(next, width, depth + 1);
			if self.keep_ends {
				self.steps.pop();
			}
			self.path.pop();
			let Some((score, rest)) = below else {
				continue;
			};
			if best.as_ref().is_none_or(|(held, _)| score > *held) {
				let mut steps = Vec::with_capacity(rest.len() + 1);
				steps.push((self.me, choice));
				steps.extend(rest);
				best = Some((score, steps));
			}
		}
		// No answer tried here reaches the end of the turn.
		let (score, rest) = best?;
		self.known.insert(key, (score, rest.clone()));
		line.extend(rest);
		Some((score, line))
	}
}

/// Searches the turn of the player `root` waits for: every answer at the root, then the widest
/// tree the budget allows below each. None when the game is over.
pub fn turn_search<R: Ruleset>(
	root: &Sim<R>,
	evaluator: &dyn Evaluator<R>,
	prior: &dyn Prior<R>,
	budget: Budget,
) -> Option<Found<R>> {
	search_turn(
		root,
		evaluator,
		prior,
		budget,
		false,
		&[],
		&mut HashMap::new(),
		Watch::timed(),
	)
}

/// A clock: the time since a moment of its own.
pub type Clock = fn() -> Duration;

/// The system's clock. A browser has none (`std::time::Instant` is missing there): its host
/// gives one (`SearchBot::timed_by`), and without it a budget's time is not read.
#[cfg(not(target_arch = "wasm32"))]
const CLOCK: Option<Clock> = Some(|| {
	static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
	START.get_or_init(std::time::Instant::now).elapsed()
});
#[cfg(target_arch = "wasm32")]
const CLOCK: Option<Clock> = None;

/// What a search asks as it goes.
#[derive(Clone, Copy)]
struct Watch<'a> {
	/// True ends it at once.
	stop: Option<&'a (dyn Fn() -> bool + Send + Sync)>,
	clock: Option<Clock>,
}

impl Watch<'_> {
	/// Nothing to stop it but its budget, read on the system's clock.
	fn timed() -> Self {
		Watch {
			stop: None,
			clock: CLOCK,
		}
	}
}

#[expect(
	clippy::too_many_arguments,
	reason = "one caller, which holds each of them: a struct would be built for this call alone"
)]
fn search_turn<R: Ruleset>(
	root: &Sim<R>,
	evaluator: &dyn Evaluator<R>,
	prior: &dyn Prior<R>,
	budget: Budget,
	keep_ends: bool,
	// States the player was in earlier this turn: a line that comes back to one has no score.
	visited: &[u64],
	// What states asked this player in earlier searches with this prior.
	asked: &mut AskedTable<R>,
	watch: Watch<'_>,
) -> Option<Found<R>> {
	let Pending::Awaiting { player, decision } = root.pending() else {
		return None;
	};
	let me = *player;
	let legal = root.legal();
	let mut order = prior.order(root.state(), me, me, decision, &legal);
	// The root tries every answer: the prior only says in which order.
	for index in 0..legal.len() {
		if !order.contains(&index) {
			order.push(index);
		}
	}
	let mut search = Search {
		me,
		turn: evaluator.turn(root.state()),
		evaluator,
		prior,
		budget,
		nodes: 0,
		deadline: budget.time.zip(watch.clock).map(|(time, clock)| {
			let now = clock();
			(clock, now + time, now + time * 4)
		}),
		late: false,
		over: false,
		stop: watch.stop,
		free: true,
		cut: false,
		known: HashMap::new(),
		asked,
		path: visited
			.iter()
			.copied()
			.chain(std::iter::once(state_key::<R>(root.state())))
			.collect(),
		steps: Vec::new(),
		keep_ends,
		ends: Vec::new(),
		ended: HashSet::new(),
	};
	let mut found = Found {
		order,
		scores: vec![None; legal.len()],
		lines: (0..legal.len()).map(|_| None).collect(),
		ends: Vec::new(),
		nodes: 0,
		complete: false,
	};
	let mut width = 1;
	'passes: loop {
		search.known.clear();
		search.cut = false;
		for index in found.order.clone() {
			if search.spent() {
				break 'passes;
			}
			let mut next = root.fork();
			let choice = legal[index].clone();
			search.nodes += 1;
			next.apply(choice.clone());
			search.steps.clear();
			if keep_ends {
				search.steps.push((me, choice.clone()));
			}
			let Some((score, rest)) = search.value(next, width, 1) else {
				continue;
			};
			search.free = false;
			if found.scores[index].is_none_or(|held| score > held) {
				let mut steps = Vec::with_capacity(rest.len() + 1);
				steps.push((me, choice));
				steps.extend(rest);
				found.scores[index] = Some(score);
				found.lines[index] = Some(steps);
			}
		}
		if !search.cut {
			found.complete = true;
			break;
		}
		if width >= budget.widest {
			break;
		}
		width += 1;
	}
	found.nodes = search.nodes;
	// Stable: equals stay in the order they were reached.
	search
		.ends
		.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
	found.ends = search.ends;
	Some(found)
}

/// How an answer stands against the best one a search finds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Judged {
	/// The best answer found.
	pub best: usize,
	/// What the answer loses against it, never negative. A slower win is no loss; a lost game
	/// is judged like any other.
	pub loss: i32,
	/// The best answer wins the game and this one does not.
	pub missed_win: bool,
}

/// Judges the answer `picked` (an index in `sim`'s legal answers) against the best one a
/// search of the turn with `budget` finds, as a chess engine marks a move: give it a budget
/// far larger than the one of the bot that picked. None: the game is over, or no line from
/// that answer reached the end of the turn.
pub fn judge<R: Ruleset>(
	sim: &Sim<R>,
	evaluator: &dyn Evaluator<R>,
	prior: &dyn Prior<R>,
	budget: Budget,
	picked: usize,
) -> Option<Judged> {
	let found = turn_search(sim, evaluator, prior, budget)?;
	let best = found.best()?;
	let score = found.scores.get(picked).copied().flatten()?;
	let top = found.scores[best].unwrap_or(score);
	let won = top >= WIN / 2;
	Some(Judged {
		best,
		loss: if won {
			0
		} else {
			(top.max(-WIN / 2) - score.max(-WIN / 2)).max(0)
		},
		missed_win: won && score < WIN / 2,
	})
}

// ==================
// MARK: The bot
// ==================

/// How strong a [`SearchBot`] plays: levels are data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Level {
	pub name: &'static str,
	pub budget: Budget,
	/// Possible worlds searched for one decision (the budget is for each).
	pub worlds: u32,
	/// Out of 100 decisions, how many take the second best answer on purpose.
	pub noise: u32,
	/// The most such a mistake may lose, by the evaluator's score: the second best answer is
	/// taken only when it is that close to the best (`i32::MAX`: whatever it loses).
	pub slip: i32,
	/// The best ends of the turn weighed again by what follows them: that many lines, each
	/// played until the searching player's next turn starts, every player answering as the
	/// prior says (`Prior::reply`); the line best there is played. 0: the turn's end decides
	/// alone.
	pub reply: u32,
	/// More possible worlds for that weighing (it uses the searched ones too).
	pub guesses: u32,
	/// In that weighing, the next player searches its turn with that many nodes (0: it answers
	/// as the prior says, like the others).
	pub answer: u32,
	/// Search again at every answer, and leave the line followed only for a better one: late
	/// in a turn little is left to see, and a search sees all of it. Off: the line chosen at
	/// the first answer is followed while the game matches it.
	pub rethink: bool,
}

impl Level {
	/// A plain search with this budget: one possible world, no mistake on purpose, the turn's
	/// end decides alone, and the line chosen is followed. A level says what it changes:
	/// `Level { noise: 30, ..Level::new("easy", budget) }`.
	pub const fn new(name: &'static str, budget: Budget) -> Self {
		Level {
			name,
			budget,
			worlds: 1,
			noise: 0,
			slip: 0,
			reply: 0,
			guesses: 0,
			answer: 0,
			rethink: false,
		}
	}

	/// Sets one of its numbers by name, as a tool that compares bots writes it (`nodes`,
	/// `widest`, `deepest`, `worlds`, `noise`, `slip`, `reply`, `guesses`, `answer`; `rethink`:
	/// 0 or 1). False, and nothing changed: no such name, or a value it can't have.
	pub fn set(&mut self, name: &str, value: i32) -> bool {
		let count = match name {
			"nodes" => &mut self.budget.nodes,
			"widest" => &mut self.budget.widest,
			"deepest" => &mut self.budget.deepest,
			"worlds" => &mut self.worlds,
			"noise" => &mut self.noise,
			"reply" => &mut self.reply,
			"guesses" => &mut self.guesses,
			"answer" => &mut self.answer,
			"slip" => {
				self.slip = value;
				return true;
			}
			"rethink" if matches!(value, 0 | 1) => {
				self.rethink = value == 1;
				return true;
			}
			_ => return false,
		};
		u32::try_from(value).is_ok_and(|value| {
			*count = value;
			true
		})
	}
}

/// The most answers played after a line to see the other players' turns.
const REPLY_STEPS: u32 = 400;

/// Why a bot chose its last answer.
pub struct Explanation<R: Ruleset> {
	/// The line it follows, its answer first, the other players' expected answers among them.
	pub line: Vec<Step<R>>,
	/// The score where the line ends (the average over the worlds searched).
	pub score: i32,
	/// What the line changes in the evaluation, by part (changed parts only).
	pub gains: Vec<(&'static str, i32)>,
	/// The other answers it weighed, with their scores, the best first.
	pub others: Vec<(R::Choice, i32)>,
	pub nodes: u32,
	/// The search saw every line to its end.
	pub complete: bool,
	/// The answer is the next step of a line chosen earlier, not a new search.
	pub planned: bool,
}

impl<R: Ruleset> Clone for Explanation<R> {
	fn clone(&self) -> Self {
		Explanation {
			line: self.line.clone(),
			score: self.score,
			gains: self.gains.clone(),
			others: self.others.clone(),
			nodes: self.nodes,
			complete: self.complete,
			planned: self.planned,
		}
	}
}

fn first_player<R: Ruleset>(searched: &[(Sim<R>, Found<R>)]) -> Option<PlayerId> {
	searched.first().and_then(|(sim, _)| sim.player())
}

/// A bot that searches its turn on a few possible worlds.
pub struct SearchBot<R: Ruleset, E, P> {
	evaluator: E,
	prior: P,
	level: Level,
	rng: GameRng,
	/// The rest of the line it follows: what it expects to be asked (the legal answers), and
	/// its answer.
	plan: VecDeque<(Vec<R::Choice>, R::Choice)>,
	said: Option<Explanation<R>>,
	/// The worlds of the turn being played (their seeds): a line is compared with another on
	/// the same guesses.
	seeds: Vec<u64>,
	seeds_turn: Option<u64>,
	/// The states it answered from this turn, on those worlds: thinking again must not lead
	/// back to one (start a move, cancel it, start it again).
	visited: Vec<u64>,
	/// What the states searched this turn ask `asked_by`: the bot searches again at every
	/// answer, over much the same states.
	asked: AskedTable<R>,
	asked_by: Option<PlayerId>,
	/// Who answers when no world can be searched (a host that gives none).
	otherwise: Option<Box<dyn Decider<R>>>,
	/// Asked during a search: its answer is no longer wanted.
	stop: Option<crate::bot::Stop>,
	/// What a budget in time is read on (none: the budget's time is not read).
	clock: Option<Clock>,
}

impl<R: Ruleset, E: Evaluator<R>, P: Prior<R>> SearchBot<R, E, P> {
	pub fn new(evaluator: E, prior: P, level: Level, seed: u64) -> Self {
		SearchBot {
			evaluator,
			prior,
			level,
			rng: GameRng::from_seed(seed),
			plan: VecDeque::new(),
			said: None,
			seeds: Vec::new(),
			seeds_turn: None,
			visited: Vec::new(),
			asked: HashMap::new(),
			asked_by: None,
			otherwise: None,
			stop: None,
			clock: CLOCK,
		}
	}

	/// The clock a budget in time is read on, where the system has none (a browser).
	#[must_use]
	pub fn timed_by(mut self, clock: Clock) -> Self {
		self.clock = Some(clock);
		self
	}

	/// The decider that answers when no world can be searched (else: the first legal answer).
	#[must_use]
	pub fn or(mut self, otherwise: Box<dyn Decider<R>>) -> Self {
		self.otherwise = Some(otherwise);
		self
	}

	pub fn level(&self) -> &Level {
		&self.level
	}

	fn seed(&mut self) -> u64 {
		(u64::from(self.rng.below(u32::MAX)) << 32) | u64::from(self.rng.below(u32::MAX))
	}

	/// Where `line` leads on `world` once the other players had their turns: the score as the
	/// searching player's next turn starts (or the game ends), every answer the prior's first.
	/// None: the line cannot be played on this world.
	fn after_reply(&self, world: &Sim<R>, me: PlayerId, line: &[Step<R>]) -> Option<i32> {
		let mut sim = world.fork();
		for (player, choice) in line {
			if sim.player() != Some(*player) || !sim.legal().contains(choice) {
				return None;
			}
			sim.apply(choice.clone());
		}
		let mut turn = self.evaluator.turn(sim.state());
		let mut turns = 0;
		// The next player searches its turn; the rest is played as the prior says.
		if self.level.answer > 0 && sim.player().is_some_and(|player| player != me) {
			let budget = Budget {
				nodes: self.level.answer,
				..self.level.budget
			};
			if let Some(found) = turn_search(&sim, &self.evaluator, &self.prior, budget)
				&& let Some(answer) = found.best().and_then(|best| found.lines[best].as_ref())
			{
				for (_, choice) in answer {
					sim.apply(choice.clone());
				}
			}
		}
		for _ in 0..REPLY_STEPS {
			let Pending::Awaiting { player, decision } = sim.pending() else {
				break;
			};
			let now = self.evaluator.turn(sim.state());
			if now != turn {
				turn = now;
				turns += 1;
				if *player == me || turns >= 8 {
					break;
				}
			}
			let legal = sim.legal();
			let index = self.prior.reply(sim.state(), *player, decision, &legal);
			let choice = legal[index.min(legal.len() - 1)].clone();
			sim.apply(choice);
		}
		Some(match sim.pending() {
			Pending::GameOver {
				winner: Some(winner),
			} => {
				if *winner == me {
					WIN - 1000
				} else {
					1000 - WIN
				}
			}
			_ => self.evaluator.score(sim.state(), me),
		})
	}

	/// Among the best ends the searches found, the line that stands best once the other
	/// players had their turns, on average over the searched worlds and a few more: the
	/// world it came from, the line and that score.
	fn weigh(
		&mut self,
		searched: &[(Sim<R>, Found<R>)],
		worlds: &dyn Fn(u64) -> Option<Sim<R>>,
		legal: &[R::Choice],
	) -> Option<(usize, Vec<Step<R>>, i32)> {
		let me = first_player(searched)?;
		// One line a score: ends of the same worth are mostly the same turn in another order.
		let mut lines: Vec<(usize, &Vec<Step<R>>)> = Vec::new();
		for (world, (_, found)) in searched.iter().enumerate() {
			let mut last = None;
			let mut kept = 0;
			for (score, line) in &found.ends {
				// A win is played, not weighed.
				if *score >= WIN / 2 {
					return None;
				}
				if kept >= self.level.reply {
					break;
				}
				if last != Some(*score) {
					last = Some(*score);
					kept += 1;
					if !lines.iter().any(|(_, held)| *held == line) {
						lines.push((world, line));
					}
				}
			}
		}
		if lines.len() < 2 {
			return None;
		}
		let mut more = Vec::new();
		for _ in 0..self.level.guesses {
			let seed = self.seed();
			if let Some(sim) = worlds(seed)
				&& sim.legal() == legal
			{
				more.push(sim);
			}
		}
		let mut best: Option<(usize, &Vec<Step<R>>, i32)> = None;
		for (world, line) in lines {
			let mut total = 0i64;
			let mut count = 0i64;
			for sim in searched.iter().map(|(sim, _)| sim).chain(&more) {
				if let Some(score) = self.after_reply(sim, me, line) {
					total += i64::from(score);
					count += 1;
				}
			}
			if count == 0 {
				continue;
			}
			let score = (total / count) as i32;
			if best.is_none_or(|(_, _, held)| score > held) {
				best = Some((world, line, score));
			}
		}
		best.map(|(world, line, score)| (world, line.clone(), score))
	}

	/// Searches each world and keeps the answer best on average.
	/// `keep`: the answer of the line already followed, kept unless another is better (the
	/// line and what was said of it then stay as they are).
	fn think(
		&mut self,
		legal: &[R::Choice],
		worlds: &dyn Fn(u64) -> Option<Sim<R>>,
		keep: Option<usize>,
	) -> Option<usize> {
		let mut searched: Vec<(Sim<R>, Found<R>)> = Vec::new();
		for index in 0..self.level.worlds.max(1) as usize {
			if self.seeds.len() <= index {
				let seed = self.seed();
				self.seeds.push(seed);
			}
			let Some(mut sim) = worlds(self.seeds[index]) else {
				continue;
			};
			// A new turn: new worlds.
			let turn = self.evaluator.turn(sim.state());
			if self.seeds_turn != Some(turn) {
				self.seeds_turn = Some(turn);
				self.seeds.clear();
				self.visited.clear();
				self.asked.clear();
				let seed = self.seed();
				self.seeds.push(seed);
				match worlds(seed) {
					Some(again) => sim = again,
					None => continue,
				}
			}
			// A world that asks something else is not this game.
			if sim.legal() != legal {
				continue;
			}
			if self.asked_by != sim.player() || self.asked.len() > ASKED_KEPT {
				self.asked.clear();
				self.asked_by = sim.player();
			}
			let found = search_turn(
				&sim,
				&self.evaluator,
				&self.prior,
				self.level.budget,
				self.level.reply > 0,
				&self.visited,
				&mut self.asked,
				Watch {
					stop: self.stop.as_deref(),
					clock: self.clock,
				},
			);
			if self.level.rethink {
				self.visited.push(state_key::<R>(sim.state()));
			}
			if let Some(found) = found {
				searched.push((sim, found));
			}
		}
		let (_, first) = searched.first()?;
		// An answer counts where every world tried it.
		let mut ranked: Vec<(usize, i32)> = first
			.order
			.iter()
			.filter_map(|index| {
				let mut total = 0i64;
				for (_, found) in &searched {
					total += i64::from(found.scores[*index]?);
				}
				Some((*index, (total / searched.len() as i64) as i32))
			})
			.collect();
		// Stable: equals stay in the order they were tried.
		ranked.sort_by_key(|(_, score)| std::cmp::Reverse(*score));
		if let Some(keep) = keep
			&& let Some((_, top)) = ranked.first()
			&& ranked
				.iter()
				.any(|(index, score)| *index == keep && score >= top)
		{
			return Some(keep);
		}
		let mut pick = 0;
		if ranked.len() > 1
			&& self.level.noise > 0
			&& self.rng.below(100) < self.level.noise
			&& ranked[0].1.saturating_sub(ranked[1].1) <= self.level.slip
		{
			pick = 1;
		}
		let (mut chosen, mut score) = *ranked.get(pick)?;
		let (sim, found) = searched
			.iter()
			.find(|(_, found)| found.lines[chosen].is_some())?;
		let mut sim: &Sim<R> = sim;
		let mut line = found.lines[chosen].clone()?;
		// The best ends, by where they stand after the other players' turns.
		if pick == 0
			&& self.level.reply > 0
			&& let Some((world, weighed, after)) = self.weigh(&searched, worlds, legal)
			&& let Some(index) = weighed
				.first()
				.and_then(|(_, choice)| legal.iter().position(|answer| answer == choice))
		{
			(chosen, score, line) = (index, after, weighed);
			sim = &searched[world].0;
			ranked.retain(|(index, _)| *index != chosen);
		}
		// Play the line again on its world: what the bot will be asked along it, and where
		// it ends.
		let me = sim.player()?;
		let mut replay = sim.fork();
		self.plan.clear();
		for (index, (player, choice)) in line.iter().enumerate() {
			if *player == me && index > 0 {
				self.plan.push_back((replay.legal(), choice.clone()));
			}
			replay.apply(choice.clone());
		}
		let before = self.evaluator.terms(sim.state(), me);
		let gains = self
			.evaluator
			.terms(replay.state(), me)
			.into_iter()
			.filter_map(|(name, after)| {
				let was = before
					.iter()
					.find(|(held, _)| *held == name)
					.map_or(0, |(_, value)| *value);
				(after != was).then_some((name, after - was))
			})
			.collect();
		self.said = Some(Explanation {
			line,
			score,
			gains,
			others: ranked
				.iter()
				.filter(|(index, _)| *index != chosen)
				.map(|(index, score)| (legal[*index].clone(), *score))
				.collect(),
			nodes: searched.iter().map(|(_, found)| found.nodes).sum(),
			complete: searched.iter().all(|(_, found)| found.complete),
			planned: false,
		});
		Some(chosen)
	}
}

impl<R: Ruleset, E: Evaluator<R>, P: Prior<R>> Decider<R> for SearchBot<R, E, P> {
	/// Without worlds there is nothing to search.
	fn decide(&mut self, view: &R::View, legal: &[R::Choice]) -> usize {
		self.decide_with(view, legal, &|_| None)
	}

	fn decide_with(
		&mut self,
		view: &R::View,
		legal: &[R::Choice],
		worlds: &dyn Fn(u64) -> Option<Sim<R>>,
	) -> usize {
		// The line chosen earlier, while the game asks what it expected.
		let planned = self
			.plan
			.pop_front()
			.filter(|(expected, _)| expected == legal)
			.and_then(|(_, choice)| legal.iter().position(|answer| *answer == choice));
		if let Some(index) = planned {
			if let Some(said) = &mut self.said {
				said.planned = true;
			}
			// One answer left to give, or a level that does not think twice: the line.
			if !self.level.rethink || legal.len() < 2 {
				return index;
			}
			return self.think(legal, worlds, planned).unwrap_or(index);
		}
		self.plan.clear();
		self.said = None;
		let found = self.think(legal, worlds, None);
		// A search that was told to stop saw too little: nothing of it is followed later.
		if self.stop.as_ref().is_some_and(|stop| stop()) {
			self.plan.clear();
			self.said = None;
		}
		match found {
			Some(index) => index,
			None => self
				.otherwise
				.as_mut()
				.map_or(0, |decider| decider.decide(view, legal)),
		}
	}

	fn stop_when(&mut self, stop: crate::bot::Stop) {
		self.stop = Some(stop);
	}

	fn explain(&self) -> Option<Explanation<R>> {
		self.said.clone()
	}
}
