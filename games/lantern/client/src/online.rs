//! Games with someone else: the page where the two find each other and wait, and at the table
//! what the other player says and does, the undo they ask for and the chat. What is behind it
//! is shared (`arbiter_x_play::rooms`, `arbiter_x_kit_card::rooms`) or below the screen
//! (`arbiter_x_play_lantern::online`).

use std::path::PathBuf;

use arbiter_x_kernel::PlayerId;
use arbiter_x_kit::input::{Kind, Rule};
use arbiter_x_kit::layout::{Area, Cut};
use arbiter_x_kit::text::Look;
use arbiter_x_kit::widgets::{Dialog, Ui};
use arbiter_x_kit::{theme, ui};
use arbiter_x_kit_card::chat::{self, Hits};
use arbiter_x_kit_card::rooms;
use arbiter_x_play::chat::LINE_MAX;
use arbiter_x_play::meeting::relay::{
	self, PROTOCOL, SERVER_MAX, clean_code, room_name, room_pass,
};
use arbiter_x_play::meeting::{At, NAME_MAX, player_id};
use arbiter_x_play::rooms::{Act, Desk, Does, Focus, ServerAct, ServerEdit, server_typed};
use arbiter_x_play::words::{plain, sentence};
use arbiter_x_play_lantern::online::{Agreed, Lobby, Meeting, Side, Stage, Step};
use arbiter_x_play_lantern::session::Heard;
use arbiter_x_play_lantern::{GameRecord, Session, words};
use arbiter_x_table::platform;
use skia_safe::{Point, Rect};

use crate::pages::Page;
use crate::table::{Button, Hit, Table};

/// Whom the next game is against.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum With {
	#[default]
	Bot,
	/// Someone on the local network, or anywhere.
	Network,
	Online,
}

impl With {
	pub const ALL: [(With, &'static str); 3] = [
		(With::Bot, "Bot"),
		(With::Network, "Network"),
		(With::Online, "Online"),
	];
}

/// What the chat's parts and the undo asked for answer to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Said {
	/// The chat's button, its field and Send.
	Chat,
	Line,
	Send,
	/// The other player's undo: yes or no.
	Undo(bool),
}

/// What is typed, shown and under way with another player.
#[derive(Default)]
pub struct Online {
	pub with: With,
	pub desk: Desk,
	/// The dialog that names another server.
	pub server_edit: Option<ServerEdit>,
	/// A page on a public site: nobody is met on the local network.
	pub hosted: bool,
	/// This player's name, and the server when it is not the usual one: settings.
	pub name: String,
	pub server: String,
	/// Where the player's id is kept.
	pub user_dir: Option<PathBuf>,
	meeting: Option<Meeting>,
	/// The game opened is a saved one: who comes takes its other seat.
	inviting: bool,
	/// The clipboard's text is awaited.
	wanted: bool,
	pub chat_open: bool,
	chat_line: String,
}

fn hit(act: Act) -> Button {
	Button::Room(act)
}

impl Table {
	/// This player's seat, and the other one: the first two when no game is there.
	pub(crate) fn me(&self) -> PlayerId {
		self.session.as_ref().map_or(PlayerId(0), Session::me)
	}

	pub(crate) fn them(&self) -> PlayerId {
		self.session.as_ref().map_or(PlayerId(1), Session::them)
	}

	/// A player's color.
	pub(crate) fn side(&self, player: PlayerId) -> skia_safe::Color {
		crate::theme::side(player == self.me())
	}

	/// "The bot", or the other player's name.
	pub(crate) fn rival(&self) -> &str {
		let session = self.session.as_ref();
		session.map_or("The bot", |session| words::who(session, session.them()))
	}

	/// Whether someone waits at the other end of a game that goes on: it is not left for
	/// another one.
	pub(crate) fn engaged(&self) -> bool {
		(self.session.as_ref()).is_some_and(|session| session.linked() && !session.over())
	}

	/// True when another game can begin; says why not.
	pub(crate) fn free(&mut self) -> bool {
		let engaged = self.engaged();
		if engaged {
			let said = format!("You are in a game with {}: finish it first", self.rival());
			self.input.toast(said);
		}
		!engaged
	}

	// ==================
	// MARK: Meeting someone
	// ==================

	/// This player's id for online games.
	pub(crate) fn player_id(&self) -> Result<String, String> {
		let folder = self.online.user_dir.as_deref();
		player_id(folder.ok_or("there is no place to keep your player id")?)
	}

	pub(crate) fn server(&self) -> Result<String, String> {
		let settings = self.settings();
		let address = settings.server_address().map(str::to_string);
		address.ok_or_else(|| "no online server is set (Settings, Online server)".into())
	}

	/// The waiting room the player is in.
	pub(crate) fn lobby(&self) -> Option<&Lobby> {
		self.online.meeting.as_ref()?.lobby()
	}

	/// Whom the next game is against, from now on.
	pub(crate) fn plays_with(&mut self, with: With) {
		self.stop_meeting();
		self.online.with = with;
		self.online.desk.dialog = None;
		self.online.desk.meets(if with == With::Online {
			relay::Net::Online
		} else {
			relay::Net::Lan
		});
		self.input.blur();
	}

	fn stop_meeting(&mut self) {
		self.online.meeting = None;
		self.online.inviting = false;
	}

	/// Makes a meeting where the page says, to do `what`.
	fn meets(&mut self, what: &str, make: impl FnOnce(At) -> Result<Meeting, String>) {
		if !self.free() {
			return;
		}
		let made = match self.online.with {
			With::Online => self.server().and_then(|address| {
				let id = self.player_id()?;
				make(At::Online {
					address: &address,
					id: &id,
				})
			}),
			_ => make(At::Lan),
		};
		self.stop_meeting();
		match made {
			Ok(meeting) => {
				if meeting.lobby().is_some() {
					self.online.desk.came_in();
				}
				self.online.meeting = Some(meeting);
			}
			Err(why) => self.input.toast(format!("Can't {what}: {why}.")),
		}
	}

	/// Opens a saved game to someone, who takes its other seat: online when a server is set,
	/// else on the local network.
	pub(crate) fn invite(&mut self, record: GameRecord) {
		let with = if self.online.hosted || self.server().is_ok() {
			With::Online
		} else {
			With::Network
		};
		self.show(Page::Play);
		self.from_table = false;
		self.plays_with(with);
		self.meets("invite", |at| Meeting::invite(at, record));
		self.online.inviting = self.online.meeting.is_some();
	}

	/// A click on what finds the other player, a dialog of the rooms or the waiting room.
	pub(crate) fn act_room(&mut self, act: &Act) {
		let other = self.lobby().is_some_and(|lobby| lobby.other.is_some());
		// Both players draw from the same piles: there is no deck to choose.
		let (does, focus) = (self.online.desk).act(act, true, other, &self.online.name);
		match focus {
			Focus::As => {}
			Focus::None => self.input.blur(),
			Focus::On(act) => self.input.set_focus(hit(act), Kind::Field),
		}
		match does {
			Does::Shows | Does::NeedsDeck => {}
			Does::NeedsCode => self.input.toast("Type the letters the host sees"),
			Does::Host => self.meets("host", |at| Meeting::host(at, 0)),
			Does::HostRoom(room) => self.meets("open a room", |at| Meeting::room(at, 0, room)),
			Does::Join { code, pass } => {
				self.meets("join", |at| Meeting::join(at, 0, code, &pass));
			}
			Does::Say(line) => {
				if let Some(meeting) = &mut self.online.meeting {
					meeting.say(&line);
				}
			}
			Does::Start => {
				self.meeting_step(Meeting::start);
			}
			Does::Yours => match act {
				Act::Cancel => self.stop_meeting(),
				Act::Copy => self.copy_code(),
				Act::Paste => self.wants_paste(hit(Act::Code)),
				_ => {}
			},
		}
	}

	/// The code to give: of the room, or of the game hosted. Empty until there is one.
	pub(crate) fn hosted_code(&self) -> String {
		match self.online.meeting.as_ref().map(Meeting::stage) {
			Some(Stage::Hosting(code)) => code.clone(),
			_ => (self.lobby()).map_or_else(String::new, |lobby| lobby.code.clone()),
		}
	}

	fn copy_code(&mut self) {
		let code = self.hosted_code();
		self.input.toast(match platform::clipboard::set(&code) {
			Ok(()) => "Code copied".to_string(),
			Err(error) => format!("Not copied: {error}"),
		});
	}

	/// The clipboard's text goes into `field` when it comes.
	fn wants_paste(&mut self, field: Button) {
		self.input.set_focus(field, Kind::Field);
		self.online.wanted = true;
		if !platform::clipboard::request() {
			self.input.toast("Paste with Ctrl+V");
		}
	}

	/// The dialog that names another server.
	pub(crate) fn act_server(&mut self, act: ServerAct) {
		let Some(edit) = &mut self.online.server_edit else {
			return;
		};
		match act {
			ServerAct::Agree => {
				edit.agreed = true;
				edit.text.clone_from(&self.online.server);
				let field = Button::Server(ServerAct::Text);
				self.input.set_focus(field, Kind::Field);
			}
			ServerAct::Text => {}
			ServerAct::Paste => self.wants_paste(Button::Server(ServerAct::Text)),
			ServerAct::Cancel => self.online.server_edit = None,
			// Only after the warning, and only an address that passes the checks.
			ServerAct::Use if !edit.agreed => {}
			ServerAct::Use => match relay::server_address(&edit.text) {
				Ok(address) => {
					self.online.server_edit = None;
					self.names_server(address);
				}
				Err(why) => self.input.toast(sentence(why)),
			},
		}
	}

	/// Online games meet there from now on; empty: on the usual server.
	pub(crate) fn names_server(&mut self, address: String) {
		self.online.server = address;
		self.keep_settings();
	}

	/// The meeting goes on, and the list of rooms while it is shown. True when something
	/// changed.
	pub(crate) fn meets_on(&mut self) -> bool {
		if !self.at_setup || self.page != Page::Play {
			// Leaving the page stops hosting or looking.
			self.stop_meeting();
			return false;
		}
		let server = self.server();
		let listed = self.online.desk.tick(|| server);
		listed | self.meeting_step(Meeting::tick) | self.poll_code()
	}

	/// The clipboard's text came for the code or the server's address, if it was awaited.
	pub(crate) fn poll_code(&mut self) -> bool {
		if !self.online.wanted {
			return false;
		}
		let Some(text) = platform::clipboard::take() else {
			return false;
		};
		self.online.wanted = false;
		if self.input.focus() == Some(&hit(Act::Code)) {
			// The whole code: it takes the place of what was typed.
			self.online.desk.code = clean_code(&text, self.online.desk.net.code_len());
		} else {
			self.type_in(&text);
		}
		true
	}

	fn meeting_step(&mut self, ask: impl FnOnce(&mut Meeting, Side) -> Step) -> bool {
		let Some(meeting) = &mut self.online.meeting else {
			return false;
		};
		let was_in = meeting.lobby().is_some();
		let side = Side {
			library: &self.library,
			nickname: &self.online.name,
		};
		let step = ask(meeting, side);
		if !was_in && meeting.lobby().is_some() {
			self.online.desk.came_in();
			self.input.blur();
		}
		match step {
			Step::Waits => return false,
			Step::Changed => {}
			// A room says it among its lines.
			Step::TurnedAway(why) => {
				if !was_in {
					self.input.toast(why);
				}
			}
			Step::DeckKept { why, .. } => self.input.toast(why),
			Step::AsksPass { code, wrong } => {
				self.stop_meeting();
				self.online.desk.ask_pass(code);
				self.input.set_focus(hit(Act::Pass), Kind::Field);
				if wrong {
					self.input.toast("Wrong password");
				}
			}
			Step::Agreed(agreed) => {
				let Agreed {
					deal,
					link,
					opponent,
				} = *agreed;
				let library = self.library.clone();
				self.sits(Session::with_person(library, deal, link, opponent));
			}
			Step::TakesSeat { session, .. } => {
				self.sits(*session);
				self.input.toast("You take a seat in a game under way");
			}
			Step::Seated(session) => self.sits(*session),
			Step::Failed(why) => self.fails(why),
		}
		true
	}

	fn fails(&mut self, why: String) {
		self.stop_meeting();
		self.input.toast(why);
	}

	/// A game with someone takes the table.
	fn sits(&mut self, session: Session) {
		self.stop_meeting();
		self.leave_game();
		self.online.chat_open = false;
		self.online.chat_line.clear();
		self.enter(session);
		self.keep_game();
		self.calls();
	}

	// ==================
	// MARK: At the table
	// ==================

	/// Takes what the other player said and did, a move at a time: the next one waits for
	/// this one's glides. True when something changed.
	pub(crate) fn hears(&mut self) -> bool {
		let mut any = false;
		while self.session.as_ref().is_some_and(Session::linked)
			&& (self.still || !self.stage.animating())
		{
			let before = self.drawn_now();
			let asked = self.undo_asked();
			let Some(heard) = self.session.as_mut().map(Session::hears) else {
				break;
			};
			match heard {
				Heard::Nothing => break,
				Heard::Said => {
					self.reads_again();
					if !asked && self.undo_asked() {
						// The dialog is over the table: nothing is held above it.
						self.puts_back();
						self.calls();
					}
				}
				Heard::Moved(events) => {
					self.puts_back();
					self.shows(&events, &before);
					self.moved();
				}
				Heard::Elsewhere => {
					self.puts_back();
					(self.banner, self.reveal) = (None, None);
					self.shows(&[], &before);
					self.moved();
				}
			}
			if let Some(news) = self.session.as_mut().and_then(Session::news) {
				self.input.toast(news);
			}
			if self.online.chat_open {
				self.reads_chat();
			}
			any = true;
		}
		any
	}

	/// The game stands elsewhere: it is kept, and what is asked now is read.
	fn moved(&mut self) {
		self.last_move = arbiter_x_kit::time::Instant::now();
		self.keep_game();
		self.asked();
		self.calls();
	}

	pub(crate) fn undo_asked(&self) -> bool {
		(self.session.as_ref()).is_some_and(|session| session.undo_asked().is_some())
	}

	/// Asks the other player to go back to before the choice `at`, the last one with none.
	pub(crate) fn asks_undo(&mut self, at: Option<usize>) {
		self.let_go();
		let Some(session) = &mut self.session else {
			return;
		};
		let Some(at) = at.or_else(|| session.last_choice()) else {
			return;
		};
		if session.ask_undo(at) {
			self.reads_again();
		} else {
			self.input.toast("An undo can't be asked for now");
		}
	}

	pub(crate) fn act_said(&mut self, said: Said) {
		match said {
			Said::Chat => {
				self.online.chat_open = !self.online.chat_open;
				self.reads_chat();
				if self.online.chat_open {
					let field = Button::Said(Said::Line);
					self.input.set_focus(field, Kind::Field);
				} else {
					self.input.blur();
				}
			}
			Said::Line => {}
			Said::Send => {
				let line = std::mem::take(&mut self.online.chat_line);
				if let Some(session) = &mut self.session {
					session.say(&line);
				}
				self.input.set_focus(Button::Said(Said::Line), Kind::Field);
			}
			Said::Undo(yes) => {
				let before = self.drawn_now();
				let went = (self.session.as_mut()).is_some_and(|session| session.answer_undo(yes));
				if went {
					self.let_go();
					(self.banner, self.reveal) = (None, None);
					self.shows(&[], &before);
					self.moved();
				}
			}
		}
	}

	fn reads_chat(&mut self) {
		if let Some(session) = &mut self.session {
			session.read_chat();
		}
	}

	/// Closes what is open of a game with someone, the last thing first. False when nothing
	/// is.
	pub(crate) fn closes(&mut self) -> bool {
		let online = &mut self.online;
		let closed = online.server_edit.take().is_some()
			|| online.desk.dialog.take().is_some()
			|| !self.at_setup && std::mem::take(&mut online.chat_open);
		if closed {
			self.input.blur();
		}
		closed
	}

	// ==================
	// MARK: The fields
	// ==================

	/// The text of a field of these pages, and what it takes.
	pub(crate) fn online_field(&mut self, field: &Button) -> Option<(&mut String, Rule)> {
		let online = &mut self.online;
		let desk = &mut online.desk;
		Some(match field {
			Button::Room(Act::Code) => (&mut desk.code, Rule::code(desk.net.code_len())),
			Button::Room(Act::Name) => (&mut desk.name, Rule::up_to(relay::ROOM_NAME_MAX)),
			Button::Room(Act::Pass) => (&mut desk.pass, Rule::up_to(relay::ROOM_PASS_MAX)),
			Button::Room(Act::Line) => (&mut desk.line, Rule::up_to(LINE_MAX)),
			Button::Room(Act::Nickname) => (&mut online.name, Rule::up_to(NAME_MAX)),
			Button::Server(ServerAct::Text) => {
				let edit = online.server_edit.as_mut().filter(|edit| edit.agreed)?;
				(&mut edit.text, Rule::up_to(SERVER_MAX))
			}
			Button::Said(Said::Line) => (&mut online.chat_line, Rule::up_to(LINE_MAX)),
			_ => return None,
		})
	}

	/// What was typed in one of them, as the field takes it.
	pub(crate) fn online_typed(&self, field: &Button, text: String) -> String {
		match field {
			Button::Room(Act::Code) => clean_code(&text, self.online.desk.net.code_len()),
			Button::Room(Act::Name) => room_name(&text),
			Button::Room(Act::Pass) => room_pass(&text),
			Button::Room(Act::Line) | Button::Said(Said::Line) => plain(&text, LINE_MAX),
			Button::Room(Act::Nickname) => plain(&text, NAME_MAX),
			Button::Server(_) => server_typed(&text, ""),
			_ => text,
		}
	}

	/// Return in one of them: what its main button does. False for another field.
	pub(crate) fn online_enter(&mut self) -> bool {
		let act = match self.input.focus() {
			Some(Button::Room(field)) => self.online.desk.enter(field).map(Button::Room),
			Some(Button::Server(_)) => Some(Button::Server(ServerAct::Use)),
			Some(Button::Said(_)) => Some(Button::Said(Said::Send)),
			_ => None,
		};
		let done = act.is_some();
		if let Some(act) = act {
			self.act(act);
		}
		done
	}

	// ==================
	// MARK: Drawing
	// ==================

	/// Where the other player is found, or the room the two wait in, down the play page's
	/// column.
	pub(crate) fn draw_meeting(&self, kit: &Ui<Button>, column: &mut Cut) {
		if let Some(lobby) = self.lobby() {
			if lobby.host {
				rooms::code_row(kit, column.take(38.0), &lobby.code, hit(Act::Copy));
			}
			let line = match &lobby.other {
				Some(other) => format!("{} is here", other.name),
				None => "Waiting for a player…".into(),
			};
			let look = Look::new(theme::TEXT_STRONG, theme::ink()).bold();
			kit.text(column.skip(8.0).take(30.0), &line, look);
			let talk = rooms::Talk {
				host: lobby.host,
				them: lobby.other.as_ref().map(|other| other.name.as_str()),
				chat: &lobby.chat,
				line: &self.online.desk.line,
			};
			let room = column.rest().trim(0.0, 0.0, 0.0, 24.0);
			rooms::talk(kit, room, &talk, 56.0, hit);
			return;
		}
		let hosted = if self.online.inviting {
			(
				"Your saved game's code",
				"Who joins takes the other seat and sees its hand.",
			)
		} else {
			("Your game's code", "Give it to the other player.")
		};
		let idle = Stage::Idle;
		let stage = self.online.meeting.as_ref().map_or(&idle, Meeting::stage);
		let settings = self.settings();
		let meet = rooms::Meet {
			stage,
			server: (settings.server_address())
				.map(|_| ())
				.ok_or("in Settings, Online server."),
			nickname: &self.online.name,
			deck: true,
			typing: self.input.focus() == Some(&hit(Act::Code)),
			hosted,
		};
		let area = column.take(262.0);
		// Its lines are laid out for the column with some air around it.
		rooms::meet(
			kit,
			area.with_outset((16.0, 0.0)),
			&self.online.desk,
			&meet,
			hit,
		);
		let (label, style, act) = rooms::host_button(stage, self.online.desk.net);
		kit.button(column.skip(16.0).take(56.0), label, style, hit(act));
	}

	/// The dialogs over a page.
	pub(crate) fn draw_dialogs(&self, kit: &Ui<Button>) {
		match self.page {
			Page::Play => {
				rooms::dialog(kit, &self.online.desk, true, hit);
			}
			Page::Settings => {
				if let Some(edit) = &self.online.server_edit {
					rooms::server(kit, edit, Button::Server);
				}
			}
			_ => {}
		}
	}

	/// The words of the settings' row about the server.
	pub(crate) fn server_help(&self) -> String {
		match self.settings().server_address() {
			Some(address) if !self.online.server.is_empty() => {
				format!("Online games meet on {address} (relay protocol {PROTOCOL}).")
			}
			Some(_) => format!("Online games meet on AxRelay (protocol {PROTOCOL})."),
			None => "Where online games meet. None is set yet.".into(),
		}
	}

	/// The chat, over the table.
	pub(crate) fn draw_chat(&self, kit: &Ui<Button>, session: &Session) {
		let Some(chat) = session.chat() else {
			return;
		};
		let button = self.chat_button();
		let frame = Rect::from_wh(self.width, arbiter_x_table::design::HEIGHT);
		let talk = chat::Talk {
			chat,
			them: self.rival(),
			line: &self.online.chat_line,
			open: self.online.chat_open,
		};
		// What is under it takes no press.
		self.hits.add(button, Hit::Cover);
		if let Some((bubble, ..)) = chat::bubble(kit.text, button, &talk) {
			self.hits.add(bubble, Hit::Cover);
		}
		if talk.open {
			self.hits.add(chat::parts(button, frame).panel, Hit::Cover);
		}
		let hits = Hits {
			open: Button::Said(Said::Chat),
			field: Button::Said(Said::Line),
			send: Button::Said(Said::Send),
		};
		chat::draw(kit, (button, frame), &talk, hits);
	}

	/// Why the game waits, in the middle of the table; the rail says it too while the player
	/// has nothing to answer.
	pub(crate) fn draw_held_up(&self, kit: &Ui<Button>, session: &Session) {
		let Some(why) = session.held_up().filter(|_| !session.over()) else {
			return;
		};
		// An upright phone says it where the question is.
		if self.compact() {
			return;
		}
		let at = Point::new(self.center().center_x(), self.middle() - 8.0);
		ui::glass_chip_centered(kit.text, kit.canvas, &why, at, theme::ink(), 0.95);
	}

	/// The undo the other player asks for.
	pub(crate) fn draw_undo_asked(&self, kit: &Ui<Button>, session: &Session) {
		let Some(to) = session.undo_asked() else {
			return;
		};
		self.hits.clear();
		self.read.replace(None);
		let mut steps = session.steps();
		steps.reverse();
		let first = steps.iter().find(|step| step.at >= to);
		let since = steps.iter().filter(|step| step.at > to).count();
		let mut said = first.map_or_else(String::new, |step| {
			format!("Back to before: {}.", step.label)
		});
		if since > 0 {
			said += " What was done since is taken back too.";
		}
		let title = format!("{} asks for an undo", self.rival());
		let dialog = Dialog::new(&title)
			.text(&said)
			.button("Agree", ui::Style::Normal, Button::Said(Said::Undo(true)))
			.button("Refuse", ui::Style::Normal, Button::Said(Said::Undo(false)));
		kit.dialog(dialog);
	}
}
