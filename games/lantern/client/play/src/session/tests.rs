use std::collections::HashSet;

use super::*;
use crate::library::tests::data;

fn start(seed: u64) -> Start {
	Start { level: 0, seed }
}

/// A bot that shares no memory with the table (a browser's worker) plays the game again from
/// its seed and its choices, from either seat, and answers what it is asked.
#[test]
fn a_bot_elsewhere_answers_from_the_games_script() {
	use arbiter_x_play::thinker::{question_text, verdict_index};
	let library = Arc::new(data());
	let mut brain = brain(&library);
	for seat in [PlayerId(0), PlayerId(1)] {
		let deal = Deal {
			seat,
			..Deal::of(start(4))
		};
		let mut session = Session::with(library.clone(), deal, Policy::solo());
		for _ in 0..12 {
			let (player, _) = session.asked().expect("a question");
			let script = Script::of(&session.engine, player, (), session.deal.seed);
			let text = question_text(1, LEVELS[0].name, 3, session.answers(), script);
			let index = verdict_index(&brain(&text)).expect("an answer");
			let choice = session.engine.legal_choices(player).swap_remove(index);
			session.apply(player, choice).expect("legal");
		}
	}
}

/// Whole games, any legal answer against the bot: every question and answer has its words, and
/// no card named in the log is one the player may not see.
#[test]
fn a_game_is_played_to_its_end_in_words() {
	let library = Arc::new(data());
	let mut named = 0;
	for seed in 0..12 {
		let mut session = Session::new(library.clone(), start(seed));
		let mut seen: HashSet<String> = HashSet::new();
		while !session.over() {
			assert!(session.answers() < 5_000, "seed {seed} does not end");
			let state = session.state();
			let shown = (state.seats.iter())
				.flat_map(|seat| seat.cards().collect::<Vec<_>>())
				.filter(|held| words::known(&session, held.id).is_some());
			seen.extend(shown.map(|held| library.card(held.kind).id.clone()));
			let at = session.answers();
			let events = if session.my_turn_to_answer() {
				let legal = session.legal();
				assert!(!words::question(&session).is_empty());
				for choice in &legal {
					assert!(!words::choice(&session, *choice).contains("a card"));
				}
				session.answer(legal[at * 7 % legal.len()])
			} else {
				session.bot_answers(true, true)
			};
			let events = events.expect("answered");
			let told = events.iter().filter_map(|event| match event {
				Event::Drew { card, .. } => *card,
				Event::Played { card, .. } | Event::Died { card, .. } => Some(*card),
				_ => None,
			});
			seen.extend(told.map(|held| library.card(held.kind).id.clone()));
			for (_, line) in session.log.iter().filter(|(of, _)| *of == at) {
				assert!(line.said.text.starts_with(char::is_uppercase), "{line:?}");
				for (_, card) in &line.said.links {
					named += 1;
					assert!(seen.contains(card), "{}: {card}", line.said.text);
				}
			}
			let theirs = &session.state().seat(session.them()).hand;
			assert!((theirs.iter()).all(|held| words::known(&session, held.id).is_none()));
		}
		assert!(session.log().count() > 20);
		assert!(!session.can_undo() && !session.undo(), "the end stays");
	}
	assert!(named > 300);
}

/// A piece says why it can't be used exactly when no answer uses it.
#[test]
fn what_cannot_be_used_says_why() {
	let library = Arc::new(data());
	for seed in 0..8 {
		let mut session = Session::new(library.clone(), start(seed));
		while !session.over() {
			let legal = session.legal();
			let seat = session.state().seat(session.me());
			let units = seat.field.iter().map(|unit| unit.card.id);
			let pieces = seat.hand.iter().map(|held| held.id).chain(units);
			for id in pieces {
				let used = legal.iter().any(|choice| match choice {
					Choice::Play { card, .. } => *card == id,
					Choice::Attack { unit, .. } => *unit == id,
					_ => false,
				});
				assert_eq!(words::why_not(&session, id).is_none(), used, "seed {seed}");
			}
			if session.my_turn_to_answer() {
				let choice = legal[session.answers() * 5 % legal.len()];
				session.answer(choice).expect("given");
			} else {
				session.bot_answers(true, true).expect("the bot's");
			}
		}
	}
}

/// Who goes first is told before anything is answered, stays there through an undo, and is
/// no choice to go back to.
#[test]
fn who_goes_first_is_told() {
	let mut firsts = HashSet::new();
	for seed in 0..8 {
		let mut session = Session::new(Arc::new(data()), start(seed));
		let told = |session: &Session| session.log().next().map(|line| line.said.text.clone());
		let said = told(&session).expect("a line");
		firsts.insert(said.clone());
		play_on(&mut session, 2);
		assert!(!session.steps().iter().any(|step| step.label == said));
		while session.undo() {}
		assert_eq!(told(&session), Some(said));
	}
	assert_eq!(
		firsts,
		HashSet::from(["You go first".into(), "The bot goes first".into()])
	);
}

/// A game after `given` choices of the player.
pub(crate) fn played(given: usize) -> Session {
	let mut session = Session::new(Arc::new(data()), start(4));
	play_on(&mut session, given);
	session
}

/// A whole game, played by habit.
pub(crate) fn finished(seed: u64) -> Session {
	let mut session = Session::new(Arc::new(data()), start(seed));
	while !session.over() {
		if session.my_turn_to_answer() {
			let choice = session.habit().expect("an answer");
			session.answer(choice).expect("given");
		} else {
			session.bot_answers(true, true).expect("the bot's");
		}
	}
	session
}

/// Plays until the player has given that many more, and must give another.
fn play_on(session: &mut Session, mut given: usize) {
	loop {
		if !session.my_turn_to_answer() {
			session.bot_answers(true, true).expect("the bot's");
		} else if given == 0 {
			return;
		} else {
			given -= 1;
			let choice = session.habit().expect("an answer");
			session.answer(choice).expect("given");
		}
	}
}

/// All that a game shows and hides.
fn whole(session: &Session) -> (Vec<Line>, u64, usize) {
	let log = session.log().cloned().collect();
	(log, session.engine.state_hash(), session.answers())
}

#[test]
fn undo_goes_back_to_what_the_player_gave_and_redo_comes_again() {
	let mut session = played(12);
	let before = whole(&session);
	let steps = session.steps();
	assert_eq!(steps.iter().filter(|step| step.mine).count(), 12);
	assert!(steps.iter().any(|step| !step.mine), "the bot's are listed");
	let mut back = 0;
	while session.can_undo() {
		let mut left = session.steps().into_iter();
		let last = left.find(|step| step.mine && !step.undone);
		assert!(session.undo());
		back += 1;
		assert_eq!(Some(session.answers()), last.map(|step| step.at));
		assert!(session.my_turn_to_answer() && session.can_redo());
		let said = session.log().last().map(|line| line.weight);
		assert_eq!(said, Some(Weight::Back));
	}
	assert_eq!(back, 12);
	assert!(!session.undo());
	assert!(session.steps().iter().all(|step| step.undone));
	for _ in 0..12 {
		assert!(session.redo());
		assert!(session.my_turn_to_answer());
	}
	assert!(!session.can_redo() && !session.redo());
	assert_eq!(whole(&session), before);
	assert_eq!(session.steps(), steps);
	// Any step of the list, both ways.
	let mine = steps.iter().filter(|step| step.mine);
	let given: Vec<usize> = mine.map(|step| step.at).collect();
	assert!(session.go_back(given[7]));
	assert_eq!(session.answers(), given[7]);
	assert!(session.go_forward(given[3]));
	assert_eq!(session.answers(), given[2], "up to the next one");
	assert!(session.go_forward(given[0]));
	assert_eq!(whole(&session), before);
	assert!(!session.go_back(before.2), "nothing is there yet");
}

#[test]
fn another_answer_after_an_undo_is_another_game() {
	let mut session = played(8);
	let length = session.answers();
	assert!(session.undo() && session.undo());
	while session.legal().len() < 2 {
		assert!(session.undo());
	}
	// The same answer keeps the rest of what was taken back.
	let at = session.answers();
	let (_, same) = session.redo.next().expect("taken back");
	let same = *same;
	session.answer(same).expect("legal");
	assert!(session.can_redo());
	assert!(session.go_back(at));
	let mut legal = session.legal();
	legal.retain(|choice| *choice != same);
	session.answer(legal.remove(0)).expect("legal");
	assert!(!session.can_redo());
	assert!(session.steps().iter().all(|step| !step.undone));
	// The bot is asked again where it had been asked before the undo.
	play_on(&mut session, 6);
	assert!(session.answers() > length);
	session.concede().expect("given up");
	assert!(!session.can_undo() && !session.can_redo());
}

#[test]
fn the_bot_is_asked_again_after_an_undo() {
	let mut session = played(3);
	while session.my_turn_to_answer() {
		let ends = session.legal().contains(&Choice::EndTurn);
		let choice = ends.then_some(Choice::EndTurn).or_else(|| session.habit());
		session.answer(choice.expect("an answer")).expect("legal");
	}
	// Asked and not waited for: what it says then is not taken after the undo.
	assert!(session.bot_answers(false, false).is_none());
	let at = session.answers();
	assert!(session.undo());
	assert!(
		session.bot_answers(true, true).is_none(),
		"the player's turn"
	);
	assert!(session.redo());
	assert_eq!(session.answers(), at);
	assert!(session.bot_answers(true, true).is_some());
	assert_eq!(session.answers(), at + 1);
}
