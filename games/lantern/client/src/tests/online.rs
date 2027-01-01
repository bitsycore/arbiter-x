//! Two tables of the same game: they meet through a server on this machine and play by the
//! pointer.

use std::time::Duration;

use arbiter_x_play::meeting::relay::{Limits, test_server_with};
use arbiter_x_play::rooms::{Act, Dialog, ServerAct};
use arbiter_x_table::platform::clipboard;

use super::*;
use crate::online::{Said, With};

const PATIENCE: Duration = Duration::from_secs(25);

fn server() -> String {
	test_server_with(Limits {
		frames_per_second: 100_000,
		..Limits::default()
	})
}

/// The two players, each with files of their own, on the play page of online games.
pub(super) struct Two {
	kept: [Kept; 2],
	pub(super) tables: [Table; 2],
}

impl Two {
	fn new(name: &str) -> Two {
		let server = server();
		let kept = ["Ann", "Bo"].map(|who| Kept::new(&format!("{name}-{who}")));
		let mut tables = [&kept[0], &kept[1]].map(Kept::table);
		for (place, table) in tables.iter_mut().enumerate() {
			table.online.server.clone_from(&server);
			table.online.name = ["Ann", "Bo"][place].into();
			table.keep_settings();
			table.press(Button::Page(Page::Play));
			table.press(Button::With(With::Online));
		}
		Two { kept, tables }
	}

	/// Both go on until `found` says so.
	pub(super) fn until(&mut self, mut found: impl FnMut(&mut [Table; 2]) -> bool) {
		let started = Instant::now();
		while !found(&mut self.tables) {
			let said = self.tables.each_ref().map(|table| {
				let held = table.session.as_ref().and_then(Session::held_up);
				let at = table.session.as_ref().map(|session| {
					let asked = session.asked().map(|(player, _)| player);
					(session.answers(), asked, session.state_hash())
				});
				(table.page, held, at)
			});
			assert!(started.elapsed() < PATIENCE, "it never came: {said:?}");
			for table in &mut self.tables {
				table.tick();
			}
			std::thread::sleep(Duration::from_millis(1));
		}
	}

	/// The first one opens a room, the second one comes in by its code.
	fn in_a_room(name: &str) -> Two {
		let mut two = Two::new(name);
		two.tables[0].press(Button::Room(Act::Host));
		assert!(matches!(
			two.tables[0].online.desk.dialog,
			Some(Dialog::Create)
		));
		two.tables[0].press(Button::Room(Act::Open));
		two.enters(|table| {
			let lobby = table.lobby().expect("a room");
			lobby.code.clone()
		});
		two.until(|tables| {
			let there = |table: &Table| table.lobby().is_some_and(|lobby| lobby.other.is_some());
			tables.iter().all(there)
		});
		two
	}

	/// The second one types the code the first one is given.
	fn enters(&mut self, code: impl Fn(&Table) -> String) {
		self.until(|tables| !code(&tables[0]).is_empty());
		let code = code(&self.tables[0]);
		let guest = &mut self.tables[1];
		guest.press(Button::Room(Act::Code));
		guest.text(&code.to_lowercase());
		assert_eq!(guest.online.desk.code, code);
		guest.press(Button::Room(Act::Join));
	}

	pub(super) fn at_the_table(name: &str) -> Two {
		let mut two = Two::in_a_room(name);
		two.tables[0].press(Button::Room(Act::Start));
		two.until(|tables| tables.iter().all(|table| !table.at_setup));
		two
	}

	/// Plays by the pointer until both have that many answers.
	pub(super) fn play(&mut self, steps: usize) {
		let mut count = 0;
		self.until(|tables| {
			for table in tables.iter_mut() {
				let session = table.session();
				if session.answers() < steps && session.my_turn_to_answer() {
					let habit = session.habit().expect("an answer");
					let before = session.answers();
					count += 1;
					table.play(habit, count % 2 == 0, WIDE);
					let session = table.session();
					assert!(
						!session.my_turn_to_answer() || session.answers() > before,
						"{habit:?}"
					);
				}
			}
			let [one, two] = [&tables[0], &tables[1]].map(Table::session);
			one.answers() >= steps && one.state_hash() == two.state_hash()
		});
	}

	fn drawn(&mut self) {
		for table in &mut self.tables {
			table.drawn();
		}
	}
}

/// A room, its talk, the start, the game by the pointer from both sides, the chat over the
/// table, and the end one of them concedes.
#[test]
fn two_meet_in_a_room_and_play() {
	let mut two = Two::in_a_room("room");
	let [_, guest] = &mut two.tables;
	assert!(
		guest.input.rect_of(&Button::Room(Act::Start)).is_none(),
		"the host's"
	);
	guest.press(Button::Room(Act::Line));
	guest.text("ready");
	guest.enter_text();
	two.until(|tables| {
		let lobby = tables[0].lobby().expect("a room");
		lobby.chat.lines.iter().any(|line| line.text == "ready")
	});
	two.drawn();
	two.tables[0].press(Button::Room(Act::Start));
	two.until(|tables| tables.iter().all(|table| !table.at_setup));
	two.play(20);
	let [host, guest] = &mut two.tables;
	assert_eq!((host.me(), guest.me()), (ME, BOT));
	assert_eq!((host.rival(), guest.rival()), ("Bo", "Ann"));
	assert_eq!(guest.field(BOT), host.field(ME), "each at the bottom");
	// Neither can go off to another game meanwhile.
	let seed = guest.session().deal.seed;
	guest.act(Button::Play);
	assert_eq!(guest.session().deal.seed, seed);
	guest.press(Button::Menu);
	guest.drawn();
	assert!(guest.input.rect_of(&Button::Leave).is_none());
	guest.escape();

	guest.press(Button::Said(Said::Chat));
	assert!(guest.wants_text());
	guest.text("hello");
	guest.enter_text();
	two.until(|tables| {
		tables[0]
			.session()
			.chat()
			.is_some_and(|chat| chat.unread == 1)
	});
	two.tables[0].press(Button::Said(Said::Chat));
	assert_eq!(
		two.tables[0].session().chat().map(|chat| chat.unread),
		Some(0)
	);
	two.tables[0].escape();
	assert!(!two.tables[0].online.chat_open && two.tables[0].open.is_none());

	two.tables[0].press(Button::Menu);
	two.tables[0].press(Button::Concede);
	two.tables[0].press(Button::Concede);
	two.until(|tables| tables.iter().all(|table| table.session().over()));
	two.drawn();
	for (table, won) in two.tables.iter().zip([false, true]) {
		let record = &table.games.finished[0].record;
		assert_eq!(record.won, Some(won));
		assert_eq!(record.person.as_deref(), Some(table.rival()));
	}
	two.tables[1].press(Button::Leave);
	assert!(two.tables[1].session.is_none());
	two.until(|tables| !tables[0].session().linked());
}

/// An undo is asked by its button and answered in a dialog, both ways.
#[test]
fn an_undo_is_asked_over_the_table() {
	let mut two = Two::at_the_table("undo");
	two.play(14);
	let at = two.tables[0].session().last_choice().expect("a choice");
	for yes in [false, true] {
		let before = two.tables[0].session().answers();
		two.tables[0].press(Button::Undo);
		assert!(two.tables[0].legal.is_empty(), "it waits");
		two.until(|tables| tables[1].undo_asked());
		assert!(two.tables[1].covered());
		two.tables[1].press(Button::Said(Said::Undo(yes)));
		two.until(|tables| tables[0].session().held_up().is_none());
		let len = if yes { at } else { before };
		for table in &two.tables {
			assert_eq!(table.session().answers(), len);
		}
	}
	two.play(20);
}

/// One of the two closes the program and comes back: the game goes on where it was.
#[test]
fn a_game_waits_for_who_closed_the_program() {
	let mut two = Two::at_the_table("back");
	two.play(12);
	let folder = arbiter_x_play_lantern::record::folder(&two.kept[1].0);
	drop(std::mem::replace(&mut two.tables[1], table(9)));
	let kept: GameRecord = arbiter_x_play::store::load_current(&folder).expect("kept");
	assert!(kept.online.is_some() && kept.seat == 1);
	two.until(|tables| tables[0].session().held_up().is_some());
	assert!(!two.tables[0].session().over(), "not taken for leaving");
	two.drawn_first();
	two.tables[1] = two.kept[1].table();
	two.tables[1].press(Button::Resume);
	two.until(|tables| (tables.iter()).all(|table| table.session().held_up().is_none()));
	two.play(18);
}

impl Two {
	fn drawn_first(&mut self) {
		self.tables[0].drawn();
	}
}

/// A saved game against the bot is opened to someone, who plays on in the bot's seat; left by
/// them, it is won.
#[test]
fn a_saved_game_is_opened_to_someone() {
	let mut two = Two::new("invite");
	let host = &mut two.tables[0];
	host.act(Button::With(With::Bot));
	host.play_alone(4);
	host.act(Button::Menu);
	host.press(Button::Kept(Keep::Save));
	let answers = host.session().answers();
	host.act(Button::Page(Page::History));
	host.press(Button::Kept(Keep::Invite(0)));
	assert_eq!((host.page, host.online.with), (Page::Play, With::Online));
	two.enters(Table::hosted_code);
	two.until(|tables| tables.iter().all(|table| !table.at_setup));
	two.until(|tables| (tables.iter()).all(|table| table.session().held_up().is_none()));
	assert_eq!(two.tables[1].session().answers(), answers);
	two.play(answers + 6);
	// The one who leaves for good gives the game up.
	let guest = &mut two.tables[1];
	drop(guest.session.take());
	two.until(|tables| tables[0].session().over());
	let host = two.tables[0].session();
	assert_eq!(host.state().over, Some(host.me()));
}

/// Another server is named after its warning, and kept.
#[test]
fn another_server_is_named_after_a_warning() {
	let kept = Kept::new("server");
	let mut table = kept.table();
	table.act(Button::Page(Page::Settings));
	table.press(Button::OtherServer);
	table.drawn();
	let server = Button::Server;
	assert!(table.input.rect_of(&server(ServerAct::Text)).is_none());
	table.escape();
	assert!(table.online.server_edit.is_none() && table.page == Page::Settings);
	table.press(Button::OtherServer);
	table.press(server(ServerAct::Agree));
	table.text("http://a b.example");
	table.act(server(ServerAct::Use));
	assert!(table.online.server_edit.is_some(), "not an address");
	// Paste puts the clipboard's text in the field, once it comes.
	table.press(server(ServerAct::Paste));
	table.edit_key(EditKey::SelectAll, false);
	clipboard::pasted("wss://play.example.org\n".into());
	table.tick();
	let edit = table.online.server_edit.as_ref().expect("the dialog");
	assert_eq!(edit.text, "wss://play.example.org");
	table.press(server(ServerAct::Use));
	assert!(table.online.server_edit.is_none());
	let settings = kept.table().settings();
	assert_eq!(settings.server, "wss://play.example.org");
	table.press(Button::UsualServer);
	assert_eq!(kept.table().settings().server, "");
}

/// Where another player is found fits every window, and leaving the page stops hosting.
#[test]
fn the_pages_of_someone_else_fit_every_window() {
	let mut two = Two::in_a_room("sizes");
	let idle = Two::new("sizes-idle").tables;
	let [mut idle, _] = idle;
	for size in UiSize::ALL {
		for (width, height) in [(1600, 900), (1280, 620), (800, 1100), (400, 850)] {
			let fits = |table: &mut Table, buttons: &[Button]| {
				table.size = size;
				arbiter_x_table::shot_drawn(table, width, height, (0.0, 0.0));
				for button in buttons {
					let rect = table.input.rect_of(button);
					let rect = rect.unwrap_or_else(|| panic!("no {button:?}"));
					let page = Rect::from_wh(table.width, table.height);
					assert!(
						page.contains(rect),
						"{button:?} at {rect:?} of {width}x{height}, {size:?}"
					);
				}
			};
			let room = Button::Room;
			fits(&mut two.tables[0], &[room(Act::Start), room(Act::Line)]);
			fits(&mut idle, &[room(Act::Join), room(Act::Host)]);
		}
	}
	two.tables[0].press(Button::Back);
	assert_eq!(two.tables[0].page, Page::Menu);
	two.until(|tables| tables[0].lobby().is_none() && tables[1].lobby().is_none());
}
