//! AxRelay: where two players meet by a code, from anywhere.
//!
//! Today it is a relay. One client hosts and is given a code; the other joins with it; from
//! then on every text frame of one is passed to the other, unread. The clients make and check
//! every decision themselves, as on a local network. (Later the server runs the game and is
//! the authority: not built.)
//!
//! The protocol, over a WebSocket (TLS is the reverse proxy's, `relay/server/README.md`):
//!
//! 1. The client's first frame, within `Limits::hello_time`: `{"v":6,"host":true,"id":"…"}`,
//!    `{"v":6,"join":"CODE","id":"…"}`, or `{"v":6,"back":"CODE","id":"…","key":"…"}` to
//!    come back. The id is the player's: 32 hex digits the client drew once and keeps
//!    secret. The key is the game's: 32 hex digits the server drew when it linked the two
//!    and told both (`{"connected":true,"key":"…"}`), and nobody else.
//! 2. A host is answered `{"code":"CODE"}` and waits. When a guest joins with that code, both
//!    are sent `{"connected":true,"key":"…"}`. A host may name its room (`"name":"…"`): it is then
//!    in the list of open rooms until its guest comes. It may ask for a password
//!    (`"pass":"…"`), which the guest's join must carry.
//! 3. `{"v":6,"list":true}` is answered `{"rooms":[{"code":"…","name":"…","locked":true},…]}`
//!    (the open rooms that have a name, `Limits::list_rooms` at most) and closed.
//! 4. Then each text frame is passed to the other player as it is, after the mark `>`
//!    (`SAID`). Nothing the server says itself starts with it, so no player's frame passes
//!    for the server's word.
//! 5. A player whose connection ends is waited for, `Limits::away_time`: the other is sent
//!    `{"away":true}`, and `{"back":true}` when the first comes back with the game's code
//!    the id it gave and the game's key (answered `{"connected":true,"key":"…"}` too). What
//!    was sent meanwhile is not kept: the clients catch up between themselves. After that
//!    time the one who stayed is told the other left.
//!    **A server that started again knows no game.** For `Limits::reopen_time` after its
//!    start, a player who comes back to a code it does not know opens that game again, with
//!    the key it gives: it sits and waits as if the other were away, and the other seat is
//!    for the first who comes back to that code with the same key (nobody came in
//!    `Limits::away_time`: there is no such game, and nobody left it). The server kept nothing:
//!    the two clients did. Whoever does not hold the key is told there is no such game.
//! 6. One frame is the server's to answer: `{"there":true}`, exactly, is answered
//!    `{"here":true}` and not passed on. It counts as any frame does.
//! 7. Anything refused is answered `{"error":"…"}` (a fixed text, never the client's words)
//!    and the connection is closed. A client of another version is answered with this
//!    server's too, `{"error":"…","protocol":6}`, so it can say which of the two is older;
//!    its hello is read for `v` alone first, since the rest may be of a shape this version
//!    does not know.
//!
//! 8. `{"v":6,"report":[{"name":"message.txt","bytes":N},…]}` asks to send a bug report of
//!    those files. Answered
//!    `{"ready":true}`, the client sends them one after the other in text frames, and is
//!    answered `{"reported":true}` once it is kept (`reports`). Refused by a server that was
//!    given no folder for them (`Limits::reports`).
//!
//! What keeps it safe: nothing a client sends is run, logged, used as a path or given to a
//! shell, and nothing is written but a bug report, as cleaned text in a zip the server names,
//! in the one folder given for them; the only text read is the first frame, into a fixed
//! shape (a later frame is at most compared with one fixed text), and every size, time, rate
//! and count has a limit (`Limits`). No `unsafe`.
//!
//! What it holds of a client's words, in memory only and only while a host waits: the
//! room's name (short, no control or direction characters; the one text of a client another
//! is sent by the server itself, so a client draws it as text and nothing else) and its
//! password (short, compared in constant time, never sent to anyone). Both are dropped when
//! the guest comes or the host leaves.
//!
//! The status (`serve_with_status`, off unless asked for): a second listener, for the
//! machine's own panel and never for players, answers any request with what is open now as
//! JSON over HTTP: `{"server":"…","protocol":6,"up":S,"connections":N,"addresses":N,
//! "open":N,"games":N,"rooms":[{"name":"…"|null,"locked":true,"age":S},…],
//! "playing":[{"here":2,"age":S},…]}` (ages in seconds, the oldest first,
//! `Limits::status_rooms` of each at most). Nothing of the request is used; a listed room's
//! name is the only text of a client in it, and no code, id, password or address ever is.

#![forbid(unsafe_code)]

mod reports;

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv6Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot};
use tokio::time::{Instant, sleep_until, timeout};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::error::ProtocolError;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{Error as WsError, Message, Utf8Bytes};

/// The protocol's version: a client that speaks another is turned away. (Version 1 had no
/// id and no coming back, version 2 no `THERE`, version 3 no named rooms, passwords or list,
/// version 5 no key and no game opened again after the server's restart.)
pub const PROTOCOL: u32 = 6;

/// What the server tells a player about the other one's connection.
const AWAY: &str = r#"{"away":true}"#;
const BACK: &str = r#"{"back":true}"#;

/// The one frame the server answers itself, and its answer: a client asks whether its
/// connection still stands (a browser cannot ping). Compared whole, never read.
const THERE: &str = r#"{"there":true}"#;
const HERE: &str = r#"{"here":true}"#;

/// What starts every frame passed from one player to the other, and nothing the server says
/// itself: a player cannot word a frame that the other takes for the server's.
pub const SAID: &str = ">";

/// Code letters: no I, L or O, which read as digits (the same as the clients').
pub const LETTERS: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ";

/// How many frames wait for a player who reads slowly before they are dropped.
const QUEUE: usize = 256;

/// Every limit of the server. The defaults suit a small public server.
#[derive(Debug, Clone)]
pub struct Limits {
	/// Connections at once, all told.
	pub connections: usize,
	/// Connections at once from one address.
	pub per_address: usize,
	/// Connections still in their WebSocket handshake at once, beside `connections`: one more
	/// pushes the oldest out.
	pub openings: usize,
	/// How long the WebSocket handshake and the first frame may take together.
	pub hello_time: Duration,
	/// The first frame's size, in bytes.
	pub hello_bytes: usize,
	/// How long a hosted code waits for its guest.
	pub wait_time: Duration,
	/// How long a player may send nothing (a ping or its answer counts) before the connection
	/// is closed. The server pings three times in that time, so only a dead one is silent.
	pub idle_time: Duration,
	/// How long two players may stay linked.
	pub game_time: Duration,
	/// How long a player whose connection ended may take to come back.
	pub away_time: Duration,
	/// How long after its start the server lets a game it does not know be opened again by
	/// a player who comes back to it. Zero: never.
	pub reopen_time: Duration,
	/// A relayed frame's size, in bytes.
	pub frame_bytes: usize,
	/// Frames a second from one client (pings too), on average; three seconds' worth at once.
	pub frames_per_second: u32,
	/// The bytes that may wait for a player who reads slowly.
	pub queue_bytes: usize,
	/// Hosts waiting and games at once, all told.
	pub games: usize,
	/// Games one address may host in `tries_window`.
	pub hosts: u32,
	/// Codes one address may try in `tries_window` before it must wait.
	pub tries: u32,
	pub tries_window: Duration,
	/// Letters in a code.
	pub code_len: usize,
	/// A room name's length, in characters.
	pub name_chars: usize,
	/// A room password's length, in bytes.
	pub pass_bytes: usize,
	/// Rooms in one answer to a list.
	pub list_rooms: usize,
	/// Lists one address may ask for in `tries_window`.
	pub lists: u32,
	/// Connections to the status listener at once; one more is closed unanswered.
	pub status_connections: usize,
	/// How long a status request may take, read and answered.
	pub status_time: Duration,
	/// Hosts waiting, and games, in one status (the oldest first); the counts are whole.
	pub status_rooms: usize,
	/// The folder bug reports are kept in (made if it is not there); none: they are refused.
	pub reports: Option<PathBuf>,
	/// A report's size, in bytes.
	pub report_bytes: usize,
	/// How long a report may take to come, once asked for.
	pub report_time: Duration,
	/// Reports received at once, from everyone.
	pub reports_at_once: usize,
	/// Reports one address may send in `reports_window`, sent whole or not.
	pub reports_each: u32,
	/// Reports everyone together may send in `reports_window`.
	pub reports_all: u32,
	pub reports_window: Duration,
	/// What the folder may hold before reports are refused: files, and bytes.
	pub reports_files: usize,
	pub reports_bytes: u64,
	/// The address is read from `X-Forwarded-For` (its last entry): only behind a reverse
	/// proxy that sets it, never when clients reach the server directly.
	pub trust_proxy: bool,
}

impl Default for Limits {
	fn default() -> Limits {
		Limits {
			connections: 2000,
			per_address: 8,
			openings: 256,
			hello_time: Duration::from_secs(10),
			hello_bytes: 512,
			wait_time: Duration::from_secs(600),
			idle_time: Duration::from_secs(120),
			game_time: Duration::from_secs(8 * 3600),
			away_time: Duration::from_secs(300),
			reopen_time: Duration::from_secs(600),
			frame_bytes: 64 << 10,
			frames_per_second: 20,
			queue_bytes: 1 << 20,
			games: 10_000,
			hosts: 30,
			tries: 10,
			tries_window: Duration::from_secs(60),
			code_len: 6,
			name_chars: 24,
			pass_bytes: 32,
			list_rooms: 50,
			lists: 30,
			status_connections: 8,
			status_time: Duration::from_secs(2),
			status_rooms: 200,
			reports: None,
			report_bytes: 2 << 20,
			report_time: Duration::from_secs(60),
			reports_at_once: 8,
			reports_each: 5,
			reports_all: 100,
			reports_window: Duration::from_secs(3600),
			reports_files: 5000,
			reports_bytes: 512 << 20,
			trust_proxy: false,
		}
	}
}

/// What a client of an older version is told, and one of a newer version (the server's own
/// version goes with it).
const OLD_CLIENT: &str = "the game is older than this server: update the game";
const OLD_SERVER: &str = "this server is older than the game: it needs an update";

/// What a guest without the room's password is told (the clients know this text: they then
/// ask for the password).
pub const WRONG_PASS: &str = "wrong password";

/// The version of a first frame, read before the rest: a client of another version may say
/// hello in a shape this one does not know, and is still told about versions.
#[derive(Deserialize)]
struct Version {
	v: u32,
}

/// Why a game ended at `Limits::game_time`: both players are told it, and nobody left.
const TOO_LONG: &str = "the game lasted too long";

/// What a client that sends without end is told.
const FLOOD: &str = "too many messages";

/// The first frame.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Hello {
	/// Checked before (`Version`); named here so that it is a known field.
	#[serde(rename = "v")]
	_version: u32,
	#[serde(default)]
	host: bool,
	#[serde(default)]
	join: Option<String>,
	/// Coming back to the game of this code.
	#[serde(default)]
	back: Option<String>,
	/// The player's own secret: what lets them, and nobody else, back into their seat.
	/// (Absent in a hello of version 1, which is told to update, not that it is unreadable.)
	#[serde(default)]
	id: String,
	/// Coming back: the game's key, as the server told it when the two were linked.
	#[serde(default)]
	key: Option<String>,
	/// A host's: the room's name, which puts it in the list of open rooms.
	#[serde(default)]
	name: Option<String>,
	/// A host's: the password a guest must give. A guest's: the one it gives.
	#[serde(default)]
	pass: Option<String>,
	/// Asks for the open rooms.
	#[serde(default)]
	list: bool,
	/// Asks to send a bug report of these files.
	#[serde(default)]
	report: Option<Vec<reports::Announced>>,
}

/// What a player's connection is handed to send.
enum Out {
	/// The other player's frame, as it is after the mark (`said`), and the bytes it takes of
	/// the line, given back once it is sent.
	Text(Utf8Bytes, OwnedSemaphorePermit),
	/// The server's word about the other player (`AWAY`, `BACK`).
	Note(&'static str),
	/// The game is over for this player, and why.
	End(&'static str),
}

/// The way to a player's connection: what waits for it has a limit in frames (`QUEUE`) and in
/// bytes (`Limits::queue_bytes`).
#[derive(Clone)]
struct Line {
	to: mpsc::Sender<Out>,
	bytes: Arc<Semaphore>,
}

impl Line {
	fn new(limits: &Limits) -> (Line, mpsc::Receiver<Out>) {
		let (to, from) = mpsc::channel(QUEUE);
		let bytes = Arc::new(Semaphore::new(limits.queue_bytes));
		(Line { to, bytes }, from)
	}

	/// Queues the other player's frame; false when too much waits already. A connection that
	/// just ended takes it and loses it, as an empty seat does.
	fn pass(&self, text: Utf8Bytes) -> bool {
		let size = u32::try_from(text.len()).unwrap_or(u32::MAX);
		let Ok(held) = self.bytes.clone().try_acquire_many_owned(size) else {
			return false;
		};
		!matches!(
			self.to.try_send(Out::Text(text, held)),
			Err(mpsc::error::TrySendError::Full(_))
		)
	}

	/// Queues the server's own word.
	fn tell(&self, word: Out) {
		let _ = self.to.try_send(word);
	}
}

/// What one client may send: three seconds' worth of frames at most, refilled as time passes.
/// Every frame counts, pings and their answers too.
struct Allowance {
	rate: f64,
	left: f64,
	filled: Instant,
}

impl Allowance {
	fn new(limits: &Limits) -> Allowance {
		let rate = f64::from(limits.frames_per_second);
		Allowance {
			rate,
			left: rate * 3.0,
			filled: Instant::now(),
		}
	}

	/// Counts a frame that came; false when it is one too many.
	fn take(&mut self) -> bool {
		let now = Instant::now();
		let passed = now.duration_since(self.filled).as_secs_f64();
		self.left = (self.left + passed * self.rate).min(self.rate * 3.0);
		self.filled = now;
		if self.left < 1.0 {
			return false;
		}
		self.left -= 1.0;
		true
	}
}

/// One of a game's two places.
struct Seat {
	/// What lets its player come back. Empty: the seat of a game opened again that waits
	/// for its player (no id is empty, so none takes it by its id).
	id: String,
	/// The connection sitting there now; none while its player is away.
	to: Option<Line>,
	/// Counts the connections that sat there: one that was replaced must not empty the seat
	/// when it ends.
	turn: u64,
}

/// Two players linked, by the code they met on.
struct Room {
	seats: [Seat; 2],
	/// What the two were told when they were linked, and nobody else: what a player must
	/// give to come back, with their id.
	key: String,
	/// While a seat is empty: when the game stops waiting for it.
	away_until: Option<Instant>,
	/// When the two were linked.
	since: Instant,
}

/// A host waiting for its guest.
struct Waiting {
	/// Told when the guest came (the room then exists).
	came: oneshot::Sender<()>,
	id: String,
	to: Line,
	/// Where it connected (`place_of`): its guest comes to the same place.
	place: String,
	/// The room's name, if it is in the list.
	name: Option<String>,
	/// What a guest must give, if anything.
	pass: Option<String>,
	/// When it began to wait.
	since: Instant,
}

/// A connection's place in a room.
struct Place {
	code: String,
	/// The game's key, told to this connection as it is seated.
	key: String,
	seat: usize,
	turn: u64,
	/// When the two were linked: a game's time is counted from there, whoever comes back.
	since: Instant,
	from: mpsc::Receiver<Out>,
}

/// A connection in its handshake. Dropped, it ends that connection.
struct Opening {
	number: u64,
	/// The client's address, unless a proxy is between.
	address: Option<IpAddr>,
	_open: oneshot::Sender<()>,
}

#[derive(Default)]
struct State {
	/// The connections in their handshake, the oldest first, and the next one's number.
	openings: VecDeque<Opening>,
	opened: u64,
	/// The connections past it.
	total: usize,
	by_address: HashMap<IpAddr, usize>,
	/// Codes tried by an address: since when, how many.
	tries: HashMap<IpAddr, (Instant, u32)>,
	/// Lists asked by an address: since when, how many.
	lists: HashMap<IpAddr, (Instant, u32)>,
	/// Games hosted by an address: since when, how many.
	hosts: HashMap<IpAddr, (Instant, u32)>,
	/// Reports sent by an address: since when, how many.
	reports: HashMap<IpAddr, (Instant, u32)>,
	/// Reports sent by everyone: since when, how many.
	all_reports: Option<(Instant, u32)>,
	/// The hosts waiting, by code.
	waiting: HashMap<String, Waiting>,
	/// The games going on, by code.
	rooms: HashMap<String, Room>,
}

impl State {
	/// Forgets the games nobody is in and nobody may come back to.
	fn prune(&mut self, now: Instant) {
		self.rooms.retain(|_, room| {
			room.seats.iter().any(|seat| seat.to.is_some())
				|| room.away_until.is_some_and(|until| until > now)
		});
	}

	/// Counts a code tried by `address`; false once it tried too many.
	fn may_try(&mut self, address: IpAddr, limits: &Limits) -> bool {
		counted(&mut self.tries, address, limits.tries, limits.tries_window)
	}

	/// Counts a list asked by `address`; false once it asked too many.
	fn may_list(&mut self, address: IpAddr, limits: &Limits) -> bool {
		counted(&mut self.lists, address, limits.lists, limits.tries_window)
	}

	/// Counts a game hosted by `address`; false once it hosted too many.
	fn may_host(&mut self, address: IpAddr, limits: &Limits) -> bool {
		counted(&mut self.hosts, address, limits.hosts, limits.tries_window)
	}

	/// Whether no game can be added: a guest makes a game of a host that waits, so the two
	/// are counted together.
	fn is_full(&self, limits: &Limits) -> bool {
		self.waiting.len() + self.rooms.len() >= limits.games
	}

	/// Counts a report sent by `address`; false once it, or everyone together, sent too many.
	fn may_report(&mut self, address: IpAddr, limits: &Limits) -> bool {
		let (most, window) = (limits.reports_each, limits.reports_window);
		if !counted(&mut self.reports, address, most, window) {
			return false;
		}
		let now = Instant::now();
		let (since, count) = self
			.all_reports
			.filter(|(since, _)| now.duration_since(*since) < window)
			.unwrap_or((now, 0));
		if count >= limits.reports_all {
			return false;
		}
		self.all_reports = Some((since, count + 1));
		true
	}

	/// The open rooms of `place` that have a name, by name: `most` at most.
	fn open_rooms(&self, place: &str, most: usize) -> Vec<serde_json::Value> {
		let mut rooms: Vec<(&str, &str, bool)> = self
			.waiting
			.iter()
			.filter(|(_, waiting)| waiting.place == place)
			.filter_map(|(code, waiting)| {
				let name = waiting.name.as_deref()?;
				Some((name, code.as_str(), waiting.pass.is_some()))
			})
			.collect();
		rooms.sort_unstable();
		rooms
			.into_iter()
			.take(most)
			.map(
				|(name, code, locked)| serde_json::json!({ "code": code, "name": name, "locked": locked }),
			)
			.collect()
	}

	/// What the status listener answers: how many are connected, the hosts waiting and the
	/// games going on, the oldest first, `most` of each. Of a client's words only a listed
	/// room's name is there (what any client may ask for already); never a code, an id, a
	/// password or an address.
	fn status(&self, now: Instant, started: Instant, most: usize) -> String {
		let age = |since: Instant| now.saturating_duration_since(since).as_secs();
		let mut waiting: Vec<&Waiting> = self.waiting.values().collect();
		waiting.sort_unstable_by_key(|waiting| waiting.since);
		let mut games: Vec<&Room> = self
			.rooms
			.values()
			.filter(|room| {
				room.seats.iter().any(|seat| seat.to.is_some())
					|| room.away_until.is_some_and(|until| until > now)
			})
			.collect();
		games.sort_unstable_by_key(|room| room.since);
		let rooms: Vec<serde_json::Value> = waiting
			.iter()
			.take(most)
			.map(|waiting| {
				serde_json::json!({
					"name": waiting.name,
					"locked": waiting.pass.is_some(),
					"age": age(waiting.since),
				})
			})
			.collect();
		let playing: Vec<serde_json::Value> = games
			.iter()
			.take(most)
			.map(|room| {
				serde_json::json!({
					"here": room.seats.iter().filter(|seat| seat.to.is_some()).count(),
					"age": age(room.since),
				})
			})
			.collect();
		serde_json::json!({
			"server": env!("CARGO_PKG_VERSION"),
			"protocol": PROTOCOL,
			"up": age(started),
			"connections": self.total,
			"addresses": self.by_address.len(),
			"open": waiting.len(),
			"games": games.len(),
			"rooms": rooms,
			"playing": playing,
		})
		.to_string()
	}

	/// Takes back a try that was no guess: a guest who joined, a player back in their own
	/// seat.
	fn not_a_guess(&mut self, address: IpAddr) {
		if let Some((_, tried)) = self.tries.get_mut(&address) {
			*tried = tried.saturating_sub(1);
		}
	}
}

/// Counts one more for `address` in `table`; false once it has `most` in `window`.
fn counted(
	table: &mut HashMap<IpAddr, (Instant, u32)>,
	address: IpAddr,
	most: u32,
	window: Duration,
) -> bool {
	let now = Instant::now();
	// Old counts go, so the table holds only the addresses of the last window.
	table.retain(|_, (since, _)| now.duration_since(*since) < window);
	let (_, count) = table.entry(address).or_insert((now, 0));
	if *count >= most {
		return false;
	}
	*count += 1;
	true
}

/// Whether `letter` is not drawn as a letter (a control character) or turns or hides the text
/// around it (a direction mark, a space of no width).
fn is_unseen(letter: char) -> bool {
	letter.is_control()
		|| matches!(letter, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
}

/// Whether `name` may be a room's: some text, short, with nothing that is not drawn as a
/// letter (control characters) or that turns the text around it (direction marks).
fn is_name(name: &str, limits: &Limits) -> bool {
	!name.is_empty()
		&& name.trim() == name
		&& name.chars().count() <= limits.name_chars
		&& !name.chars().any(is_unseen)
}

/// Whether `pass` may be a password: some bytes, not many.
fn is_pass(pass: &str, limits: &Limits) -> bool {
	!pass.is_empty() && pass.len() <= limits.pass_bytes
}

/// Whether two passwords are the same, in a time that does not tell where they differ:
/// every byte up to the longest allowed is compared.
fn same_pass(asked: &str, given: &str, limits: &Limits) -> bool {
	let (asked, given) = (asked.as_bytes(), given.as_bytes());
	let mut differ = asked.len() ^ given.len();
	for at in 0..limits.pass_bytes.max(asked.len()).max(given.len()) {
		differ |=
			usize::from(asked.get(at).copied().unwrap_or(0) ^ given.get(at).copied().unwrap_or(0));
	}
	differ == 0
}

struct Shared {
	limits: Limits,
	state: Mutex<State>,
	/// When the server began.
	started: Instant,
	reports: reports::Reports,
}

impl Shared {
	/// The state; a task that panicked while holding it does not stop the server.
	fn state(&self) -> MutexGuard<'_, State> {
		self.state
			.lock()
			.unwrap_or_else(std::sync::PoisonError::into_inner)
	}
}

/// One of the connections counted, given back when dropped.
struct Slot {
	shared: Arc<Shared>,
	address: Option<IpAddr>,
}

impl Slot {
	/// A place among all the connections, if one is left.
	fn take(shared: &Arc<Shared>) -> Option<Slot> {
		let mut state = shared.state();
		if state.total >= shared.limits.connections {
			return None;
		}
		state.total += 1;
		Some(Slot {
			shared: shared.clone(),
			address: None,
		})
	}

	/// Counts the connection for its address, if that address has a place left.
	fn of(&mut self, address: IpAddr) -> bool {
		let mut state = self.shared.state();
		let count = state.by_address.entry(address).or_insert(0);
		if *count >= self.shared.limits.per_address {
			return false;
		}
		*count += 1;
		drop(state);
		self.address = Some(address);
		true
	}
}

impl Drop for Slot {
	fn drop(&mut self) {
		let mut state = self.shared.state();
		state.total = state.total.saturating_sub(1);
		if let Some(address) = self.address
			&& let Some(count) = state.by_address.get_mut(&address)
		{
			*count = count.saturating_sub(1);
			if *count == 0 {
				state.by_address.remove(&address);
			}
		}
	}
}

/// A connection's place among those in their handshake, given back when dropped.
struct Door {
	shared: Arc<Shared>,
	number: u64,
}

impl Door {
	/// A place, and what tells that it was given to a newer connection: a full house pushes
	/// out the oldest, so connections that never say a word keep nobody else out. An address
	/// that holds all it may loses its own oldest.
	fn take(shared: &Arc<Shared>, address: Option<IpAddr>) -> (Door, oneshot::Receiver<()>) {
		let (open, ended) = oneshot::channel();
		let mut state = shared.state();
		let theirs = |opening: &Opening| address.is_some() && opening.address == address;
		let held = state.openings.iter().filter(|held| theirs(held)).count();
		if held >= shared.limits.per_address {
			if let Some(oldest) = state.openings.iter().position(theirs) {
				state.openings.remove(oldest);
			}
		} else if state.openings.len() >= shared.limits.openings {
			state.openings.pop_front();
		}
		let number = state.opened;
		state.opened += 1;
		state.openings.push_back(Opening {
			number,
			address,
			_open: open,
		});
		let door = Door {
			shared: shared.clone(),
			number,
		};
		(door, ended)
	}
}

impl Drop for Door {
	fn drop(&mut self) {
		self.shared
			.state()
			.openings
			.retain(|opening| opening.number != self.number);
	}
}

/// A hosted code, forgotten when its host stops waiting.
struct Hosted {
	shared: Arc<Shared>,
	code: String,
}

impl Drop for Hosted {
	fn drop(&mut self) {
		self.shared.state().waiting.remove(&self.code);
	}
}

/// Serves `listener` until it fails for good.
pub async fn serve(listener: TcpListener, limits: Limits) -> std::io::Result<()> {
	serve_with_status(listener, None, limits).await
}

/// Serves `listener` until it fails for good, and on `status`, if given, answers what is
/// open now (`State::status`) to whoever connects: a listener for the machine's own panel,
/// never one the players can reach (it names the listed rooms and tells how many play).
pub async fn serve_with_status(
	listener: TcpListener,
	status: Option<TcpListener>,
	limits: Limits,
) -> std::io::Result<()> {
	if let Some(folder) = &limits.reports {
		std::fs::create_dir_all(folder)?;
	}
	let shared = Arc::new(Shared {
		reports: reports::Reports::new(&limits),
		limits,
		state: Mutex::default(),
		started: Instant::now(),
	});
	if let Some(status) = status {
		tokio::spawn(serve_status(shared.clone(), status));
	}
	loop {
		match listener.accept().await {
			Ok((stream, peer)) => {
				let shared = shared.clone();
				tokio::spawn(async move {
					connection(shared, stream, peer).await;
				});
			}
			// Out of sockets, a connection reset before it was taken: wait, then go on.
			Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
		}
	}
}

/// The most a status request's head may be, in bytes. Nothing in it is used.
const STATUS_HEAD: usize = 2048;

/// Answers every connection to `listener` with the status, a few at once.
async fn serve_status(shared: Arc<Shared>, listener: TcpListener) {
	let free = Arc::new(Semaphore::new(shared.limits.status_connections));
	loop {
		match listener.accept().await {
			Ok((stream, _)) => {
				// With every place taken the connection is dropped, which closes it.
				let Ok(place) = free.clone().try_acquire_owned() else {
					continue;
				};
				let shared = shared.clone();
				tokio::spawn(async move {
					let _place = place;
					let _ =
						timeout(shared.limits.status_time, answer_status(&shared, stream)).await;
				});
			}
			Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
		}
	}
}

/// Reads a request's head, whatever it asks, and answers the status as JSON over HTTP. A
/// head that is too long or never ends is closed unanswered.
async fn answer_status(shared: &Shared, mut stream: TcpStream) -> std::io::Result<()> {
	let mut head = [0u8; STATUS_HEAD];
	let mut read = 0;
	loop {
		let more = stream.read(&mut head[read..]).await?;
		if more == 0 {
			return Ok(());
		}
		// The end may straddle two reads: look again from three bytes before.
		let from = read.saturating_sub(3);
		read += more;
		if head[from..read].windows(4).any(|end| end == b"\r\n\r\n") {
			break;
		}
		if read == head.len() {
			return Ok(());
		}
	}
	let body = shared
		.state()
		.status(Instant::now(), shared.started, shared.limits.status_rooms);
	let answer = format!(
		"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
		body.len()
	);
	stream.write_all(answer.as_bytes()).await?;
	stream.shutdown().await
}

type Socket = WebSocketStream<TcpStream>;

/// Says why and closes. The text is ours, never the client's.
async fn refuse(socket: &mut Socket, why: &'static str) {
	answer_and_close(socket, serde_json::json!({ "error": why }).to_string()).await;
}

/// Turns away a client that speaks version `theirs`: who is older, and this server's version.
async fn refuse_version(socket: &mut Socket, theirs: u32) {
	let why = if theirs < PROTOCOL {
		OLD_CLIENT
	} else {
		OLD_SERVER
	};
	let text = serde_json::json!({ "error": why, "protocol": PROTOCOL }).to_string();
	answer_and_close(socket, text).await;
}

async fn answer_and_close(socket: &mut Socket, text: String) {
	let _ = timeout(Duration::from_secs(5), async {
		let _ = socket.send(Message::text(text)).await;
		let _ = socket.close(None).await;
	})
	.await;
}

/// What the limits of an address are counted on: the network of an IPv6 address (its /64, which
/// one host has whole), an IPv4 address itself, also one written as IPv6.
fn counted_on(address: IpAddr) -> IpAddr {
	match address.to_canonical() {
		IpAddr::V6(address) => {
			let [a, b, c, d, ..] = address.segments();
			IpAddr::V6(Ipv6Addr::new(a, b, c, d, 0, 0, 0, 0))
		}
		address @ IpAddr::V4(_) => address,
	}
}

/// The last address of `X-Forwarded-For`: the one the proxy saw.
fn forwarded(request: &Request) -> Option<IpAddr> {
	request
		.headers()
		// Several lines are one list, in their order. A proxy writes at its end, on the last line
		// or on one more: the last address of the last line is the proxy's either way, and what
		// is before it is the client's to write.
		.get_all("x-forwarded-for")
		.iter()
		.next_back()?
		.to_str()
		.ok()?
		.rsplit(',')
		.next()?
		.trim()
		.parse()
		.ok()
}

/// The longest path that is a place of its own, in bytes.
const PLACE_MAX: usize = 64;

/// The place a client connected to: the path of the address, without the slashes around it. A
/// game has its own on one host, and its rooms are apart from the other games'. One that is
/// too long, or is no plain path, is the place with no name.
fn place_of(request: &Request) -> String {
	let path = request.uri().path().trim_matches('/');
	let plain = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'_');
	if path.len() > PLACE_MAX || !path.bytes().all(plain) {
		return String::new();
	}
	path.to_string()
}

async fn connection(shared: Arc<Shared>, stream: TcpStream, peer: SocketAddr) {
	let limits = shared.limits.clone();
	// A full server greets nobody.
	if shared.state().total >= limits.connections {
		return;
	}
	let direct = (!limits.trust_proxy).then(|| counted_on(peer.ip()));
	let (door, pushed_out) = Door::take(&shared, direct);
	let _ = stream.set_nodelay(true);
	let hello_by = Instant::now() + limits.hello_time;
	let mut address = peer.ip();
	let seen = Arc::new(Mutex::new((None, String::new())));
	let config = WebSocketConfig::default()
		.max_message_size(Some(limits.frame_bytes))
		.max_frame_size(Some(limits.frame_bytes))
		.max_write_buffer_size((limits.frame_bytes * 4).max(1 << 20));
	let handshake = {
		let (seen, trust) = (seen.clone(), limits.trust_proxy);
		tokio_tungstenite::accept_hdr_async_with_config(
			stream,
			move |request: &Request, response: Response| -> Result<Response, ErrorResponse> {
				if let Ok(mut seen) = seen.lock() {
					let address = trust.then(|| forwarded(request)).flatten();
					*seen = (address, place_of(request));
				}
				Ok(response)
			},
			Some(config),
		)
	};
	let mut socket = tokio::select! {
		opened = tokio::time::timeout_at(hello_by, handshake) => match opened {
			Ok(Ok(socket)) => socket,
			_ => return,
		},
		_ = pushed_out => return,
	};
	let Some(mut slot) = Slot::take(&shared) else {
		return;
	};
	drop(door);
	let (seen, at) = seen.lock().map(|seen| seen.clone()).unwrap_or_default();
	address = counted_on(seen.unwrap_or(address));
	if !slot.of(address) {
		return refuse(&mut socket, "too many connections from your address").await;
	}
	// The first frame, in time and in size.
	let mut allowance = Allowance::new(&limits);
	let first = loop {
		match tokio::time::timeout_at(hello_by, socket.next()).await {
			Ok(Some(Ok(Message::Text(text)))) => break text,
			Ok(Some(Ok(Message::Ping(_) | Message::Pong(_)))) if allowance.take() => {}
			_ => return,
		}
	};
	if first.len() > limits.hello_bytes {
		return refuse(&mut socket, "unreadable request").await;
	}
	match serde_json::from_str::<Version>(first.as_str()) {
		Ok(version) if version.v != PROTOCOL => {
			return refuse_version(&mut socket, version.v).await;
		}
		Ok(_) => {}
		Err(_) => return refuse(&mut socket, "unreadable request").await,
	}
	let Ok(hello) = serde_json::from_str::<Hello>(first.as_str()) else {
		return refuse(&mut socket, "unreadable request").await;
	};
	// Asked by whoever plays with nobody: such a hello says nothing else.
	if hello.list || hello.report.is_some() {
		let alone = !hello.host
			&& hello.join.is_none()
			&& hello.back.is_none()
			&& hello.key.is_none()
			&& hello.name.is_none()
			&& hello.pass.is_none()
			&& hello.id.is_empty();
		if !alone || (hello.list && hello.report.is_some()) {
			return refuse(&mut socket, "unreadable request").await;
		}
	}
	if let Some(files) = hello.report {
		if limits.reports.is_none() {
			return refuse(&mut socket, "this server takes no bug reports").await;
		}
		if !reports::well_said(&files) {
			return refuse(&mut socket, "unreadable request").await;
		}
		if reports::total(&files) > limits.report_bytes {
			return refuse(&mut socket, "the report is too large").await;
		}
		// Counted before it comes: one given up halfway cost as much.
		if !shared.state().may_report(address, &limits) {
			return refuse(&mut socket, "too many reports: try again later").await;
		}
		return reports::receive(&shared, &mut socket, files).await;
	}
	// The open rooms: asked, answered, closed.
	if hello.list {
		let rooms = {
			let mut state = shared.state();
			state
				.may_list(address, &limits)
				.then(|| state.open_rooms(&at, limits.list_rooms))
		};
		return match rooms {
			Some(rooms) => {
				answer_and_close(
					&mut socket,
					serde_json::json!({ "rooms": rooms }).to_string(),
				)
				.await
			}
			None => refuse(&mut socket, "too many lists asked: wait a minute").await,
		};
	}
	let well_said = is_id(&hello.id)
		&& hello.key.as_deref().is_none_or(is_id)
		&& hello.key.is_some() == hello.back.is_some()
		&& hello
			.name
			.as_deref()
			.is_none_or(|name| is_name(name, &limits))
		&& hello
			.pass
			.as_deref()
			.is_none_or(|pass| is_pass(pass, &limits));
	if !well_said {
		return refuse(&mut socket, "unreadable request").await;
	}
	let id = hello.id;
	let place = match (hello.host, hello.join, hello.back) {
		(true, None, None) => {
			let room = (hello.name, hello.pass);
			host(&shared, &mut socket, address, id, at, room).await
		}
		(false, Some(code), None) if hello.name.is_none() => {
			join(
				&shared,
				&mut socket,
				address,
				(&at, &code, hello.pass.as_deref()),
				id,
			)
			.await
		}
		(false, None, Some(code)) if hello.name.is_none() && hello.pass.is_none() => {
			let key = hello.key.unwrap_or_default();
			back(&shared, &mut socket, address, &code, (&id, &key)).await
		}
		_ => return refuse(&mut socket, "unreadable request").await,
	};
	let Some(place) = place else {
		return;
	};
	// From here the seat is this connection's: it is emptied whatever ends it.
	let (code, seat, turn) = (place.code.clone(), place.seat, place.turn);
	let linked = serde_json::json!({ "connected": true, "key": place.key }).to_string();
	let sent = socket.send(Message::text(linked)).await;
	let ended = match sent {
		Ok(()) => relay(&shared, &mut socket, place).await,
		Err(_) => Ended::Dropped,
	};
	leave(&shared, &code, seat, turn, &ended);
	match ended {
		Ended::Refused(why) => refuse(&mut socket, why).await,
		Ended::Quiet => refuse(&mut socket, "the connection went quiet").await,
		Ended::Dropped | Ended::Replaced => {
			let _ = timeout(Duration::from_secs(5), socket.close(None)).await;
		}
	}
	drop(slot);
}

/// Whether `id` is a player's id: 32 lowercase hex digits.
fn is_id(id: &str) -> bool {
	id.len() == 32
		&& id
			.bytes()
			.all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// A new key for a game: 32 hex digits from the system's random source.
fn new_key() -> Option<String> {
	let mut bytes = [0u8; 16];
	getrandom::fill(&mut bytes).ok()?;
	Some(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Whether two keys are the same, in a time that does not tell where they differ.
fn same_key(ours: &str, given: &str) -> bool {
	let (ours, given) = (ours.as_bytes(), given.as_bytes());
	let mut differ = ours.len() ^ given.len();
	for at in 0..ours.len().max(given.len()) {
		differ |=
			usize::from(ours.get(at).copied().unwrap_or(0) ^ given.get(at).copied().unwrap_or(0));
	}
	differ == 0
}

/// How a linked connection ended.
enum Ended {
	/// The connection went away (closed, cut, silent): its player may come back.
	Dropped,
	/// It sent nothing for too long: told so, and waited for like one that dropped.
	Quiet,
	/// Another connection took the seat (its player came back on a new one).
	Replaced,
	/// Turned away, and why: the game is over.
	Refused(&'static str),
}

/// Empties a seat when its connection ended. A player who dropped is waited for and the
/// other told so; anything else ends the game for both, its time for the same reason.
fn leave(shared: &Arc<Shared>, code: &str, seat: usize, turn: u64, ended: &Ended) {
	let mut state = shared.state();
	let Some(room) = state.rooms.get_mut(code) else {
		return;
	};
	// A connection that was replaced no longer owns the seat.
	if room.seats[seat].turn != turn {
		return;
	}
	room.seats[seat].to = None;
	let other = &room.seats[1 - seat];
	match ended {
		// Waited for from now, whatever was waited before: a game both left is forgotten
		// at that time (`State::prune`).
		Ended::Dropped | Ended::Quiet => {
			room.away_until = Some(Instant::now() + shared.limits.away_time);
			if let Some(to) = &other.to {
				to.tell(Out::Note(AWAY));
			}
		}
		// Turned away: nothing to wait for.
		Ended::Refused(_) | Ended::Replaced => {
			let why = match ended {
				Ended::Refused(TOO_LONG) => TOO_LONG,
				_ => "the other player left",
			};
			if let Some(to) = &other.to {
				to.tell(Out::End(why));
			}
			state.rooms.remove(code);
		}
	}
}

/// A new code: letters drawn from the system's random source, each as likely as another.
fn new_code(length: usize) -> Option<String> {
	let mut code = String::with_capacity(length);
	let mut bytes = [0u8; 32];
	while code.len() < length {
		getrandom::fill(&mut bytes).ok()?;
		for byte in bytes {
			// 230 is the largest multiple of the 23 letters a byte holds: no letter is favored.
			if byte < 230 && code.len() < length {
				code.push(LETTERS[usize::from(byte) % LETTERS.len()] as char);
			}
		}
	}
	Some(code)
}

/// Hosts: gives a code, then waits for its guest. `None`: nobody came, or the host left.
async fn host(
	shared: &Arc<Shared>,
	socket: &mut Socket,
	address: IpAddr,
	id: String,
	place: String,
	(name, pass): (Option<String>, Option<String>),
) -> Option<Place> {
	if !shared.state().may_host(address, &shared.limits) {
		refuse(socket, "too many games hosted: wait a minute").await;
		return None;
	}
	let (came, mut guest) = oneshot::channel();
	let (to, from) = Line::new(&shared.limits);
	let mut waiting = Some(Waiting {
		came,
		id,
		to,
		place,
		name,
		pass,
		since: Instant::now(),
	});
	let mut hosted = None;
	// A code already in use is drawn again (a few tries are plenty).
	for _ in 0..8 {
		let code = new_code(shared.limits.code_len)?;
		let mut state = shared.state();
		state.prune(Instant::now());
		if state.is_full(&shared.limits) {
			break;
		}
		if !state.waiting.contains_key(&code) && !state.rooms.contains_key(&code) {
			state.waiting.insert(code.clone(), waiting.take()?);
			drop(state);
			hosted = Some(Hosted {
				shared: shared.clone(),
				code,
			});
			break;
		}
	}
	let Some(hosted) = hosted else {
		refuse(socket, "the server is busy: try again").await;
		return None;
	};
	let answer = serde_json::json!({ "code": hosted.code }).to_string();
	socket.send(Message::text(answer)).await.ok()?;
	let until = Instant::now() + shared.limits.wait_time;
	// A guest who came at the very moment the host left or its time ended has made the
	// game: the host's seat is then taken all the same, and left as any other is (its
	// guest told, the host waited for), never held by nobody. The code is freed before
	// the last look, so no guest joins a host that is leaving or being turned away.
	let joined_at_the_end = |guest: &mut oneshot::Receiver<()>| {
		shared.state().waiting.remove(&hosted.code);
		guest.try_recv().is_ok()
	};
	let mut allowance = Allowance::new(&shared.limits);
	let came = loop {
		tokio::select! {
			came = &mut guest => break came.is_ok(),
			frame = socket.next() => match frame {
				// A waiting host has nothing to say but pings.
				Some(Ok(Message::Ping(_) | Message::Pong(_))) if allowance.take() => {}
				Some(Ok(Message::Ping(_) | Message::Pong(_))) => {
					if joined_at_the_end(&mut guest) {
						break true;
					}
					refuse(socket, FLOOD).await;
					return None;
				}
				_ => break joined_at_the_end(&mut guest),
			},
			() = sleep_until(until) => {
				if joined_at_the_end(&mut guest) {
					break true;
				}
				refuse(socket, "nobody joined: host again").await;
				return None;
			}
		}
	};
	if !came {
		return None;
	}
	// The room its guest made holds the key; a game already over has none to give.
	let (key, since) = {
		let state = shared.state();
		let room = state.rooms.get(&hosted.code)?;
		(room.key.clone(), room.since)
	};
	Some(Place {
		code: hosted.code.clone(),
		key,
		seat: 0,
		turn: 0,
		since,
		from,
	})
}

/// Whether `code` could be one of ours: the right length, code letters only.
fn well_formed(code: &str, length: usize) -> bool {
	code.len() == length && code.bytes().all(|byte| LETTERS.contains(&byte))
}

/// Joins the host waiting at `place` with `code`, with the password given: the two are a room from
/// here. `None`: refused. A wrong password is a code tried, and leaves the host waiting; a
/// join that made the game is no try.
async fn join(
	shared: &Arc<Shared>,
	socket: &mut Socket,
	address: IpAddr,
	(place, code, pass): (&str, &str, Option<&str>),
	id: String,
) -> Option<Place> {
	let limits = &shared.limits;
	let (to, from) = Line::new(limits);
	let since = Instant::now();
	let Some(key) = new_key() else {
		refuse(socket, "the server is busy: try again").await;
		return None;
	};
	let found = {
		let mut state = shared.state();
		// A game waiting at another place is none here.
		let here = |waiting: &Waiting| waiting.place == place;
		let known = well_formed(code, limits.code_len) && state.waiting.get(code).is_some_and(here);
		let locked = known
			&& state
				.waiting
				.get(code)
				.and_then(|waiting| waiting.pass.as_deref())
				.is_some_and(|asked| !same_pass(asked, pass.unwrap_or(""), limits));
		if !state.may_try(address, limits) {
			Err("too many codes tried: wait a minute")
		} else if locked {
			Err(WRONG_PASS)
		} else {
			match known.then(|| state.waiting.remove(code)).flatten() {
				// The room first, then the host is told: it finds its seat ready. A host
				// that just left leaves no room behind.
				Some(waiting) => {
					let seats = [
						Seat {
							id: waiting.id,
							to: Some(waiting.to),
							turn: 0,
						},
						Seat {
							id,
							to: Some(to),
							turn: 0,
						},
					];
					state.rooms.insert(
						code.to_string(),
						Room {
							seats,
							key: key.clone(),
							away_until: None,
							since,
						},
					);
					if waiting.came.send(()).is_ok() {
						state.not_a_guess(address);
						Ok(())
					} else {
						state.rooms.remove(code);
						Err("no game with this code")
					}
				}
				None => Err("no game with this code"),
			}
		}
	};
	if let Err(why) = found {
		refuse(socket, why).await;
		return None;
	}
	Some(Place {
		code: code.to_string(),
		key,
		seat: 1,
		turn: 0,
		since,
		from,
	})
}

/// Comes back to the game of `code`, into the seat `id` sat in, with the game's `key`.
/// `None`: refused. A wrong code, id or key counts as a code tried, like a join; coming back
/// for real does not, however often a poor connection makes it happen.
///
/// A code this server does not know, soon after its start (`Limits::reopen_time`), is a game
/// of before its restart: it is opened again with the key given, this player seated and
/// waiting, the other seat kept for whoever comes back to the code with that key. Opening
/// one counts as a code tried: the server cannot tell it from a guess.
async fn back(
	shared: &Arc<Shared>,
	socket: &mut Socket,
	address: IpAddr,
	code: &str,
	(id, key): (&str, &str),
) -> Option<Place> {
	let limits = &shared.limits;
	let (to, from) = Line::new(limits);
	let found = {
		let mut state = shared.state();
		let now = Instant::now();
		state.prune(now);
		let full = state.is_full(limits);
		let known = well_formed(code, limits.code_len);
		let reopens = known
			&& now.saturating_duration_since(shared.started) < limits.reopen_time
			&& !state.waiting.contains_key(code);
		if !state.may_try(address, limits) {
			Err("too many codes tried: wait a minute")
		} else {
			match known.then(|| state.rooms.get_mut(code)).flatten() {
				Some(room) if same_key(&room.key, key) => {
					// The empty seat of this id first; one still held by a connection that
					// is cut but not yet seen so is taken over; then the seat a game opened
					// again keeps for its other player.
					let seat = [true, false]
						.into_iter()
						.find_map(|empty| {
							room.seats
								.iter()
								.position(|seat| seat.id == id && seat.to.is_none() == empty)
						})
						.or_else(|| room.seats.iter().position(|seat| seat.id.is_empty()));
					match seat {
						Some(seat) => {
							room.seats[seat].id = id.to_string();
							room.seats[seat].turn += 1;
							let turn = room.seats[seat].turn;
							// The one who stayed is told; if nobody did, this one waits.
							match &room.seats[1 - seat].to {
								Some(other) => {
									other.tell(Out::Note(BACK));
									room.away_until = None;
								}
								None => {
									to.tell(Out::Note(AWAY));
								}
							}
							room.seats[seat].to = Some(to);
							Ok((seat, turn, room.since, true))
						}
						None => Err("no game with this code"),
					}
				}
				Some(_) => Err("no game with this code"),
				None if reopens && full => Err("the server is busy: try again"),
				None if reopens => {
					to.tell(Out::Note(AWAY));
					let seats = [
						Seat {
							id: id.to_string(),
							to: Some(to),
							turn: 0,
						},
						Seat {
							id: String::new(),
							to: None,
							turn: 0,
						},
					];
					state.rooms.insert(
						code.to_string(),
						Room {
							seats,
							key: key.to_string(),
							away_until: Some(now + limits.away_time),
							since: now,
						},
					);
					Ok((0, 0, now, false))
				}
				None => Err("no game with this code"),
			}
		}
	};
	match found {
		Ok((seat, turn, since, known)) => {
			if known {
				shared.state().not_a_guess(address);
			}
			Some(Place {
				code: code.to_string(),
				key: key.to_string(),
				seat,
				turn,
				since,
				from,
			})
		}
		Err(why) => {
			refuse(socket, why).await;
			None
		}
	}
}

/// A player's frame as the other is sent it: after the mark, unread.
fn said(text: &Utf8Bytes) -> Utf8Bytes {
	let mut marked = String::with_capacity(SAID.len() + text.len());
	marked.push_str(SAID);
	marked.push_str(text.as_str());
	marked.into()
}

/// Passes frames both ways until the connection ends or a limit is met.
async fn relay(shared: &Arc<Shared>, socket: &mut Socket, mut place: Place) -> Ended {
	let limits = &shared.limits;
	let ends = place.since + limits.game_time;
	let mut heard = Instant::now();
	// The server asks too: a browser cannot ping, and answers one by itself.
	let mut ping_at = heard + limits.idle_time / 3;
	// While the other player is away: when this one stops waiting.
	let mut away_until: Option<Instant> = None;
	let mut allowance = Allowance::new(limits);
	loop {
		let waiting = away_until.map_or(ends, |until| until.min(ends));
		tokio::select! {
			frame = socket.next() => match frame {
				Some(Ok(Message::Text(text))) => {
					heard = Instant::now();
					if !allowance.take() {
						return Ended::Refused(FLOOD);
					}
					// The client asks whether its connection stands: the server's to answer.
					if text.as_str() == THERE {
						let sent = timeout(Duration::from_secs(10), socket.send(Message::text(HERE))).await;
						if !matches!(sent, Ok(Ok(()))) {
							return Ended::Dropped;
						}
						continue;
					}
					// To the other player, if there: what is said to an empty seat is lost
					// (the clients catch up when its player is back).
					let other = shared
						.state()
						.rooms
						.get(&place.code)
						.and_then(|room| room.seats[1 - place.seat].to.clone());
					if let Some(other) = other
						&& !other.pass(said(&text))
					{
						return Ended::Refused("the other player is not answering");
					}
				}
				Some(Ok(Message::Ping(_) | Message::Pong(_))) => {
					heard = Instant::now();
					if !allowance.take() {
						return Ended::Refused(FLOOD);
					}
				}
				Some(Ok(Message::Binary(_) | Message::Frame(_))) => return Ended::Refused("unreadable message"),
				Some(Ok(Message::Close(_))) | None => return Ended::Dropped,
				// A connection that broke is waited for; a frame that breaks the rules
				// (too large, not text) is not.
				Some(Err(
					WsError::Io(_)
					| WsError::ConnectionClosed
					| WsError::AlreadyClosed
					| WsError::Protocol(ProtocolError::ResetWithoutClosingHandshake),
				)) => return Ended::Dropped,
				Some(Err(_)) => return Ended::Refused("unreadable message"),
			},
			out = place.from.recv() => {
				// The bytes of a frame are given back once it is sent, at this arm's end.
				let (frame, _held) = match out {
					Some(Out::Text(text, held)) => (Message::Text(text), Some(held)),
					Some(Out::Note(note)) => {
						away_until = (note == AWAY).then(|| Instant::now() + limits.away_time);
						(Message::text(note), None)
					}
					Some(Out::End(why)) => return Ended::Refused(why),
					// The seat was given to another connection.
					None => return Ended::Replaced,
				};
				let sent = timeout(Duration::from_secs(10), socket.send(frame)).await;
				if !matches!(sent, Ok(Ok(()))) {
					return Ended::Dropped;
				}
			}
			() = sleep_until(heard + limits.idle_time) => return Ended::Quiet,
			() = sleep_until(ping_at) => {
				ping_at = Instant::now() + limits.idle_time / 3;
				let sent = timeout(Duration::from_secs(10), socket.send(Message::Ping(Vec::new().into()))).await;
				if !matches!(sent, Ok(Ok(()))) {
					return Ended::Dropped;
				}
			}
			() = sleep_until(waiting) => {
				// A game opened again that nobody joined never had another player here: its
				// one player is told there is no such game, not that somebody left it.
				let alone = shared
					.state()
					.rooms
					.get(&place.code)
					.is_some_and(|room| room.seats[1 - place.seat].id.is_empty());
				return Ended::Refused(if Instant::now() >= ends {
					TOO_LONG
				} else if alone {
					"no game with this code"
				} else {
					"the other player left"
				});
			}
		}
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

	#[test]
	fn codes_are_code_letters_of_the_length_asked() {
		for length in [5, 6, 9] {
			let code = new_code(length).unwrap();
			assert!(well_formed(&code, length), "{code}");
		}
		assert_ne!(new_code(6), new_code(6));
		for bad in [
			"", "ABCDE", "ABCDEFG", "abcdef", "ABCDEO", "ABC EF", "ÀBCDE",
		] {
			assert!(!well_formed(bad, 6), "{bad}");
		}
	}

	#[test]
	fn only_the_shape_asked_is_a_hello() {
		for good in [
			r#"{"v":1,"host":true}"#,
			r#"{"v":3,"join":"ABCDEF","id":"0123456789abcdef0123456789abcdef"}"#,
			r#"{"v":3,"host":true,"id":"0123456789abcdef0123456789abcdef"}"#,
			r#"{"v":3,"back":"ABCDEF","id":"0123456789abcdef0123456789abcdef"}"#,
		] {
			assert!(serde_json::from_str::<Hello>(good).is_ok());
		}
		for bad in [
			"",
			"[]",
			"null",
			r#"{"host":true}"#,
			r#"{"v":"1","host":true}"#,
			r#"{"v":1,"host":true,"more":1}"#,
			r#"{"v":1,"join":7}"#,
			r#"{"v":-1,"host":true}"#,
			r#"{"v":3,"host":true,"id":7}"#,
		] {
			assert!(serde_json::from_str::<Hello>(bad).is_err(), "{bad}");
		}
		assert!(is_id("0123456789abcdef0123456789abcdef"));
		for bad in [
			"",
			"0123456789abcdef0123456789abcde",
			"0123456789abcdef0123456789abcdef0",
			"0123456789ABCDEF0123456789ABCDEF",
			"0123456789abcdef0123456789abcdeg",
			"../../../../../../../../../../etc",
		] {
			assert!(!is_id(bad), "{bad}");
		}
	}
}
