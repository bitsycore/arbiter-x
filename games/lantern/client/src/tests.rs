//! Whole games by the pointer alone, and every page before and after them.

use std::path::Path;
use std::sync::Arc;

use arbiter_x_kernel::{JournalEntry, PlayerId};
use arbiter_x_kernel_lantern::cards::Tier;
use arbiter_x_kernel_lantern::{Choice, Event, Target};
use arbiter_x_kit::edit::EditKey;
use arbiter_x_kit::input::Key;
use arbiter_x_kit::time::Instant;
use arbiter_x_play_lantern::settings::{Settings, UiSize};
use arbiter_x_play_lantern::words::Weight;
use arbiter_x_play_lantern::{GameRecord, Library, Session, Start};
use arbiter_x_table::client::Client;
use arbiter_x_table::games;
use skia_safe::{Contains, Point, Rect};

use crate::kept::{Keep, List};
use crate::online::With;
use crate::pages::Page;
use crate::report::Report;
use crate::table::{BOT_PACE, Button, Hit, Open, Table, aimed, subject};

mod motion;
mod online;
mod over;
mod reports;

/// The player's seat against a bot, and the bot's.
const ME: PlayerId = PlayerId(0);
const BOT: PlayerId = PlayerId(1);
/// A computer's window, and an upright phone.
const WIDE: (i32, i32) = (1600, 900);
const PHONE: (i32, i32) = (400, 866);

fn table(seed: u64) -> Table {
	let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/packs");
	let library = Arc::new(Library::read(&data.join("lantern.cards")).expect("the pack"));
	// The shell sets it when it opens the game.
	arbiter_x_kit::theme::set(&crate::theme::FIRESIDE);
	let mut table = Table::new(library, Start { level: 0, seed });
	table.still = true;
	table.page = Page::Play;
	table
}

impl Table {
	fn drawn_at(&mut self, (width, height): (i32, i32)) {
		arbiter_x_table::shot_drawn(self, width, height, (0.0, 0.0));
	}

	/// Draws the table, so a press lands on what is shown.
	fn drawn(&mut self) {
		self.drawn_at(WIDE);
	}

	fn tap(&mut self, point: Point) {
		self.pressed(point.x, point.y);
		self.released(point.x, point.y);
	}

	fn press(&mut self, button: Button) {
		self.press_at(button, WIDE);
	}

	fn press_at(&mut self, button: Button, size: (i32, i32)) {
		self.drawn_at(size);
		let rect = (self.input.rect_of(&button))
			.unwrap_or_else(|| panic!("no {button:?} on {:?}", self.page));
		self.tap(rect.center());
	}

	fn has(&self, button: &Button) -> bool {
		self.input.rect_of(button).is_some()
	}

	fn session(&self) -> &Session {
		self.session.as_ref().expect("a game")
	}

	fn last_line(&self) -> Option<Weight> {
		self.session().log().last().map(|line| line.weight)
	}

	/// The left edge of a piece: a card under its neighbor still shows there.
	fn edge(&self, hit: Hit) -> Point {
		let rect = self.hits.rect_of(&hit).expect("on the table");
		Point::new(rect.left + 4.0, rect.top + 6.0)
	}

	/// Where a card is put to give this answer.
	fn goal(&self, choice: Choice) -> Point {
		let target = match choice {
			Choice::Play { target, .. } => target,
			Choice::Attack { target, .. } => Some(target),
			_ => None,
		};
		let rect = match target {
			Some(target) => self.rect_of(aimed(target)).expect("a target"),
			None => self.field(self.me()),
		};
		rect.center()
	}

	/// Gives the answer as a player would, by a drag or by taps, then confirms it when it waits.
	fn play(&mut self, choice: Choice, drag: bool, size: (i32, i32)) {
		let given = self.session().answers();
		self.offers(choice, drag, size);
		if self.session().answers() > given {
			return;
		}
		if self.ending {
			assert_eq!(choice, Choice::EndTurn);
			self.press_at(Button::Answer(choice), size);
		} else if self.picked.is_some() {
			assert_eq!(self.picked, Some(choice));
			self.press_at(Button::Confirm, size);
		}
	}

	fn offers(&mut self, choice: Choice, drag: bool, size: (i32, i32)) {
		self.drawn_at(size);
		let Some(id) = subject(choice) else {
			self.press_at(Button::Answer(choice), size);
			return;
		};
		let (from, to) = (self.edge(Hit::Piece(id)), self.goal(choice));
		self.pressed(from.x, from.y);
		assert!(self.held.is_some(), "{choice:?} is not picked up");
		if drag {
			self.pointer_moved(f32::midpoint(from.x, to.x), f32::midpoint(from.y, to.y));
			self.pointer_moved(to.x, to.y);
			self.released(to.x, to.y);
		} else {
			self.released(from.x, from.y);
			self.pointer_moved(to.x, to.y);
			self.tap(to);
		}
	}

	/// The answer a bot of rules of thumb would give.
	fn sensible(&self) -> Choice {
		self.session().habit().expect("an answer")
	}

	/// Plays until the player may give an answer `wanted` says yes to.
	fn until(&mut self, wanted: impl Fn(&Table, Choice) -> bool) -> Choice {
		for _ in 0..600 {
			while self.bot_plays() {}
			if self.session().over() {
				self.deal();
				continue;
			}
			let mut legal = self.legal.iter().copied();
			if let Some(choice) = legal.find(|choice| wanted(self, *choice)) {
				self.drawn();
				return choice;
			}
			let choice = self.sensible();
			self.answer(choice);
		}
		panic!("never asked");
	}

	/// A game given up, and the table of its end.
	fn finish(&mut self, answers: usize) {
		self.play_alone(answers);
		if !self.session().over() {
			self.act(Button::Concede);
			self.act(Button::Concede);
		}
		assert!(self.session().over());
	}
}

/// A whole game, any legal answer: each one can be given by the pointer and is what the game
/// then gets.
fn plays_by_the_pointer(seed: u64, size: (i32, i32)) {
	let mut table = table(seed);
	// Half of the games without the confirmations.
	table.confirms = seed.is_multiple_of(2);
	table.press_at(Button::Play, size);
	let mut count = 0;
	loop {
		while table.bot_plays() {}
		if table.session().over() {
			break;
		}
		count += 1;
		assert!(count < 2_000, "seed {seed} does not end");
		// Mostly a sensible game, so that it gets far; every third answer is any.
		let choice = if count % 3 == 0 {
			table.legal[count * 7 % table.legal.len()]
		} else {
			table.sensible()
		};
		table.play(choice, count % 2 == 0, size);
		let last = |table: &Table| {
			let steps = table.session().steps();
			steps
				.iter()
				.rev()
				.find(|step| step.mine)
				.map(|step| step.at)
		};
		assert!(last(&table).is_some() && !table.covered() || table.session().over());
	}
	table.press_at(Button::Leave, size);
	assert!(table.at_setup);
}

// A test for each few games: they run side by side.

#[test]
fn games_by_the_pointer_with_confirmations() {
	for seed in [0, 2, 4, 6] {
		plays_by_the_pointer(seed, WIDE);
	}
}

#[test]
fn games_by_the_pointer_without_confirmations() {
	for seed in [1, 3, 5, 7] {
		plays_by_the_pointer(seed, WIDE);
	}
}

#[test]
fn games_by_the_finger_on_a_phone() {
	for seed in [8, 9, 10, 11] {
		plays_by_the_pointer(seed, PHONE);
	}
}

/// Each answer given is the one the game gets, on both layouts.
#[test]
fn an_answer_given_is_the_one_played() {
	for size in [WIDE, PHONE] {
		let mut table = table(3);
		table.press_at(Button::Play, size);
		for count in 0..60 {
			while table.bot_plays() {}
			if table.session().over() {
				break;
			}
			let (choice, at) = (table.sensible(), table.session().answers());
			table.play(choice, count % 2 == 0, size);
			let made = &table.session().journal()[at];
			assert_eq!(*made, JournalEntry::Choice { player: ME, choice });
		}
	}
}

/// The log's names are pointed at to read the card.
#[test]
fn a_name_of_the_log_shows_its_card() {
	let mut table = table(1);
	table.play_alone(24);
	table.board = true;
	table.drawn();
	let rail = table.rail(false);
	let mut shown = std::collections::HashSet::new();
	for step in 0..36 {
		let y = 180.0 + step as f32 * 15.0;
		for x in [rail.left + 26.0, rail.left + 80.0, rail.left + 130.0] {
			table.pointer_moved(x, y);
			table.drawn();
			shown.extend(table.reading().map(|(kind, _)| kind));
		}
	}
	let links = table.session().log().flat_map(|line| &line.said.links);
	let named: std::collections::HashSet<_> = links
		.filter_map(|(_, key)| table.library.named(key))
		.collect();
	assert!(shown.len() > 2, "{shown:?}");
	assert!(shown.is_subset(&named));
}

/// The pause menu holds the game, by its button or Escape; the keyboard goes through it, and
/// conceding asks twice.
#[test]
fn the_pause_menu_holds_the_game() {
	let mut table = table(1);
	table.press(Button::Play);
	while table.bot_plays() {}
	let paused = |table: &Table| table.open == Some(Open::Pause);
	table.escape();
	assert!(paused(&table));
	let given = table.session().answers();
	table.drawn();
	assert!(table.has(&Button::Resume));
	assert!(!table.bot_plays() && !table.key(Key::Letter('x')));
	table.escape();
	assert!(!paused(&table));
	table.press(Button::Menu);
	table.drawn();
	table.tab(false);
	assert_eq!(table.input.focus(), Some(&Button::Resume));
	table.press(Button::Concede);
	assert!(paused(&table) && !table.session().over());
	assert_eq!(table.session().answers(), given);
	// Closed and opened again, it asks again.
	table.escape();
	table.press(Button::Menu);
	table.press(Button::Concede);
	assert!(paused(&table));
	table.press(Button::Concede);
	assert!(table.open.is_none() && table.session().over());
	assert_eq!(table.last_line(), Some(Weight::Won(BOT)));
	table.escape();
	assert!(!paused(&table), "the end has its own panel");
	table.press(Button::Play);
	table.press(Button::Menu);
	table.press(Button::Leave);
	assert!(table.at_setup && table.open.is_none());
	table.press(Button::Back);
	table.press(Button::Resume);
	assert!(!table.at_setup);
	table.press(Button::Menu);
	table.press(Button::Quit);
	assert!(table.quit());
}

/// Undo and redo by their buttons, their keys and the list: each stops at a choice the player
/// gave, which is asked again as it was.
#[test]
fn a_choice_is_taken_back_and_made_again() {
	let mut table = table(1);
	table.press(Button::Play);
	while table.bot_plays() {}
	table.press(Button::Undo);
	assert!(!table.session().can_undo(), "nothing was given yet");
	table.play_alone(10);
	let given = table.session().answers();
	let mine = |table: &Table| {
		let steps = table.session().steps().into_iter();
		let mine = steps.enumerate().filter(|(_, step)| step.mine);
		mine.collect::<Vec<_>>()
	};
	let steps = mine(&table);
	assert_eq!(steps.len(), 10);
	table.press(Button::Undo);
	assert_eq!(table.session().answers(), steps[0].1.at);
	assert!(!table.legal.is_empty(), "asked again");
	assert!(table.key(Key::Letter('u')));
	assert_eq!(table.session().answers(), steps[1].1.at);
	assert!(table.key(Key::Letter('r')));
	table.press(Button::Redo);
	assert_eq!(table.session().answers(), given);
	assert!(!table.session().can_redo());
	// The list, from the pause menu: it holds the game, and stays to show where it is.
	let list = |table: &Table| table.open == Some(Open::History);
	table.press(Button::Menu);
	table.press(Button::History);
	assert!(list(&table) && !table.bot_plays());
	assert!(!table.key(Key::Letter('u')), "covered");
	table.press(Button::Step(steps[3].0));
	assert!(list(&table));
	assert_eq!(table.session().answers(), steps[3].1.at);
	let taken = mine(&table);
	assert_eq!(taken.iter().filter(|(_, step)| step.undone).count(), 4);
	table.press(Button::Step(taken[2].0));
	assert_eq!(table.session().answers(), steps[1].1.at, "through it");
	table.press(Button::Close);
	assert!(table.open.is_none());
	table.press(Button::History);
	table.escape();
	assert!(table.open.is_none());
	// Another game has a history of its own.
	table.press(Button::Menu);
	table.press(Button::Leave);
	table.press(Button::Play);
	assert!(table.session().steps().is_empty() && !table.session().can_redo());
}

/// The table fits every window at any point of a game, an upright phone too.
#[test]
fn the_table_draws_in_every_window() {
	for answers in [0, 8, 20, 40] {
		let mut table = table(3);
		table.play_alone(answers);
		table.board = true;
		for size in [(1280, 900), WIDE, (2400, 900), PHONE, (360, 800)] {
			table.drawn_at(size);
			let center = table.center();
			for (spot, rect, _) in table.places() {
				assert!(
					rect.left >= center.left - 1.0 && rect.right <= center.right + 1.0,
					"{spot:?} at {rect:?} of {size:?}"
				);
			}
			for player in [ME, BOT] {
				let (slots, field) = (table.slots(player), table.field(player));
				for slot in [slots.lantern, slots.discard, slots.pile] {
					assert!(center.contains(slot), "{slot:?} of {size:?}");
					assert!(!Rect::intersects(&slot, field), "{size:?}");
				}
			}
		}
	}
}

/// A card is drawn once: the same frame again adds no image, and draws the same.
#[test]
fn a_card_is_kept_as_it_was_drawn() {
	let mut table = table(3);
	table.play_alone(12);
	let first = arbiter_x_table::shot_png(&mut table, 1600, 900, (0.0, 0.0));
	let kept = table.faces.drawn.len();
	assert!(kept > 3, "the cards of the table");
	let again = arbiter_x_table::shot_png(&mut table, 1600, 900, (0.0, 0.0));
	assert_eq!(table.faces.drawn.len(), kept);
	assert!(first == again, "from its image as when it was made");
	table.release_memory();
	assert!(table.faces.drawn.is_empty());
}

/// A page on a public site has nobody beside it on the local network.
#[test]
fn a_public_page_offers_no_local_network() {
	let mut table = table(3);
	table.drawn();
	assert!(table.has(&Button::With(With::Network)));
	table.set_hosted();
	table.drawn();
	assert!(!table.has(&Button::With(With::Network)));
	assert!(table.has(&Button::With(With::Online)));
	assert!(!table.set_installable(false) && table.set_installable(true));
	table.act(Button::Install);
	assert!(table.take_install() && !table.take_install());
}

/// The way back to the choice of a game is there when the program has several, with a game
/// under way too: it is kept.
#[test]
fn another_game_is_chosen_from_the_first_page() {
	let mut table = table(3);
	table.page = Page::Menu;
	table.drawn();
	assert!(!table.has(&Button::Games), "alone");
	games::offer(|| {
		let game = games::entries()[0].game();
		let open = || Err::<Box<dyn Client>, String>("closed".into());
		vec![(game, Box::new(open)), (game, Box::new(open))]
	});
	table.press(Button::Games);
	assert!(table.next().is_some());
	assert!(table.next().is_none(), "once");
	table.act(Button::Play);
	table.press(Button::Menu);
	table.press(Button::Leave);
	table.press(Button::Back);
	table.press(Button::Games);
	assert!(table.next().is_some() && table.game_waits());
}

/// The start menu leads to each page and back; a page opened from the table goes back there.
#[test]
fn the_menu_leads_to_every_page_and_back() {
	let mut table = table(3);
	table.page = Page::Menu;
	table.drawn();
	assert!(!table.has(&Button::Resume), "no game");
	for (page, _) in Page::ALL.into_iter().skip(1) {
		table.press(Button::Page(page));
		assert_eq!(table.page, page);
		table.press(Button::Back);
		assert_eq!(table.page, Page::Menu);
	}
	table.press(Button::Page(Page::Play));
	table.escape();
	assert_eq!(table.page, Page::Menu, "Escape is Back");
	// Enter goes to the play page, then to the game.
	assert!(table.key(Key::Confirm) && table.page == Page::Play);
	assert!(table.key(Key::Confirm) && !table.at_setup);

	table.act(Button::Page(Page::Settings));
	table.press(Button::Back);
	assert!(!table.at_setup, "the table again");
	table.press(Button::Menu);
	table.press(Button::Leave);
	assert_eq!((table.at_setup, table.page), (true, Page::Play));
	table.press(Button::Back);
	assert_eq!((table.at_setup, table.page), (true, Page::Menu));
	table.press(Button::Resume);
	assert!(!table.at_setup && table.game_waits());
}

/// A folder of the player's own for a test, gone after it.
struct Kept(std::path::PathBuf);

impl Kept {
	fn new(name: &str) -> Kept {
		let name = format!("ax-lantern-{name}-{}", std::process::id());
		Kept(std::env::temp_dir().join(name))
	}

	/// The program started again.
	fn table(&self) -> Table {
		let mut table = table(3);
		table.page = Page::Menu;
		table.keeps(&self.0);
		table
	}
}

impl Drop for Kept {
	fn drop(&mut self) {
		let _ = std::fs::remove_dir_all(&self.0);
	}
}

/// A game that can't be written says so, once.
#[test]
fn a_game_that_is_not_saved_says_so() {
	let kept = Kept::new("unsaved");
	let mut table = kept.table();
	let folder = arbiter_x_play_lantern::record::folder(&kept.0);
	// Something that is no file is where the game goes.
	let taken = arbiter_x_play::store::current_path(&folder);
	std::fs::create_dir_all(taken.join("in-the-way")).expect("a folder");
	table.play_alone(4);
	table.keep_game();
	table.games.flush();
	assert!(table.tells_unkept());
	assert!(!table.tells_unkept(), "told once");
}

/// A phone that puts the program in the background has the last change written first.
#[test]
fn the_running_game_is_written_when_the_host_asks() {
	let kept = Kept::new("flushed");
	let mut table = kept.table();
	let folder = arbiter_x_play_lantern::record::folder(&kept.0);
	table.play_alone(1);
	while let Some(choice) = table.session().habit().filter(|_| !table.session().over()) {
		Client::flush_saves(&table);
		let record = arbiter_x_play::store::load_current::<GameRecord>(&folder);
		let written = record.map(|record| record.journal.len());
		assert_eq!(written, Some(table.session().journal().len()));
		table.answer(choice);
		while table.bot_plays() {}
	}
}

/// The running game is there at the next start; saved or left for another it is in History, and
/// goes on from there.
#[test]
fn a_game_is_kept_and_taken_up() {
	let kept = Kept::new("games");
	let mut first = kept.table();
	first.start.level = 1;
	first.play_alone(5);
	first.keep_game();
	let (answers, hash) = (first.session().answers(), first.session().state_hash());
	assert!(answers > 0 && !first.session().over());
	drop(first);

	let mut again = kept.table();
	assert!(again.at_setup && again.game_waits());
	again.press(Button::Resume);
	assert_eq!(again.session().state_hash(), hash);
	assert_eq!(again.session().level().name, Session::levels()[1].name);
	again.press(Button::Menu);
	again.press(Button::Kept(Keep::Save));
	assert!(again.open.is_none());
	assert_eq!(again.games.saves.len(), 1);

	// Another game: the one left was saved as it is; once it went on, it is kept again.
	let another = |table: &mut Table| {
		table.press(Button::Menu);
		table.press(Button::Leave);
		table.press(Button::Play);
	};
	another(&mut again);
	assert_eq!(again.games.saves.len(), 1);
	again.act(Button::Page(Page::History));
	again.press(Button::Kept(Keep::Take(0)));
	assert!(!again.at_setup);
	assert_eq!(again.session().state_hash(), hash);
	assert_eq!(
		again.games.saves.len(),
		1,
		"nothing was played in the other"
	);
	while !again.session().my_turn_to_answer() {
		again.bot_plays();
	}
	let choice = again.sensible();
	again.answer(choice);
	another(&mut again);
	assert_eq!(again.games.saves.len(), 2);

	// One is removed once the player says so again.
	again.act(Button::Page(Page::History));
	again.press(Button::Kept(Keep::Remove(List::Saves, 0)));
	again.press(Button::Kept(Keep::Stay));
	assert_eq!(again.games.saves.len(), 2);
	again.press(Button::Kept(Keep::Remove(List::Saves, 0)));
	assert!(again.key(Key::Confirm));
	assert_eq!(again.games.saves.len(), 1);
}

/// A finished game is counted once, shown in numbers, watched with its bar and its keys, and
/// taken in from its text; the game under way waits behind the one watched.
#[test]
fn a_finished_game_is_counted_and_watched() {
	let kept = Kept::new("watched");
	let mut table = kept.table();
	table.finish(12);
	assert!(table.games.saves.is_empty());
	assert_eq!((table.games.finished.len(), table.games.sums.len()), (1, 1));
	let hash = table.session().state_hash();
	table.press(Button::Kept(Keep::Last));
	assert_eq!(table.page, Page::Game);
	table.press(Button::Back);
	assert!(!table.at_setup, "its table again");

	// A new game waits while the finished one is watched.
	table.press(Button::Leave);
	table.press(Button::Play);
	let mine = table.session().state_hash();
	table.act(Button::Page(Page::History));
	table.press(Button::Kept(Keep::Watch(0)));
	assert!(table.watching() && !table.covered());
	table.drawn();
	let bar = table.timeline().expect("its bar").panel;
	assert!(table.field(BOT).top > bar.bottom, "it hides no unit");
	let (total, at) = steps(&table);
	assert_eq!(at, 0);
	table.press(Button::Kept(Keep::Play));
	let playing = |table: &Table| {
		let replay = table.session().replay.as_ref();
		replay.is_some_and(|now| now.playing)
	};
	let was = playing(&table);
	assert!(table.key(Key::Confirm));
	assert_ne!(playing(&table), was);
	assert!(table.key(Key::Right) && steps(&table).1 > 0);
	assert!(table.key(Key::Left) && steps(&table).1 == 0);
	table.drawn();
	let track = table.timeline().expect("its bar").track;
	table.pressed(track.center_x(), track.center_y());
	let middle = steps(&table).1;
	assert!(middle > 0 && middle < total);
	table.pointer_moved(track.right + 50.0, track.center_y());
	table.released(track.right + 50.0, track.center_y());
	assert_eq!(steps(&table).1, total);
	assert_eq!(table.session().state_hash(), hash, "the same end");
	assert!(!table.covered(), "its end covers nothing");
	table.press(Button::Kept(Keep::Leave));
	assert!(table.at_setup && table.page == Page::History);
	assert_eq!(table.session().state_hash(), mine);
	assert_eq!(table.games.finished.len(), 1, "watched, not played");

	table.press(Button::Kept(Keep::Open(0)));
	table.press(Button::Kept(Keep::WatchAt(0)));
	table.press_at(Button::Kept(Keep::Leave), PHONE);
	assert_eq!(table.page, Page::Game);
	table.press(Button::Back);
	assert_eq!(table.page, Page::History);

	let text = table.games.finished[0].record.exported().expect("a text");
	table.import(&text);
	assert_eq!(table.games.finished.len(), 1, "the same game");
	table.press(Button::Kept(Keep::Remove(List::Finished, 0)));
	table.press(Button::Kept(Keep::Removed));
	assert!(table.games.finished.is_empty());
	table.import("not a game");
	assert!(table.games.finished.is_empty());
	table.import(&text);
	assert_eq!(table.games.finished.len(), 1);
}

/// The step a watched game is at, after how many in all.
fn steps(table: &Table) -> (usize, usize) {
	let replay = table.session().replay.as_ref().expect("a game watched");
	(replay.journal.len(), replay.at)
}

/// Each setting is changed on its page and there at the next start; the full screen key's too.
#[test]
fn the_settings_are_changed_and_kept() {
	let kept = Kept::new("settings");
	let file = Settings::path(&kept.0);
	let mut table = kept.table();
	table.page = Page::Settings;
	let usual = table.settings();
	table.press(Button::Confirms(false));
	table.press(Button::FullScreen(true));
	assert!(table.fullscreen());
	table.press(Button::AwayOnly(true));
	table.drawn();
	let slider = table.input.rect_of(&Button::Volume).expect("a slider");
	arbiter_x_kit::sound::take();
	table.pressed(slider.center_x(), slider.center_y());
	table.released(slider.center_x(), slider.center_y());
	let heard = arbiter_x_kit::sound::take();
	assert_eq!(heard, [arbiter_x_table::sound::TRIED], "the volume tried");
	table.press(Button::Size(UiSize::Larger));
	let chosen = Settings {
		confirm: false,
		fullscreen: true,
		volume: 50,
		away_only: true,
		size: UiSize::Larger,
		..usual
	};
	assert_eq!(table.settings(), chosen);
	assert_eq!(Settings::load(&file), chosen);
	table.toggle_fullscreen();
	table.page = Page::Play;
	table.press(Button::Level(1));
	let again = Settings::load(&file);
	assert!(!again.fullscreen && again.level() == Some(1));
	assert_eq!(kept.table().start.level, 1);
}

/// Every page fits every window: what it offers is inside, whatever the size chosen.
#[test]
fn the_pages_fit_every_window() {
	let kept = Kept::new("fits");
	let mut table = kept.table();
	table.finish(12);
	table.act(Button::Leave);
	let sizes = [WIDE, (1280, 620), (2400, 1300), (800, 1100), (400, 850)];
	for size in UiSize::ALL {
		table.size = size;
		for window in sizes {
			let mut inside = |page: Page, buttons: &[Button]| {
				table.page = page;
				table.input.scroll_reset(&Button::Rows);
				table.drawn_at(window);
				for button in buttons {
					let rect = (table.input.rect_of(button))
						.unwrap_or_else(|| panic!("no {button:?} at {window:?}, {size:?}"));
					let page = Rect::from_wh(table.width, table.height);
					assert!(
						page.contains(rect) && !rect.is_empty(),
						"{button:?} at {rect:?} of {window:?}, {size:?}"
					);
				}
			};
			let [settings, report] = [Page::Settings, Page::Report].map(Button::Page);
			inside(Page::Menu, &[settings, report, Button::Quit]);
			inside(Page::Play, &[Button::Level(1), Button::Play, Button::Back]);
			inside(Page::Cards, &[Button::Of(Some(Tier::Rare)), Button::Back]);
			inside(Page::History, &[Button::Kept(Keep::Watch(0))]);
			inside(Page::Statistics, &[Button::Back]);
			inside(Page::Settings, &[Button::Confirms(true)]);
			inside(Page::About, &[Button::Copy]);
			let send = Button::Report(Report::Send);
			inside(Page::Report, &[send, Button::Report(Report::Words)]);
		}
	}
}

/// The cards of one pile are shown alone, and one of them whole.
#[test]
fn the_cards_are_looked_through() {
	let mut table = table(3);
	table.page = Page::Cards;
	for size in [WIDE, PHONE] {
		table.press_at(Button::Of(Some(Tier::Rare)), size);
		table.drawn_at(size);
		let kinds: Vec<_> = table.library.rules.list().kinds().collect();
		let shown = |table: &Table, tier: Tier| {
			let of = |kind: &&arbiter_x_kernel_lantern::cards::Kind| {
				table.library.card(**kind).tier == tier
			};
			let mut kinds = kinds.iter().filter(of);
			kinds.find(|kind| table.has(&Button::Look(**kind))).copied()
		};
		assert_eq!(shown(&table, Tier::Common), None);
		let first = shown(&table, Tier::Rare).expect("a card");
		table.press_at(Button::Look(first), size);
		assert_eq!(table.look.map(|looked| looked.kind), Some(first));
		table.drawn_at(size);
		table.escape();
		assert!(table.look.is_none() && table.page == Page::Cards);
		table.press_at(Button::Of(None), size);
	}
}

/// The sound calls the player when the bot has played and the game waits for them.
#[test]
fn the_player_is_called_after_the_bot() {
	let mut table = table(3);
	table.act(Button::Play);
	table.still = false;
	arbiter_x_kit::sound::take();
	let mut calls = 0;
	let begun = Instant::now();
	while calls <= 3 && begun.elapsed().as_secs() < 60 && !table.session().over() {
		if table.session().my_turn_to_answer() {
			let choice = table.sensible();
			table.answer(choice);
			assert!(arbiter_x_kit::sound::take().is_empty(), "their own answer");
			continue;
		}
		table.last_move = Instant::now() - BOT_PACE;
		table.stage.clear();
		let answered = table.bot_plays();
		let called = !arbiter_x_kit::sound::take().is_empty();
		let mine = table.session().my_turn_to_answer() && !table.session().over();
		assert_eq!(called, answered && mine);
		calls += usize::from(called);
		if !answered {
			// It thinks on its own thread.
			std::thread::sleep(std::time::Duration::from_millis(1));
		}
	}
	assert!(calls > 1);
}

#[test]
fn the_about_page_names_the_game_and_its_libraries() {
	let text = arbiter_x_table::about::report(&table(3).facts());
	for part in ["Lantern Duel", "arbiter-x-play-lantern", "MIT"] {
		assert!(text.contains(part), "{part}: {text}");
	}
}
