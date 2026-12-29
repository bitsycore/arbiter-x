//! A complete toy game on the generic kernel ("race to 10"): players alternately add 1 or 2 to
//! a shared counter; whoever reaches 10 wins. Used to test the kernel itself (undo, tabletop,
//! consent, replay) independently of any card game, and as the smallest example of a `Ruleset`: a
//! second ruleset on the kernel, played, undone, replayed and hashed through the kernel's API only.

use arbiter_x_kernel::{
	Decider, Enforcement, Engine, EngineError, GameRng, Issue, Pending, PlayerId, Policy,
	ProposalKind, ProposalOutcome, RandomBot, RuleError, RuleKey, Ruleset, TableOp, Viewer,
	check_replay, play_checked,
};
use serde::Serialize;

const TARGET: u32 = 10;

#[derive(Debug, Clone, Hash, PartialEq, Eq)]
struct RaceState {
	counter: u32,
	turn: PlayerId,
	winner: Option<PlayerId>,
	/// A hidden "secret" per player, to test redaction.
	secrets: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum RaceDecision {
	Add,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct Add(u32);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
enum RaceEvent {
	Added {
		player: PlayerId,
		amount: u32,
		total: u32,
	},
	Edited {
		by: PlayerId,
	},
	Won {
		player: PlayerId,
	},
}

#[derive(Debug, Serialize)]
struct RaceView {
	counter: u32,
	my_secret: Option<u32>,
}

struct Race;

impl Ruleset for Race {
	type Setup = ();
	type State = RaceState;
	type Decision = RaceDecision;
	type Choice = Add;
	type Event = RaceEvent;
	type View = RaceView;
	type SetupError = std::fmt::Error;

	fn game_name(&self) -> &'static str {
		"race"
	}

	fn ruleset_id(&self) -> &str {
		"race-1"
	}

	fn setup(
		&self,
		_: (),
		rng: &mut GameRng,
		_: &mut Vec<RaceEvent>,
	) -> Result<RaceState, std::fmt::Error> {
		Ok(RaceState {
			counter: 0,
			turn: PlayerId(0),
			winner: None,
			secrets: vec![rng.below(100), rng.below(100)],
		})
	}

	fn advance(
		&self,
		state: &mut RaceState,
		_: &mut GameRng,
		events: &mut Vec<RaceEvent>,
	) -> Pending<RaceDecision> {
		if state.winner.is_none() && state.counter >= TARGET {
			let winner = PlayerId(1 - state.turn.0);
			state.winner = Some(winner);
			events.push(RaceEvent::Won { player: winner });
		}
		match state.winner {
			Some(winner) => Pending::GameOver {
				winner: Some(winner),
			},
			None => Pending::Awaiting {
				player: state.turn,
				decision: RaceDecision::Add,
			},
		}
	}

	fn legal_choices(&self, _: &RaceState, _: PlayerId, _: &RaceDecision) -> Vec<Add> {
		vec![Add(1), Add(2)]
	}

	fn rule_for(&self, _: &RaceDecision) -> RuleKey {
		RuleKey("race.add")
	}

	fn apply_choice(
		&self,
		state: &mut RaceState,
		_: &mut GameRng,
		player: PlayerId,
		choice: Add,
		events: &mut Vec<RaceEvent>,
	) {
		state.counter += choice.0;
		state.turn = PlayerId(1 - player.0);
		events.push(RaceEvent::Added {
			player,
			amount: choice.0,
			total: state.counter,
		});
	}

	fn concede(
		&self,
		state: &mut RaceState,
		_: &mut GameRng,
		player: PlayerId,
		_: &mut Vec<RaceEvent>,
	) -> Result<(), RuleError> {
		state.winner = Some(PlayerId(1 - player.0));
		Ok(())
	}

	fn active_players(&self, _: &RaceState) -> Vec<PlayerId> {
		vec![PlayerId(0), PlayerId(1)]
	}

	fn view(&self, state: &RaceState, _: &Pending<RaceDecision>, viewer: Viewer) -> RaceView {
		let my_secret = match viewer {
			Viewer::Player(player) => Some(state.secrets[player.index()]),
			Viewer::Omniscient => Some(state.secrets[0]),
			Viewer::Spectator => None,
		};
		RaceView {
			counter: state.counter,
			my_secret,
		}
	}

	fn redact(&self, event: &RaceEvent, _: Viewer) -> RaceEvent {
		event.clone()
	}

	fn apply_table_op(
		&self,
		state: &mut RaceState,
		_: &mut GameRng,
		player: PlayerId,
		op: &TableOp,
		events: &mut Vec<RaceEvent>,
	) -> Result<(), RuleError> {
		match op {
			TableOp::Custom { name, args } if name == "set_counter" => {
				state.counter = args.get("value").and_then(|text| text.parse().ok()).ok_or(
					RuleError::Illegal {
						rule: RuleKey("race.table"),
						reason: "value".into(),
					},
				)?;
				events.push(RaceEvent::Edited { by: player });
				Ok(())
			}
			_ => Err(RuleError::Illegal {
				rule: RuleKey("race.table"),
				reason: "unsupported".into(),
			}),
		}
	}

	fn validate(&self, state: &RaceState) -> Vec<Issue> {
		if state.counter > TARGET + 1 {
			vec![Issue {
				rule: RuleKey("race.counter"),
				message: format!("counter {} is impossible", state.counter),
			}]
		} else {
			Vec::new()
		}
	}
}

const P1: PlayerId = PlayerId(0);
const P2: PlayerId = PlayerId(1);

fn set_counter(value: u32) -> TableOp {
	TableOp::Custom {
		name: "set_counter".into(),
		args: [("value".to_string(), value.to_string())].into(),
	}
}

#[test]
fn strict_mode_enforces_turns_and_legality() {
	let mut game = Engine::new(Race, (), 1, Policy::solo()).unwrap();
	assert_eq!(
		game.apply(P2, Add(1)),
		Err(EngineError::NotYourDecision { expected: P1 })
	);
	assert!(matches!(
		game.apply(P1, Add(3)),
		Err(EngineError::Illegal { .. })
	));
	assert_eq!(
		game.table(P1, set_counter(5)),
		Err(EngineError::NotTabletop)
	);
	game.apply(P1, Add(2)).unwrap();
	assert_eq!(game.state().counter, 2);
}

#[test]
fn undo_restores_state_rng_and_log() {
	let mut game = Engine::new(Race, (), 1, Policy::solo()).unwrap();
	game.apply(P1, Add(2)).unwrap();
	let hash_after_first = game.state_hash();
	game.apply(P2, Add(1)).unwrap();
	game.apply(P1, Add(2)).unwrap();
	assert_eq!(game.journal().len(), 3);
	assert_eq!(
		game.propose(P1, ProposalKind::Undo { to_entry: 1 }),
		Ok(ProposalOutcome::Executed)
	);
	assert_eq!(game.state_hash(), hash_after_first);
	assert_eq!(game.journal().len(), 1);
	assert_eq!(game.log().len(), 1);
	assert_eq!(game.pending().player(), Some(P2));
	assert!(matches!(
		game.propose(P1, ProposalKind::Undo { to_entry: 5 }),
		Err(EngineError::UndoOutOfRange { .. })
	));
}

#[test]
fn history_window_limits_undo() {
	let policy = Policy {
		max_history: 2,
		..Policy::solo()
	};
	let mut game = Engine::new(Race, (), 1, policy).unwrap();
	for player in [P1, P2, P1, P2] {
		game.apply(player, Add(1)).unwrap();
	}
	assert_eq!(game.undo_range(), 2..4);
	assert!(matches!(
		game.propose(P1, ProposalKind::Undo { to_entry: 1 }),
		Err(EngineError::UndoOutOfRange { .. })
	));
	game.propose(P1, ProposalKind::Undo { to_entry: 2 })
		.unwrap();
	assert_eq!(game.state().counter, 2);
}

#[test]
fn competitive_policy_forbids_tabletop_and_undo() {
	let mut game = Engine::new(Race, (), 1, Policy::competitive()).unwrap();
	game.apply(P1, Add(1)).unwrap();
	assert!(matches!(
		game.propose(
			P1,
			ProposalKind::SwitchEnforcement {
				to: Enforcement::Tabletop
			}
		),
		Err(EngineError::PermissionDenied { .. })
	));
	assert!(matches!(
		game.propose(P1, ProposalKind::Undo { to_entry: 0 }),
		Err(EngineError::PermissionDenied { .. })
	));
}

#[test]
fn casual_policy_needs_consent() {
	let mut game = Engine::new(Race, (), 1, Policy::casual()).unwrap();
	let outcome = game
		.propose(
			P1,
			ProposalKind::SwitchEnforcement {
				to: Enforcement::Tabletop,
			},
		)
		.unwrap();
	let ProposalOutcome::AwaitingConsent { id } = outcome else {
		panic!("expected a consent request")
	};
	assert_eq!(game.enforcement(), Enforcement::Strict);
	assert!(matches!(
		game.respond(P1, id, true),
		Err(EngineError::CannotAnswer { .. })
	));
	assert_eq!(
		game.respond(P2, id, false),
		Ok(ProposalOutcome::Rejected { id })
	);
	assert_eq!(game.enforcement(), Enforcement::Strict);
	let ProposalOutcome::AwaitingConsent { id } = game
		.propose(
			P1,
			ProposalKind::SwitchEnforcement {
				to: Enforcement::Tabletop,
			},
		)
		.unwrap()
	else {
		panic!()
	};
	assert_eq!(game.respond(P2, id, true), Ok(ProposalOutcome::Executed));
	assert_eq!(game.enforcement(), Enforcement::Tabletop);
}

#[test]
fn tabletop_edits_then_back_to_strict_only_when_valid() {
	let mut game = Engine::new(Race, (), 1, Policy::solo()).unwrap();
	game.propose(
		P1,
		ProposalKind::SwitchEnforcement {
			to: Enforcement::Tabletop,
		},
	)
	.unwrap();
	game.table(P2, set_counter(50)).unwrap();
	let back = ProposalKind::SwitchEnforcement {
		to: Enforcement::Strict,
	};
	assert!(matches!(
		game.propose(P1, back.clone()),
		Err(EngineError::InvalidState { .. })
	));
	game.table(P2, set_counter(9)).unwrap();
	game.propose(P1, back).unwrap();
	assert_eq!(game.enforcement(), Enforcement::Strict);
	// Undo can also rewind the mode switch itself.
	game.propose(P1, ProposalKind::Undo { to_entry: 3 })
		.unwrap();
	assert_eq!(game.enforcement(), Enforcement::Tabletop);
}

#[test]
fn journal_replays_to_the_same_hash() {
	let mut game = Engine::new(Race, (), 42, Policy::solo()).unwrap();
	game.apply(P1, Add(2)).unwrap();
	game.propose(
		P2,
		ProposalKind::SwitchEnforcement {
			to: Enforcement::Tabletop,
		},
	)
	.unwrap();
	game.table(P2, set_counter(7)).unwrap();
	game.propose(
		P2,
		ProposalKind::SwitchEnforcement {
			to: Enforcement::Strict,
		},
	)
	.unwrap();
	game.apply(P2, Add(2)).unwrap();
	game.apply(P1, Add(1)).unwrap();
	assert_eq!(game.pending(), &Pending::GameOver { winner: Some(P1) });
	let replayed = Engine::replay(Race, (), 42, Policy::solo(), game.journal()).unwrap();
	assert_eq!(replayed.state_hash(), game.state_hash());
}

#[test]
fn views_are_per_viewer() {
	let game = Engine::new(Race, (), 3, Policy::solo()).unwrap();
	assert_eq!(game.view(Viewer::Spectator).my_secret, None);
	assert_eq!(
		game.view(Viewer::Player(P2)).my_secret,
		Some(game.state().secrets[1])
	);
}

/// The generic self-play loop plays this toy game to its end with the generic random bots,
/// checks its invariants after every decision, and every game replays from its journal to the
/// same state hash: the kernel's whole play path, through the kernel's API only.
#[test]
fn random_bots_finish_and_every_game_replays() {
	let mut winners = [0u32; 2];
	for seed in 0..40 {
		let mut game = Engine::new(Race, (), seed, Policy::solo()).unwrap();
		let mut deciders: Vec<Box<dyn Decider<Race>>> = vec![
			Box::new(RandomBot::new(seed)),
			Box::new(RandomBot::new(seed + 1000)),
		];
		let result = play_checked(&mut game, &mut deciders, 100, 1).unwrap();
		let winner = result.winner.expect("a race always ends");
		winners[winner.index()] += 1;
		assert!(game.state().counter >= TARGET);
		assert_eq!(result.final_hash, game.state_hash());
		assert_eq!(game.journal().len() as u32, result.decisions);
		check_replay(&game, Race, (), seed, Policy::solo()).unwrap();
	}
	assert!(winners[0] > 0 && winners[1] > 0, "{winners:?}");
}

/// Undo, then another line of play: the journal holds only the new line, it replays to the
/// same hash, and the same answers on a new engine reach that hash too (the hash is the
/// state's, not the history's).
#[test]
fn undo_then_another_line_replays() {
	let mut game = Engine::new(Race, (), 7, Policy::solo()).unwrap();
	let start = game.state_hash();
	game.apply(P1, Add(1)).unwrap();
	assert_ne!(game.state_hash(), start);
	let after_first = game.state_hash();
	game.apply(P2, Add(1)).unwrap();
	let old_line = game.state_hash();
	game.propose(P1, ProposalKind::Undo { to_entry: 1 })
		.unwrap();
	assert_eq!(game.state_hash(), after_first);
	game.apply(P2, Add(2)).unwrap();
	assert_ne!(game.state_hash(), old_line);
	assert_eq!(game.state().counter, 3);
	let replayed = Engine::replay(Race, (), 7, Policy::solo(), game.journal()).unwrap();
	assert_eq!(replayed.state_hash(), game.state_hash());
	assert_eq!(replayed.state(), game.state());
	let mut fresh = Engine::new(Race, (), 7, Policy::solo()).unwrap();
	fresh.apply(P1, Add(1)).unwrap();
	fresh.apply(P2, Add(2)).unwrap();
	assert_eq!(fresh.state_hash(), game.state_hash());
	assert_eq!(fresh.log(), game.log());
}

/// Events reach each viewer through the rules' redaction, and a concession ends the game.
#[test]
fn events_and_concession_through_the_kernel() {
	let mut game = Engine::new(Race, (), 5, Policy::solo()).unwrap();
	let events = game.apply(P1, Add(2)).unwrap();
	assert_eq!(
		game.events_for(&events, Viewer::Spectator),
		vec![RaceEvent::Added {
			player: P1,
			amount: 2,
			total: 2,
		}]
	);
	game.concede(P2).unwrap();
	assert_eq!(game.pending(), &Pending::GameOver { winner: Some(P1) });
	assert!(game.legal_choices(P1).is_empty());
	check_replay(&game, Race, (), 5, Policy::solo()).unwrap();
}

/// A `Sim` taken from a game plays the same answers to the same state as the game does, and a
/// fork goes its own way without touching the game it was taken from.
#[test]
fn a_sim_plays_like_the_engine_and_forks_apart() {
	let mut game = Engine::new(Race, (), 7, Policy::solo()).unwrap();
	game.apply(P1, Add(1)).unwrap();
	let mut sim = game.sim();
	let fork = sim.fork();
	while !sim.is_over() {
		let player = sim.player().unwrap();
		let choice = sim.legal()[0].clone();
		assert_eq!(game.legal_choices(player), sim.legal());
		game.apply(player, choice.clone()).unwrap();
		sim.apply(choice);
		assert_eq!(game.pending(), sim.pending());
		assert_eq!(game.state().counter, sim.state().counter);
	}
	assert!(sim.legal().is_empty());
	assert!(!fork.is_over());
	assert_eq!(fork.state().counter, 1);
}
