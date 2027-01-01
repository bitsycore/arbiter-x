//! The pages where two players find each other, below their drawing: the code typed, the room
//! to open, the server's open rooms, the password asked, the line to say. A client says what
//! was clicked (`Act`) and does what comes of it (`Does`).

use std::time::Duration;

use arbiter_x_relay_client::{
	Net, PROTOCOL, ROOM_NAME_MAX, ROOM_PASS_MAX, Room, RoomRow, Rooms, SERVER_MAX, clean_code,
	room_name, room_pass,
};

use crate::chat::LINE_MAX;
use crate::time::Instant;
use crate::words::plain;

/// The rows of the list on one page.
pub const ROWS: usize = 6;
/// How often the list of open rooms is asked again while it is shown.
const EVERY: Duration = Duration::from_secs(10);

/// A dialog over the page that starts a game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dialog {
	/// A room to open: its name and its password.
	Create,
	/// The open rooms of the server, a page of them.
	List { page: usize },
	/// The password of the room `code`, called `name` when the list knows it.
	Password { code: String, name: String },
}

/// What is clicked on these pages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
	/// The fields: a game's code, a room's name, its password, the line to say, the player's
	/// name.
	Code,
	Name,
	Pass,
	Line,
	Nickname,
	/// Host a game, or open the dialog of a room to open.
	Host,
	/// Join the game of the code typed.
	Join,
	/// Stop hosting or looking.
	Cancel,
	Copy,
	Paste,
	/// The server's open rooms; asked again; a page back (false) or on.
	List,
	Refresh,
	Page(bool),
	/// Close the dialog.
	Close,
	/// Open the room of the dialog.
	Open,
	/// Join a listed room, by its code.
	JoinRoom(String),
	/// Join with the password typed.
	JoinLocked,
	/// Send the line typed.
	Say,
	/// The host starts the game with the guest in its room.
	Start,
}

/// What comes of a click.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Does {
	/// Nothing more than what the desk shows.
	Shows,
	/// The player has no deck to bring yet.
	NeedsDeck,
	/// The code typed lacks letters.
	NeedsCode,
	Host,
	HostRoom(Room),
	Join {
		code: String,
		pass: String,
	},
	Say(String),
	Start,
	/// Left to the client: a field, the clipboard, Cancel.
	Yours,
}

/// The field that takes the keys after a click.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Focus {
	As,
	None,
	On(Act),
}

/// What is typed and shown on these pages.
#[derive(Default)]
pub struct Desk {
	pub net: Net,
	pub dialog: Option<Dialog>,
	pub code: String,
	pub name: String,
	pub pass: String,
	pub line: String,
	/// The server's open rooms as last answered; none: asked, not answered yet.
	pub list: Option<Result<Vec<RoomRow>, String>>,
	asked: Option<Instant>,
	asking: Option<Rooms>,
}

impl Desk {
	/// Where the two meet from now on. True when it was elsewhere: a code of there is no code
	/// here.
	pub fn meets(&mut self, net: Net) -> bool {
		let moved = self.net != net;
		if moved {
			self.code.clear();
		}
		self.net = net;
		moved
	}

	/// The text the field `of` edits; none for what is no field of the desk (the player's name is
	/// a setting).
	pub fn field(&mut self, of: &Act) -> Option<&mut String> {
		Some(match of {
			Act::Code => &mut self.code,
			Act::Name => &mut self.name,
			Act::Pass => &mut self.pass,
			Act::Line => &mut self.line,
			_ => return None,
		})
	}

	/// The most letters the field `of` takes; 0 for what is no field of the desk.
	pub fn most(&self, of: &Act) -> usize {
		match of {
			Act::Code => self.net.code_len(),
			Act::Name => ROOM_NAME_MAX,
			Act::Pass => ROOM_PASS_MAX,
			Act::Line => LINE_MAX,
			_ => 0,
		}
	}

	/// What was typed in the field `of`, as it takes it: a code's letters, plain text cut at its
	/// longest. The text of no field of the desk stays as it is.
	pub fn cleaned(&self, of: &Act, text: &str) -> String {
		match of {
			Act::Code => clean_code(text, self.most(of)),
			Act::Name => room_name(text),
			Act::Pass => room_pass(text),
			Act::Line => plain(text, LINE_MAX),
			_ => text.to_string(),
		}
	}

	/// The rooms listed, and how many pages they make.
	pub fn listed(&self) -> (&[RoomRow], usize) {
		let rooms = match &self.list {
			Some(Ok(rooms)) => rooms.as_slice(),
			_ => &[],
		};
		(rooms, rooms.len().div_ceil(ROWS).max(1))
	}

	/// A click. `deck`: the player chose one that can be played; `other`: someone is in the
	/// room; `nickname`: names a room to open.
	pub fn act(&mut self, act: &Act, deck: bool, other: bool, nickname: &str) -> (Does, Focus) {
		match act {
			Act::List => {
				self.dialog = Some(Dialog::List { page: 0 });
				self.list = None;
				self.asked = None;
				(Does::Shows, Focus::None)
			}
			Act::Refresh => {
				self.asked = None;
				(Does::Shows, Focus::As)
			}
			Act::Page(forward) => {
				let last = self.listed().1 - 1;
				if let Some(Dialog::List { page }) = &mut self.dialog {
					*page = if *forward {
						(*page + 1).min(last)
					} else {
						page.saturating_sub(1)
					};
				}
				(Does::Shows, Focus::As)
			}
			Act::Close => {
				self.dialog = None;
				(Does::Shows, Focus::None)
			}
			Act::Host | Act::Open | Act::Join | Act::JoinRoom(_) | Act::JoinLocked if !deck => {
				(Does::NeedsDeck, Focus::As)
			}
			Act::Host if self.net == Net::Lan => (Does::Host, Focus::None),
			Act::Host => {
				if self.name.is_empty() && !nickname.trim().is_empty() {
					self.name = room_name(&format!("{}'s room", nickname.trim()));
				}
				self.dialog = Some(Dialog::Create);
				(Does::Shows, Focus::On(Act::Name))
			}
			Act::Open => {
				self.dialog = None;
				let room = Room {
					name: self.name.trim().to_string(),
					pass: self.pass.clone(),
				};
				(Does::HostRoom(room), Focus::None)
			}
			Act::Join if self.code.len() < self.net.code_len() => {
				(Does::NeedsCode, Focus::On(Act::Code))
			}
			Act::Join => self.join(self.code.clone(), String::new()),
			Act::JoinRoom(code) => {
				// The list may have changed since it was drawn: the room is found by its code.
				let Some(room) = self.listed().0.iter().find(|room| room.code == *code) else {
					return (Does::Shows, Focus::As);
				};
				if room.locked {
					self.ask_pass(code.clone());
					return (Does::Shows, Focus::On(Act::Pass));
				}
				self.join(code.clone(), String::new())
			}
			Act::JoinLocked => match &self.dialog {
				Some(Dialog::Password { code, .. }) if !self.pass.is_empty() => {
					self.join(code.clone(), self.pass.clone())
				}
				_ => (Does::Shows, Focus::As),
			},
			Act::Say if !other || self.line.trim().is_empty() => (Does::Shows, Focus::As),
			Act::Say => {
				let line = std::mem::take(&mut self.line).trim().to_string();
				(Does::Say(line), Focus::On(Act::Line))
			}
			Act::Start if other => (Does::Start, Focus::As),
			Act::Start => (Does::Shows, Focus::As),
			_ => (Does::Yours, Focus::As),
		}
	}

	fn join(&mut self, code: String, pass: String) -> (Does, Focus) {
		self.dialog = None;
		(Does::Join { code, pass }, Focus::None)
	}

	/// Enter in the field `of`: what its main button does.
	pub fn enter(&self, of: &Act) -> Option<Act> {
		Some(match (of, &self.dialog) {
			(Act::Line, None) => Act::Say,
			(Act::Name | Act::Pass, Some(Dialog::Create)) => Act::Open,
			(Act::Pass, Some(Dialog::Password { .. })) => Act::JoinLocked,
			(Act::Code, None) => Act::Join,
			_ => return None,
		})
	}

	/// Asks for the password of the room `code`.
	pub fn ask_pass(&mut self, code: String) {
		let listed = self.listed().0.iter().find(|room| room.code == code);
		let name = listed.map_or_else(String::new, |room| room.name.clone());
		self.pass.clear();
		self.dialog = Some(Dialog::Password { code, name });
	}

	/// The player came into a room, which takes the place of what led to it.
	pub fn came_in(&mut self) {
		self.dialog = None;
		self.line.clear();
	}

	/// The list of open rooms: its answer when it comes, and asked again now and then while it
	/// is shown (`server`: its address, or why there is none). True when something changed.
	pub fn tick(&mut self, server: impl FnOnce() -> Result<String, String>) -> bool {
		if !matches!(self.dialog, Some(Dialog::List { .. })) {
			self.asking = None;
			return false;
		}
		if let Some(asking) = &mut self.asking {
			let Some(answer) = asking.poll() else {
				return false;
			};
			self.asking = None;
			self.list = Some(answer);
			return true;
		}
		if self.asked.is_some_and(|asked| asked.elapsed() < EVERY) {
			return false;
		}
		self.asked = Some(Instant::now());
		match server().and_then(|address| Rooms::ask(&address)) {
			Ok(asking) => {
				self.asking = Some(asking);
				false
			}
			Err(why) => {
				self.list = Some(Err(why));
				true
			}
		}
	}
}

// ==================
// MARK: Another server
// ==================

/// Another online server being named: its warning first, then its address.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ServerEdit {
	/// The warning was read and accepted: the address can be typed.
	pub agreed: bool,
	pub text: String,
}

/// What is clicked on its dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerAct {
	Agree,
	/// The field of the address.
	Text,
	Paste,
	Use,
	Cancel,
}

/// Where online games meet, for a settings page: on `address` (none: there is no server), which
/// the player chose (`own`) or not.
pub fn server_line(address: Option<&str>, own: bool) -> String {
	match address {
		Some(address) if own => {
			format!("Online games meet on {address} (it must speak relay protocol {PROTOCOL}).")
		}
		Some(_) => format!("Online games meet on AxRelay (protocol {PROTOCOL})."),
		None => "Where online games meet. None is set yet.".into(),
	}
}

/// A server's address being typed, with `more` added: plain characters only, cut at the longest.
pub fn server_typed(text: &str, more: &str) -> String {
	text.chars()
		.chain(more.chars())
		.filter(char::is_ascii_graphic)
		.take(SERVER_MAX)
		.collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	fn listed(count: usize) -> Desk {
		let room = |place: usize| RoomRow {
			code: format!("CODE{place}"),
			name: format!("Room {place}"),
			locked: place == 1,
		};
		Desk {
			net: Net::Online,
			list: Some(Ok((0..count).map(room).collect())),
			dialog: Some(Dialog::List { page: 0 }),
			..Desk::default()
		}
	}

	#[test]
	fn a_listed_room_is_joined_and_a_locked_one_asks() {
		let mut desk = listed(14);
		for (forward, page) in [(true, 1), (true, 2), (true, 2), (false, 1)] {
			desk.act(&Act::Page(forward), true, false, "");
			assert_eq!(desk.dialog, Some(Dialog::List { page }));
		}
		let first = Act::JoinRoom("CODE0".into());
		assert_eq!(desk.act(&first, false, false, "").0, Does::NeedsDeck);
		let gone = Act::JoinRoom("CODE99".into());
		assert_eq!(desk.act(&gone, true, false, "").0, Does::Shows);
		let locked = Act::JoinRoom("CODE1".into());
		assert_eq!(desk.act(&locked, true, false, "").1, Focus::On(Act::Pass));
		assert_eq!(desk.act(&Act::JoinLocked, true, false, "").0, Does::Shows);
		desk.pass = "sesame".into();
		assert_eq!(desk.enter(&Act::Pass), Some(Act::JoinLocked));
		let joins = Does::Join {
			code: "CODE1".into(),
			pass: "sesame".into(),
		};
		assert_eq!(desk.act(&Act::JoinLocked, true, false, "").0, joins);
		assert_eq!(desk.dialog, None);
	}

	#[test]
	fn a_room_is_opened_under_the_players_name() {
		let mut desk = Desk::default();
		assert_eq!(desk.act(&Act::Host, true, false, "Ann").0, Does::Host);
		desk.net = Net::Online;
		assert_eq!(desk.act(&Act::Host, true, false, "Ann").0, Does::Shows);
		assert_eq!(
			(desk.name.as_str(), &desk.dialog),
			("Ann's room", &Some(Dialog::Create))
		);
		let (does, focus) = desk.act(&Act::Open, true, false, "");
		assert!(matches!(does, Does::HostRoom(room) if room.name == "Ann's room"));
		assert_eq!((focus, &desk.dialog), (Focus::None, &None));
		desk.line = " hello ".into();
		assert_eq!(
			desk.act(&Act::Say, true, false, "").0,
			Does::Shows,
			"nobody"
		);
		assert_eq!(
			desk.act(&Act::Say, true, true, "").0,
			Does::Say("hello".into())
		);
		assert_eq!(desk.act(&Act::Start, true, false, "").0, Does::Shows);
		assert_eq!(desk.act(&Act::Start, true, true, "").0, Does::Start);
	}

	#[test]
	fn each_field_edits_its_text_and_cleans_it() {
		let mut desk = Desk::default();
		for (act, typed, kept) in [
			(Act::Name, "  A\u{7} room", room_name("  A\u{7} room")),
			(Act::Pass, "se\nsame", room_pass("se\nsame")),
			(Act::Line, "hi\u{202E} you", "hi you".to_string()),
			(
				Act::Code,
				"abcdefghijkl",
				clean_code("abcdefghijkl", Net::Lan.code_len()),
			),
		] {
			let text = desk.cleaned(&act, typed);
			assert_eq!(text, kept, "{act:?}");
			assert!(text.chars().count() <= desk.most(&act));
			*desk.field(&act).expect("a field") = text;
		}
		assert_eq!(
			(desk.line.as_str(), desk.name),
			("hi you", room_name("  A\u{7} room"))
		);
		assert_eq!(Desk::default().field(&Act::Nickname), None);
	}

	#[test]
	fn a_server_is_named_when_the_player_chose_it() {
		assert!(server_line(Some("wss://own"), true).contains("wss://own"));
		let usual = server_line(Some("wss://usual"), false);
		assert!(usual.contains("AxRelay") && !usual.contains("wss://"));
		assert!(server_line(None, false).contains("None is set"));
	}

	#[test]
	fn a_list_with_no_server_says_why() {
		let mut desk = listed(0);
		assert!(desk.tick(|| Err("no server".into())));
		assert_eq!(desk.list, Some(Err("no server".into())));
		assert!(!desk.tick(|| panic!("asked again too soon")));
	}
}
