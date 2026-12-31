//! Short words for what is asked, what may be answered and what happened.

use arbiter_x_kernel::{ObjectId, PlayerId};
use arbiter_x_kernel_lantern::cards::{Kind, Type};
use arbiter_x_kernel_lantern::{Choice, Decision, End, Event, Held, Target, other};
use arbiter_x_play::words::{Linked, link};

use crate::session::Session;

/// "You", "The bot", or the other player's name.
pub fn who(session: &Session, player: PlayerId) -> &str {
	if player == session.me() {
		"You"
	} else {
		session.person.as_deref().unwrap_or("The bot")
	}
}

/// The same inside a sentence: "you", "the bot".
fn whom(session: &Session, player: PlayerId) -> &str {
	if player == session.me() {
		"you"
	} else {
		session.person.as_deref().unwrap_or("the bot")
	}
}

/// "Your", "The bot's", or the other player's name so.
pub fn whose(session: &Session, player: PlayerId) -> String {
	if player == session.me() {
		"Your".into()
	} else {
		format!("{}'s", who(session, player))
	}
}

/// The card of a piece, when the player may know it: not one of a pile, nor of the other hand.
pub fn known(session: &Session, id: ObjectId) -> Option<Kind> {
	let state = session.state();
	let mine = state.seat(session.me()).hand.iter().copied();
	let mut seen = (state.seats.iter())
		.flat_map(|seat| {
			(seat.field.iter())
				.flat_map(|unit| std::iter::once(unit.card).chain(unit.gear))
				.chain(seat.lantern.map(|lit| lit.card))
				.chain(seat.discard.iter().copied())
		})
		.chain(mine);
	seen.find(|held| held.id == id).map(|held| held.kind)
}

/// What a piece is called: its card's name, when it is seen.
pub fn piece(session: &Session, id: ObjectId) -> &str {
	known(session, id).map_or("a card", |kind| &session.library.card(kind).name)
}

fn target(session: &Session, target: Target) -> &str {
	match target {
		Target::Unit(id) => piece(session, id),
		Target::Player(player) => whom(session, player),
	}
}

fn cards(count: u8) -> String {
	if count == 1 {
		"a card".into()
	} else {
		format!("{count} cards")
	}
}

/// What the player is asked, in a few words.
pub fn question(session: &Session) -> String {
	let Some((player, decision)) = session.asked() else {
		return "The game is over".into();
	};
	if !session.my_turn_to_answer()
		&& let Some(held) = session.held_up()
	{
		return held;
	}
	if player != session.me() {
		return format!("{} is thinking", who(session, player));
	}
	match decision {
		Decision::Turn => "Your turn".into(),
		Decision::Draw { left } => format!("Draw {}: from which pile?", cards(*left)),
	}
}

/// Why the player's piece `id` is not one they can use now: a card of the hand to play, a unit
/// to attack with. None when it can, and for any other piece.
pub fn why_not(session: &Session, id: ObjectId) -> Option<String> {
	if session.over() || session.watched() {
		return None;
	}
	let (state, me) = (session.state(), session.me());
	let seat = state.seat(me);
	let unit = seat.field.iter().find(|unit| unit.card.id == id);
	if unit.is_none() && !seat.hand.iter().any(|held| held.id == id) {
		return None;
	}
	let (player, decision) = session.asked()?;
	if player != me {
		return Some(format!("Not now: it is {}'s turn", whom(session, player)));
	}
	if matches!(decision, Decision::Draw { .. }) {
		return Some("Draw a card first".into());
	}
	let Some(unit) = unit else {
		return session.rules().why_not(state, me, id).map(str::to_string);
	};
	if session.rules().can_attack(unit) {
		None
	} else if unit.ready {
		Some("It came this turn and can't attack yet".into())
	} else {
		Some("It has attacked this turn".into())
	}
}

/// An answer as a button or a list of the game's choices says it.
pub fn choice(session: &Session, choice: Choice) -> String {
	match choice {
		Choice::Draw { from } => format!("Draw from {}", from.name()),
		Choice::Play { card, target: None } => format!("Play {}", piece(session, card)),
		Choice::Play {
			card,
			target: Some(at),
		} => format!("Play {} on {}", piece(session, card), target(session, at)),
		Choice::Attack { unit, target: at } => {
			format!("{} attacks {}", piece(session, unit), target(session, at))
		}
		Choice::EndTurn => "End turn".into(),
	}
}

/// A choice about to be made, as the list of the game's choices says it.
pub fn step(session: &Session, made: Choice) -> String {
	choice(session, made)
}

/// How much a line of the log matters, and whose it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
	/// A turn begins.
	Turn(PlayerId),
	/// Said in passing.
	Note,
	/// Something a player did.
	Act(PlayerId),
	/// An attack.
	Fight(PlayerId),
	/// A unit dies.
	Lost,
	/// What changes the game, for that player: the other one's life or Shield is hit.
	Strong(PlayerId),
	/// The game's end.
	Won(PlayerId),
	/// The player went back to here.
	Back,
}

/// A line of the log: its words, with the cards they name (by their id).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
	pub said: Linked,
	pub weight: Weight,
}

fn line(weight: Weight, said: &str) -> Line {
	Line {
		said: Linked::read(said),
		weight,
	}
}

/// The log's line of an undo.
pub(crate) fn taken_back() -> Line {
	line(Weight::Back, "Taken back to here")
}

/// The log's first line: the player goes first, or the other one, the bot or a `person`.
/// Then its first turn.
pub(crate) fn first(person: Option<&str>, mine: bool, player: PlayerId) -> [Line; 2] {
	let who = if mine {
		"You"
	} else {
		person.unwrap_or("The bot")
	};
	let goes = if mine { "go" } else { "goes" };
	[
		line(Weight::Note, &format!("{who} {goes} first")),
		line(Weight::Turn(player), &format!("Turn 1 · {who}")),
	]
}

/// The log's lines of what happened at one answer, as the player sees it. The damage of a unit
/// has none: it is on the unit.
pub fn events(session: &Session, events: &[Event]) -> Vec<Line> {
	(events.iter())
		.filter_map(|event| self::event(session, event))
		.collect()
}

fn event(session: &Session, event: &Event) -> Option<Line> {
	let linked = |kind: Kind| {
		let card = session.library.card(kind);
		link(&card.id, &card.name)
	};
	let card = |held: Held| linked(held.kind);
	let name = |id: ObjectId| known(session, id).map_or_else(|| "a card".into(), linked);
	let at = |target: Target| match target {
		Target::Unit(id) => name(id),
		Target::Player(player) => whom(session, player).to_string(),
	};
	let (weight, said) = match *event {
		Event::TurnStarted { player, number } => (
			Weight::Turn(player),
			format!("Turn {number} · {}", who(session, player)),
		),
		Event::Drew {
			player,
			card: Some(held),
			..
		} => (
			Weight::Note,
			format!("{} drew {}", who(session, player), card(held)),
		),
		Event::Drew { player, from, .. } => (
			Weight::Note,
			format!("{} drew from {}", who(session, player), from.name()),
		),
		Event::Played {
			player,
			card: held,
			target,
		} => {
			let word = match session.library.card(held.kind).is {
				Type::Lantern => "lit",
				_ => "played",
			};
			let on = target.map_or_else(String::new, |target| format!(" on {}", at(target)));
			let said = format!("{} {word} {}{on}", who(session, player), card(held));
			(Weight::Act(player), said)
		}
		Event::Attacked {
			player,
			unit,
			target,
		} => (
			Weight::Fight(player),
			format!("{} attacked {}", name(unit), at(target)),
		),
		Event::Damaged {
			target: Target::Player(player),
			amount,
		} => (
			Weight::Strong(other(player)),
			format!("{} took {amount} damage", who(session, player)),
		),
		Event::Shielded {
			player,
			broke: true,
		} => (
			Weight::Strong(other(player)),
			format!(
				"{} Shield broke: no damage this turn",
				whose(session, player)
			),
		),
		Event::Shielded { player, .. } => (
			Weight::Note,
			format!("{} broken Shield still holds", whose(session, player)),
		),
		Event::Healed { player, amount } if amount > 0 => (
			Weight::Note,
			format!("{} gained {amount} life", who(session, player)),
		),
		Event::Burned { player, card: held } => {
			(Weight::Act(player), format!("{} burned", card(held)))
		}
		Event::WentOut { card: held, .. } => (Weight::Note, format!("{} went out", card(held))),
		Event::Dropped { card: held, .. } => (Weight::Note, format!("{} was dropped", card(held))),
		Event::Died { card: held, .. } => (Weight::Lost, format!("{} died", card(held))),
		Event::Won { winner, how } => {
			let loser = other(winner);
			let has = if loser == session.me() { "have" } else { "has" };
			let whom = whom(session, loser);
			let why = match how {
				End::Life => format!("{whom} {has} no life left"),
				End::NoCards => format!("{whom} {has} no card left to draw"),
				End::Conceded => format!("{whom} gave up"),
			};
			(
				Weight::Won(winner),
				format!("{} won: {why}", who(session, winner)),
			)
		}
		Event::Damaged { .. } | Event::Healed { .. } => return None,
	};
	Some(line(weight, &said))
}
