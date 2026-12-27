//! Game-agnostic deciders and self-play. A decider only receives its own player's redacted view
//! and the legal choices, so a bot cannot cheat even by accident. Remote players and AI agents
//! implement the same trait through an adapter. A game's own bots live beside its engine.

use std::ops::ControlFlow;

use crate::{Engine, GameRng, Pending, PlayerId, Policy, Ruleset, Viewer};

/// Anything that can answer a decision: UI, bot, network peer, AI agent.
/// Asked by a decider while it thinks: true once its answer is no longer wanted (the question
/// was taken back), and it gives up at once.
pub type Stop = std::sync::Arc<dyn Fn() -> bool + Send + Sync>;

pub trait Decider<R: Ruleset> {
	/// Returns the index of the chosen option in `legal` (never empty).
	fn decide(&mut self, view: &R::View, legal: &[R::Choice]) -> usize;

	/// [`Decider::decide`] for a decider that searches: `worlds` gives, for a seed, a game its
	/// player cannot tell from the real one ([`Engine::imagine`]), or none. The others ignore it.
	fn decide_with(
		&mut self,
		view: &R::View,
		legal: &[R::Choice],
		_worlds: &dyn Fn(u64) -> Option<crate::Sim<R>>,
	) -> usize {
		self.decide(view, legal)
	}

	/// What a decider that thinks for long asks while it does, from its next answer on
	/// ([`Stop`]). The others ignore it.
	fn stop_when(&mut self, _stop: Stop) {}

	/// Why it chose its last answer, for deciders that can say (a searching bot).
	fn explain(&self) -> Option<crate::search::Explanation<R>> {
		None
	}
}

/// Picks uniformly among legal choices. Used for fuzzing (millions of games must never panic).
pub struct RandomBot {
	rng: GameRng,
}

impl RandomBot {
	pub fn new(seed: u64) -> Self {
		RandomBot {
			rng: GameRng::from_seed(seed),
		}
	}
}

impl<R: Ruleset> Decider<R> for RandomBot {
	fn decide(&mut self, _view: &R::View, legal: &[R::Choice]) -> usize {
		self.rng.below(legal.len() as u32) as usize
	}
}

/// Result of a self-play game.
#[derive(Debug, Clone)]
pub struct MatchResult {
	pub winner: Option<PlayerId>,
	pub decisions: u32,
	pub final_hash: u64,
}

/// Plays a game to the end (or `max_decisions`) with one decider per seat.
pub fn play<R: Ruleset>(
	engine: &mut Engine<R>,
	deciders: &mut [Box<dyn Decider<R>>],
	max_decisions: u32,
) -> Result<MatchResult, String> {
	play_checked(engine, deciders, max_decisions, 0)
}

/// [`play`], checking the rules' invariants ([`Ruleset::validate`]) after every `check_every`
/// decisions and at the end (0: never). A broken invariant is an error naming the decision.
pub fn play_checked<R: Ruleset>(
	engine: &mut Engine<R>,
	deciders: &mut [Box<dyn Decider<R>>],
	max_decisions: u32,
	check_every: u32,
) -> Result<MatchResult, String> {
	play_watched(engine, deciders, max_decisions, check_every, &mut |_| {})
}

/// A decision of a watched game: answered, not yet applied.
pub struct Asked<'a, R: Ruleset> {
	pub engine: &'a Engine<R>,
	/// The decisions applied before this one.
	pub decisions: u32,
	pub player: PlayerId,
	pub decision: &'a R::Decision,
	pub view: &'a R::View,
	pub legal: &'a [R::Choice],
	/// The index in `legal` of the answer.
	pub picked: usize,
	/// Who answered (to ask it why: [`Decider::explain`]).
	pub decider: &'a dyn Decider<R>,
}

impl<R: Ruleset> Asked<'_, R> {
	pub fn choice(&self) -> &R::Choice {
		&self.legal[self.picked]
	}
}

/// [`play_checked`], showing `watch` every decision once it is answered and before it is
/// applied. For tools that count or judge what the deciders do.
pub fn play_watched<R: Ruleset>(
	engine: &mut Engine<R>,
	deciders: &mut [Box<dyn Decider<R>>],
	max_decisions: u32,
	check_every: u32,
	watch: &mut dyn FnMut(&Asked<R>),
) -> Result<MatchResult, String> {
	play_until(
		engine,
		deciders,
		max_decisions,
		check_every,
		&mut |_| ControlFlow::Continue(()),
		watch,
	)
}

/// A decision of a watched game that waits for its answer: nobody was asked yet.
pub struct Waiting<'a, R: Ruleset> {
	pub engine: &'a Engine<R>,
	/// The decisions applied before this one.
	pub decisions: u32,
	pub player: PlayerId,
	pub decision: &'a R::Decision,
}

/// [`play_watched`], showing `before` every decision before its player is asked: the game
/// stops there, that decision left open, once `before` breaks. For tools that play a part of
/// a game (a turn, up to a position).
pub fn play_until<R: Ruleset>(
	engine: &mut Engine<R>,
	deciders: &mut [Box<dyn Decider<R>>],
	max_decisions: u32,
	check_every: u32,
	before: &mut dyn FnMut(&Waiting<R>) -> ControlFlow<()>,
	watch: &mut dyn FnMut(&Asked<R>),
) -> Result<MatchResult, String> {
	let check = |engine: &Engine<R>, decisions: u32| {
		let issues = engine.rules().validate(engine.state());
		if issues.is_empty() {
			Ok(())
		} else {
			let issues: Vec<String> = issues
				.iter()
				.map(|issue| format!("{}: {}", issue.rule, issue.message))
				.collect();
			Err(format!(
				"invariant broken after decision {decisions}: {}",
				issues.join("; ")
			))
		}
	};
	let mut decisions = 0;
	while decisions < max_decisions {
		let Pending::Awaiting { player, decision } = engine.pending().clone() else {
			break;
		};
		let waiting = Waiting {
			engine,
			decisions,
			player,
			decision: &decision,
		};
		if before(&waiting).is_break() {
			break;
		}
		let legal = engine.legal_choices(player);
		if legal.is_empty() {
			return Err(format!(
				"{player} must decide but has no legal choice (decision {}: {decision:?})",
				decisions + 1
			));
		}
		let view = engine.view(Viewer::Player(player));
		let index = deciders[player.index()]
			.decide_with(&view, &legal, &|seed| engine.imagine(player, seed));
		let choice = legal
			.get(index)
			.cloned()
			.ok_or("decider returned an out-of-range index")?;
		watch(&Asked {
			engine,
			decisions,
			player,
			decision: &decision,
			view: &view,
			legal: &legal,
			picked: index,
			decider: &*deciders[player.index()],
		});
		engine
			.apply(player, choice.clone())
			.map_err(|error| format!("legal choice {choice:?} rejected: {error}"))?;
		decisions += 1;
		if check_every > 0 && decisions % check_every == 0 {
			check(engine, decisions)?;
		}
	}
	if check_every > 0 {
		check(engine, decisions)?;
	}
	let winner = match engine.pending() {
		Pending::GameOver { winner } => *winner,
		Pending::Awaiting { .. } => None,
	};
	Ok(MatchResult {
		winner,
		decisions,
		final_hash: engine.state_hash(),
	})
}

/// Replays `engine`'s journal from the same setup, seed and policy and compares the final
/// state hash: a game must be reproducible from its journal (saves, replays, network play).
pub fn check_replay<R: Ruleset>(
	engine: &Engine<R>,
	rules: R,
	setup: R::Setup,
	seed: u64,
	policy: Policy,
) -> Result<(), String> {
	let replayed = Engine::replay(rules, setup, seed, policy, engine.journal())
		.map_err(|error| format!("replay failed: {error}"))?;
	if replayed.state_hash() == engine.state_hash() {
		Ok(())
	} else {
		Err(format!(
			"replay diverged: state hash {:016x}, replayed {:016x} ({} journal entries)",
			engine.state_hash(),
			replayed.state_hash(),
			engine.journal().len()
		))
	}
}

/// Checks a game `viewer` imagines from `seed` ([`Engine::imagine`]): it shows the viewer what
/// the real one shows, and breaks no rule. Gives the imagined game, or none when the rules
/// imagine none.
pub fn check_imagined<R: Ruleset>(
	engine: &Engine<R>,
	viewer: PlayerId,
	seed: u64,
) -> Result<Option<crate::Sim<R>>, String>
where
	R::View: PartialEq,
{
	let Some(sim) = engine.imagine(viewer, seed) else {
		return Ok(None);
	};
	let seen = sim
		.rules()
		.view(sim.state(), sim.pending(), Viewer::Player(viewer));
	if seen != engine.view(Viewer::Player(viewer)) {
		return Err(format!("{viewer} can tell an imagined game"));
	}
	let issues = sim.rules().validate(sim.state());
	if !issues.is_empty() {
		let issues: Vec<String> = issues
			.iter()
			.map(|issue| format!("{}: {}", issue.rule, issue.message))
			.collect();
		return Err(format!("imagined game: {}", issues.join("; ")));
	}
	Ok(Some(sim))
}

/// Pairs of games played from the same seed, two bots in each other's seat: luck weighs the
/// same on both, so equal bots split every pair.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PairScore {
	/// Pairs whose two games the first bot won.
	pub both: u32,
	/// Pairs whose two games the other bot won.
	pub neither: u32,
	/// Every other pair (a game each, or a game without a winner).
	pub split: u32,
}

impl PairScore {
	/// Adds a pair: for each of its games, whether the first bot won it (none: no winner).
	pub fn add(&mut self, first_won: [Option<bool>; 2]) {
		match first_won {
			[Some(true), Some(true)] => self.both += 1,
			[Some(false), Some(false)] => self.neither += 1,
			_ => self.split += 1,
		}
	}

	pub fn pairs(&self) -> u32 {
		self.both + self.neither + self.split
	}

	/// The first bot's share of the games in percent, and the error left on it once luck is
	/// taken out; none without a pair.
	pub fn share(&self) -> Option<(f64, f64)> {
		let pairs = f64::from(self.pairs());
		if pairs == 0.0 {
			return None;
		}
		let lead = (f64::from(self.both) - f64::from(self.neither)) / pairs;
		let spread = (f64::from(self.both + self.neither) / pairs - lead * lead).max(0.0);
		Some((50.0 + 50.0 * lead, 50.0 * (spread / pairs).sqrt()))
	}
}

/// Runs `job(0)`, `job(1)`, … `job(count - 1)` on `threads` threads (each index once, in no
/// order) and gives back every result with its index, sorted by index. Progress is printed
/// every `every` finished jobs. Once `stop` holds for a result, no new job starts (the ones
/// running finish). For self-play runs and tournaments of any game: a job plays one game from
/// a seed derived from its index, so the results do not depend on the number of threads.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_jobs<T: Send>(
	count: u64,
	threads: usize,
	every: u64,
	job: impl Fn(u64) -> T + Sync,
	stop: impl Fn(&T) -> bool + Sync,
) -> Vec<(u64, T)> {
	use std::sync::Mutex;
	use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

	let started = std::time::Instant::now();
	let every = every.max(1);
	let next = AtomicU64::new(0);
	let done = AtomicU64::new(0);
	let stopped = AtomicBool::new(false);
	let results: Mutex<Vec<(u64, T)>> = Mutex::new(Vec::new());
	std::thread::scope(|scope| {
		for _ in 0..threads.clamp(1, count.max(1) as usize) {
			scope.spawn(|| {
				while !stopped.load(Ordering::Relaxed) {
					let index = next.fetch_add(1, Ordering::Relaxed);
					if index >= count {
						break;
					}
					let result = job(index);
					if stop(&result) {
						stopped.store(true, Ordering::Relaxed);
					}
					results.lock().unwrap().push((index, result));
					done.fetch_add(1, Ordering::Relaxed);
				}
				#[cfg(feature = "prof")]
				crate::prof::flush();
			});
		}
		// Progress, from this thread, while the workers play.
		let mut shown = 0;
		loop {
			let finished = done.load(Ordering::Relaxed);
			if finished >= count || stopped.load(Ordering::Relaxed) {
				break;
			}
			if finished / every > shown / every {
				shown = finished;
				let elapsed = started.elapsed().as_secs_f64();
				let left = elapsed / finished as f64 * (count - finished) as f64;
				println!(
					"  {finished:>9} / {count} games ({:>3}%) · {elapsed:.0} s · about {left:.0} s left",
					finished * 100 / count
				);
			}
			std::thread::sleep(std::time::Duration::from_millis(100));
		}
	});
	let mut results = results.into_inner().unwrap();
	results.sort_by_key(|(index, _)| *index);
	results
}
