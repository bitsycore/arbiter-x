//! arbiter-x-relay-client: how the two players of a game reach each other, for any game's
//! client. It needs no window and no toolkit: a client of any kind can use it.
//! It carries a game's messages and reads none of them: a game says what its messages are
//! (`Talk`), and gets `Host`, `Join` and `Link`.
//!
//! On the local network one player hosts and gets a five-letter code; the other types it.
//! The guest asks the network for the code over UDP (a broadcast, and this machine too), the
//! host answers with its TCP port, and the two talk over one TCP connection, one JSON
//! message per line. In the browser the page reaches the network through a relay (`web.rs`).
//!
//! Online, the two meet on the common server instead (`relay/server/`, AxRelay): each opens a
//! WebSocket to it, the host is given a six-letter code, the guest sends it, and the server
//! passes their messages to each other, unread. The server's address is the game's to keep
//! (a setting); `server_address` says whether one may be used.
//!
//! An online game outlives a cut connection (`steady.rs`): each player has an id, made once
//! and kept in their files (`player_id`), that only the server is told. The server keeps the
//! seat of a player who dropped for a few minutes and lets that id, and no other, back in;
//! the two clients then send each other what the cut lost.
//!
//! It outlives the app closing too: a game saves what brings its player back (`Kept`: the
//! server, the code, the line), and `Link::back` asks the server for the seat.
//!
//! Everything read from the network is a stranger's: sizes, counts and times have limits, a
//! name is cut to plain letters, and nothing received is run, kept in a file or shown as it
//! came.

use serde::Serialize;
use serde::de::DeserializeOwned;

mod clock;
// The desktop talks to the network itself; the browser can't (no UDP, no raw TCP), so it goes
// through a relay over a WebSocket (`web/page/serve.py` today, a matchmaking server later) with the
// same API: `Host`, `Join`, `Link`.
#[cfg(not(target_arch = "wasm32"))]
mod conn;
#[cfg(not(target_arch = "wasm32"))]
mod native;
mod steady;
#[cfg(not(target_arch = "wasm32"))]
pub use native::{Host, Join, Link, Report, Rooms};
mod report;
pub use report::{REPORT_MAX, ReportFile};
pub use steady::{Kept, Standing};
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
pub use web::{Host, Join, Link, Report, Rooms};

/// What a game's two clients say to each other. A message is one JSON object with a `say`
/// field naming it (`#[serde(tag = "say")]`): the link tells a message from its own frames
/// by that field, and reads nothing else of it.
pub trait Talk: Serialize + DeserializeOwned + Send + 'static {
	/// Two clients talk only when they speak the same version.
	const VERSION: u32;
	/// The UDP ports a host listens on for code queries on the local network (the first
	/// free one); a guest asks them all. A game has its own.
	const PORTS: [u16; 4];
}

/// The bytes of the frames that may wait unread on a connection to the server, whatever their
/// number: with more, the connection is left.
pub(crate) const UNREAD_BYTES: usize = 8 << 20;

/// Code letters: no I, L or O, which read as digits.
const LETTERS: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ";
pub const CODE_LEN: usize = 5;
/// The letters of a code the common server gives.
pub const ONLINE_CODE_LEN: usize = 6;
/// The version of the common server's protocol this client speaks (`relay/server/src/lib.rs`).
pub const PROTOCOL: u32 = 6;
/// The longest server address kept.
pub const SERVER_MAX: usize = 200;

/// The longest room name (characters) and password (bytes) the server takes, and the most
/// rooms read from one list.
pub const ROOM_NAME_MAX: usize = 24;
pub const ROOM_PASS_MAX: usize = 32;
pub const ROOMS_MAX: usize = 50;
/// What the server answers a guest without the room's password.
pub const WRONG_PASS: &str = "wrong password";

/// A room hosted on the common server. With a name it is in the server's list of open
/// rooms; with a password only who gives it joins. Both may be empty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Room {
	pub name: String,
	pub pass: String,
}

/// An open room, as the server lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomRow {
	pub code: String,
	pub name: String,
	/// It asks for a password.
	pub locked: bool,
}

/// Whether a letter may be in a room's name: nothing that is not drawn, nothing that turns
/// the text around it (the server refuses them too).
fn name_letter(letter: char) -> bool {
	!letter.is_control()
		&& !matches!(letter, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
}

/// A name as a stranger gave it (a deck's, a player's): its letters only, cut to `max`.
pub fn plain_name(text: &str, max: usize) -> String {
	text.chars()
		.filter(|letter| name_letter(*letter))
		.take(max)
		.collect()
}

/// A room's name as typed or as a server gave it: its letters only, cut to the length kept.
pub fn room_name(text: &str) -> String {
	plain_name(text, ROOM_NAME_MAX)
}

/// A room's password as typed: no control character, cut to the bytes the server takes.
pub fn room_pass(text: &str) -> String {
	let mut pass = String::new();
	for letter in text.chars().filter(|letter| !letter.is_control()) {
		if pass.len() + letter.len_utf8() > ROOM_PASS_MAX {
			break;
		}
		pass.push(letter);
	}
	pass
}

/// Reads a server's list of open rooms; `None` when the frame is not one. Each row is
/// checked as if a stranger wrote it (one did write its name): a code as the server makes
/// them, a name of plain letters cut to its length, and no more rows than a list holds.
pub(crate) fn rooms(text: &str) -> Option<Vec<RoomRow>> {
	let said: serde_json::Value = serde_json::from_str(text).ok()?;
	let listed = said.as_object()?.get("rooms")?.as_array()?;
	Some(
		listed
			.iter()
			.filter_map(|room| {
				let code = room.get("code")?.as_str()?;
				let name = room_name(room.get("name")?.as_str()?.trim());
				let known =
					code.len() == ONLINE_CODE_LEN && clean_code(code, ONLINE_CODE_LEN) == code;
				(known && !name.is_empty()).then(|| RoomRow {
					code: code.to_string(),
					name,
					locked: room.get("locked").and_then(serde_json::Value::as_bool) == Some(true),
				})
			})
			.take(ROOMS_MAX)
			.collect(),
	)
}

/// Where the two players of a game meet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Net {
	/// On the local network: one finds the other by its code.
	#[default]
	Lan,
	/// On the common server, from anywhere.
	Online,
}

impl Net {
	pub fn code_len(self) -> usize {
		match self {
			Net::Lan => CODE_LEN,
			Net::Online => ONLINE_CODE_LEN,
		}
	}
}

/// A server address taken apart.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub struct Server {
	/// `wss://`: the connection is encrypted and the server proven to be the one named.
	pub secure: bool,
	pub host: String,
	pub port: u16,
}

/// Reads a server address: `wss://host[:port][/path]`. Without encryption (`ws://`) only
/// this machine is allowed (a server being tried). No user name, no query, nothing but the
/// plain characters of an address.
pub fn server_parts(address: &str) -> Result<Server, &'static str> {
	if address.len() > SERVER_MAX {
		return Err("this address is too long");
	}
	if !address.bytes().all(|byte| byte.is_ascii_graphic()) {
		return Err("an address has no spaces or special characters");
	}
	let (secure, rest) = if let Some(rest) = address.strip_prefix("wss://") {
		(true, rest)
	} else if let Some(rest) = address.strip_prefix("ws://") {
		(false, rest)
	} else {
		return Err("an address starts with wss:// or https://");
	};
	let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
	if authority.contains('@') || path.contains(['?', '#', '\\']) {
		return Err("an address is wss://, a name, and no more");
	}
	let (host, port) = if let Some(inner) = authority.strip_prefix('[') {
		// An IPv6 address in brackets.
		let (host, after) = inner.split_once(']').ok_or("unreadable address")?;
		let port = match after.strip_prefix(':') {
			Some(port) => Some(port),
			None if after.is_empty() => None,
			None => return Err("unreadable address"),
		};
		if host.is_empty()
			|| !host
				.bytes()
				.all(|byte| byte.is_ascii_hexdigit() || byte == b':')
		{
			return Err("unreadable address");
		}
		(host, port)
	} else {
		let (host, port) = match authority.rsplit_once(':') {
			Some((host, port)) => (host, Some(port)),
			None => (authority, None),
		};
		let named = !host.is_empty()
			&& host
				.bytes()
				.all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'.');
		if !named {
			return Err("unreadable address");
		}
		(host, port)
	};
	let port = match port {
		Some(port) => port
			.parse::<u16>()
			.ok()
			.filter(|port| *port != 0)
			.ok_or("unreadable port")?,
		None if secure => 443,
		None => 80,
	};
	if !secure && !matches!(host, "localhost" | "127.0.0.1" | "::1") {
		return Err("an address starts with wss:// (ws:// is for this machine only)");
	}
	Ok(Server {
		secure,
		host: host.to_string(),
		port,
	})
}

/// A typed server address, trimmed, if it is one (`server_parts`). An address given as a
/// web page's (`https://`) is the same server: it is kept as `wss://`.
pub fn server_address(text: &str) -> Result<String, &'static str> {
	let address = text.trim();
	let address = match address.strip_prefix("https://") {
		Some(rest) => format!("wss://{rest}"),
		None => address.to_string(),
	};
	server_parts(&address).map(|_| address)
}

/// This player's id for online games: 32 hex digits drawn once from the system's random
/// source, for the client to keep in the player's files. It is what lets them, and nobody
/// else, back into a game after a cut; only the server is told it, never the other player.
///
/// `kept` is what the player's files hold. The id, and whether it is a new one: a new id
/// must be kept before it is used (one that is not kept would be another next time).
pub fn player_id(kept: Option<&str>) -> Result<(String, bool), String> {
	if let Some(kept) = kept.map(str::trim)
		&& steady::is_id(kept)
	{
		return Ok((kept.to_string(), false));
	}
	let mut bytes = [0u8; 16];
	if !clock::secret(&mut bytes) {
		return Err("this system gives no random numbers to make your player id from".into());
	}
	Ok((
		bytes.iter().map(|byte| format!("{byte:02x}")).collect(),
		true,
	))
}

/// What a player may be called in what others read (a bug report): the same for one id, and
/// nothing that leads back to it (half its size), since the id itself is a secret.
pub fn player_tag(id: &str) -> String {
	// FNV-1a, 64 bits.
	let tag = id.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |tag, byte| {
		(tag ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
	});
	format!("{tag:016x}")
}

/// What a server says to a player.
#[derive(Debug, PartialEq, Eq)]
pub enum Greeting {
	/// The code of the game hosted.
	Code(String),
	/// The other player is there (or, coming back: the seat is this player's again).
	Connected,
	/// The other player's connection ended: the server waits for them.
	Away,
	/// The other player came back.
	Back,
	/// Turned away, and why (shown to the player: cut short, plain characters only).
	Error(String),
}

/// Reads a server's frame; `None` when it is none of its own.
pub fn greeting(text: &str) -> Option<Greeting> {
	let said: serde_json::Value = serde_json::from_str(text).ok()?;
	let said = said.as_object()?;
	if said.get("connected").and_then(serde_json::Value::as_bool) == Some(true) {
		return Some(Greeting::Connected);
	}
	for (word, means) in [("away", Greeting::Away), ("back", Greeting::Back)] {
		if said.get(word).and_then(serde_json::Value::as_bool) == Some(true) {
			return Some(means);
		}
	}
	if let Some(code) = said.get("code").and_then(serde_json::Value::as_str) {
		// Only a code as the server makes them is shown and sent on.
		return (code.len() == ONLINE_CODE_LEN && clean_code(code, ONLINE_CODE_LEN) == code)
			.then(|| Greeting::Code(code.to_string()));
	}
	let why: String = said
		.get("error")?
		.as_str()?
		.chars()
		.filter(|c| !c.is_control())
		.take(120)
		.collect();
	let server = said.get("protocol").and_then(serde_json::Value::as_u64);
	Some(Greeting::Error(refusal(why, server)))
}

/// What a refusal tells the player. A server that turns the game away for its version says
/// its own (`server`): the player is told which of the two is older, and the versions. A
/// server from before that says only that the versions differ, or that it cannot read the
/// hello: the game's version is named, so that whoever runs the server knows what it needs.
fn refusal(why: String, server: Option<u64>) -> String {
	let game = u64::from(PROTOCOL);
	match server {
		Some(server) if server < game => format!(
			"This server is older than the game: it speaks relay protocol {server} and the game \
			 needs {game}. The server must be updated; until then, another one can be set in \
			 Settings, Online server."
		),
		Some(server) if server > game => format!(
			"The game is older than this server: it speaks relay protocol {game} and the server \
			 needs {server}. Update the game."
		),
		_ if why == "another version: update the game" => format!(
			"This server speaks another relay protocol than the game's ({game}). Update the \
			 game; if it is up to date, the server is the older one and must be updated."
		),
		_ if why == "unreadable request" => format!(
			"This server did not understand the game (relay protocol {game}). It may be older \
			 than the game, or not a server for it."
		),
		_ => why,
	}
}
/// A new code: five letters from the clock and the process.
pub fn new_code(entropy: u64) -> String {
	let mut state = entropy ^ 0xA076_1D64_78BD_642F;
	(0..CODE_LEN)
		.map(|_| {
			state = state
				.wrapping_mul(0x5851_F42D_4C95_7F2D)
				.wrapping_add(0x1405_7B7E_F767_814F);
			LETTERS[((state >> 33) % LETTERS.len() as u64) as usize] as char
		})
		.collect()
}

/// A typed code, cleaned: upper case, code letters only (a mistyped O, I or L becomes the digit
/// it looks like and is dropped, so the field shows what is missing).
pub fn clean_code(text: &str, length: usize) -> String {
	text.chars()
		.map(|c| c.to_ascii_uppercase())
		.filter(|c| c.is_ascii() && LETTERS.contains(&(*c as u8)))
		.take(length)
		.collect()
}

/// Runs the common server on this machine, on a thread of its own; its address.
#[cfg(all(any(test, feature = "testing"), not(target_arch = "wasm32")))]
pub fn test_server() -> String {
	test_server_with(Limits::default())
}

/// What that server allows.
#[cfg(all(any(test, feature = "testing"), not(target_arch = "wasm32")))]
pub use arbiter_x_relay_server::Limits;

/// The same, with the server's limits given.
#[cfg(all(any(test, feature = "testing"), not(target_arch = "wasm32")))]
pub fn test_server_with(limits: Limits) -> String {
	let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
	listener.set_nonblocking(true).unwrap();
	let port = listener.local_addr().unwrap().port();
	std::thread::spawn(move || {
		let runtime = tokio::runtime::Builder::new_current_thread()
			.enable_all()
			.build()
			.unwrap();
		runtime.block_on(async {
			let listener = tokio::net::TcpListener::from_std(listener).unwrap();
			let _ = arbiter_x_relay_server::serve(listener, limits).await;
		});
	});
	format!("ws://127.0.0.1:{port}")
}

/// What two clients say in this crate's tests.
#[cfg(test)]
pub(crate) mod said {
	use serde::{Deserialize, Serialize};

	#[derive(Debug, Clone, Serialize, Deserialize)]
	#[serde(tag = "say", rename_all = "snake_case")]
	pub(crate) enum Message {
		Chat { text: String },
		Pick { first: u8 },
		Concede,
	}

	impl crate::Talk for Message {
		// What the page's relay speaks (`web/page/serve.py`, `LAN_VERSION` and `LAN_PORTS`):
		// the test that meets it needs the same.
		const VERSION: u32 = 9;
		const PORTS: [u16; 4] = [47842, 47843, 47844, 47845];
	}
}

/// This library's name and version, for a page or a report that lists what a program is
/// built from.
pub const fn version_info() -> (&'static str, &'static str) {
	(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod tests {
	use super::*;

	/// An id that is kept stays; anything else kept gives a new one.
	#[test]
	fn a_players_tag_tells_players_apart_and_not_their_id() {
		let (one, two) = (player_id(None).unwrap().0, player_id(None).unwrap().0);
		assert_eq!(player_tag(&one), player_tag(&one));
		assert_ne!(player_tag(&one), player_tag(&two));
		assert_eq!(player_tag(&one).len(), 16);
		assert!(!steady::is_id(&player_tag(&one)));
	}

	#[test]
	fn a_player_id_is_made_once() {
		let (id, new) = player_id(None).unwrap();
		assert!(new && steady::is_id(&id), "{id}");
		assert_eq!(
			player_id(Some(&format!(" {id}\n"))).unwrap(),
			(id.clone(), false)
		);
		for bad in [
			"",
			"hello",
			"../../etc/passwd",
			&id.to_uppercase(),
			&id[1..],
		] {
			let (again, new) = player_id(Some(bad)).unwrap();
			assert!(new && steady::is_id(&again) && again != id, "{bad}");
		}
	}

	#[test]
	fn only_a_safe_address_is_a_server() {
		for good in [
			"wss://play.example.org",
			"wss://play.example.org:8443/ax",
			"  wss://a.b  ",
			"ws://localhost:8765",
			"ws://127.0.0.1:8765",
			"ws://[::1]:8765",
			"wss://[2001:db8::1]",
		] {
			assert!(server_address(good).is_ok(), "{good}");
		}
		for bad in [
			"",
			"play.example.org",
			"http://play.example.org",
			"ws://play.example.org",
			"ws://localhost.evil.org",
			"wss://",
			"wss://user:secret@play.example.org",
			"wss://play.example.org/?token=1",
			"wss://play.example.org/#x",
			"wss://play example.org",
			"wss://play.example.org:0",
			"wss://play.example.org:99999",
			"wss://pläy.example.org",
			"wss://[::1",
			"wss://a/\\b",
			"file:///etc/passwd",
		] {
			assert!(server_address(bad).is_err(), "{bad}");
		}
		assert!(server_address(&format!("wss://{}", "a".repeat(SERVER_MAX))).is_err());
		assert_eq!(
			server_address(" https://play.example.org/endpoints/game/ ").as_deref(),
			Ok("wss://play.example.org/endpoints/game/")
		);
		assert!(server_parts("https://play.example.org").is_err());
		let parts = server_parts("wss://play.example.org").unwrap();
		assert!(parts.secure && parts.host == "play.example.org" && parts.port == 443);
		let parts = server_parts("ws://[::1]:8765").unwrap();
		assert!(!parts.secure && parts.host == "::1" && parts.port == 8765);
	}

	/// A list of rooms is a stranger's words: only rows of the server's shape are kept, a
	/// name is its plain letters cut to length, and a long list is cut.
	#[test]
	fn a_list_of_rooms_is_read_as_a_strangers() {
		assert_eq!(rooms(r#"{"rooms":[]}"#), Some(Vec::new()));
		for not_a_list in [
			r#"{"connected":true}"#,
			r#"{"rooms":7}"#,
			r#"["rooms"]"#,
			"rooms",
			"",
		] {
			assert_eq!(rooms(not_a_list), None, "{not_a_list}");
		}
		let listed = rooms(
			r#"{"rooms":[
				{"code":"ABCDEF","name":"Friends","locked":true},
				{"code":"ABCDEG","name":"  a\u0007b\u202Ec\nd\u200B  "},
				{"code":"abcdef","name":"lower case code"},
				{"code":"ABCDE","name":"short code"},
				{"code":"ABCDEFG","name":"long code"},
				{"code":"../../x","name":"a path"},
				{"code":"ABCDEH","name":""},
				{"code":"ABCDEJ","name":"\u0007\u200B"},
				{"code":"ABCDEK"},
				{"name":"no code"},
				{"code":7,"name":8},
				"a row that is no row",
				{"code":"ABCDEM","name":"0123456789012345678901234567890123456789","locked":"yes"}
			]}"#,
		)
		.unwrap();
		let shown: Vec<(&str, &str, bool)> = listed
			.iter()
			.map(|room| (room.code.as_str(), room.name.as_str(), room.locked))
			.collect();
		assert_eq!(
			shown,
			[
				("ABCDEF", "Friends", true),
				("ABCDEG", "abcd", false),
				("ABCDEM", "012345678901234567890123", false),
			]
		);
		// More rows than a list holds: the first ones.
		let many: Vec<_> = (0..500)
			.map(|_| serde_json::json!({ "code": "ABCDEF", "name": "x" }))
			.collect();
		let listed = rooms(&serde_json::json!({ "rooms": many }).to_string()).unwrap();
		assert_eq!(listed.len(), ROOMS_MAX);
		// What is typed: a name's letters and length, a password's bytes.
		assert_eq!(room_name("a\tb\u{202E}c"), "abc");
		assert_eq!(room_name(&"é".repeat(40)).chars().count(), ROOM_NAME_MAX);
		assert_eq!(room_pass(&"é".repeat(40)).len(), ROOM_PASS_MAX);
		assert_eq!(room_pass("a\nb"), "ab");
	}

	#[test]
	fn a_server_says_few_things() {
		assert_eq!(greeting(r#"{"connected":true}"#), Some(Greeting::Connected));
		assert_eq!(
			greeting(r#"{"code":"ABCDEF"}"#),
			Some(Greeting::Code("ABCDEF".into()))
		);
		for odd in [
			r#"{"code":"abcdef"}"#,
			r#"{"code":"ABCDE"}"#,
			r#"{"code":"AB<DEF"}"#,
			r#"{"code":7}"#,
		] {
			assert_eq!(greeting(odd), None, "{odd}");
		}
		// An error is shown to the player: cut short, no control characters.
		let long = format!(r#"{{"error":"{}"}}"#, "a".repeat(500));
		assert_eq!(greeting(&long), Some(Greeting::Error("a".repeat(120))));
		assert_eq!(
			greeting(r#"{"error":"gone\n\u0007\u001b[31m now"}"#),
			Some(Greeting::Error("gone[31m now".into()))
		);
		assert_eq!(greeting("[]"), None);
		// A server of another version: which is older, and both versions.
		let said = |text: &str| match greeting(text) {
			Some(Greeting::Error(why)) => why,
			other => panic!("{other:?}"),
		};
		let older =
			said(r#"{"error":"the game is older than this server: update the game","protocol":1}"#);
		assert!(
			older.starts_with("This server is older than the game"),
			"{older}"
		);
		assert!(older.contains("relay protocol 1") && older.contains(&format!("needs {PROTOCOL}")));
		let newer = said(r#"{"error":"this server is older than the game","protocol":9}"#);
		assert!(
			newer.starts_with("The game is older than this server"),
			"{newer}"
		);
		assert!(newer.contains("needs 9"), "{newer}");
		// The same version, or one that is no number: the server's words as they are.
		assert_eq!(
			said(&format!(
				r#"{{"error":"no game with this code","protocol":{PROTOCOL}}}"#
			)),
			"no game with this code"
		);
		assert_eq!(said(r#"{"error":"gone","protocol":"<b>9</b>"}"#), "gone");
		assert_eq!(said(r#"{"error":"gone","protocol":-4}"#), "gone");
		// A server from before it said its version.
		for old in ["another version: update the game", "unreadable request"] {
			let told = said(&format!(r#"{{"error":"{old}"}}"#));
			assert!(
				told.contains(&format!("relay protocol {PROTOCOL}"))
					|| told.contains(&format!("({PROTOCOL})")),
				"{told}"
			);
		}
		assert_eq!(greeting(r#"{"say":"concede"}"#), None);
		assert_eq!(greeting(r#"{"away":true}"#), Some(Greeting::Away));
		assert_eq!(greeting(r#"{"back":true}"#), Some(Greeting::Back));
		assert_eq!(greeting(r#"{"away":false}"#), None);
		assert_eq!(greeting(r#"{"back":"ABCDEF"}"#), None);
	}
}
