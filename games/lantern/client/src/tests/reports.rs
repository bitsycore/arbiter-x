//! The bug report: from a game its game is in it, from the menu one is chosen; what is sent
//! reaches the server's folder, and what is not sent is kept to send again.

use std::time::Duration;

use arbiter_x_play::meeting::player_id;
use arbiter_x_play::meeting::relay::{Limits, player_tag, test_server, test_server_with};
use arbiter_x_play::report::From;
use arbiter_x_play_lantern::GameRecord;

use super::*;

const WORDS: Button = Button::Report(Report::Words);
const SEND: Button = Button::Report(Report::Send);

/// The page as it stands, on a wide window and a narrow one.
fn shoot(table: &mut Table, name: &str) {
	let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/gui-shots");
	std::fs::create_dir_all(&folder).expect("the pictures' folder");
	for (size, width, height) in [("wide", 1600, 900), ("narrow", 400, 850)] {
		let png = arbiter_x_table::shot_png(table, width, height, (0.0, 0.0));
		let file = format!("lantern-report-{name}-{size}.png");
		std::fs::write(folder.join(file), png).expect("a picture");
	}
}

/// What would be sent: the words, the facts, and the game as History's Import reads it.
fn written(table: &Table) -> (String, String, Option<GameRecord>) {
	let files = table.report_files(&table.report).expect("files");
	let names: Vec<&str> = files.iter().map(|(name, _)| *name).collect();
	assert_eq!(names[..2], ["message.txt", "info.txt"]);
	let game = files.get(2).map(|(name, text)| {
		assert_eq!(*name, "game.axgame");
		GameRecord::imported(text).expect("a game")
	});
	(files[0].1.clone(), files[1].1.clone(), game)
}

fn answered(table: &mut Table) {
	let started = Instant::now();
	while table.report.sending() {
		assert!(started.elapsed() < Duration::from_secs(10), "no answer");
		table.tick();
		std::thread::sleep(Duration::from_millis(5));
	}
}

#[test]
fn a_report_from_a_game_holds_it_and_reaches_the_server() {
	let kept = Kept::new("report-game");
	let folder = kept.0.join("server");
	let mut table = kept.table();
	table.online.name = "Ann".into();
	table.online.server = test_server_with(Limits {
		reports: Some(folder.clone()),
		..Limits::default()
	});
	table.play_alone(6);
	table.press(Button::Menu);
	table.press(Button::Page(Page::Report));
	let about = table.report.game().map(|game| game.from);
	assert_eq!(about, Some(From::Table));
	assert!(table.wants_text(), "the words can be typed at once");
	// Nothing written: nothing to send.
	table.press(SEND);
	assert!(!table.report.sending());
	table.press(WORDS);
	table.text("The unit did not move.");
	table.enter_text();
	table.text("It should have.");
	assert_eq!(table.report.text, "The unit did not move.\nIt should have.");
	shoot(&mut table, "game");
	let (words, facts, game) = written(&table);
	assert_eq!(words, format!("{}\n", table.report.text));
	for fact in ["Game: lantern\n", "Player: Ann\n", "confirm = on\n"] {
		assert!(facts.contains(fact), "{fact:?} in {facts}");
	}
	// The game is there whole: it can be taken in and played again.
	let game = game.expect("the game on the table");
	assert_eq!(game.journal, table.session().journal());
	assert_eq!(game.state_hash, table.session().state_hash());
	assert_eq!(game.won, None);
	// The player's id is theirs alone: a tag stands for it.
	let id = player_id(&kept.0).expect("an id");
	assert!(facts.contains(&format!("Player id: {}\n", player_tag(&id))));
	for (name, text) in table.report_files(&table.report).expect("files") {
		assert!(!text.contains(&id), "the secret id is sent in {name}");
	}
	// Back leads to the game, and what was written is kept.
	table.press(Button::Back);
	assert!(!table.at_setup);
	table.press(Button::Page(Page::Report));
	assert!(table.report.text.starts_with("The unit"));
	table.press(SEND);
	assert!(table.report.sending());
	// Pressed again meanwhile, it is not sent twice.
	table.press(SEND);
	answered(&mut table);
	assert_eq!(table.input.said(), Some("Report sent. Thank you!"));
	assert!(table.report.text.is_empty());
	assert_eq!(std::fs::read_dir(&folder).expect("reports").count(), 1);
}

#[test]
fn a_report_from_the_menu_is_about_the_game_chosen() {
	let kept = Kept::new("report-menu");
	let mut table = kept.table();
	table.play_alone(4);
	table.act(Button::Kept(Keep::Save));
	table.act(Button::Concede);
	table.act(Button::Concede);
	let finished = table.games.finished[0].record.clone();
	table.act(Button::Leave);
	table.act(Button::Page(Page::Menu));
	table.from_table = false;
	shoot(&mut table, "from");
	table.press(Button::Page(Page::Report));
	// None is chosen for the player, and the game that is over is there once.
	assert_eq!(table.report.about, None);
	assert!(written(&table).2.is_none());
	let from: Vec<From> = table.report.games.iter().map(|game| game.from).collect();
	assert_eq!(from, [From::Save, From::Finished]);
	shoot(&mut table, "menu");
	table.press(Button::Report(Report::About(Some(1))));
	let sent = written(&table).2.expect("a game");
	assert_eq!((sent.won, sent.journal), (finished.won, finished.journal));
	table.press(Button::Report(Report::About(Some(0))));
	assert_eq!(written(&table).2.expect("a game").won, None);
	// A server that takes none: said, and the words are kept.
	table.online.server = test_server();
	table.press(WORDS);
	table.text("Kept");
	table.press(SEND);
	answered(&mut table);
	let said = "Report not sent: this server takes no bug reports";
	assert_eq!(table.report.trouble, said);
	assert_eq!(table.report.text, "Kept");
	shoot(&mut table, "refused");
	table.press(Button::Back);
	assert_eq!(table.page, Page::Menu);
}

/// A game watched is reported whole, with the step it was at.
#[test]
fn a_report_from_a_game_watched_holds_it_whole() {
	let kept = Kept::new("report-watched");
	let mut table = kept.table();
	table.play_alone(8);
	table.act(Button::Concede);
	table.act(Button::Concede);
	let record = table.games.finished[0].record.clone();
	table.watch(&record, 5);
	table.press(Button::Menu);
	table.press(Button::Page(Page::Report));
	let (_, facts, game) = written(&table);
	assert!(facts.contains("Replay: step 5 of "), "{facts}");
	assert_eq!(game.expect("the game").journal, record.journal);
	table.press(Button::Back);
	assert!(table.watching() && !table.at_setup);
}
