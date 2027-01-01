//! Whole games of Lantern Duel: they end, replay to the same state, and hide what they must.

use arbiter_x_kernel::{
	Decider, Engine, GameRng, ObjectId, PairScore, PlayerId, Policy, RandomBot, Ruleset, Viewer,
	check_imagined, check_replay, play_checked,
};
use arbiter_x_kernel_lantern::bot::{EASY, HARD, bot};
use arbiter_x_kernel_lantern::cards::{DECK, Kind, Tier};
use arbiter_x_kernel_lantern::{
	Choice, Decision, End, Event, Held, LIFE, LanternDuel, Lit, OPENING_HAND, Setup, State, Target,
	Unit, View,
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
// MARK: The deal
// ==================

/// Every game deals both pools whole: 28 common cards and 12 rare ones to each player, never all
/// the copies of one, in one shuffled pile.
#[test]
fn the_pools_are_split_between_the_players() {
	let rules = LanternDuel::here();
	let (mut firsts, mut rare_tops) = ([0; 2], 0);
	// How many times a player had each count of copies, by pool.
	let mut counts = [[0; 4]; 2];
	for seed in 0..200 {
		let engine = game(seed);
		let state = engine.state();
		assert_eq!(rules.validate(state), vec![], "seed {seed}");
		firsts[state.turn.index()] += 1;
		for seat in &state.seats {
			assert_eq!(seat.hand.len(), OPENING_HAND);
			assert_eq!(seat.pile.len() + seat.hand.len(), DECK);
			let rare = |held: &Held| rules.card(held.kind).tier == Tier::Rare;
			assert_eq!(seat.cards().filter(rare).count(), 12);
			let top = &seat.pile[seat.pile.len() - DECK / 2..];
			rare_tops += top.iter().filter(|held| rare(held)).count();
			for kind in rules.list().kinds() {
				let copies = seat.cards().filter(|held| held.kind == kind).count();
				counts[rules.card(kind).tier as usize][copies] += 1;
			}
		}
	}
	assert!(
		firsts.iter().all(|count| *count > 60),
		"who starts is drawn: {firsts:?}"
	);
	// One to three copies of a common card, one or two of a rare one, and each of them happens.
	let [[no_common, commons @ ..], [no_rare, one, two, three]] = counts;
	assert_eq!((no_common, no_rare, three), (0, 0, 0));
	assert!(commons.iter().all(|count| *count > 800), "{commons:?}");
	assert_eq!((one, two), (1_600, 1_600));
	// The rare cards are mixed all along a pile.
	let share = f64::from(rare_tops as u32) / f64::from(400 * 20);
	assert!((0.27..0.33).contains(&share), "{share}");
}

/// What a player imagines is a deal the rules may have made, all along a game, and not the
/// real one: the same world for each seed.
#[test]
fn an_imagined_world_is_a_possible_deal() {
	let rules = LanternDuel::here();
	for seed in 0..40 {
		let mut engine = game(seed);
		let mut seats: Seats = vec![
			Box::new(RandomBot::new(seed)),
			Box::new(RandomBot::new(seed + 1)),
		];
		play_checked(&mut engine, &mut seats, 10 + seed as u32 * 3, 1).expect("a legal game");
		for viewer in [P1, P2] {
			let world = rules.imagine(engine.state(), viewer, 7).expect("a world");
			assert_eq!(rules.validate(&world), vec![], "seed {seed}");
			assert_eq!(
				rules.imagine(engine.state(), viewer, 7),
				Some(world.clone())
			);
			// It says nothing of where the hidden cards really are.
			let again = rules.imagine(&world, viewer, 7).expect("a world");
			assert_eq!(again, world, "seed {seed}");
			assert_ne!(&world, engine.state());
		}
	}
}

// ==================
// MARK: One rule at a time
// ==================

const P1: PlayerId = PlayerId(0);
const P2: PlayerId = PlayerId(1);

/// A game at the first player's first decision, both with 7 Energy, for a rule to be tried.
fn duel() -> (State, GameRng) {
	let rules = LanternDuel::here();
	// A seed whose first player is the first seat.
	for seed in 1.. {
		let mut rng = GameRng::from_seed(seed);
		let Ok(mut state) = rules.setup(Setup, &mut rng, &mut Vec::new());
		if state.turn != P1 {
			continue;
		}
		rules.advance(&mut state, &mut rng, &mut Vec::new());
		for seat in &mut state.seats {
			(seat.energy, seat.energy_max) = (7, 7);
		}
		return (state, rng);
	}
	unreachable!()
}

/// The kind of card of that id.
fn named(id: &str) -> Kind {
	LanternDuel::here().list().named(id).expect("a card")
}

/// A new card of that kind in the player's hand, its last card.
fn give(state: &mut State, player: PlayerId, kind: &str) -> ObjectId {
	let id = ObjectId(
		1_000
			+ state
				.seats
				.iter()
				.map(|seat| seat.cards().count() as u32)
				.sum::<u32>(),
	);
	let hand = &mut state.seats[player.index()].hand;
	hand.push(Held {
		id,
		kind: named(kind),
	});
	id
}

/// A unit of that kind on the player's field, ready to attack.
fn stand(state: &mut State, player: PlayerId, kind: &str) -> ObjectId {
	let id = give(state, player, kind);
	let seat = &mut state.seats[player.index()];
	let card = seat.hand.pop().expect("just given");
	seat.field.push(Unit {
		card,
		damage: 0,
		gear: None,
		ready: true,
		fresh: false,
	});
	id
}

fn legal(state: &State, player: PlayerId) -> Vec<Choice> {
	LanternDuel::here().legal_choices(state, player, &Decision::Turn)
}

fn plays(state: &State, player: PlayerId, card: ObjectId) -> Vec<Option<Target>> {
	(legal(state, player).into_iter())
		.filter_map(|choice| match choice {
			Choice::Play {
				card: played,
				target,
			} if played == card => Some(target),
			_ => None,
		})
		.collect()
}

fn attacks(state: &State, player: PlayerId, attacker: ObjectId) -> Vec<Target> {
	(legal(state, player).into_iter())
		.filter_map(|choice| match choice {
			Choice::Attack { unit, target } if unit == attacker => Some(target),
			_ => None,
		})
		.collect()
}

/// A legal answer given: what happened.
fn answer(state: &mut State, rng: &mut GameRng, player: PlayerId, choice: Choice) -> Vec<Event> {
	assert!(
		legal(state, player).contains(&choice),
		"{choice:?} is not legal"
	);
	let mut events = Vec::new();
	LanternDuel::here().apply_choice(state, rng, player, choice, &mut events);
	LanternDuel::here().advance(state, rng, &mut events);
	events
}

/// The turn ends and the next player draws its card.
fn pass(state: &mut State, rng: &mut GameRng) -> Vec<Event> {
	let player = state.turn;
	answer(state, rng, player, Choice::EndTurn)
}

const fn play(card: ObjectId, target: Option<Target>) -> Choice {
	Choice::Play { card, target }
}

/// A player draws the top card of its pile as its turn starts, and what its cards say.
#[test]
fn cards_are_drawn_from_the_top() {
	let (mut state, mut rng) = duel();
	let top = state.seats[1].pile.last().copied();
	let events = pass(&mut state, &mut rng);
	let drew = Event::Drew {
		player: P2,
		card: top,
	};
	assert_eq!(events.last(), Some(&drew));
	assert_eq!(state.seats[1].hand.last().copied(), top);
	let insight = give(&mut state, P2, "insight");
	state.seats[1].energy = 2;
	let (hand, pile) = (state.seats[1].hand.len(), state.seats[1].pile.len());
	answer(&mut state, &mut rng, P2, play(insight, None));
	assert_eq!(state.seats[1].hand.len(), hand + 1);
	assert_eq!(state.seats[1].pile.len(), pile - 2);
}

#[test]
fn a_player_with_no_card_left_to_draw_loses() {
	let (mut state, mut rng) = duel();
	state.seats[1].pile.truncate(1);
	pass(&mut state, &mut rng);
	assert_eq!((state.seats[1].pile.len(), state.over), (0, None));
	pass(&mut state, &mut rng);
	let events = pass(&mut state, &mut rng);
	assert_eq!(
		events.last(),
		Some(&Event::Won {
			winner: P1,
			how: End::NoCards
		})
	);
}

/// Damage stays through the other player's turn, then goes as its player's turn starts, and is
/// said.
#[test]
fn a_unit_heals_as_its_players_turn_starts() {
	let (mut state, mut rng) = duel();
	let mine = stand(&mut state, P1, "giant");
	let theirs = stand(&mut state, P2, "giant");
	stand(&mut state, P2, "scout");
	for seat in &mut state.seats {
		seat.field[0].damage = 3;
	}
	let mended = |events: &[Event]| -> Vec<(ObjectId, u8)> {
		let mended = events.iter().filter_map(|event| match event {
			Event::Mended { card, amount } => Some((card.id, *amount)),
			_ => None,
		});
		mended.collect()
	};
	// Only who was hurt is said.
	assert_eq!(mended(&pass(&mut state, &mut rng)), vec![(theirs, 3)]);
	let damage = |state: &State| [0, 1].map(|seat| state.seats[seat].field[0].damage);
	assert_eq!(damage(&state), [3, 0]);
	assert_eq!(mended(&pass(&mut state, &mut rng)), vec![(mine, 3)]);
	assert_eq!(damage(&state), [0, 0]);
}

/// A player with fewer units as its turn starts has 1 more Energy, for that turn.
#[test]
fn a_player_with_fewer_units_has_more_energy() {
	let (mut state, mut rng) = duel();
	let rallied =
		|events: &[Event]| (events.iter()).any(|event| matches!(event, Event::Rallied { .. }));
	assert!(!rallied(&pass(&mut state, &mut rng)), "as many units");
	stand(&mut state, P2, "scout");
	assert!(rallied(&pass(&mut state, &mut rng)));
	assert_eq!((state.seat(P1).energy, state.seat(P1).energy_max), (8, 7));
	// Not the player who has more.
	assert!(!rallied(&pass(&mut state, &mut rng)));
	assert_eq!(state.seat(P2).energy, 7);
	stand(&mut state, P1, "scout");
	assert!(!rallied(&pass(&mut state, &mut rng)));
	assert_eq!(state.seat(P1).energy, 7);
}

/// A Shield that breaks gives its player a card; with an empty pile it gives none.
#[test]
fn a_broken_shield_gives_a_card() {
	let (mut state, mut rng) = duel();
	let riders = ["rider", "rider"].map(|kind| stand(&mut state, P1, kind));
	let hit = |unit| Choice::Attack {
		unit,
		target: Target::Player(P2),
	};
	let hand = state.seat(P2).hand.len();
	answer(&mut state, &mut rng, P1, hit(riders[0]));
	assert_eq!(state.seat(P2).hand.len(), hand + 1);
	// The same Shield still holds: one card only.
	answer(&mut state, &mut rng, P1, hit(riders[1]));
	assert_eq!(state.seat(P2).hand.len(), hand + 1);
	pass(&mut state, &mut rng);
	pass(&mut state, &mut rng);
	state.seats[1].pile.clear();
	let hand = state.seat(P2).hand.len();
	answer(&mut state, &mut rng, P1, hit(riders[0]));
	assert_eq!((state.seat(P2).hand.len(), state.over), (hand, None));
}

#[test]
fn a_guard_closes_its_player_to_attacks() {
	let (mut state, _) = duel();
	let scout = stand(&mut state, P1, "scout");
	let firebolt = give(&mut state, P1, "firebolt");
	let caller = give(&mut state, P1, "caller");
	let spark = give(&mut state, P1, "spark");
	let theirs = stand(&mut state, P2, "scout");
	// No Guard: the player is open to attacks. A spell aims at what it says.
	assert_eq!(
		attacks(&state, P1, scout),
		vec![Target::Unit(theirs), Target::Player(P2)]
	);
	assert_eq!(plays(&state, P1, firebolt), vec![Some(Target::Player(P2))]);
	assert_eq!(plays(&state, P1, spark), vec![Some(Target::Unit(theirs))]);
	let guard = stand(&mut state, P2, "gatekeeper");
	// A Guard: units attack that side's units only. Spells are aimed as before.
	let units = vec![Target::Unit(theirs), Target::Unit(guard)];
	let aimed: Vec<_> = units.iter().copied().map(Some).collect();
	assert_eq!(attacks(&state, P1, scout), units);
	assert_eq!(plays(&state, P1, firebolt), vec![Some(Target::Player(P2))]);
	assert_eq!(plays(&state, P1, spark), aimed);
	let any = [aimed, vec![Some(Target::Player(P2))]].concat();
	assert_eq!(plays(&state, P1, caller), any);
}

#[test]
fn a_shield_takes_the_first_hit_of_a_turn_and_the_rest_of_it() {
	let (mut state, mut rng) = duel();
	let riders = ["rider", "rider"].map(|kind| stand(&mut state, P1, kind));
	let hit = |unit| Choice::Attack {
		unit,
		target: Target::Player(P2),
	};
	let shielded = |broke| Event::Shielded { player: P2, broke };
	let events = answer(&mut state, &mut rng, P1, hit(riders[0]));
	assert!(events.contains(&shielded(true)));
	let events = answer(&mut state, &mut rng, P1, hit(riders[1]));
	assert!(events.contains(&shielded(false)));
	assert_eq!((state.seat(P2).life, state.seat(P2).shields), (LIFE, 2));
	// The next turn is another one: a hit breaks another Shield.
	pass(&mut state, &mut rng);
	assert!(!state.seat(P2).shielded);
	pass(&mut state, &mut rng);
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
	answer(&mut state, &mut rng, P1, play(warden, None));
	assert_eq!((state.seat(P1).energy, state.seat(P1).energy_max), (4, 6));
	// It grows back one a turn.
	pass(&mut state, &mut rng);
	pass(&mut state, &mut rng);
	assert_eq!((state.seat(P1).energy, state.seat(P1).energy_max), (7, 7));
	// A maximum smaller than the Sacrifice: the card is not played.
	let warden = give(&mut state, P1, "warden");
	state.seats[0].energy_max = 0;
	assert_eq!(plays(&state, P1, warden), vec![]);
	let why = LanternDuel::here().why_not(&state, P1, warden);
	assert!(why.is_some_and(|why| why.contains("Sacrifice")));
}

#[test]
fn a_unit_does_its_effect_when_it_enters() {
	let (mut state, mut rng) = duel();
	// Nothing to aim at: the Archer is played without a target.
	let archer = give(&mut state, P1, "archer");
	assert_eq!(plays(&state, P1, archer), vec![None]);
	let scout = stand(&mut state, P2, "scout");
	let aimed = Some(Target::Unit(scout));
	assert_eq!(plays(&state, P1, archer), vec![aimed]);
	let events = answer(&mut state, &mut rng, P1, play(archer, aimed));
	assert!(
		(events.iter()).any(|event| matches!(event, Event::Died { card, .. } if card.id == scout))
	);
	// It attacks next turn, not this one.
	assert_eq!(attacks(&state, P1, archer), vec![]);
	// The Hearth Keeper gives life, never more than a game starts with.
	state.seats[0].life = LIFE - 1;
	let keeper = give(&mut state, P1, "keeper");
	let events = answer(&mut state, &mut rng, P1, play(keeper, None));
	assert_eq!(state.seat(P1).life, LIFE);
	assert!(events.contains(&Event::Healed {
		player: P1,
		amount: 1
	}));
	pass(&mut state, &mut rng);
	pass(&mut state, &mut rng);
	assert_eq!(attacks(&state, P1, archer), vec![Target::Player(P2)]);
	// The dragon reaches every enemy unit, and asks for no target.
	let units = ["scout", "gatekeeper"].map(|kind| stand(&mut state, P2, kind));
	let dragon = give(&mut state, P1, "dragon");
	assert_eq!(plays(&state, P1, dragon), vec![None]);
	answer(&mut state, &mut rng, P1, play(dragon, None));
	let left: Vec<_> = (state.seat(P2).field.iter())
		.map(|unit| (unit.card.id, unit.damage))
		.collect();
	assert_eq!(left, vec![(units[1], 2)]);
}

#[test]
fn a_spell_needs_what_it_reaches() {
	let (mut state, mut rng) = duel();
	let rules = LanternDuel::here();
	let snuff = give(&mut state, P1, "snuff");
	let wildfire = give(&mut state, P1, "wildfire");
	for card in [snuff, wildfire] {
		assert_eq!(plays(&state, P1, card), vec![]);
		let why = rules.why_not(&state, P1, card);
		assert_eq!(why, Some("There is no enemy unit"));
	}
	let giant = stand(&mut state, P2, "giant");
	assert_eq!(plays(&state, P1, wildfire), vec![None]);
	let aimed = Some(Target::Unit(giant));
	assert_eq!(plays(&state, P1, snuff), vec![aimed]);
	answer(&mut state, &mut rng, P1, play(snuff, aimed));
	assert!(state.seat(P2).field.is_empty());
	state.seats[0].energy = 3;
	assert_eq!(
		rules.why_not(&state, P1, wildfire),
		Some("Not enough Energy")
	);
	assert_eq!(
		rules.why_not(&state, P2, state.seats[1].hand[0].id),
		Some("It is not your turn")
	);
}

#[test]
fn a_gear_is_carried_until_its_unit_dies() {
	let (mut state, mut rng) = duel();
	let rules = LanternDuel::here();
	let shield = give(&mut state, P1, "shield");
	assert_eq!(
		rules.why_not(&state, P1, shield),
		Some("You have no unit to carry it")
	);
	let scout = give(&mut state, P1, "scout");
	answer(&mut state, &mut rng, P1, play(scout, None));
	// A Gear goes to its player's own units.
	stand(&mut state, P2, "scout");
	let carrier = Some(Target::Unit(scout));
	assert_eq!(plays(&state, P1, shield), vec![carrier]);
	answer(&mut state, &mut rng, P1, play(shield, carrier));
	let unit = state.seat(P1).field[0];
	assert_eq!(
		(rules.strength(&unit, None), rules.has_guard(&unit)),
		(3, true)
	);
	assert_eq!(attacks(&state, P1, scout), vec![]);
	// Another takes its place; this one is Swift, so its unit may attack at once, and once.
	state.seats[0].energy = 7;
	let blade = give(&mut state, P1, "dawnblade");
	let events = answer(&mut state, &mut rng, P1, play(blade, carrier));
	assert!(
		(events.iter())
			.any(|event| matches!(event, Event::Dropped { card, .. } if card.id == shield))
	);
	let unit = state.seat(P1).field[0];
	assert_eq!(
		(rules.strength(&unit, None), rules.has_guard(&unit)),
		(4, false)
	);
	let hit = Choice::Attack {
		unit: scout,
		target: Target::Player(P2),
	};
	answer(&mut state, &mut rng, P1, hit);
	assert_eq!(attacks(&state, P1, scout), vec![]);
	let again = give(&mut state, P1, "dawnblade");
	state.seats[0].energy = 7;
	answer(&mut state, &mut rng, P1, play(again, carrier));
	assert_eq!(attacks(&state, P1, scout), vec![], "it has attacked");
	// Both are discarded when the unit dies.
	pass(&mut state, &mut rng);
	state.seats[0].field[0].damage = 3;
	let spark = give(&mut state, P2, "spark");
	state.seats[1].energy = 7;
	answer(&mut state, &mut rng, P2, play(spark, carrier));
	let discard: Vec<ObjectId> = (state.seat(P1).discard.iter())
		.map(|held| held.id)
		.collect();
	assert_eq!(discard, vec![shield, blade, scout, again]);
}

#[test]
fn a_lantern_burns_for_its_turns() {
	let (mut state, mut rng) = duel();
	let hearth = give(&mut state, P1, "hearth");
	state.seats[0].life = 1;
	answer(&mut state, &mut rng, P1, play(hearth, None));
	// It does nothing yet, then its effect at the start of each of its player's turns.
	assert_eq!(state.seat(P1).life, 1);
	let turns = [
		(4, Some(2), false),
		(7, Some(1), false),
		(10, None, true),
		(10, None, false),
	];
	for (life, left, out) in turns {
		pass(&mut state, &mut rng);
		let events = pass(&mut state, &mut rng);
		let burns = state.seat(P1).lantern.map(|lit: Lit| lit.left);
		assert_eq!((state.seat(P1).life, burns), (life, left));
		let went = |event: &Event| matches!(event, Event::WentOut { .. });
		assert_eq!(events.iter().any(went), out);
	}
	assert_eq!(state.seat(P1).discard[0].id, hearth);
	// A new one takes the place of the old.
	let cards = ["hearth", "war"].map(|kind| give(&mut state, P1, kind));
	state.seats[0].energy = 7;
	for card in cards {
		answer(&mut state, &mut rng, P1, play(card, None));
	}
	assert_eq!(
		state.seat(P1).lantern.map(|lit| lit.card.id),
		Some(cards[1])
	);
	assert_eq!(
		state.seat(P1).discard.last().map(|held| held.id),
		Some(cards[0])
	);
}

/// The War Lantern's strength counts at once and until it goes out.
#[test]
fn a_lantern_strengthens_its_players_units() {
	let (mut state, mut rng) = duel();
	let rules = LanternDuel::here();
	stand(&mut state, P1, "scout");
	let war = give(&mut state, P1, "war");
	answer(&mut state, &mut rng, P1, play(war, None));
	let strength = |state: &State| {
		let seat = state.seat(P1);
		rules.strength(&seat.field[0], seat.lantern)
	};
	assert_eq!(strength(&state), 3);
	// Hurt past its own strength, it lives by the Lantern, and has healed when that goes out.
	for turn in 1..=3 {
		state.seats[0].field[0].damage = 2;
		pass(&mut state, &mut rng);
		pass(&mut state, &mut rng);
		assert_eq!(strength(&state), if turn < 3 { 3 } else { 2 });
	}
	assert_eq!(state.seat(P1).field.len(), 1);
}
