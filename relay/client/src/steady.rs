//! An online game's connection, kept through a cut. The common server holds the seat of a
//! player whose connection ended (`relay/server/src/lib.rs`): this side comes back to it with the
//! game's code and the player's id, and the two clients then catch up between themselves.
//!
//! Every message sent is kept and numbered (`"n"` in its frame). A client back on the line
//! says how many it has (`{"resume":N}`), and the other sends again from there; a message
//! that comes twice is dropped by its number, one that comes early is asked again. So the
//! game above sees each message once, in order, whatever happened to the connection.
//!
//! A client whose app closed lost that count. Back from its saved game (`Steady::restored`),
//! it opens a new line: a number higher than the last (`"e"` in every frame). The other
//! client takes the higher number, forgets its own count, and the game above is told
//! (`take_reset`), so the two can compare their games and catch up (`session/remote.rs`).
//!
//! A connection can die without a word (a browser is told late, and cannot ping): when
//! nothing came for a while, this side asks the server whether it is there (`THERE`,
//! the one frame the server answers itself), and a line that stays silent is left for a
//! new one, as a cut one is.
//!
//! The server passes a player's frame after a mark (`SAID`) and says its own words without
//! it: nothing the other player writes is read as the server's.
//!
//! The same code runs on the desktop and in the browser: each gives its own `Pipe`.

use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::clock::Instant;
use crate::{Greeting, Room};

/// What came from the server.
pub(crate) enum Event {
	Text(String),
	/// The connection ended, and why (empty: this side closed it).
	Closed(String),
}

/// One connection to the server: a WebSocket, however the platform makes one.
pub(crate) trait Pipe: Sized {
	/// Connects to `address` and sends `first`. May not wait: a failure can come later, as
	/// `Event::Closed`.
	fn open(address: &str, first: String) -> Result<Self, String>;
	/// Queues a frame; false once the connection ended.
	fn send(&self, text: String) -> bool;
	fn poll(&self) -> Option<Event>;
}

/// How often this side tries to come back, and for how long (the server keeps the seat a
/// little longer: `Limits::away_time`).
const RETRY_EVERY: Duration = Duration::from_secs(3);
const GIVE_UP: Duration = Duration::from_secs(270);
/// How many new lines a game takes from the other player: far more than apps close.
const RENEW_MAX: u32 = 50;
/// Messages sent again go one at a time, this far apart: the server cuts a flood.
const RESEND_EVERY: Duration = Duration::from_millis(100);
/// A message that came early is asked again at most this often.
const ASK_EVERY: Duration = Duration::from_secs(1);
/// With nothing heard for this long, the server is asked whether it is there; with no
/// answer in that time, the connection is taken for dead.
const ASK_AFTER: Duration = Duration::from_secs(10);
const ANSWER_IN: Duration = Duration::from_secs(8);
/// The question, and the server's answer.
const THERE: &str = r#"{"there":true}"#;
/// The server's word when the other player is gone for good: the one reason that is theirs.
pub(crate) const LEFT: &str = "the other player left";
/// What a player's client says when it lets the game go on purpose (left, closed), so the
/// other is not kept waiting for a connection that will not come back.
const BYE: &str = r#"{"bye":true}"#;
/// What a client says when its game no longer agrees with the other's: the game stops for
/// both, and nobody left it.
pub(crate) const APART: &str = r#"{"apart":true}"#;
/// Why a link ended when the other player's client said so.
pub(crate) const WENT_APART: &str = "the two games went out of step";
/// What starts every frame the server passes from the other player, and none of its own.
const SAID: &str = ">";
/// The server's answer to `THERE`.
const HERE: &str = r#"{"here":true}"#;
/// The server's word to an address that asked for too many codes in a minute.
const TOO_MANY_TRIES: &str = "too many codes tried: wait a minute";
/// The server's word when it heard nothing of this side for too long (an app asleep): it
/// ends the line and keeps the seat, so this side comes back.
const WENT_QUIET: &str = "the connection went quiet";
/// Why a link ended on a frame nobody says: never the frame's own words.
pub(crate) const UNREADABLE: &str = "unreadable message";

/// What brings a player back to an online game after the app closed, kept with the saved
/// game: the server, the game's code there, the key the server told for it, and the line's
/// number. (A game saved before there were keys holds none, and is not taken up again.)
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Kept {
	pub server: String,
	pub code: String,
	#[serde(default)]
	pub key: String,
	pub line: u64,
}

/// How a link stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Standing {
	/// Both players are on the line.
	#[default]
	Up,
	/// This side's connection ended: it is coming back.
	Rejoining,
	/// The other player's connection ended: the server waits for them.
	Away,
}

/// A player's id as the server reads one: 32 lowercase hex digits.
pub fn is_id(id: &str) -> bool {
	id.len() == 32
		&& id
			.bytes()
			.all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// The first frame sent to the common server: to host `room` (its name and its password,
/// each only if there is one), or to join `code` with the password of `room`, as the player
/// `id`.
pub(crate) fn hello(join: Option<&str>, id: &str, room: &Room) -> String {
	let mut hello = match join {
		Some(code) => serde_json::json!({ "v": crate::PROTOCOL, "join": code, "id": id }),
		None => serde_json::json!({ "v": crate::PROTOCOL, "host": true, "id": id }),
	};
	let name = room.name.trim();
	if join.is_none() && !name.is_empty() {
		hello["name"] = name.into();
	}
	if !room.pass.is_empty() {
		hello["pass"] = room.pass.as_str().into();
	}
	hello.to_string()
}

/// The open rooms of a server, asked once: one connection, one answer.
pub(crate) struct Listing<P: Pipe> {
	pipe: Option<P>,
}

impl<P: Pipe> Listing<P> {
	pub fn open(address: &str) -> Result<Listing<P>, String> {
		let ask = serde_json::json!({ "v": crate::PROTOCOL, "list": true }).to_string();
		Ok(Listing {
			pipe: Some(P::open(address, ask)?),
		})
	}

	/// The rooms, an error, or nothing yet; nothing more once it answered.
	pub fn poll(&mut self) -> Option<Result<Vec<crate::RoomRow>, String>> {
		let event = self.pipe.as_ref()?.poll()?;
		self.pipe = None;
		Some(match event {
			Event::Text(text) => match (crate::rooms(&text), crate::greeting(&text)) {
				(Some(rooms), _) => Ok(rooms),
				(None, Some(Greeting::Error(why))) => Err(why),
				(None, _) => Err("this address did not answer as a game server".into()),
			},
			Event::Closed(why) if why.is_empty() => Err("the server did not answer".into()),
			Event::Closed(why) => Err(why),
		})
	}
}

/// The first frame of a player coming back to the game `code`, with the key the server told
/// for it. A server that started again and knows no such game opens it again with that key,
/// and keeps the other seat for the one who gives the same.
fn back(code: &str, id: &str, key: &str) -> String {
	serde_json::json!({ "v": crate::PROTOCOL, "back": code, "id": id, "key": key }).to_string()
}

/// The game's key in the server's word that links two players (`{"connected":true,"key":…}`):
/// 32 lowercase hex digits, as an id.
fn game_key(text: &str) -> Option<String> {
	let said: serde_json::Value = serde_json::from_str(text).ok()?;
	let key = said.get("key")?.as_str()?;
	is_id(key).then(|| key.to_string())
}

/// A game being hosted or joined on the server, until the other player is there.
pub(crate) struct Calling<P: Pipe> {
	pipe: Option<P>,
	address: String,
	id: String,
	/// The code joined; none for a host, whose code the server gives.
	join: Option<String>,
	/// A host's room, or the password a guest gives.
	room: Room,
	/// The code of the game, once known.
	code: String,
}

impl<P: Pipe> Calling<P> {
	/// Hosts `room` (no `join`) or joins a code with the password of `room`, on the server at
	/// `address`, as the player `id`.
	pub fn open(
		address: &str,
		join: Option<&str>,
		id: &str,
		room: &Room,
	) -> Result<Calling<P>, String> {
		if !is_id(id) {
			return Err("no player id".into());
		}
		Ok(Calling {
			pipe: Some(P::open(address, hello(join, id, room))?),
			address: address.to_string(),
			id: id.to_string(),
			join: join.map(str::to_string),
			room: room.clone(),
			code: join.unwrap_or_default().to_string(),
		})
	}

	/// The connection became a link: nothing is being waited for.
	pub fn done(&self) -> bool {
		self.pipe.is_none()
	}

	/// Hosts again, on a new connection, for a new code.
	pub fn again(&mut self) -> Result<(), String> {
		self.code.clear();
		self.pipe = Some(P::open(
			&self.address,
			hello(self.join.as_deref(), &self.id, &self.room),
		)?);
		Ok(())
	}

	/// Waits for the server to link the other player: the link, an error, or nothing yet. The
	/// code the server gives a host goes into `code`.
	pub fn poll(&mut self, code: &mut String) -> Option<Result<Steady<P>, String>> {
		loop {
			let (said, key) = match self.pipe.as_ref()?.poll()? {
				Event::Text(text) => (crate::greeting(&text), game_key(&text)),
				Event::Closed(why) => (Some(Greeting::Error(why)), None),
			};
			match said {
				Some(Greeting::Code(given)) if self.join.is_none() => {
					self.code.clone_from(&given);
					*code = given;
				}
				Some(Greeting::Connected) => {
					// A server that links two players tells the game's key.
					let Some(key) = key else {
						self.pipe = None;
						return Some(Err("this address did not answer as a game server".into()));
					};
					return Some(Ok(Steady::new(
						self.pipe.take()?,
						&self.address,
						(&self.code, &key),
						&self.id,
					)));
				}
				Some(Greeting::Error(why)) => {
					self.pipe = None;
					return Some(Err(why));
				}
				// A guest is given no code, and nobody is away before the game.
				Some(Greeting::Code(_) | Greeting::Away | Greeting::Back) => {}
				None => {
					self.pipe = None;
					return Some(Err("this address did not answer as a game server".into()));
				}
			}
		}
	}
}

/// The connection of two players linked by the server.
pub(crate) struct Steady<P: Pipe> {
	/// None between a connection that ended and the next try.
	pipe: Option<P>,
	/// The server linked this connection: frames go to the other player.
	live: bool,
	address: String,
	code: String,
	/// The game's key, as the server told it: given with the id to come back.
	key: String,
	id: String,
	/// Every frame sent, in order: a frame's number is its place.
	sent: Vec<String>,
	/// The first of `sent` not on the wire yet.
	next_out: usize,
	/// Nothing goes on the wire until `release`: what was just decided is saved first.
	held: bool,
	/// How many of the other player's messages were taken.
	got: u64,
	standing: Standing,
	/// Since when this side has been coming back, and when it last tried.
	cut_at: Option<Instant>,
	tried: Option<Instant>,
	resent: Instant,
	asked: Option<Instant>,
	/// When the server was last heard, and since when it is asked whether it is there.
	heard_at: Instant,
	there_asked: Option<Instant>,
	/// The line's number: higher after each client that came back from a saved game.
	line: u64,
	/// A new line was opened (by the other player, or by this one coming back): the game
	/// above has not been told yet.
	fresh: bool,
	renewed: u32,
	/// The app closes with the game saved: letting go is not leaving.
	parked: bool,
	/// The link ended for good, and why.
	pub lost: Option<String>,
}

impl<P: Pipe> Steady<P> {
	fn new(pipe: P, address: &str, (code, key): (&str, &str), id: &str) -> Steady<P> {
		let now = Instant::now();
		Steady {
			pipe: Some(pipe),
			live: true,
			address: address.to_string(),
			code: code.to_string(),
			key: key.to_string(),
			id: id.to_string(),
			sent: Vec::new(),
			next_out: 0,
			held: false,
			got: 0,
			standing: Standing::Up,
			cut_at: None,
			tried: None,
			resent: now,
			asked: None,
			heard_at: now,
			there_asked: None,
			line: 0,
			fresh: false,
			renewed: 0,
			parked: false,
			lost: None,
		}
	}

	/// The link of a game taken up from its save: not connected yet, it asks for its seat
	/// back and opens a new line (`now`: seconds since 1970, so a line is never opened
	/// twice).
	pub fn restored(kept: &Kept, id: &str, now: u64) -> Result<Steady<P>, String> {
		if !is_id(id) {
			return Err("no player id".into());
		}
		if !is_id(&kept.key) {
			return Err("this game was saved without what brings its players back".into());
		}
		let at = Instant::now();
		Ok(Steady {
			pipe: None,
			live: false,
			address: kept.server.clone(),
			code: kept.code.clone(),
			key: kept.key.clone(),
			id: id.to_string(),
			sent: Vec::new(),
			next_out: 0,
			held: false,
			got: 0,
			standing: Standing::Rejoining,
			cut_at: Some(at),
			tried: None,
			resent: at,
			asked: None,
			heard_at: at,
			there_asked: None,
			line: now.max(kept.line.saturating_add(1)),
			fresh: true,
			renewed: 0,
			parked: false,
			lost: None,
		})
	}

	/// What brings this player back to the game once the app closed.
	pub fn kept(&self) -> Kept {
		Kept {
			server: self.address.clone(),
			code: self.code.clone(),
			key: self.key.clone(),
			line: self.line,
		}
	}

	/// True once after a new line was opened: nothing said before it counts any more.
	pub fn take_reset(&mut self) -> bool {
		std::mem::take(&mut self.fresh)
	}

	/// The app closes and the game is saved: the link goes without a word, as a cut one.
	pub fn park(&mut self) {
		self.parked = true;
	}

	/// The two games no longer agree: the other player is told so, which is not leaving, and
	/// the link says nothing more when it is let go.
	pub fn apart(&mut self) {
		if self.live
			&& self.lost.is_none()
			&& let Some(pipe) = &self.pipe
		{
			pipe.send(APART.to_string());
		}
		self.parked = true;
	}

	pub fn standing(&self) -> Standing {
		self.standing
	}

	/// Whether the link ended because the other player is gone for good (the server says
	/// so); any other end is this side's, or nobody's.
	pub fn other_left(&self) -> bool {
		self.lost.as_deref() == Some(LEFT)
	}

	/// Sends a message, now or once the line is back.
	pub fn send<M: Serialize>(&mut self, message: &M) {
		if self.lost.is_some() {
			return;
		}
		let Ok(mut frame) = serde_json::to_value(message) else {
			return;
		};
		frame["n"] = self.sent.len().into();
		frame["e"] = self.line.into();
		let behind = self.next_out < self.sent.len();
		self.sent.push(frame.to_string());
		// Behind, it waits its turn (`poll` sends what is late, in order).
		if !behind {
			self.put();
		}
	}

	/// Keeps what is sent from now on off the wire until `release` (in order, with what
	/// waits already): a choice leaves once the save holds it, so a game taken up from its
	/// save never lacks a choice the other player has.
	pub fn hold(&mut self) {
		self.held = true;
	}

	pub fn holding(&self) -> bool {
		self.held
	}

	/// What was held goes out (the first now, the rest in turn as `poll` sends what is late).
	pub fn release(&mut self) {
		self.held = false;
		if self.next_out < self.sent.len() {
			self.put();
		}
	}

	/// Sends `text` to the other player as it is (tests: what no client would send).
	#[cfg(any(test, feature = "testing"))]
	pub fn send_raw(&mut self, text: &str) {
		if let Some(pipe) = &self.pipe {
			pipe.send(text.to_string());
		}
	}

	/// Cuts this side's connection as a network would (tests).
	#[cfg(any(test, feature = "testing"))]
	pub fn cut(&mut self) {
		self.dropped();
	}

	/// Puts the next frame on the wire, when the other player is there to take it.
	fn put(&mut self) {
		if self.held || !self.live || self.standing != Standing::Up {
			return;
		}
		let (Some(pipe), Some(frame)) = (&self.pipe, self.sent.get(self.next_out)) else {
			return;
		};
		if pipe.send(frame.clone()) {
			self.next_out += 1;
		} else {
			self.dropped();
		}
	}

	/// Tells the other player how many of their messages were taken.
	fn resume(&mut self) {
		self.asked = Some(Instant::now());
		if let Some(pipe) = &self.pipe {
			pipe.send(serde_json::json!({ "resume": self.got, "e": self.line }).to_string());
		}
	}

	/// This side's connection ended: come back.
	fn dropped(&mut self) {
		self.pipe = None;
		self.live = false;
		self.there_asked = None;
		// The first try comes at once, the next ones in their time.
		let now = Instant::now();
		self.tried = self.cut_at.map(|_| now);
		self.cut_at.get_or_insert(now);
		self.standing = Standing::Rejoining;
	}

	/// The next message, if one came. Keeps the link going: call it often.
	pub fn poll<M: DeserializeOwned>(&mut self) -> Option<M> {
		loop {
			if self.lost.is_some() {
				return None;
			}
			let Some(pipe) = &self.pipe else {
				// Between two tries.
				let since = self.cut_at.map_or(Duration::ZERO, |cut| cut.elapsed());
				if since > GIVE_UP {
					self.lost = Some("the connection could not be made again".into());
				} else if self
					.tried
					.is_none_or(|tried| tried.elapsed() >= RETRY_EVERY)
				{
					self.tried = Some(Instant::now());
					match P::open(&self.address, back(&self.code, &self.id, &self.key)) {
						Ok(pipe) => self.pipe = Some(pipe),
						Err(why) => self.lost = Some(why),
					}
				}
				return None;
			};
			let Some(event) = pipe.poll() else {
				// Nothing came: what is late goes out, a frame at a time.
				if self.next_out < self.sent.len() && self.resent.elapsed() >= RESEND_EVERY {
					self.resent = Instant::now();
					self.put();
				}
				self.ask_there();
				return None;
			};
			match event {
				Event::Text(text) => {
					self.heard_at = Instant::now();
					self.there_asked = None;
					if let Some(message) = self.heard(&text) {
						return Some(message);
					}
				}
				Event::Closed(_) => self.dropped(),
			}
		}
	}

	/// A line that has been silent is asked about, and left when the server does not
	/// answer: this side then comes back on a new one.
	fn ask_there(&mut self) {
		if !self.live {
			return;
		}
		match self.there_asked {
			Some(asked) if asked.elapsed() >= ANSWER_IN => self.dropped(),
			Some(_) => {}
			None if self.heard_at.elapsed() >= ASK_AFTER => {
				self.there_asked = Some(Instant::now());
				if let Some(pipe) = &self.pipe
					&& !pipe.send(THERE.to_string())
				{
					self.dropped();
				}
			}
			None => {}
		}
	}

	/// Nothing was heard for `by` more than it was (tests).
	#[cfg(test)]
	pub fn quiet(&mut self, by: Duration) {
		self.heard_at -= by;
		if let Some(asked) = &mut self.there_asked {
			*asked -= by;
		}
	}

	/// Reads one frame: the other player's, which the server marked, or the server's word.
	fn heard<M: DeserializeOwned>(&mut self, text: &str) -> Option<M> {
		match text.strip_prefix(SAID) {
			Some(theirs) => self.heard_theirs(theirs),
			None => {
				self.heard_server(text);
				None
			}
		}
	}

	/// Reads the other player's frame: a message, their count, or how their game ended.
	fn heard_theirs<M: DeserializeOwned>(&mut self, text: &str) -> Option<M> {
		let Ok(frame) = serde_json::from_str::<serde_json::Value>(text) else {
			self.lost = Some(UNREADABLE.into());
			return None;
		};
		if frame.get("say").is_some() || frame.get("resume").is_some() {
			// What was said on an older line is void; a newer line is taken, from its start.
			let line = frame
				.get("e")
				.and_then(serde_json::Value::as_u64)
				.unwrap_or(0);
			if line < self.line {
				return None;
			}
			if line > self.line {
				self.renewed += 1;
				if self.renewed > RENEW_MAX {
					self.lost = Some("unreadable message: too many new lines".into());
					return None;
				}
				self.line = line;
				self.sent.clear();
				self.next_out = 0;
				self.got = 0;
				self.fresh = true;
				// They are told this side is on it, with nothing of theirs yet.
				self.resume();
			}
		}
		if frame.get("say").is_some() {
			// Numbered: one seen already is dropped, one that skips others is asked again.
			match frame.get("n").and_then(serde_json::Value::as_u64) {
				Some(n) if n < self.got => return None,
				Some(n) if n > self.got => {
					if self.asked.is_none_or(|asked| asked.elapsed() >= ASK_EVERY) {
						self.resume();
					}
					return None;
				}
				_ => {}
			}
			return match serde_json::from_value::<M>(frame) {
				Ok(message) => {
					self.got += 1;
					Some(message)
				}
				Err(_) => {
					self.lost = Some(UNREADABLE.into());
					None
				}
			};
		}
		if flagged(&frame, "bye") {
			// They let the game go on purpose: nothing to wait for.
			self.lost = Some(LEFT.into());
		} else if flagged(&frame, "apart") {
			self.lost = Some(WENT_APART.into());
		} else if let Some(have) = frame.get("resume").and_then(serde_json::Value::as_u64) {
			// They have `have` of this side's messages: the rest goes again.
			let have = usize::try_from(have).unwrap_or(usize::MAX);
			self.next_out = self.next_out.min(have);
		} else {
			self.lost = Some(UNREADABLE.into());
		}
		None
	}

	/// Reads the server's word.
	fn heard_server(&mut self, text: &str) {
		match crate::greeting(text) {
			Some(Greeting::Connected) => {
				// Back in the seat.
				if let Some(key) = game_key(text) {
					self.key = key;
				}
				self.live = true;
				self.cut_at = None;
				self.standing = Standing::Up;
				self.resume();
			}
			Some(Greeting::Away) => self.standing = Standing::Away,
			Some(Greeting::Back) => {
				if self.live {
					self.standing = Standing::Up;
				}
				self.resume();
			}
			// The seat was asked for too often in a minute: asked again in its time.
			Some(Greeting::Error(why)) if !self.live && why == TOO_MANY_TRIES => self.dropped(),
			Some(Greeting::Error(why)) if self.live && why == WENT_QUIET => self.dropped(),
			Some(Greeting::Error(why)) => self.lost = Some(why),
			Some(Greeting::Code(_)) => {}
			// The server is there (`ask_there`): hearing it was the answer.
			None if text == HERE => {}
			None => self.lost = Some(UNREADABLE.into()),
		}
	}
}

/// Whether a frame says `word`: `{"word":true}`.
fn flagged(frame: &serde_json::Value, word: &str) -> bool {
	frame.get(word).and_then(serde_json::Value::as_bool) == Some(true)
}

/// A link let go while it stands (the player left the game, closed the app) says so to the
/// other player. A connection that is cut says nothing, and is waited for.
impl<P: Pipe> Drop for Steady<P> {
	fn drop(&mut self) {
		if self.live
			&& !self.parked
			&& self.lost.is_none()
			&& let Some(pipe) = &self.pipe
		{
			pipe.send(BYE.to_string());
		}
	}
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
	use std::cell::RefCell;
	use std::collections::VecDeque;
	use std::rc::Rc;

	use super::*;
	use crate::said::Message;

	const ID: &str = "0123456789abcdef0123456789abcdef";
	const KEY: &str = "fedcba9876543210fedcba9876543210";
	/// What the server says as it links two players.
	const LINKED: &str = r#"{"connected":true,"key":"fedcba9876543210fedcba9876543210"}"#;

	/// A pretend server's side of one connection.
	#[derive(Default)]
	struct Wire {
		/// What the client sent, and what waits for it.
		sent: Vec<String>,
		coming: VecDeque<Event>,
		closed: bool,
	}

	thread_local! {
		/// Every connection opened in this test, oldest first.
		static WIRES: RefCell<Vec<Rc<RefCell<Wire>>>> = const { RefCell::new(Vec::new()) };
	}

	struct Fake(Rc<RefCell<Wire>>);

	impl Pipe for Fake {
		fn open(_address: &str, first: String) -> Result<Fake, String> {
			let wire = Rc::new(RefCell::new(Wire {
				sent: vec![first],
				..Wire::default()
			}));
			WIRES.with(|wires| wires.borrow_mut().push(wire.clone()));
			Ok(Fake(wire))
		}

		fn send(&self, text: String) -> bool {
			let mut wire = self.0.borrow_mut();
			if wire.closed {
				return false;
			}
			wire.sent.push(text);
			true
		}

		fn poll(&self) -> Option<Event> {
			self.0.borrow_mut().coming.pop_front()
		}
	}

	fn wire(index: usize) -> Rc<RefCell<Wire>> {
		WIRES.with(|wires| wires.borrow()[index].clone())
	}

	fn wires() -> usize {
		WIRES.with(|wires| wires.borrow().len())
	}

	fn says(wire: &Rc<RefCell<Wire>>, text: &str) {
		wire.borrow_mut()
			.coming
			.push_back(Event::Text(text.to_string()));
	}

	/// The other player says `text`: the server passes it after its mark.
	fn theirs(wire: &Rc<RefCell<Wire>>, text: &str) {
		says(wire, &format!("{SAID}{text}"));
	}

	fn chat(text: &str) -> Message {
		Message::Chat {
			text: text.to_string(),
		}
	}

	fn numbered(n: u64, text: &str) -> String {
		let mut frame = serde_json::to_value(chat(text)).unwrap();
		frame["n"] = n.into();
		frame["e"] = 0.into();
		frame.to_string()
	}

	/// A linked game, as a guest of the code ABCDEF.
	fn linked() -> Steady<Fake> {
		WIRES.with(|wires| wires.borrow_mut().clear());
		let mut calling =
			Calling::<Fake>::open("wss://x", Some("ABCDEF"), ID, &Room::default()).unwrap();
		assert!(calling.poll(&mut String::new()).is_none());
		says(&wire(0), LINKED);
		calling.poll(&mut String::new()).unwrap().unwrap()
	}

	#[test]
	fn a_hello_carries_the_players_id() {
		assert_eq!(
			hello(None, ID, &Room::default()),
			format!(r#"{{"host":true,"id":"{ID}","v":6}}"#)
		);
		assert_eq!(
			hello(Some("ABCDEF"), ID, &Room::default()),
			format!(r#"{{"id":"{ID}","join":"ABCDEF","v":6}}"#)
		);
		// A room's name is a host's; its password is the host's, and the guest's to give.
		let room = Room {
			name: " Friends ".into(),
			pass: "sesame".into(),
		};
		assert_eq!(
			hello(None, ID, &room),
			format!(r#"{{"host":true,"id":"{ID}","name":"Friends","pass":"sesame","v":6}}"#)
		);
		assert_eq!(
			hello(Some("ABCDEF"), ID, &room),
			format!(r#"{{"id":"{ID}","join":"ABCDEF","pass":"sesame","v":6}}"#)
		);
		// Nothing is asked of a server without one.
		for none in ["", "abc", "0123456789ABCDEF0123456789ABCDEF"] {
			WIRES.with(|wires| wires.borrow_mut().clear());
			assert!(Calling::<Fake>::open("wss://x", None, none, &Room::default()).is_err());
			assert_eq!(wires(), 0);
		}
		assert_eq!(
			back("ABCDEF", ID, KEY),
			format!(r#"{{"back":"ABCDEF","id":"{ID}","key":"{KEY}","v":6}}"#)
		);
	}

	#[test]
	fn messages_are_numbered_and_taken_once_in_order() {
		let mut steady = linked();
		steady.send(&chat("a"));
		steady.send(&chat("b"));
		assert_eq!(
			wire(0).borrow().sent[1..],
			[numbered(0, "a"), numbered(1, "b")]
		);
		theirs(&wire(0), &numbered(0, "one"));
		// Twice: dropped.
		theirs(&wire(0), &numbered(0, "one"));
		// Early: dropped, and asked again from where this side is.
		theirs(&wire(0), &numbered(2, "three"));
		theirs(&wire(0), &numbered(1, "two"));
		theirs(&wire(0), &numbered(2, "three"));
		let mut heard = Vec::new();
		while let Some(Message::Chat { text }) = steady.poll::<Message>() {
			heard.push(text);
		}
		assert_eq!(heard, ["one", "two", "three"]);
		assert_eq!(wire(0).borrow().sent[3], r#"{"e":0,"resume":1}"#);
		assert!(steady.lost.is_none());
	}

	#[test]
	fn a_cut_connection_comes_back_and_catches_up() {
		let mut steady = linked();
		steady.send(&chat("a"));
		wire(0)
			.borrow_mut()
			.coming
			.push_back(Event::Closed("cut".into()));
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(steady.standing(), Standing::Rejoining);
		// Said while away from the line: kept.
		steady.send(&chat("b"));
		// A new connection asks for the seat with the code and the id.
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(wires(), 2);
		assert_eq!(wire(1).borrow().sent, [back("ABCDEF", ID, KEY)]);
		// That one fails too: another try comes, in its time, not at once.
		wire(1)
			.borrow_mut()
			.coming
			.push_back(Event::Closed("no".into()));
		assert!(steady.poll::<Message>().is_none());
		assert!(steady.lost.is_none());
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(wires(), 2);
		steady.tried = Some(Instant::now() - RETRY_EVERY);
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(wires(), 3);
		// Seated again: this side says what it has, and the other what it has of ours.
		says(&wire(2), LINKED);
		theirs(&wire(2), r#"{"resume":0}"#);
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(steady.standing(), Standing::Up);
		assert_eq!(wire(2).borrow().sent[1], r#"{"e":0,"resume":0}"#);
		// Everything from there goes again, a frame at a time.
		for _ in 0..2 {
			steady.resent = Instant::now() - RESEND_EVERY;
			assert!(steady.poll::<Message>().is_none());
		}
		assert_eq!(
			wire(2).borrow().sent[2..],
			[numbered(0, "a"), numbered(1, "b")]
		);
	}

	#[test]
	fn the_other_player_away_is_waited_for() {
		let mut steady = linked();
		says(&wire(0), r#"{"away":true}"#);
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(steady.standing(), Standing::Away);
		// Nothing is sent into an empty seat.
		steady.send(&chat("kept"));
		assert_eq!(wire(0).borrow().sent.len(), 1);
		says(&wire(0), r#"{"back":true}"#);
		theirs(&wire(0), r#"{"resume":0}"#);
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(steady.standing(), Standing::Up);
		steady.resent = Instant::now() - RESEND_EVERY;
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(
			wire(0).borrow().sent[1..],
			[r#"{"e":0,"resume":0}"#.to_string(), numbered(0, "kept")]
		);
		// Gone for good: the server says so, and only that is the other's leaving.
		says(&wire(0), r#"{"error":"the other player left"}"#);
		assert!(steady.poll::<Message>().is_none());
		assert!(steady.other_left());
	}

	#[test]
	fn an_end_that_is_not_the_others_leaving_is_nobodys_win() {
		for last in [
			r#"{"error":"the game lasted too long"}"#,
			r#"{"error":"no game with this code"}"#,
			r#"{"say":"nothing known"}"#,
			r#">{"say":"nothing known"}"#,
			r#">{"say":"chat","text":7,"n":0}"#,
			"not json",
			">not json",
			"[]",
			">[]",
			">",
		] {
			let mut steady = linked();
			says(&wire(0), last);
			assert!(steady.poll::<Message>().is_none());
			assert!(steady.lost.is_some(), "{last}");
			assert!(!steady.other_left(), "{last}");
		}
		// Never back: it gives up.
		let mut steady = linked();
		wire(0)
			.borrow_mut()
			.coming
			.push_back(Event::Closed("cut".into()));
		assert!(steady.poll::<Message>().is_none());
		steady.pipe = None;
		steady.cut_at = Some(Instant::now() - GIVE_UP - Duration::from_secs(1));
		assert!(steady.poll::<Message>().is_none());
		assert!(steady.lost.is_some() && !steady.other_left());
	}

	#[test]
	fn a_link_let_go_says_so_and_a_cut_one_does_not() {
		let steady = linked();
		drop(steady);
		assert_eq!(wire(0).borrow().sent.last().map(String::as_str), Some(BYE));
		// Heard, it is the other player's leaving: nothing is waited for.
		let mut steady = linked();
		theirs(&wire(0), BYE);
		assert!(steady.poll::<Message>().is_none());
		assert!(steady.other_left());
		// Said once only: a link that ended says nothing more.
		drop(steady);
		assert_eq!(wire(0).borrow().sent.len(), 1);
		// Cut: no word (there is nobody to say it to), on the old connection or the new.
		let mut steady = linked();
		wire(0)
			.borrow_mut()
			.coming
			.push_back(Event::Closed("cut".into()));
		assert!(steady.poll::<Message>().is_none());
		drop(steady);
		assert_eq!(wire(0).borrow().sent.len(), 1);
		assert_eq!(wire(1).borrow().sent.len(), 1);
	}

	/// The server's words are the server's alone: said by the other player (the server
	/// marks what it passes), they change nothing of how the link stands, and end it as
	/// nobody's leaving.
	#[test]
	fn the_other_player_cannot_speak_as_the_server() {
		for forged in [
			r#"{"away":true}"#,
			r#"{"back":true}"#,
			LINKED,
			r#"{"here":true}"#,
			r#"{"code":"ABCDEF"}"#,
			r#"{"error":"the other player left"}"#,
			r#"{"error":"you lost"}"#,
		] {
			let mut steady = linked();
			theirs(&wire(0), forged);
			assert!(steady.poll::<Message>().is_none());
			assert_eq!(steady.standing(), Standing::Up, "{forged}");
			assert_eq!(steady.lost.as_deref(), Some(UNREADABLE), "{forged}");
			assert!(!steady.other_left(), "{forged}");
		}
		// Nothing of an unreadable message is kept as why the link ended.
		let mut steady = linked();
		theirs(
			&wire(0),
			r#"{"say":"chat","text":["<a long text of theirs>"],"n":0}"#,
		);
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(steady.lost.as_deref(), Some(UNREADABLE));
	}

	/// Games out of step are not a leaving: the one that saw it says so and nothing more,
	/// and the one that hears it has a link that ended with nobody gone.
	#[test]
	fn games_apart_are_said_and_are_nobodys_leaving() {
		let mut steady = linked();
		steady.apart();
		drop(steady);
		assert_eq!(wire(0).borrow().sent[1..], [APART.to_string()]);
		let mut steady = linked();
		theirs(&wire(0), APART);
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(steady.lost.as_deref(), Some(WENT_APART));
		assert!(!steady.other_left());
		drop(steady);
		assert_eq!(wire(0).borrow().sent.len(), 1);
	}

	/// A seat asked for too often in a minute (a poor connection, or others at the same
	/// address) is asked for again in its time: the game is not lost for it.
	#[test]
	fn a_seat_refused_for_too_many_tries_is_asked_again() {
		let mut steady = linked();
		wire(0)
			.borrow_mut()
			.coming
			.push_back(Event::Closed("cut".into()));
		assert!(steady.poll::<Message>().is_none());
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(wires(), 2);
		says(&wire(1), &format!(r#"{{"error":"{TOO_MANY_TRIES}"}}"#));
		assert!(steady.poll::<Message>().is_none());
		assert!(steady.lost.is_none());
		assert_eq!(steady.standing(), Standing::Rejoining);
		// Not at once.
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(wires(), 2);
		steady.tried = Some(Instant::now() - RETRY_EVERY);
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(wires(), 3);
		says(&wire(2), LINKED);
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(steady.standing(), Standing::Up);
		// On a line that stands it ends the link, as any refusal does.
		says(&wire(2), &format!(r#"{{"error":"{TOO_MANY_TRIES}"}}"#));
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(steady.lost.as_deref(), Some(TOO_MANY_TRIES));
	}

	/// The server ends a line it heard nothing on (an app asleep) and keeps the seat: this
	/// side takes it again.
	#[test]
	fn a_line_the_server_found_quiet_is_taken_again() {
		let mut steady = linked();
		says(&wire(0), &format!(r#"{{"error":"{WENT_QUIET}"}}"#));
		assert!(steady.poll::<Message>().is_none());
		assert!(steady.lost.is_none());
		assert_eq!(steady.standing(), Standing::Rejoining);
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(wires(), 2);
		says(&wire(1), LINKED);
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(steady.standing(), Standing::Up);
	}

	#[test]
	fn what_is_held_leaves_in_order_once_released() {
		let mut steady = linked();
		let before = wire(0).borrow().sent.len();
		steady.hold();
		steady.send(&chat("a"));
		steady.send(&chat("b"));
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(
			wire(0).borrow().sent.len(),
			before,
			"nothing leaves while held"
		);
		steady.release();
		assert_eq!(wire(0).borrow().sent.len(), before + 1);
		assert_eq!(wire(0).borrow().sent[before], numbered(0, "a"));
		steady.resent = Instant::now() - RESEND_EVERY;
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(wire(0).borrow().sent[before + 1], numbered(1, "b"));
	}

	#[test]
	fn a_count_from_the_other_player_only_rewinds() {
		let mut steady = linked();
		steady.send(&chat("a"));
		// More than was sent, or not a number: nothing moves, nothing breaks.
		for odd in [r#"{"resume":99}"#, r#"{"resume":18446744073709551615}"#] {
			theirs(&wire(0), odd);
			assert!(steady.poll::<Message>().is_none());
			assert_eq!(steady.next_out, 1);
			assert!(steady.lost.is_none());
		}
		theirs(&wire(0), r#"{"resume":-1}"#);
		assert!(steady.poll::<Message>().is_none());
		assert!(steady.lost.is_some());
	}

	fn on_line(line: u64, n: u64, text: &str) -> String {
		let mut frame = serde_json::to_value(chat(text)).unwrap();
		frame["n"] = n.into();
		frame["e"] = line.into();
		frame.to_string()
	}

	#[test]
	fn a_game_taken_up_opens_a_new_line() {
		WIRES.with(|wires| wires.borrow_mut().clear());
		let kept = Kept {
			server: "wss://x".into(),
			code: "ABCDEF".into(),
			key: KEY.into(),
			line: 7,
		};
		assert!(Steady::<Fake>::restored(&kept, "nobody", 5).is_err());
		// Higher than the line it left, whatever the clock says.
		let mut steady = Steady::<Fake>::restored(&kept, ID, 5).unwrap();
		assert_eq!(steady.kept().line, 8);
		assert_eq!(
			Steady::<Fake>::restored(&kept, ID, 99).unwrap().kept().line,
			99
		);
		assert!(steady.take_reset() && !steady.take_reset());
		assert_eq!(steady.standing(), Standing::Rejoining);
		// Said before the seat is back: kept.
		steady.send(&chat("mine"));
		assert_eq!(wires(), 0);
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(wire(0).borrow().sent, [back("ABCDEF", ID, KEY)]);
		// Seated: what the other still says on the old line is void.
		says(&wire(0), LINKED);
		theirs(&wire(0), &numbered(0, "old"));
		theirs(&wire(0), r#"{"resume":9,"e":0}"#);
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(steady.standing(), Standing::Up);
		assert_eq!(wire(0).borrow().sent[1], r#"{"e":8,"resume":0}"#);
		steady.resent = Instant::now() - RESEND_EVERY;
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(wire(0).borrow().sent[2], on_line(8, 0, "mine"));
		// On the new line the other is heard from its start.
		theirs(&wire(0), &on_line(8, 0, "theirs"));
		assert!(
			matches!(steady.poll::<Message>(), Some(Message::Chat { text }) if text == "theirs")
		);
		assert!(!steady.take_reset() && steady.lost.is_none());
	}

	#[test]
	fn the_other_players_new_line_is_taken() {
		let mut steady = linked();
		steady.send(&chat("a"));
		steady.send(&chat("b"));
		theirs(&wire(0), &numbered(0, "one"));
		assert!(steady.poll::<Message>().is_some());
		assert!(!steady.take_reset());
		// They came back from a saved game: the counts start again, and the game is told.
		theirs(&wire(0), r#"{"resume":0,"e":8}"#);
		assert!(steady.poll::<Message>().is_none());
		assert!(steady.take_reset() && !steady.take_reset());
		assert_eq!(
			(steady.kept().line, steady.sent.len(), steady.got),
			(8, 0, 0)
		);
		theirs(&wire(0), &numbered(1, "old"));
		theirs(&wire(0), &on_line(8, 0, "new"));
		assert!(matches!(steady.poll::<Message>(), Some(Message::Chat { text }) if text == "new"));
		assert!(steady.poll::<Message>().is_none());
		steady.send(&chat("c"));
		assert_eq!(wire(0).borrow().sent.last().unwrap(), &on_line(8, 0, "c"));
		// A line cannot go back, and one that changes without end stops the game for nobody.
		theirs(&wire(0), r#"{"resume":0,"e":3}"#);
		assert!(steady.poll::<Message>().is_none());
		assert!(!steady.take_reset());
		for line in 9..9 + u64::from(RENEW_MAX) {
			assert!(steady.lost.is_none());
			theirs(&wire(0), &on_line(line, 0, "again"));
			let _ = steady.poll::<Message>();
		}
		assert!(steady.lost.is_some() && !steady.other_left());
	}

	#[test]
	fn a_link_parked_with_its_saved_game_says_nothing() {
		let mut steady = linked();
		steady.park();
		drop(steady);
		assert_eq!(wire(0).borrow().sent.len(), 1);
	}

	/// A connection that died without a word: the server is asked, and with no answer
	/// this side comes back on a new one.
	#[test]
	fn a_silent_line_is_asked_about_and_left() {
		let second = Duration::from_secs(1);
		let mut steady = linked();
		let said = |index: usize| wire(index).borrow().sent.clone();
		assert!(steady.poll::<Message>().is_none());
		let before = said(0).len();
		// Heard not long ago: nothing is asked.
		steady.quiet(ASK_AFTER - second);
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(said(0).len(), before);
		// Silent: asked once, and the answer settles it.
		steady.quiet(second * 2);
		assert!(steady.poll::<Message>().is_none());
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(said(0)[before..], [THERE.to_string()]);
		says(&wire(0), r#"{"here":true}"#);
		steady.quiet(ANSWER_IN + second);
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(steady.standing(), Standing::Up);
		assert_eq!(wires(), 1);
		// Silent again, and no answer: a new connection asks for the seat.
		steady.quiet(ASK_AFTER + second);
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(said(0).len(), before + 2);
		steady.quiet(ANSWER_IN + second);
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(steady.standing(), Standing::Rejoining);
		assert!(steady.poll::<Message>().is_none());
		assert_eq!(wires(), 2);
		assert_eq!(said(1), [back("ABCDEF", ID, KEY)]);
		assert!(steady.lost.is_none());
	}
}
