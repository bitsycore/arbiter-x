//! Whole games of Lantern Duel: they end, replay to the same state, and hide what they must.

use arbiter_x_kernel::{
	Decider, Engine, GameRng, ObjectId, PairScore, PlayerId, Policy, RandomBot, Ruleset, Viewer,
	check_imagined, check_replay, play_checked,
};
use arbiter_x_kernel_lantern::bot::{EASY, HARD, bot};
use arbiter_x_kernel_lantern::cards::Kind;
use arbiter_x_kernel_lantern::{
	Choice, Decision, Event, LIFE, LanternDuel, Setup, State, Target, Unit, View,
};

type Seats = Vec<Box<dyn Decider<LanternDuel>>>;

fn game(seed: u64) -> Engine<LanternDuel> {
	Engine::new(LanternDuel::here(), Setup, seed, Policy::competitive()).expect("setup cannot fail")
}

#[test]
fn random_games_end_and_replay() {
	for seed in 0..300 {
		let mut engine = game(seed);
		let mut seats: Seats = vec![
			Box::new(RandomBot::new(seed)),
			Box::new(RandomBot::new(seed + 1)),
		];
		let result = play_checked(&mut engine, &mut seats, 5_000, 1).expect("a legal game");
		assert!(result.winner.is_some(), "seed {seed}: no winner");
		check_replay(
			&engine,
			LanternDuel::here(),
			Setup,
			seed,
			Policy::competitive(),
		)
		.expect("replay");
	}
}

#[test]
fn the_hard_bot_beats_the_easy_one() {
	let rules = LanternDuel::here();
	let mut score = PairScore::default();
	for seed in 0..40 {
		// The same seed twice, the bots swapping seats.
		score.add([0, 1].map(|hard| {
			let mut engine = game(seed);
			let mut seats: Seats = vec![
				Box::new(bot(&rules, EASY, seed)),
				Box::new(bot(&rules, EASY, seed)),
			];
			seats[hard] = Box::new(bot(&rules, HARD, seed));
			let result = play_checked(&mut engine, &mut seats, 5_000, 1).expect("a legal game");
			result.winner.map(|winner| winner.index() == hard)
		}));
	}
	let (share, _) = score.share().expect("pairs were played");
	assert!(share > 62.5, "the hard bot won {share:.1}% of 80 games");
}

#[test]
fn a_view_hides_the_other_hand() {
	let mut engine = game(7);
	let mut seats: Seats = vec![Box::new(RandomBot::new(1)), Box::new(RandomBot::new(2))];
	play_checked(&mut engine, &mut seats, 12, 1).expect("a legal game");
	for player in [PlayerId(0), PlayerId(1)] {
		let view: View = engine.view(Viewer::Player(player));
		let other = 1 - player.index();
		assert!(
			view.seats[player.index()]
				.hand
				.iter()
				.all(|card| card.kind.is_some())
		);
		assert!(
			view.seats[other]
				.hand
				.iter()
				.all(|card| card.kind.is_none())
		);
		// A world imagined by a player looks the same to that player.
		check_imagined(&engine, player, 99)
			.expect("an honest world")
			.expect("the game imagines");
	}
	let spectator: View = engine.view(Viewer::Spectator);
	assert!(
		spectator
			.seats
			.iter()
			.flat_map(|seat| &seat.hand)
			.all(|card| card.kind.is_none())
	);
	let drew = Event::Drew {
		player: PlayerId(0),
		card: engine.state().seat(PlayerId(0)).hand.first().copied(),
	};
	let hidden = Event::Drew {
		player: PlayerId(0),
		card: None,
	};
	assert_eq!(
		engine.rules().redact(&drew, Viewer::Player(PlayerId(1))),
		hidden
	);
	assert_eq!(
		engine.rules().redact(&drew, Viewer::Player(PlayerId(0))),
		drew
	);
}

// ==================
// MARK: One rule at a time
// ==================

/// A game at the first player's first decision, both with 6 Energy, for a rule to be tried.
fn duel() -> (State, GameRng) {
	let mut rng = GameRng::from_seed(1);
	let rules = LanternDuel::here();
	let Ok(mut state) = rules.setup(Setup, &mut rng, &mut Vec::new());
	rules.advance(&mut state, &mut rng, &mut Vec::new());
	for seat in &mut state.seats {
		(seat.energy, seat.energy_max) = (6, 6);
	}
	(state, rng)
}

/// The kind of card of that id.
fn named(id: &str) -> Kind {
	LanternDuel::here().list().named(id).expect("a card")
}

/// A card of that kind in the player's hand, its last card: taken from its deck, or already
/// held.
fn give(state: &mut State, player: PlayerId, kind: &str) -> ObjectId {
	let seat = &mut state.seats[player.index()];
	let card = match seat.deck.iter().position(|card| card.kind == named(kind)) {
		Some(at) => seat.deck.remove(at),
		None => {
			let at = seat.hand.iter().position(|card| card.kind == named(kind));
			seat.hand.remove(at.expect("in the deck or the hand"))
		}
	};
	seat.hand.push(card);
	card.id
}

/// A unit of that kind on the player's field, ready to attack.
fn stand(state: &mut State, player: PlayerId, kind: &str) -> ObjectId {
	let card = give(state, player, kind);
	let seat = &mut state.seats[player.index()];
	let held = seat.hand.pop().expect("just given");
	seat.field.push(Unit {
		card: held,
		damage: 0,
		ready: true,
	});
	card
}

fn plays(state: &State, player: PlayerId, card: ObjectId) -> Vec<Option<Target>> {
	LanternDuel::here()
		.legal_choices(state, player, &Decision::Turn)
		.into_iter()
		.filter_map(|choice| match choice {
			Choice::Play {
				card: played,
				target,
			} if played == card => Some(target),
			_ => None,
		})
		.collect()
}

/// A legal answer given: what happened.
fn answer(state: &mut State, rng: &mut GameRng, player: PlayerId, choice: Choice) -> Vec<Event> {
	let legal = LanternDuel::here().legal_choices(state, player, &Decision::Turn);
	assert!(legal.contains(&choice), "{choice:?} is not legal");
	let mut events = Vec::new();
	LanternDuel::here().apply_choice(state, rng, player, choice, &mut events);
	LanternDuel::here().advance(state, rng, &mut events);
	events
}

const P1: PlayerId = PlayerId(0);
const P2: PlayerId = PlayerId(1);

#[test]
fn a_guard_closes_its_player_to_attacks() {
	let (mut state, _) = duel();
	let scout = stand(&mut state, P1, "scout");
	let firebolt = give(&mut state, P1, "firebolt");
	let lightning = give(&mut state, P1, "lightning");
	let spark = give(&mut state, P1, "spark");
	let theirs = stand(&mut state, P2, "scout");
	let attacks = |state: &State| -> Vec<Target> {
		LanternDuel::here()
			.legal_choices(state, P1, &Decision::Turn)
			.into_iter()
			.filter_map(|choice| match choice {
				Choice::Attack { unit, target } if unit == scout => Some(target),
				_ => None,
			})
			.collect()
	};
	// No Guard: the player is open to attacks. A spell aims at what it says.
	assert_eq!(
		attacks(&state),
		vec![Target::Unit(theirs), Target::Player(P2)]
	);
	assert_eq!(plays(&state, P1, firebolt), vec![Some(Target::Player(P2))]);
	assert_eq!(plays(&state, P1, spark), vec![Some(Target::Unit(theirs))]);
	let guard = stand(&mut state, P2, "gatekeeper");
	// A Guard: units attack that side's units only. Spells are aimed as before.
	let units = vec![Target::Unit(theirs), Target::Unit(guard)];
	assert_eq!(attacks(&state), units);
	assert_eq!(plays(&state, P1, firebolt), vec![Some(Target::Player(P2))]);
	assert_eq!(
		plays(&state, P1, spark),
		units.iter().copied().map(Some).collect::<Vec<_>>()
	);
	assert_eq!(
		plays(&state, P1, lightning),
		units
			.into_iter()
			.chain([Target::Player(P2)])
			.map(Some)
			.collect::<Vec<_>>()
	);
}

#[test]
fn a_shield_takes_the_first_hit_of_a_turn_and_the_rest_of_it() {
	let (mut state, mut rng) = duel();
	let riders = ["rider", "rider"].map(|kind| stand(&mut state, P1, kind));
	let hit = |unit| Choice::Attack {
		unit,
		target: Target::Player(P2),
	};
	let events = answer(&mut state, &mut rng, P1, hit(riders[0]));
	assert!(events.contains(&Event::Shielded {
		player: P2,
		broke: true
	}));
	let events = answer(&mut state, &mut rng, P1, hit(riders[1]));
	assert!(events.contains(&Event::Shielded {
		player: P2,
		broke: false
	}));
	assert_eq!((state.seat(P2).life, state.seat(P2).shields), (LIFE, 2));
	// The next turn is another one: a hit breaks another Shield.
	answer(&mut state, &mut rng, P1, Choice::EndTurn);
	assert!(!state.seat(P2).shielded);
	answer(&mut state, &mut rng, P2, Choice::EndTurn);
	answer(&mut state, &mut rng, P1, hit(riders[0]));
	assert_eq!((state.seat(P2).life, state.seat(P2).shields), (LIFE, 1));
	// With no Shield left, damage is taken.
	state.seats[1].shields = 0;
	state.seats[1].shielded = false;
	answer(&mut state, &mut rng, P1, hit(riders[1]));
	assert_eq!(state.seat(P2).life, LIFE - 3);
}

#[test]
fn a_sacrifice_takes_from_the_energy_maximum() {
	let (mut state, mut rng) = duel();
	let warden = give(&mut state, P1, "warden");
	let bargain = give(&mut state, P1, "bargain");
	let hand = state.seat(P1).hand.len();
	answer(
		&mut state,
		&mut rng,
		P1,
		Choice::Play {
			card: warden,
			target: None,
		},
	);
	assert_eq!((state.seat(P1).energy, state.seat(P1).energy_max), (3, 4));
	answer(
		&mut state,
		&mut rng,
		P1,
		Choice::Play {
			card: bargain,
			target: None,
		},
	);
	assert_eq!((state.seat(P1).energy, state.seat(P1).energy_max), (2, 3));
	assert_eq!(state.seat(P1).hand.len(), hand - 2 + 3);
	// It grows back one a turn.
	answer(&mut state, &mut rng, P1, Choice::EndTurn);
	answer(&mut state, &mut rng, P2, Choice::EndTurn);
	assert_eq!((state.seat(P1).energy, state.seat(P1).energy_max), (4, 4));
	// A maximum smaller than the Sacrifice: the card is not played.
	let warden = give(&mut state, P1, "warden");
	state.seats[0].energy_max = 1;
	assert_eq!(plays(&state, P1, warden), vec![]);
}

#[test]
fn a_unit_does_its_effect_when_it_enters() {
	let (mut state, mut rng) = duel();
	// Nothing to aim at: the Archer is played without a target.
	let archer = give(&mut state, P1, "archer");
	assert_eq!(plays(&state, P1, archer), vec![None]);
	let scout = stand(&mut state, P2, "scout");
	assert_eq!(plays(&state, P1, archer), vec![Some(Target::Unit(scout))]);
	let events = answer(
		&mut state,
		&mut rng,
		P1,
		Choice::Play {
			card: archer,
			target: Some(Target::Unit(scout)),
		},
	);
	assert!(
		events
			.iter()
			.any(|event| matches!(event, Event::Died { card, .. } if card.id == scout))
	);
	assert_eq!(state.seat(P1).field.len(), 1);
	// The Hearth Keeper gives life, never more than a game starts with.
	state.seats[0].life = LIFE - 1;
	let keeper = give(&mut state, P1, "keeper");
	let events = answer(
		&mut state,
		&mut rng,
		P1,
		Choice::Play {
			card: keeper,
			target: None,
		},
	);
	assert_eq!(state.seat(P1).life, LIFE);
	assert!(events.contains(&Event::Healed {
		player: P1,
		amount: 1
	}));
	answer(&mut state, &mut rng, P1, Choice::EndTurn);
	answer(&mut state, &mut rng, P2, Choice::EndTurn);
	let lamplighter = give(&mut state, P1, "lamplighter");
	let hand = state.seat(P1).hand.len();
	answer(
		&mut state,
		&mut rng,
		P1,
		Choice::Play {
			card: lamplighter,
			target: None,
		},
	);
	assert_eq!(state.seat(P1).hand.len(), hand);
}
