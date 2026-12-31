//! Where two players find each other, drawn (`arbiter_x_play::rooms` is what is behind): the
//! code to type or to give, the dialogs of the online rooms, and the talk of the room the two
//! wait in. A game turns each `Act` into its own hit, and draws the seats, whose decks are its
//! own.

use arbiter_x_kit::layout::{Area, Cut, FILL};
use arbiter_x_kit::para::Set;
use arbiter_x_kit::text::Look;
use arbiter_x_kit::ui::Style;
use arbiter_x_kit::widgets::{Dialog as Panel, Ui};
use arbiter_x_kit::{cols, theme, ui};
use arbiter_x_play::chat::Chat;
use arbiter_x_play::meeting::Stage;
use arbiter_x_play::meeting::relay::{Net, server_address};
use arbiter_x_play::rooms::{Act, Desk, Dialog, ROWS, ServerAct, ServerEdit};
use arbiter_x_play::words::sentence;
use skia_safe::Rect;

use crate::chat;

const ROW_H: f32 = 48.0;
const REACHING: &str = "Reaching the server…";

fn muted() -> Look {
	Look::new(theme::TEXT_NOTE, theme::ink_muted())
}

// ==================
// MARK: The dialogs
// ==================

/// The dialog open over the page, if one is. `deck`: the player has one to bring.
pub fn dialog<H: Clone + PartialEq>(kit: &Ui<H>, desk: &Desk, deck: bool, hit: impl Fn(Act) -> H) {
	let width = |width: f32| width.min(kit.bounds.width() - 16.0);
	match &desk.dialog {
		None => {}
		Some(Dialog::Create) => {
			let dialog = Panel::new("Open a room")
				.width(width(460.0))
				.body(theme::ROW_H * 2.0 + 34.0)
				.button("Open room", Style::Primary, hit(Act::Open))
				.button("Cancel", Style::Ghost, hit(Act::Close));
			let mut column = Cut::column(kit.dialog(dialog), 6.0);
			let row = column.take(theme::ROW_H);
			kit.field(row, &desk.name, "Room name", hit(Act::Name));
			let note = if desk.name.trim().is_empty() {
				"No name: not listed, joined by its code only."
			} else {
				"Listed for everyone on this server."
			};
			kit.text(column.take(18.0), note, muted());
			let row = column.skip(4.0).take(theme::ROW_H);
			kit.field(row, &desk.pass, "Password (optional)", hit(Act::Pass));
		}
		Some(Dialog::Password { name, .. }) => {
			let title = if name.is_empty() {
				"This room's password"
			} else {
				name
			};
			let join = !desk.pass.is_empty();
			let dialog = Panel::new(title)
				.width(width(420.0))
				.body(theme::ROW_H)
				.button_if("Join", Style::Primary, hit(Act::JoinLocked), join)
				.button("Cancel", Style::Ghost, hit(Act::Close));
			let body = kit.dialog(dialog);
			kit.field(body, &desk.pass, "Password", hit(Act::Pass));
		}
		Some(Dialog::List { page }) => list(kit, desk, *page, (width(520.0), deck), hit),
	}
}

/// The server's open rooms: a name, a lock, Join; Refresh, and pages when they are many.
fn list<H: Clone + PartialEq>(
	kit: &Ui<H>,
	desk: &Desk,
	page: usize,
	(width, deck): (f32, bool),
	hit: impl Fn(Act) -> H,
) {
	let dialog = Panel::new("Open rooms")
		.width(width)
		.body(ROWS as f32 * ROW_H)
		.button("Close", Style::Ghost, hit(Act::Close));
	let body = kit.dialog(dialog);
	// Beside the title, and beside Close: the dialog's own rows above and under its body.
	let row = |top: f32, height: f32| Rect::from_xywh(body.left, top, body.width(), height);
	let head = row(body.top - theme::GAP_M - 36.0, 36.0);
	let foot = row(body.bottom + theme::GAP_M, theme::BUTTON_H);
	let refresh = head.right_strip(100.0);
	kit.button(refresh, "Refresh", Style::Ghost, hit(Act::Refresh));
	let (rooms, pages) = desk.listed();
	let page = page.min(pages - 1);
	let empty = match &desk.list {
		None => Some("Asking the server…".to_string()),
		Some(Err(why)) => Some(sentence(why)),
		Some(Ok(rooms)) if rooms.is_empty() => Some("No open room. Open one!".to_string()),
		Some(Ok(_)) => None,
	};
	if let Some(empty) = empty {
		let set = Set::new(theme::TEXT_BODY, theme::ink_muted());
		kit.wrap(body.pad_xy(0.0, 24.0), &empty, &set);
	}
	let mut column = Cut::column(body, 6.0);
	for room in rooms.iter().skip(page * ROWS).take(ROWS) {
		let row = column.take(ROW_H - 6.0);
		ui::well(kit.canvas, row);
		let mut parts = Cut::row(row.pad_xy(4.0, 4.0), 10.0);
		kit.disable(!deck);
		let join = hit(Act::JoinRoom(room.code.clone()));
		kit.button(parts.take_end(80.0), "Join", Style::Normal, join);
		kit.disable(false);
		if room.locked {
			kit.text(parts.take_end(66.0), "Password", muted().right());
		}
		let look = Look::new(theme::TEXT_STRONG, theme::ink()).bold();
		kit.text(parts.skip(10.0).rest(), &room.name, look);
	}
	if pages > 1 {
		let mut pager = Cut::row(foot, 0.0);
		kit.disable(page == 0);
		kit.button(pager.take(44.0), "‹", Style::Normal, hit(Act::Page(false)));
		kit.disable(false);
		let at = format!("{} / {pages}", page + 1);
		kit.text(pager.take(64.0), &at, muted().center());
		kit.disable(page + 1 >= pages);
		kit.button(pager.take(44.0), "›", Style::Normal, hit(Act::Page(true)));
		kit.disable(false);
	}
}

/// The dialog that names another online server: what it means first, to accept; then the
/// address, with Paste, Cancel and Use.
pub fn server<H: Clone + PartialEq>(kit: &Ui<H>, edit: &ServerEdit, hit: impl Fn(ServerAct) -> H) {
	const WARNING: &str = "Online games pass through the server named here. Whoever runs it sees \
		your games, your deck lists and your chat, and can change what passes or stop a game.\
		\n\nUse an address only from someone you trust. Never type one a stranger sends you.\
		\n\nAxTable's own server is the default: one tap in Settings brings it back.";
	let dialog = Panel::new("Another online server").width((kit.bounds.width() - 16.0).min(520.0));
	if !edit.agreed {
		kit.dialog(
			dialog
				.text(WARNING)
				.button("I understand", Style::Normal, hit(ServerAct::Agree))
				.button("Cancel", Style::Primary, hit(ServerAct::Cancel)),
		);
		return;
	}
	let address = server_address(&edit.text);
	let can = address.is_ok();
	let dialog = dialog
		.body(theme::ROW_H + 28.0)
		.button_if("Use this server", Style::Primary, hit(ServerAct::Use), can)
		.button("Cancel", Style::Ghost, hit(ServerAct::Cancel))
		.button_left("Paste", Style::Normal, hit(ServerAct::Paste));
	let mut column = Cut::column(kit.dialog(dialog), 8.0);
	let field = column.take(theme::ROW_H);
	kit.field(field, &edit.text, "wss://…", hit(ServerAct::Text));
	let note = match address {
		_ if edit.text.trim().is_empty() => {
			"The address its owner gave you: wss:// or https://, then its name.".to_string()
		}
		Ok(_) => "This address can be used.".to_string(),
		Err(why) => sentence(why),
	};
	let look = Look::new(theme::TEXT_HELP, theme::ink_muted());
	kit.text(column.take(20.0), &note, look);
}

// ==================
// MARK: The code
// ==================

/// What `meet` shows beside what the desk holds.
pub struct Meet<'a> {
	pub stage: &'a Stage,
	/// An online server is set; where to set one, in words, when none is.
	pub server: Result<(), &'a str>,
	pub nickname: &'a str,
	/// The player has a deck to bring.
	pub deck: bool,
	/// The code's field has the keys.
	pub typing: bool,
	/// Over the code of a game hosted, and under it.
	pub hosted: (&'a str, &'a str),
}

/// The part of a page where the other player is found, 270 tall: the code to join with, or the
/// code to give while hosting.
pub fn meet<H: Clone + PartialEq>(
	kit: &Ui<H>,
	area: Rect,
	desk: &Desk,
	meet: &Meet,
	hit: impl Fn(Act) -> H,
) {
	// A centered line so far under the area's top.
	let inner = area.pad_xy(16.0, 0.0);
	let line = |words: &str, down: f32, look: Look| {
		let at = inner.trim(0.0, down, 0.0, 0.0).top_strip(look.size + 8.0);
		kit.text(at, words, look.center());
	};
	let head = theme::look::body().size(theme::TEXT_SUBHEAD);
	let said = theme::look::body().size(theme::TEXT_STRONG);
	let note = theme::look::body().color(theme::ink_muted());
	let online = desk.net == Net::Online;
	let boxes = |down: f32, code: &str, focused: bool| {
		let at = inner.trim(0.0, down, 0.0, 0.0);
		kit.code(at, desk.net.code_len(), code, focused)
	};
	match meet.stage {
		Stage::Idle => {
			let lines = match (online, meet.server) {
				(false, _) => [
					"Play someone on your network",
					"Host a game and give them its code,",
					"or type the code they give you:",
				],
				(true, Ok(())) => ["Play someone anywhere", "", "or type a room's code:"],
				(true, Err(place)) => [
					"Play someone anywhere",
					"No online server is set yet: name one",
					place,
				],
			};
			line(lines[0], 2.0, head);
			if lines[1].is_empty() {
				// The server's open rooms, in place of the line.
				let rooms = area.trim(0.0, 34.0, 0.0, 0.0).top_strip(26.0);
				let rooms = rooms.middle_strip(180.0);
				kit.chip(rooms, "See open rooms", false, None, hit(Act::List));
			}
			line(lines[1], 40.0, note);
			line(
				lines[2],
				if lines[1].is_empty() { 66.0 } else { 60.0 },
				note,
			);
			let row = boxes(98.0, &desk.code, meet.typing);
			kit.spot_text(row, hit(Act::Code));
			// Paste (the code as it was sent) beside Join, the two centered; then the player's
			// name.
			let under = Rect::from_ltrb(area.left, row.bottom + 14.0, area.right, f32::MAX);
			let mut under = Cut::column(under, 14.0);
			let join_w = (inner.width() - 96.0 - 10.0).min(160.0);
			let pair = under.take(40.0).middle_strip(96.0 + 10.0 + join_w);
			let [paste, join] = cols!(pair, 10.0; 96.0, FILL);
			kit.button(paste, "Paste", Style::Ghost, hit(Act::Paste));
			kit.disable(desk.code.len() < desk.net.code_len() || !meet.deck);
			kit.button(join, "Join", Style::Normal, hit(Act::Join));
			kit.disable(false);
			let hint = "Your name (seen by the other player)";
			let name = under.take(36.0).pad_xy(40.0, 0.0);
			kit.field(name, meet.nickname, hint, hit(Act::Nickname));
		}
		// Online, the code comes from the server.
		Stage::Hosting(code) if code.is_empty() => line(REACHING, 120.0, said),
		Stage::Hosting(code) => {
			line(meet.hosted.0, 40.0, head);
			let row = boxes(84.0, code, false);
			let copy = Rect::from_xywh(area.left, row.bottom + 12.0, area.width(), 36.0);
			let button = copy.middle_strip(140.0);
			kit.button(button, "Copy", Style::Ghost, hit(Act::Copy));
			let under = copy.bottom - area.top;
			line(meet.hosted.1, under + 12.0, note);
			line("Waiting for them to join…", under + 34.0, note);
		}
		Stage::Joining(code) => {
			boxes(84.0, code, false);
			let words = if online {
				"Joining this game…"
			} else {
				"Looking for this game on your network…"
			};
			line(words, 172.0, note);
		}
		Stage::Meeting => line("Connected: setting up the game…", 120.0, said),
	}
}

/// The button under it: Host, Open a room, or Cancel once something is under way.
pub fn host_button(stage: &Stage, net: Net) -> (&'static str, Style, Act) {
	match (stage, net) {
		(Stage::Idle, Net::Online) => ("Open a room", Style::Primary, Act::Host),
		(Stage::Idle, Net::Lan) => ("Host a game", Style::Primary, Act::Host),
		_ => ("Cancel", Style::Normal, Act::Cancel),
	}
}

// ==================
// MARK: The room
// ==================

/// The code of a room its host gives, in a row; empty until the server gave it.
pub fn code_row<H: Clone + PartialEq>(kit: &Ui<H>, row: Rect, code: &str, copy: H) {
	let mut row = Cut::row(row, 10.0);
	kit.caption(row.take(54.0), "Code");
	if code.is_empty() {
		let look = Look::new(theme::TEXT_BODY, theme::ink_muted());
		kit.text(row.rest(), REACHING, look);
		return;
	}
	kit.button(row.take_end(84.0), "Copy", Style::Ghost, copy);
	let look = Look::new(theme::TEXT_HEADING, theme::ink()).display();
	kit.text(row.rest(), code, look);
}

/// What `talk` shows of a room.
pub struct Talk<'a> {
	/// This player opened the room.
	pub host: bool,
	/// The other player's name, once there.
	pub them: Option<&'a str>,
	pub chat: &'a Chat,
	/// The line being typed.
	pub line: &'a str,
}

/// From the bottom of `area` up: Start for the host (or who starts, for the guest), the line to
/// say, and what was said.
pub fn talk<H: Clone + PartialEq>(
	kit: &Ui<H>,
	area: Rect,
	talk: &Talk,
	start_h: f32,
	hit: impl Fn(Act) -> H,
) {
	let mut column = Cut::column(area, 10.0);
	let start = column.take_end(start_h);
	if talk.host {
		kit.disable(talk.them.is_none());
		kit.button(start, "Start the game", Style::Primary, hit(Act::Start));
		kit.disable(false);
	} else {
		let who = talk.them.unwrap_or("The host");
		let look = Look::new(theme::TEXT_BODY, theme::ink_muted()).center();
		kit.text(start, &format!("{who} starts the game."), look);
	}
	let mut row = Cut::row(column.take_end(theme::ROW_H), theme::GAP_S);
	kit.disable(talk.them.is_none() || talk.line.trim().is_empty());
	kit.button(row.take_end(84.0), "Send", Style::Normal, hit(Act::Say));
	kit.disable(false);
	kit.field(row.rest(), talk.line, "Say something", hit(Act::Line));
	let said = column.rest();
	if said.height() < 30.0 {
		return;
	}
	ui::well(kit.canvas, said);
	let inside = said.trim(12.0, 6.0, 12.0, 8.0);
	chat::lines(kit, inside, talk.chat, talk.them.unwrap_or("Them"));
}
