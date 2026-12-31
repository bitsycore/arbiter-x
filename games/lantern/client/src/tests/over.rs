//! What is over the table while the game goes on: an open pile, the log of a phone, the end;
//! what is quiet; what a piece that can't be used says.

use arbiter_x_play_lantern::GameRecord;

use super::*;

/// A discard pile open to be read stays open while the bot plays, and closes when the player
/// says so.
#[test]
fn an_open_pile_stays_while_the_bot_plays() {
	let mut table = table(1);
	table.press(Button::Play);
	table.until(|table, choice| {
		let state = table.session().state();
		choice == Choice::EndTurn && !state.seat(ME).discard.is_empty()
	});
	table.answer(Choice::EndTurn);
	assert!(!table.session().my_turn_to_answer(), "the bot's turn");
	table.drawn();
	let pile = table.hits.rect_of(&Hit::Discard(ME)).expect("a pile");
	table.tap(pile.center());
	let open = Some(Open::Discard(ME));
	assert_eq!(table.open, open);
	assert!(table.bot_plays());
	assert_eq!(table.open, open);
	while table.bot_plays() {}
	assert_eq!(table.open, open, "over what is asked then too");
	table.picture("discard", WIDE);
	table.press(Button::Close);
	assert!(table.open.is_none());
}

/// An upright phone has its log over the table.
#[test]
fn a_phone_opens_its_log() {
	let mut table = table(1);
	table.press_at(Button::Play, PHONE);
	table.until(|table, _| table.session().answers() > 20);
	table.press_at(Button::ShowLog, PHONE);
	assert_eq!(table.open, Some(Open::Log));
	table.picture("log-phone", (780, 1688));
	table.press_at(Button::Close, PHONE);
	assert!(table.open.is_none());
	table.drawn();
	assert!(!table.has(&Button::ShowLog), "a rail has it");
}

/// A watched game that stands still draws no frame, and one being thought about neither.
#[test]
fn nothing_is_drawn_while_nothing_moves() {
	let kept = Kept::new("quiet");
	let mut table = kept.table();
	table.finish(10);
	table.watch(&table.games.finished[0].record.clone(), 3);
	table.drawn();
	assert!(table.watching() && !table.session().over());
	assert!(!table.animating());
	table.act(Button::Kept(Keep::Leave));

	table.act(Button::Page(Page::Play));
	table.press(Button::Play);
	table.until(|_, choice| choice == Choice::EndTurn);
	table.answer(Choice::EndTurn);
	table.drawn();
	assert!(!table.session().my_turn_to_answer(), "the bot thinks");
	assert!(!table.animating());
}

/// A file that is not a game is a pack: it is installed for the next time the game opens.
#[test]
fn a_pack_dropped_on_the_window_is_installed() {
	let kept = Kept::new("dropped");
	let mut table = kept.table();
	std::fs::create_dir_all(&kept.0).expect("a folder");
	let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/packs/lantern.cards");
	let file = kept.0.join("more.axpak");
	arbiter_x_pack::zip_packs(&[&pack], &file).expect("a pack");
	table.files_opened(vec![file]);
	let placed = arbiter_x_table::packs::game_packs(&kept.0, "lantern").join("more.axpak");
	assert!(placed.is_file());
}

/// The table of a finished game is looked at without the panel of its end, which comes back.
#[test]
fn the_final_table_is_looked_at() {
	let mut table = table(1);
	table.play_alone(4);
	table.act(Button::Concede);
	table.act(Button::Concede);
	assert!(table.session().over() && table.covered());
	table.press(Button::Board);
	assert!(!table.covered());
	table.drawn();
	let id = table.my_hand().next().expect("a hand");
	let at = table.edge(Hit::Piece(id));
	table.right_click(at.x, at.y);
	assert!(table.look.is_some(), "its cards are read");
	table.escape();
	table.press(Button::Board);
	assert!(table.covered());
	// A press outside the panel and Escape do the same.
	table.drawn();
	table.tap(Point::new(20.0, 700.0));
	assert!(!table.covered());
	table.escape();
	assert!(table.covered() && table.open.is_none());
	table.press_at(Button::Board, PHONE);
	table.press_at(Button::Board, PHONE);
	table.press_at(Button::Play, PHONE);
	assert!(!table.board && !table.session().over());
}

/// A browser's Back leaves the page from the first screen alone.
#[test]
fn only_the_first_screen_is_home() {
	let mut table = table(1);
	assert!(!table.at_home());
	table.escape();
	assert!(table.page == Page::Menu && table.at_home());
	for page in [Page::Settings, Page::History, Page::Cards, Page::About] {
		table.press(Button::Page(page));
		assert!(!table.at_home(), "{page:?}");
		table.escape();
		assert!(table.at_home());
	}
	table.act(Button::Page(Page::Play));
	table.press(Button::Play);
	assert!(!table.at_home());
	table.act(Button::Page(Page::Menu));
	assert!(!table.at_home(), "back to the table");
	table.escape();
	assert!(!table.at_setup);
}

/// The numbers of the Statistics page are worked out once for the games it shows, not at every
/// frame.
#[test]
fn the_statistics_are_worked_out_once() {
	let kept = Kept::new("numbers");
	let mut table = kept.table();
	let finish = |table: &mut Table| {
		table.act(Button::Page(Page::Play));
		table.finish(8);
		table.act(Button::Page(Page::Statistics));
	};
	finish(&mut table);
	let scope = table.games.stats.scope;
	table.drawn();
	let first = table.numbers(scope);
	table.drawn();
	assert!(std::rc::Rc::ptr_eq(&first, &table.numbers(scope)));
	finish(&mut table);
	assert!(!std::rc::Rc::ptr_eq(&first, &table.numbers(scope)));
	table.picture("statistics", WIDE);
	table.act(Button::Page(Page::History));
	table.picture("history", WIDE);
	table.press(Button::Kept(Keep::Open(0)));
	table.picture("game", WIDE);
	table.picture("game-phone", (780, 1688));
}

/// A kept game that no longer stands where it was left is taken up, and says so.
#[test]
fn a_game_that_stands_elsewhere_says_so() {
	let kept = Kept::new("elsewhere");
	let mut table = kept.table();
	table.play_alone(5);
	table.keep_game();
	drop(table);
	let shown = || {
		let table = kept.table();
		assert!(table.game_waits());
		table.input.said().map(str::to_string)
	};
	assert_eq!(shown(), None);
	let folder = arbiter_x_play_lantern::record::folder(&kept.0);
	let path = arbiter_x_play::store::current_path(&folder);
	let text = std::fs::read_to_string(&path).expect("the game");
	let mut record: GameRecord = serde_json::from_str(&text).expect("a game");
	record.state_hash = !record.state_hash;
	std::fs::write(&path, serde_json::to_string(&record).expect("text")).expect("written");
	assert!(shown().is_some());
}

/// A click on a piece of the player's that can't be used says why; one that can be says nothing.
#[test]
fn a_piece_that_cannot_be_used_says_why() {
	let mut seen = std::collections::BTreeSet::new();
	for seed in 0..5 {
		let mut table = table(seed);
		table.press(Button::Play);
		for _ in 0..50 {
			while table.bot_plays() {}
			if table.session().over() {
				break;
			}
			let seat = table.session().state().seat(ME);
			let hand = seat.hand.iter().map(|held| held.id);
			let field = seat.field.iter().map(|unit| unit.card.id);
			let mine: Vec<_> = hand.chain(field).collect();
			for id in mine {
				let hit = Hit::Piece(id);
				let plays = (table.legal.iter()).any(|choice| subject(*choice) == Some(id));
				let why = table.why_not(hit);
				if table.in_turn() {
					assert_eq!(plays, why.is_none(), "{why:?}");
				}
				if why.as_ref().is_none_or(|why| seen.contains(why)) {
					continue;
				}
				table.drawn();
				let point = table.edge(hit);
				table.input.hush();
				table.tap(point);
				assert_eq!(table.input.said(), why.as_deref());
				seen.extend(why);
				table.let_go();
			}
			let choice = table.sensible();
			table.answer(choice);
		}
	}
	assert!(seen.len() > 3, "{seen:?}");
}

/// A Guard closes its player to attacks: the unit held over the plate goes back.
#[test]
fn a_guard_keeps_its_player_from_attacks() {
	let mut table = table(1);
	table.press(Button::Play);
	let choice = table.until(|table, choice| {
		let field = &table.session().state().seat(BOT).field;
		let guard = field
			.iter()
			.any(|unit| table.session().rules().has_guard(unit));
		guard && matches!(choice, Choice::Attack { .. })
	});
	let Choice::Attack { unit, target } = choice else {
		panic!("an attack");
	};
	assert!(matches!(target, Target::Unit(_)));
	let given = table.session().answers();
	let (from, to) = (table.edge(Hit::Piece(unit)), table.plate(BOT).center());
	table.pressed(from.x, from.y);
	table.pointer_moved(to.x, to.y);
	table.picture("guard", WIDE);
	table.released(to.x, to.y);
	assert!(table.picked.is_none() && table.session().answers() == given);
}
