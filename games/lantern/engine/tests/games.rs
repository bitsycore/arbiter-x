//! Whole games of Lantern Duel: they end, replay to the same state, and hide what they must.

use arbiter_x_core::{
	Decider, Engine, ObjectId, PairScore, Pending, PlayerId, Policy, RandomBot, Ruleset, Viewer,
	check_imagined, check_replay, play_checked,
};
use arbiter_x_lantern::bot::{EASY, HARD, bot};
use arbiter_x_lantern::{Choice, Event, LanternDuel, Setup, Target, View};

type Seats = Vec<Box<dyn Decider<LanternDuel>>>;

fn game(seed: u64) -> Engine<LanternDuel> {
	Engine::new(LanternDuel, Setup, seed, Policy::competitive()).expect("setup cannot fail")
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
		check_replay(&engine, LanternDuel, Setup, seed, Policy::competitive()).expect("replay");
	}
}

#[test]
fn the_hard_bot_beats_the_easy_one() {
	let mut score = PairScore::default();
	for seed in 0..40 {
		// The same seed twice, the bots swapping seats.
		score.add([0, 1].map(|hard| {
			let mut engine = game(seed);
			let mut seats: Seats = vec![Box::new(bot(EASY, seed)), Box::new(bot(EASY, seed))];
			seats[hard] = Box::new(bot(HARD, seed));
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

#[test]
fn a_guard_must_be_attacked_first() {
	use arbiter_x_lantern::cards::Kind;
	// Find a game where the second player holds a Gatekeeper and the first a Scout.
	let seed = (0..500)
		.find(|seed| {
			let engine = game(*seed);
			let has = |player: u8, kind| {
				engine
					.state()
					.seat(PlayerId(player))
					.hand
					.iter()
					.any(|card| card.kind == kind)
			};
			has(0, Kind::Scout) && has(1, Kind::Gatekeeper)
		})
		.expect("such a deal");
	let mut engine = game(seed);
	let card = |engine: &Engine<LanternDuel>, player: u8, kind| -> ObjectId {
		let hand = &engine.state().seat(PlayerId(player)).hand;
		hand.iter()
			.find(|card| card.kind == kind)
			.expect("in hand")
			.id
	};
	let play = |engine: &mut Engine<LanternDuel>, player: u8, kind| {
		let card = card(engine, player, kind);
		engine
			.apply(PlayerId(player), Choice::Play { card, target: None })
			.expect("legal");
		card
	};
	let scout = play(&mut engine, 0, Kind::Scout);
	engine.apply(PlayerId(0), Choice::EndTurn).expect("legal");
	engine.apply(PlayerId(1), Choice::EndTurn).expect("legal");
	engine.apply(PlayerId(0), Choice::EndTurn).expect("legal");
	let guard = play(&mut engine, 1, Kind::Gatekeeper);
	engine.apply(PlayerId(1), Choice::EndTurn).expect("legal");
	assert!(matches!(
		engine.pending(),
		Pending::Awaiting {
			player: PlayerId(0),
			..
		}
	));
	let attacks: Vec<Target> = engine
		.legal_choices(PlayerId(0))
		.into_iter()
		.filter_map(|choice| match choice {
			Choice::Attack { unit, target } if unit == scout => Some(target),
			_ => None,
		})
		.collect();
	assert_eq!(attacks, vec![Target::Unit(guard)]);
	// The Scout dies on the Gatekeeper, which keeps 1 damage.
	engine
		.apply(
			PlayerId(0),
			Choice::Attack {
				unit: scout,
				target: Target::Unit(guard),
			},
		)
		.expect("legal");
	assert!(engine.state().seat(PlayerId(0)).field.is_empty());
	assert_eq!(engine.state().seat(PlayerId(1)).field[0].damage, 1);
}
