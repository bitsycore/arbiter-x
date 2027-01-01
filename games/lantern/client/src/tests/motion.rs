//! A card shown whole, the answers that wait to be confirmed, what moves, and the spells the
//! other player plays.

use std::collections::HashSet;
use std::time::Duration;

use arbiter_x_kernel_lantern::cards::Type;
use arbiter_x_kit_card::fx::Effect;

use super::*;

/// Longer than anything that moves.
const LONG: Duration = Duration::from_secs(20);

impl Table {
	/// Lets everything under way land.
	pub(super) fn lands(&mut self) {
		self.stage.age(LONG);
		self.stage.moves.clear();
		self.stage.tick();
		self.banner = None;
	}

	/// The bot's answers one after the other, `seen` called after each while it moves.
	fn bot_moves(&mut self, mut seen: impl FnMut(&mut Table)) {
		while !self.session().over() && !self.session().my_turn_to_answer() {
			self.last_move = Instant::now() - BOT_PACE;
			if self.bot_plays() {
				seen(self);
				self.lands();
			} else {
				std::thread::sleep(Duration::from_millis(1));
			}
		}
	}

	pub(super) fn picture(&mut self, name: &str, (width, height): (i32, i32)) {
		let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/gui-shots");
		std::fs::create_dir_all(&folder).expect("the pictures' folder");
		let png = arbiter_x_table::shot_png(self, width, height, (0.0, 0.0));
		std::fs::write(folder.join(format!("lantern-{name}.png")), png).expect("a picture");
	}
}

fn attack(_: &Table, choice: Choice) -> bool {
	matches!(choice, Choice::Attack { .. })
}

/// A right click on a card shows it whole and holds the bot; the next press, right click or
/// Escape closes it and does nothing else.
#[test]
fn a_right_click_shows_a_card_whole() {
	let mut table = table(1);
	table.press(Button::Play);
	let Choice::Attack { unit, .. } = table.until(attack) else {
		panic!("an attack");
	};
	let at = table.edge(Hit::Piece(unit));
	table.right_click(at.x, at.y);
	assert_eq!(table.look.and_then(|looked| looked.piece), Some(unit));
	table.picture("look", WIDE);
	table.picture("look-phone", (780, 1688));
	table.drawn();
	assert!(!table.bot_plays());
	let given = table.session().answers();
	table.tap(at);
	assert!(table.look.is_none() && table.held.is_none() && table.picked.is_none());
	assert_eq!(table.session().answers(), given);
	table.drawn();
	table.right_click(at.x, at.y);
	table.escape();
	assert!(table.look.is_none() && table.open.is_none());
	table.right_click(at.x, at.y);
	table.right_click(at.x, at.y);
	assert!(table.look.is_none());
	// A hidden card: nothing to show.
	let hidden = table.session().state().seat(BOT).hand.first().copied();
	if let Some(rect) = hidden.and_then(|held| table.hits.rect_of(&Hit::Piece(held.id))) {
		table.right_click(rect.center_x(), rect.bottom - 4.0);
		assert!(table.look.is_none(), "a card nobody may see");
	}
}

/// The damage of a unit stays from turn to turn, and its card says so.
#[test]
fn a_card_says_the_damage_that_stays() {
	let mut table = table(1);
	table.press(Button::Play);
	let hurt = |table: &Table| {
		let field = &table.session().state().seat(ME).field;
		let unit = field.iter().find(|unit| unit.damage > 0)?;
		Some((unit.card.id, unit.damage))
	};
	table.until(|table, choice| choice == Choice::EndTurn && hurt(table).is_some());
	let (id, damage) = hurt(&table).expect("a unit");
	let said = crate::look::standing(table.session(), id);
	assert!(said.contains(&format!("{damage} damage on it")), "{said:?}");
}

/// A finger held on a card shows it, and lifting it plays nothing.
#[test]
fn a_held_finger_shows_a_card_whole() {
	let mut table = table(1);
	table.press(Button::Play);
	table.until(|table, _| table.in_turn() && table.my_hand().next().is_some());
	let id = table.my_hand().next().expect("a hand");
	let at = table.edge(Hit::Piece(id));
	table.touched(at.x, at.y);
	table.tick();
	assert!(table.look.is_none(), "not yet");
	std::thread::sleep(arbiter_x_kit::input::LONG_PRESS);
	table.tick();
	assert!(table.look.is_some());
	table.released(at.x, at.y);
	assert!(table.look.is_some() && table.held.is_none());
	table.touched(at.x, at.y);
	table.released(at.x, at.y);
	assert!(table.look.is_none());
}

/// An attack dropped on its target waits: its button, a second click or Return gives it,
/// Cancel, Escape or another drag does not.
#[test]
fn an_attack_waits_to_be_confirmed() {
	let mut table = table(1);
	table.press(Button::Play);
	let choice = table.until(attack);
	let given = table.session().answers();
	table.offers(choice, true, WIDE);
	assert_eq!(table.picked, Some(choice));
	assert_eq!(table.session().answers(), given, "it waits");
	table.picture("attack", WIDE);
	table.press(Button::Unpick);
	assert_eq!((table.picked, table.session().answers()), (None, given));
	table.offers(choice, true, WIDE);
	table.escape();
	assert!(table.picked.is_none() && table.open.is_none());
	table.offers(choice, true, WIDE);
	assert!(table.key(Key::Confirm));
	assert!(table.session().answers() > given);

	// A second click, on the attacker then on the target.
	for on_target in [false, true] {
		let choice = table.until(attack);
		let Choice::Attack { unit, target } = choice else {
			panic!("an attack");
		};
		let given = table.session().answers();
		table.offers(choice, true, WIDE);
		table.drawn();
		let hit = if on_target {
			aimed(target)
		} else {
			Hit::Piece(unit)
		};
		let at = table.rect_of(hit).expect("there").center();
		table.tap(at);
		assert!(table.session().answers() > given, "{hit:?}");
	}

	// Without the confirmations the drop is the attack.
	let choice = table.until(attack);
	table.act(Button::Confirms(false));
	let given = table.session().answers();
	table.offers(choice, true, WIDE);
	assert!(table.session().answers() > given);
}

/// End turn asks twice while something can still be done, by its button and by Return.
#[test]
fn the_end_of_the_turn_asks_twice() {
	let mut table = table(1);
	table.press(Button::Play);
	let could = |table: &Table, choice: Choice| {
		choice == Choice::EndTurn && table.legal.iter().any(|other| subject(*other).is_some())
	};
	let choice = table.until(could);
	let given = table.session().answers();
	table.press(Button::Answer(choice));
	assert!(table.ending);
	assert_eq!(table.session().answers(), given);
	table.picture("ending", WIDE);
	// Doing something else forgets it.
	table.escape();
	assert!(!table.ending && table.open.is_none());
	assert!(table.key(Key::Confirm));
	assert_eq!((table.ending, table.session().answers()), (true, given));
	assert!(table.key(Key::Confirm));
	assert!(table.session().answers() > given);
}

/// A game in motion: cards fly, a unit that dies breaks, the attacker strikes; all of it lands,
/// and going back shows none of it.
#[test]
fn what_happens_is_seen_and_lands() {
	let mut seen: HashSet<&'static str> = HashSet::new();
	let mut pictured = HashSet::new();
	for seed in 1..5 {
		let mut table = table(seed);
		table.press(Button::Play);
		table.still = false;
		let mut look = |table: &mut Table| {
			let now = table.stage.fx.iter().map(|playing| playing.effect.name());
			let now: HashSet<&'static str> = now.collect();
			// The middle of each kind of motion, once.
			if now.iter().any(|name| pictured.insert(*name)) {
				table.stage.age(Duration::from_millis(230));
				let mut names: Vec<_> = now.iter().copied().collect();
				names.sort_unstable();
				table.picture(&format!("motion-{}", names.join("-").to_lowercase()), WIDE);
			}
			seen.extend(now);
		};
		for turn in 0..200 {
			table.bot_moves(&mut look);
			if table.session().over() {
				break;
			}
			let choice = table.sensible();
			table.answer(choice);
			look(&mut table);
			table.lands();
			assert!(!table.stage.animating() && !table.stage.fx.playing());
			let rests = table.places();
			assert!((rests.iter()).all(|(spot, ..)| !table.stage.waiting(*spot)));
			for player in [ME, BOT] {
				assert_eq!(table.arriving(table.slots(player).discard), 0);
			}
			if turn == 20 {
				table.act(Button::Undo);
				assert_eq!(table.stage.fx.iter().count(), 0, "going back plays nothing");
				assert!(table.reveal.is_none());
				table.lands();
			}
		}
	}
	let kill = Effect::<()>::Kill(()).name();
	for name in [kill, "fly", "damage"] {
		let there = seen.iter().any(|other| other.eq_ignore_ascii_case(name));
		assert!(there, "no {name} in {seen:?}");
	}
}

/// A spell the bot plays is a popup: a click in it or any action puts it away, the eye of the
/// rail brings it back, and it goes at its next turn.
#[test]
fn a_spell_shown_is_put_away_and_back() {
	let mut table = table(1);
	table.press(Button::Play);
	table.until(|table, _| table.in_turn() && table.my_hand().next().is_some());
	table.still = false;
	let spell =
		|kind: &arbiter_x_kernel_lantern::cards::Kind| table.library.card(*kind).is == Type::Spell;
	let kind = table
		.library
		.rules
		.list()
		.kinds()
		.find(spell)
		.expect("a spell");
	let mut card = table.session().state().seat(ME).hand[0];
	card.kind = kind;
	let events = [Event::Played {
		player: BOT,
		card,
		target: None,
	}];
	let before = table.drawn_now();
	table.shows(&events, &before);
	table.lands();
	let open = |table: &Table| (table.reveal.as_ref()).is_some_and(|reveal| reveal.peek.open());
	assert!(open(&table));
	table.picture("reveal", WIDE);
	table.picture("reveal-phone", (780, 1688));
	table.drawn();
	let given = table.session().answers();
	let middle = table.reveal_strip().expect("open").panel.center();
	table.tap(middle);
	assert!(!open(&table), "a click in it puts it away");
	assert!(table.held.is_none() && table.session().answers() == given);
	for size in [PHONE, WIDE] {
		table.press_at(Button::Reveal, size);
		assert!(open(&table), "the eye brings it back");
		table.reveal_away();
	}
	table.press(Button::Reveal);
	// A press elsewhere goes on with the game.
	let id = table.my_hand().next().expect("a hand");
	table.drawn();
	let at = table.edge(Hit::Piece(id));
	table.pressed(at.x, at.y);
	assert!(!open(&table));
	table.released(at.x, at.y);
	let turn = Event::TurnStarted {
		player: BOT,
		number: 9,
	};
	let before = table.drawn_now();
	table.shows(&[turn], &before);
	assert!(table.reveal.is_none());
}

/// A unit that can't attack yet lies on its side as one that has attacked; a Swift one stands.
#[test]
fn a_unit_that_cannot_attack_lies() {
	let mut table = table(2);
	table.press(Button::Play);
	let mut seen = [0; 2];
	for _ in 0..60 {
		table.bot_moves(&mut |_: &mut Table| ());
		if table.session().over() {
			break;
		}
		let places = table.places();
		let session = table.session();
		for unit in (session.state().seats.iter()).flat_map(|seat| &seat.field) {
			let place = places
				.iter()
				.find(|(spot, ..)| *spot == crate::table::Spot::Card(unit.card.id));
			let (_, rect, _) = place.expect("a place");
			let stands = session.rules().can_attack(unit);
			assert_eq!(rect.height() > rect.width(), stands);
			seen[usize::from(unit.ready && unit.fresh)] += usize::from(!stands);
		}
		let choice = table.sensible();
		table.answer(choice);
	}
	assert!(seen.iter().all(|count| *count > 0), "{seen:?}");
}
