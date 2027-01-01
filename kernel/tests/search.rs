//! The kernel's search on a toy game with turns of several decisions and a hidden card
//! ("harvest"): each turn a player takes three actions among Work (+1 coin), Invest (2 coins:
//! +1 coin at the start of each of its turns), Score (3 coins: 1 point), Cash (once: take the
//! coins of its hidden stash) and End. Five points win. Proves the search without a card game:
//! it finds the winning line, stays within its budget, never comes back empty-handed, plays
//! the same game from the same seed, follows its plan, explains itself, and beats the random
//! bot without ever reading the other player's stash.

use std::sync::Arc;

use arbiter_x_kernel::search::{
	AsListed, Budget, Evaluator, Level, Prior, SearchBot, WIN, turn_search,
};
use arbiter_x_kernel::{
	Decider, Engine, GameRng, Issue, Pending, PlayerId, Policy, RandomBot, RuleError, RuleKey,
	Ruleset, Sim, TableOp, Viewer, play,
};
use serde::Serialize;

const GOAL: u32 = 5;
const ACTIONS: u32 = 3;
const LAST_ROUND: u32 = 80;

#[derive(Debug, Clone, Hash, PartialEq, Eq)]
struct Farm {
	coins: [u32; 2],
	income: [u32; 2],
	points: [u32; 2],
	/// Hidden: only its owner sees it.
	stash: [u32; 2],
	cashed: [bool; 2],
	turn: PlayerId,
	actions: u32,
	round: u32,
	winner: Option<PlayerId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Ask {
	Act,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
enum Act {
	Work,
	Invest,
	Score,
	Cash,
	End,
}

/// What a player sees: everything but the other stash.
#[derive(Debug, Clone, Serialize)]
struct FarmView {
	me: PlayerId,
	coins: [u32; 2],
	income: [u32; 2],
	points: [u32; 2],
	my_stash: u32,
	cashed: [bool; 2],
	turn: PlayerId,
	actions: u32,
	round: u32,
}

struct Harvest;

impl Ruleset for Harvest {
	type Setup = ();
	type State = Farm;
	type Decision = Ask;
	type Choice = Act;
	type Event = ();
	type View = FarmView;
	type SetupError = std::fmt::Error;

	fn game_name(&self) -> &'static str {
		"harvest"
	}

	fn ruleset_id(&self) -> &str {
		"harvest-1"
	}

	fn setup(&self, (): (), rng: &mut GameRng, _: &mut Vec<()>) -> Result<Farm, std::fmt::Error> {
		Ok(Farm {
			coins: [0; 2],
			income: [0; 2],
			points: [0; 2],
			stash: [rng.below(4), rng.below(4)],
			cashed: [false; 2],
			turn: PlayerId(0),
			actions: ACTIONS,
			round: 1,
			winner: None,
		})
	}

	fn advance(&self, state: &mut Farm, _: &mut GameRng, _: &mut Vec<()>) -> Pending<Ask> {
		for seat in 0..2 {
			if state.points[seat] >= GOAL {
				state.winner = Some(PlayerId(seat as u8));
			}
		}
		if let Some(winner) = state.winner {
			return Pending::GameOver {
				winner: Some(winner),
			};
		}
		if state.actions == 0 {
			state.turn = PlayerId(1 - state.turn.0);
			state.round += 1;
			state.actions = ACTIONS;
			state.coins[state.turn.index()] += state.income[state.turn.index()];
		}
		if state.round > LAST_ROUND {
			return Pending::GameOver { winner: None };
		}
		Pending::Awaiting {
			player: state.turn,
			decision: Ask::Act,
		}
	}

	fn legal_choices(&self, state: &Farm, player: PlayerId, _: &Ask) -> Vec<Act> {
		let seat = player.index();
		let mut legal = vec![Act::Work];
		if state.coins[seat] >= 2 {
			legal.push(Act::Invest);
		}
		if state.coins[seat] >= 3 {
			legal.push(Act::Score);
		}
		if !state.cashed[seat] {
			legal.push(Act::Cash);
		}
		legal.push(Act::End);
		legal
	}

	fn rule_for(&self, _: &Ask) -> RuleKey {
		RuleKey("harvest.act")
	}

	fn apply_choice(
		&self,
		state: &mut Farm,
		_: &mut GameRng,
		player: PlayerId,
		choice: Act,
		_: &mut Vec<()>,
	) {
		let seat = player.index();
		state.actions -= 1;
		match choice {
			Act::Work => state.coins[seat] += 1,
			Act::Invest => {
				state.coins[seat] -= 2;
				state.income[seat] += 1;
			}
			Act::Score => {
				state.coins[seat] -= 3;
				state.points[seat] += 1;
			}
			Act::Cash => {
				state.coins[seat] += state.stash[seat];
				state.cashed[seat] = true;
			}
			Act::End => state.actions = 0,
		}
	}

	fn concede(
		&self,
		state: &mut Farm,
		_: &mut GameRng,
		player: PlayerId,
		_: &mut Vec<()>,
	) -> Result<(), RuleError> {
		state.winner = Some(PlayerId(1 - player.0));
		Ok(())
	}

	fn active_players(&self, _: &Farm) -> Vec<PlayerId> {
		vec![PlayerId(0), PlayerId(1)]
	}

	fn view(&self, state: &Farm, _: &Pending<Ask>, viewer: Viewer) -> FarmView {
		let me = match viewer {
			Viewer::Player(player) => player,
			_ => PlayerId(0),
		};
		FarmView {
			me,
			coins: state.coins,
			income: state.income,
			points: state.points,
			my_stash: state.stash[me.index()],
			cashed: state.cashed,
			turn: state.turn,
			actions: state.actions,
			round: state.round,
		}
	}

	fn redact(&self, (): &(), _: Viewer) {}

	fn apply_table_op(
		&self,
		_: &mut Farm,
		_: &mut GameRng,
		_: PlayerId,
		_: &TableOp,
		_: &mut Vec<()>,
	) -> Result<(), RuleError> {
		Err(RuleError::Illegal {
			rule: RuleKey("harvest.table"),
			reason: "unsupported".into(),
		})
	}

	fn validate(&self, _: &Farm) -> Vec<Issue> {
		Vec::new()
	}

	/// The other player's stash is a guess.
	fn imagine(&self, state: &Farm, viewer: PlayerId, seed: u64) -> Option<Farm> {
		let mut imagined = state.clone();
		imagined.stash[1 - viewer.index()] = (seed % 4) as u32;
		Some(imagined)
	}
}

/// Points first, then what brings points.
struct Worth;

impl Evaluator<Harvest> for Worth {
	fn score(&self, state: &Farm, player: PlayerId) -> i32 {
		self.terms(state, player)
			.iter()
			.map(|(_, value)| value)
			.sum()
	}

	fn terms(&self, state: &Farm, player: PlayerId) -> Vec<(&'static str, i32)> {
		let (me, other) = (player.index(), 1 - player.index());
		let lead = |values: [u32; 2]| values[me] as i32 - values[other] as i32;
		vec![
			("points", 100 * lead(state.points)),
			("income", 14 * lead(state.income)),
			("coins", 4 * lead(state.coins)),
		]
	}

	fn turn(&self, state: &Farm) -> u64 {
		u64::from(state.round)
	}
}

/// End first: the worst order there is, to see what the search does with a poor prior.
struct EndFirst;

impl Prior<Harvest> for EndFirst {
	fn order(&self, _: &Farm, _: PlayerId, _: PlayerId, _: &Ask, legal: &[Act]) -> Vec<usize> {
		(0..legal.len()).rev().collect()
	}
}

const SKILLED: Level = Level {
	name: "skilled",
	budget: Budget::nodes(2_000),
	worlds: 2,
	noise: 0,
	slip: i32::MAX,
	reply: 0,
	guesses: 0,
	answer: 0,
	rethink: false,
};

/// Score when it can: what a player is taken to answer.
struct ScoreFirst;

impl Prior<Harvest> for ScoreFirst {
	fn order(&self, _: &Farm, _: PlayerId, _: PlayerId, _: &Ask, legal: &[Act]) -> Vec<usize> {
		let first = legal.iter().position(|act| *act == Act::Score).unwrap_or(0);
		let mut order = vec![first];
		order.extend((0..legal.len()).filter(|index| *index != first));
		order
	}
}

fn farm(coins: u32, points: u32) -> Sim<Harvest> {
	let state = Farm {
		coins: [coins, 0],
		income: [0; 2],
		points: [points, 0],
		stash: [2, 1],
		cashed: [false; 2],
		turn: PlayerId(0),
		actions: ACTIONS,
		round: 1,
		winner: None,
	};
	Sim::from_state(Arc::new(Harvest), state, GameRng::from_seed(1))
}

fn bot(level: Level, seed: u64) -> Box<dyn Decider<Harvest>> {
	Box::new(SearchBot::new(Worth, AsListed, level, seed))
}

/// Plays `games` games, the first bot in each seat in turn; returns its wins and each game's
/// final hash.
fn duel(
	games: u64,
	mut first: impl FnMut(u64) -> Box<dyn Decider<Harvest>>,
	mut second: impl FnMut(u64) -> Box<dyn Decider<Harvest>>,
) -> (u32, Vec<u64>) {
	let mut wins = 0;
	let mut hashes = Vec::new();
	for seed in 0..games {
		let seat = (seed % 2) as usize;
		let mut deciders = vec![first(seed), second(seed)];
		if seat == 1 {
			deciders.swap(0, 1);
		}
		let mut game = Engine::new(Harvest, (), seed, Policy::solo()).unwrap();
		let result = play(&mut game, &mut deciders, 2_000).unwrap();
		if result.winner == Some(PlayerId(seat as u8)) {
			wins += 1;
		}
		hashes.push(result.final_hash);
	}
	(wins, hashes)
}

#[test]
fn the_search_finds_the_winning_line() {
	// One point from winning, the coins for it: Score now.
	let sim = farm(3, GOAL - 1);
	let found = turn_search(&sim, &Worth, &AsListed, Budget::nodes(10_000)).unwrap();
	let legal = sim.legal();
	assert!(found.complete);
	assert_eq!(legal[found.best().unwrap()], Act::Score);
	assert_eq!(found.scores[found.best().unwrap()], Some(WIN - 1));
	// Two coins short: Cash (2 coins in the stash), Work, Score wins this turn.
	let sim = farm(0, GOAL - 1);
	let found = turn_search(&sim, &Worth, &AsListed, Budget::nodes(10_000)).unwrap();
	let best = found.best().unwrap();
	let line: Vec<Act> = found.lines[best]
		.as_ref()
		.unwrap()
		.iter()
		.map(|(_, act)| *act)
		.collect();
	assert_eq!(found.scores[best], Some(WIN - 3));
	assert_eq!(line.last(), Some(&Act::Score));
	assert!(line.contains(&Act::Cash));
}

/// The same states reached by another order of the same answers are searched once.
#[test]
fn a_whole_turn_fits_a_small_budget() {
	let sim = farm(4, 0);
	let found = turn_search(&sim, &Worth, &AsListed, Budget::nodes(10_000)).unwrap();
	assert!(found.complete);
	// Five answers, three actions: 125 lines at most, and far fewer distinct states.
	assert!(found.nodes < 400, "{} nodes", found.nodes);
}

#[test]
fn a_search_out_of_budget_still_answers() {
	let sim = farm(4, 0);
	let found = turn_search(&sim, &Worth, &EndFirst, Budget::nodes(1)).unwrap();
	assert!(!found.complete);
	// The prior's first answer is the only one tried.
	assert_eq!(found.best(), Some(found.order[0]));
	assert_eq!(sim.legal()[found.order[0]], Act::End);
	// With a budget, the search leaves the poor prior behind.
	let found = turn_search(&sim, &Worth, &EndFirst, Budget::nodes(10_000)).unwrap();
	assert!(found.complete);
	assert_ne!(sim.legal()[found.best().unwrap()], Act::End);
	// A bound on the width keeps to it: one answer a decision below the root.
	let narrow = Budget {
		widest: 1,
		..Budget::nodes(10_000)
	};
	let found = turn_search(&sim, &Worth, &EndFirst, narrow).unwrap();
	assert!(!found.complete);
	assert!(found.nodes <= 10, "{} nodes", found.nodes);
}

#[test]
fn the_searching_bot_beats_the_random_bot() {
	let (wins, _) = duel(
		200,
		|seed| bot(SKILLED, seed),
		|seed| Box::new(RandomBot::new(seed + 1000)),
	);
	assert!(wins >= 190, "{wins} of 200");
}

#[test]
fn the_same_seed_plays_the_same_game() {
	let run = || {
		duel(
			20,
			|seed| bot(SKILLED, seed),
			|seed| bot(SKILLED, seed + 50),
		)
	};
	let (wins, hashes) = run();
	assert_eq!(run(), (wins, hashes));
}

/// A level that weighs the other player's turn sees what the end of its own turn does not
/// show: the other player scores its last point.
#[test]
fn the_reply_shows_what_the_other_player_does_next() {
	let mut sim = farm(0, 0);
	let mut state = sim.state().clone();
	state.points[1] = GOAL - 1;
	state.coins[1] = 3;
	sim = Sim::from_state(Arc::new(Harvest), state, GameRng::from_seed(1));
	let view = sim
		.rules()
		.view(sim.state(), sim.pending(), Viewer::Player(PlayerId(0)));
	let legal = sim.legal();
	let worlds = |seed| {
		sim.rules()
			.imagine(sim.state(), PlayerId(0), seed)
			.map(|state| Sim::from_state(Arc::new(Harvest), state, GameRng::from_seed(seed)))
	};
	let mut blind = SearchBot::new(Worth, ScoreFirst, SKILLED, 3);
	blind.decide_with(&view, &legal, &worlds);
	assert!(blind.explain().unwrap().score > -WIN / 2);
	let replying = Level {
		reply: 4,
		guesses: 2,
		..SKILLED
	};
	let mut bot = SearchBot::new(Worth, ScoreFirst, replying, 3);
	bot.decide_with(&view, &legal, &worlds);
	assert!(bot.explain().unwrap().score < -WIN / 2);
}

/// A level that thinks again at every answer plays the same game from the same seed, never
/// turns in circles, and loses nothing to the level that follows its first line.
#[test]
fn thinking_again_at_every_answer() {
	let again = Level {
		name: "again",
		rethink: true,
		..SKILLED
	};
	let run = || duel(40, |seed| bot(again, seed), |seed| bot(SKILLED, seed + 50));
	let (wins, hashes) = run();
	assert_eq!(run(), (wins, hashes));
	assert!(wins >= 18, "{wins} of 40");
	let (wins, _) = duel(
		100,
		|seed| bot(again, seed),
		|seed| Box::new(RandomBot::new(seed + 1000)),
	);
	assert!(wins >= 95, "{wins} of 100");
}

/// A level that errs on purpose loses to the same level that does not.
#[test]
fn noise_makes_a_level_weaker() {
	let clumsy = Level {
		name: "clumsy",
		noise: 60,
		..SKILLED
	};
	let (wins, _) = duel(
		100,
		|seed| bot(SKILLED, seed),
		|seed| bot(clumsy, seed + 50),
	);
	assert!(wins >= 65, "{wins} of 100");
}

/// A mistake on purpose is taken only when it loses no more than the level allows: with
/// nothing allowed, a level that always errs plays as the one that never does.
#[test]
fn a_mistake_on_purpose_has_a_largest_loss() {
	let careful = Level {
		name: "careful",
		noise: 100,
		slip: -1,
		..SKILLED
	};
	let mut game = Engine::new(Harvest, (), 3, Policy::solo()).unwrap();
	let mut best = SearchBot::new(Worth, AsListed, SKILLED, 9);
	let mut capped = SearchBot::new(Worth, AsListed, careful, 9);
	let clumsy = Level {
		slip: i32::MAX,
		..careful
	};
	let mut free = SearchBot::new(Worth, AsListed, clumsy, 9);
	let (mut answers, mut slips) = (0, 0);
	while game.pending().player().is_some() && answers < 40 {
		let view = game.view(Viewer::Player(PlayerId(0)));
		let legal = game.legal_choices(PlayerId(0));
		if legal.is_empty() {
			break;
		}
		let wanted = best.decide_with(&view, &legal, &|seed| game.imagine(PlayerId(0), seed));
		let taken = capped.decide_with(&view, &legal, &|seed| game.imagine(PlayerId(0), seed));
		assert_eq!(wanted, taken, "answer {answers}");
		let slipped = free.decide_with(&view, &legal, &|seed| game.imagine(PlayerId(0), seed));
		slips += u32::from(slipped != wanted);
		game.apply(PlayerId(0), legal[wanted]).unwrap();
		answers += 1;
	}
	assert!(slips > 0, "{slips} of {answers} answers");
}

#[test]
fn the_bot_follows_its_line_and_says_why() {
	let mut game = Engine::new(Harvest, (), 3, Policy::solo()).unwrap();
	let mut bot = SearchBot::new(Worth, AsListed, SKILLED, 9);
	assert!(Decider::<Harvest>::explain(&bot).is_none());
	let mut answer = |game: &mut Engine<Harvest>| {
		let view = game.view(Viewer::Player(PlayerId(0)));
		let legal = game.legal_choices(PlayerId(0));
		let index = bot.decide_with(&view, &legal, &|seed| game.imagine(PlayerId(0), seed));
		let said = bot.explain().expect("a searching bot explains");
		game.apply(PlayerId(0), legal[index]).unwrap();
		(legal[index], said)
	};
	let sim = &mut game;
	let (first, said) = answer(sim);
	assert!(!said.planned);
	assert_eq!(said.line[0], (PlayerId(0), first));
	assert_eq!(said.line.len(), ACTIONS as usize);
	assert!(said.complete);
	assert!(!said.others.is_empty());
	// The line gains something the evaluation names.
	assert!(
		said.gains.iter().any(|(_, gain)| *gain > 0),
		"{:?}",
		said.gains
	);
	let line = said.line.clone();
	// The next two answers are the line's, with no new search.
	for step in &line[1..] {
		let (act, said) = answer(sim);
		assert_eq!(act, step.1);
		assert!(said.planned);
	}
}

/// An imagined game shows its player what the real one shows, whatever the seed, and the other
/// player's stash in it does not come from the real one.
#[test]
fn an_imagined_game_looks_the_same_to_its_player() {
	let game = Engine::new(Harvest, (), 5, Policy::solo()).unwrap();
	let me = PlayerId(0);
	let mine = serde_json::to_string(&game.view(Viewer::Player(me))).unwrap();
	let mut stashes = std::collections::BTreeSet::new();
	for seed in 0..20 {
		let sim = game.imagine(me, seed).unwrap();
		let seen = Harvest.view(sim.state(), sim.pending(), Viewer::Player(me));
		assert_eq!(serde_json::to_string(&seen).unwrap(), mine);
		stashes.insert(sim.state().stash[1]);
	}
	assert_eq!(stashes.len(), 4);
}

/// A host that gives no world: the bot hands the decision to the decider it was given.
#[test]
fn without_a_world_the_other_decider_answers() {
	let game = Engine::new(Harvest, (), 5, Policy::solo()).unwrap();
	let view = game.view(Viewer::Player(PlayerId(0)));
	let legal = game.legal_choices(PlayerId(0));
	let mut alone = SearchBot::new(Worth, AsListed, SKILLED, 1);
	assert_eq!(alone.decide(&view, &legal), 0);
	struct Last;
	impl Decider<Harvest> for Last {
		fn decide(&mut self, _: &FarmView, legal: &[Act]) -> usize {
			legal.len() - 1
		}
	}
	let mut helped = SearchBot::new(Worth, AsListed, SKILLED, 1).or(Box::new(Last));
	assert_eq!(helped.decide(&view, &legal), legal.len() - 1);
	assert!(helped.explain().is_none());
}

/// A bot told that its answer is no longer wanted gives up at once: it tries almost nothing
/// and keeps no line of that search. Asked again, it searches.
#[test]
fn a_search_told_to_stop_gives_up_at_once() {
	use std::sync::atomic::{AtomicBool, Ordering};
	let game = Engine::new(Harvest, (), 3, Policy::solo()).unwrap();
	let view = game.view(Viewer::Player(PlayerId(0)));
	let legal = game.legal_choices(PlayerId(0));
	let mut bot = SearchBot::new(Worth, AsListed, SKILLED, 9);
	let stale = Arc::new(AtomicBool::new(true));
	let asked = stale.clone();
	bot.stop_when(Arc::new(move || asked.load(Ordering::Relaxed)));
	let index = bot.decide_with(&view, &legal, &|seed| game.imagine(PlayerId(0), seed));
	assert!(index < legal.len());
	assert!(
		bot.explain().is_none(),
		"nothing of a stopped search is kept"
	);
	stale.store(false, Ordering::Relaxed);
	bot.decide_with(&view, &legal, &|seed| game.imagine(PlayerId(0), seed));
	let said = bot.explain().expect("it searched this time");
	assert!(said.nodes > 16, "{} nodes", said.nodes);
}

/// A bot reads its budget of time on the clock its host gives (a browser has no other).
#[test]
fn a_bot_reads_its_time_on_the_clock_it_is_given() {
	use std::sync::atomic::{AtomicU64, Ordering};
	static READ: AtomicU64 = AtomicU64::new(0);
	// Each reading is a second later: the first one after the start is past every limit.
	fn clock() -> std::time::Duration {
		std::time::Duration::from_secs(READ.fetch_add(1, Ordering::Relaxed))
	}
	let hurried = Level {
		name: "hurried",
		budget: Budget {
			time: Some(std::time::Duration::from_millis(5)),
			deepest: 0,
			..Budget::nodes(u32::MAX / 8)
		},
		..SKILLED
	};
	let game = Engine::new(Harvest, (), 3, Policy::solo()).unwrap();
	let mut bot = SearchBot::new(Worth, AsListed, hurried, 9).timed_by(clock);
	let view = game.view(Viewer::Player(PlayerId(0)));
	let legal = game.legal_choices(PlayerId(0));
	let index = bot.decide_with(&view, &legal, &|seed| game.imagine(PlayerId(0), seed));
	assert!(index < legal.len());
	assert!(READ.load(Ordering::Relaxed) >= 2);
}

/// The clock ends a search that found no line yet, after four times its budget of time.
#[test]
fn the_clock_ends_a_search_with_no_line() {
	let sim = farm(4, 0);
	// A depth of 0 lets no line reach its end; the nodes would let it go on for long.
	let budget = Budget {
		time: Some(std::time::Duration::from_millis(5)),
		deepest: 0,
		..Budget::nodes(u32::MAX / 8)
	};
	let start = std::time::Instant::now();
	let found = turn_search(&sim, &Worth, &EndFirst, budget);
	assert!(start.elapsed() < std::time::Duration::from_secs(2));
	assert!(found.is_none_or(|found| !found.complete));
}

#[test]
fn a_level_is_changed_by_the_names_of_its_numbers() {
	let mut level = SKILLED;
	for (name, value) in [
		("nodes", 1),
		("widest", 2),
		("deepest", 3),
		("worlds", 4),
		("noise", 5),
		("slip", -6),
		("reply", 7),
		("guesses", 8),
		("answer", 9),
		("rethink", 1),
	] {
		assert!(level.set(name, value), "{name}");
	}
	let budget = Budget {
		nodes: 1,
		widest: 2,
		deepest: 3,
		..SKILLED.budget
	};
	let changed = Level {
		name: SKILLED.name,
		budget,
		worlds: 4,
		noise: 5,
		slip: -6,
		reply: 7,
		guesses: 8,
		answer: 9,
		rethink: true,
	};
	assert_eq!(level, changed);
	for (name, value) in [("nodes", -1), ("rethink", 2), ("name", 1), ("", 1)] {
		assert!(!level.set(name, value), "{name}");
	}
	assert_eq!(level, changed);
}
