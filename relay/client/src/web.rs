//! The browser's side of games with another player. A page can't search the network or open
//! a connection to another machine, so on the local network it talks over a WebSocket to a
//! relay on the page's own server (`/lan`; `web/page/serve.py`), which does both. The page
//! sends `{"host": CODE}` or `{"join": CODE}`, waits for `{"connected": true}` (or
//! `{"error": …}`), then each text frame is one game message. Online it opens the same kind
//! of socket to the common server (`relay/server/`), which gives the host its code.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use web_sys::{MessageEvent, WebSocket};

use std::marker::PhantomData;

use crate::report::Sending;
use crate::steady::{
	APART, Calling, Event, Kept, Listing, Pipe, Standing, Steady, UNREADABLE, WENT_APART,
};
use crate::{Greeting, ONLINE_CODE_LEN, Room, Talk};

/// How many frames may wait unread: with more, the socket is closed instead of filling the
/// memory (online, the game comes back on a new one).
const UNREAD_MAX: usize = 1024;

/// What came in on the socket, and what waits for it to open.
#[derive(Default)]
struct Inbox {
	open: bool,
	texts: VecDeque<String>,
	/// The bytes of `texts`.
	unread: usize,
	closed: Option<String>,
	outbox: Vec<String>,
}

/// A WebSocket to the relay; its handlers live as long as it does.
struct Socket {
	ws: WebSocket,
	inbox: Rc<RefCell<Inbox>>,
	_on_open: Closure<dyn FnMut()>,
	_on_message: Closure<dyn FnMut(MessageEvent)>,
	_on_close: Closure<dyn FnMut()>,
}

impl Socket {
	/// The relay of the page's own server.
	fn relay() -> Result<String, String> {
		let window = web_sys::window().ok_or("no window")?;
		let location = window.location();
		let host = location.host().map_err(|error| format!("{error:?}"))?;
		let secure = location
			.protocol()
			.is_ok_and(|protocol| protocol == "https:");
		Ok(format!(
			"{}://{host}/lan",
			if secure { "wss" } else { "ws" }
		))
	}

	/// Opens a socket to `url` and sends `first` once it is open; `absent` is what to say
	/// when nothing answers there, `gone` when it closes later.
	fn open(
		url: &str,
		first: String,
		absent: &'static str,
		gone: &'static str,
	) -> Result<Socket, String> {
		let ws = WebSocket::new(url).map_err(|_| absent.to_string())?;
		let inbox = Rc::new(RefCell::new(Inbox {
			outbox: vec![first],
			..Inbox::default()
		}));
		let on_open = {
			let (inbox, ws) = (inbox.clone(), ws.clone());
			Closure::<dyn FnMut()>::new(move || {
				let mut inbox = inbox.borrow_mut();
				inbox.open = true;
				for text in inbox.outbox.drain(..) {
					let _ = ws.send_with_str(&text);
				}
			})
		};
		let on_message = {
			let (inbox, ws) = (inbox.clone(), ws.clone());
			Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
				let Some(text) = event.data().as_string() else {
					return;
				};
				let mut inbox = inbox.borrow_mut();
				if inbox.closed.is_some() {
					return;
				}
				inbox.unread += text.len();
				if inbox.texts.len() >= UNREAD_MAX || inbox.unread > crate::UNREAD_BYTES {
					inbox.closed = Some("too many messages unread".into());
					let _ = ws.close();
					return;
				}
				inbox.texts.push_back(text);
			})
		};
		let on_close = {
			let inbox = inbox.clone();
			Closure::<dyn FnMut()>::new(move || {
				let mut inbox = inbox.borrow_mut();
				if inbox.closed.is_none() {
					inbox.closed = Some(if inbox.open { gone } else { absent }.into());
				}
			})
		};
		ws.set_onopen(Some(wasm_bindgen::JsCast::unchecked_ref(on_open.as_ref())));
		ws.set_onmessage(Some(wasm_bindgen::JsCast::unchecked_ref(
			on_message.as_ref(),
		)));
		ws.set_onclose(Some(wasm_bindgen::JsCast::unchecked_ref(on_close.as_ref())));
		Ok(Socket {
			ws,
			inbox,
			_on_open: on_open,
			_on_message: on_message,
			_on_close: on_close,
		})
	}

	fn send(&self, text: String) {
		let mut inbox = self.inbox.borrow_mut();
		if inbox.open {
			let _ = self.ws.send_with_str(&text);
		} else {
			inbox.outbox.push(text);
		}
	}

	fn next(&self) -> Option<String> {
		let mut inbox = self.inbox.borrow_mut();
		let text = inbox.texts.pop_front()?;
		inbox.unread -= text.len();
		Some(text)
	}

	fn closed(&self) -> Option<String> {
		self.inbox.borrow().closed.clone()
	}

	/// Waits for the page's relay to link the other player: the link, an error, or nothing
	/// yet.
	fn meet<M: Talk>(this: &mut Option<Socket>) -> Option<Result<Link<M>, String>> {
		loop {
			let (text, closed) = {
				let socket = this.as_ref()?;
				(socket.next(), socket.closed())
			};
			let Some(text) = text else {
				let closed = closed?;
				this.take();
				return Some(Err(closed));
			};
			match crate::greeting(&text) {
				Some(Greeting::Connected) => {
					let socket = this.take()?;
					return Some(Ok(Link {
						wire: Wire::Relay(socket),
						lost: None,
						said: PhantomData,
					}));
				}
				Some(Greeting::Error(why)) => {
					this.take();
					return Some(Err(why));
				}
				_ => {}
			}
		}
	}
}

impl Drop for Socket {
	fn drop(&mut self) {
		self.ws.set_onopen(None);
		self.ws.set_onmessage(None);
		self.ws.set_onclose(None);
		let _ = self.ws.close();
	}
}

impl Pipe for Socket {
	fn open(address: &str, first: String) -> Result<Socket, String> {
		Socket::open(address, first, NO_SERVER, "the connection ended")
	}

	fn send(&self, text: String) -> bool {
		if self.inbox.borrow().closed.is_some() {
			return false;
		}
		Socket::send(self, text);
		true
	}

	fn poll(&self) -> Option<Event> {
		match self.next() {
			Some(text) => Some(Event::Text(text)),
			None => self.closed().map(Event::Closed),
		}
	}
}

/// The connection to the other player, through the page's relay or the common server.
pub struct Link<M: Talk> {
	wire: Wire,
	said: PhantomData<fn() -> M>,
	/// The connection ended (or a message was unreadable); nothing more comes.
	pub lost: Option<String>,
}

/// What a link's messages travel on.
enum Wire {
	/// The relay of the page's own server, to a player on its local network.
	Relay(Socket),
	/// The common server, which passes each frame to the other player.
	Online(Box<Steady<Socket>>),
}

impl<M: Talk> std::fmt::Debug for Link<M> {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(f, "Link(relay)")
	}
}

impl<M: Talk> Link<M> {
	/// The link of an online game taken up from its save (`kept`), as the player `id`: it
	/// asks the server for its seat back, and opens a new line with the other player.
	pub fn back(kept: &Kept, id: &str) -> Result<Link<M>, String> {
		crate::server_address(&kept.server)?;
		Ok(Link {
			wire: Wire::Online(Box::new(Steady::restored(
				kept,
				id,
				crate::clock::unix_seconds(),
			)?)),
			lost: None,
			said: PhantomData,
		})
	}

	/// What brings this player back to the game after the app closed (online only).
	pub fn kept(&self) -> Option<Kept> {
		match &self.wire {
			Wire::Online(steady) if self.lost.is_none() => Some(steady.kept()),
			_ => None,
		}
	}

	/// True once after one of the two came back from a saved game: what was said before
	/// counts no more, and the two games are compared again.
	pub fn take_reset(&mut self) -> bool {
		match &mut self.wire {
			Wire::Online(steady) => steady.take_reset(),
			_ => false,
		}
	}

	/// The app closes with the game saved: the other player is not told this one left.
	pub fn park(&mut self) {
		if let Wire::Online(steady) = &mut self.wire {
			steady.park();
		}
	}

	/// The two games no longer agree: the other player is told so, which is not leaving.
	/// The link is then let go.
	pub fn apart(&mut self) {
		if self.lost.is_some() {
			return;
		}
		match &mut self.wire {
			Wire::Relay(socket) => socket.send(APART.to_string()),
			Wire::Online(steady) => steady.apart(),
		}
	}

	/// See `Steady::hold`: online only (a game on the local network is not taken up again).
	pub fn hold(&mut self) {
		if let Wire::Online(steady) = &mut self.wire {
			steady.hold();
		}
	}

	pub fn holding(&self) -> bool {
		matches!(&self.wire, Wire::Online(steady) if steady.holding())
	}

	pub fn release(&mut self) {
		if let Wire::Online(steady) = &mut self.wire {
			steady.release();
			self.lost.clone_from(&steady.lost);
		}
	}

	/// Whether the link ended because the other player's game said the two went out of
	/// step: nobody left, and nobody wins.
	pub fn went_apart(&self) -> bool {
		self.lost.as_deref() == Some(WENT_APART)
	}

	/// How the link stands: up, or one of the two players coming back (online only).
	pub fn standing(&self) -> Standing {
		match &self.wire {
			Wire::Relay(_) => Standing::Up,
			Wire::Online(steady) => steady.standing(),
		}
	}

	/// Whether the link ended because the other player left. Online only the server can
	/// tell: any other end there is this side's connection, and nobody's win. Games out of
	/// step are nobody's leaving.
	pub fn other_left(&self) -> bool {
		match &self.wire {
			Wire::Relay(_) => self.lost.is_some() && !self.went_apart(),
			Wire::Online(steady) => steady.other_left(),
		}
	}

	pub fn send(&mut self, message: &M) {
		if self.lost.is_some() {
			return;
		}
		match &mut self.wire {
			Wire::Relay(socket) => {
				socket.send(serde_json::to_string(message).unwrap_or_default());
			}
			Wire::Online(steady) => {
				steady.send(message);
				self.lost.clone_from(&steady.lost);
			}
		}
	}

	pub fn poll(&mut self) -> Option<M> {
		if self.lost.is_some() {
			return None;
		}
		let socket = match &mut self.wire {
			Wire::Relay(socket) => socket,
			Wire::Online(steady) => {
				let message = steady.poll();
				self.lost.clone_from(&steady.lost);
				return message;
			}
		};
		if let Some(text) = socket.next() {
			return match serde_json::from_str::<M>(&text) {
				Ok(message) => Some(message),
				Err(_) => {
					// The other game stopped out of step, the relay's last word (the other
					// player left, a limit met), or something no client says: never its words.
					self.lost = Some(match crate::greeting(&text) {
						_ if text.trim() == APART => WENT_APART.into(),
						Some(Greeting::Error(why)) => why,
						_ => UNREADABLE.into(),
					});
					None
				}
			};
		}
		self.lost = socket.closed();
		None
	}
}

/// What to say when nothing answers at the page's relay, or at the common server.
const NO_RELAY: &str = "no relay here: open the game with serve.py";
const NO_SERVER: &str = "can't reach the server";
/// The relay closes a page's socket when the other player's connection ends.
const LEFT: &str = "the other player left";

/// A hosted game waiting for its guest (the relay answers the code's queries).
pub struct Host<M: Talk> {
	/// The code to give the guest. Online it comes from the server: empty until then.
	pub code: String,
	way: HostWay,
	said: PhantomData<fn() -> M>,
}

enum HostWay {
	/// The page's relay; its socket becomes the guest's link.
	Relay(Option<Socket>),
	/// The common server; its connection becomes the guest's link.
	Online(Calling<Socket>),
}

/// The link of two players the common server linked.
fn online<M: Talk>(
	calling: &mut Calling<Socket>,
	code: &mut String,
) -> Option<Result<Link<M>, String>> {
	Some(calling.poll(code)?.map(|steady| Link {
		wire: Wire::Online(Box::new(steady)),
		lost: None,
		said: PhantomData,
	}))
}

impl<M: Talk> Host<M> {
	pub fn open(entropy: u64) -> Result<Host<M>, String> {
		let code = crate::new_code(entropy);
		let socket = Socket::open(
			&Socket::relay()?,
			serde_json::json!({ "host": code }).to_string(),
			NO_RELAY,
			LEFT,
		)?;
		Ok(Host {
			code,
			way: HostWay::Relay(Some(socket)),
			said: PhantomData,
		})
	}

	/// Hosts on the common server at `address`, as the player `id` (`player_id`).
	pub fn online(address: &str, id: &str, room: &Room) -> Result<Host<M>, String> {
		let address = crate::server_address(address)?;
		Ok(Host {
			code: String::new(),
			way: HostWay::Online(Calling::open(&address, None, id, room)?),
			said: PhantomData,
		})
	}

	pub fn poll(&mut self) -> Option<Result<Link<M>, String>> {
		match &mut self.way {
			HostWay::Relay(socket) => Socket::meet(socket),
			HostWay::Online(calling) => online(calling, &mut self.code),
		}
	}

	/// Waits for another guest after one was turned away: the socket became that guest's
	/// link, so the game is hosted again on a new one (online, with a new code).
	pub fn rearm(&mut self) -> Result<(), String> {
		match &mut self.way {
			HostWay::Relay(socket) if socket.is_none() => {
				*socket = Some(Socket::open(
					&Socket::relay()?,
					serde_json::json!({ "host": self.code }).to_string(),
					NO_RELAY,
					LEFT,
				)?);
			}
			HostWay::Online(calling) if calling.done() => {
				self.code.clear();
				calling.again()?;
			}
			_ => {}
		}
		Ok(())
	}
}

/// A bug report on its way to the common server.
pub struct Report(Sending<Socket>);

impl Report {
	/// Sends these files (`REPORT_MAX` bytes in all at most) to the server at `address`.
	pub fn send(address: &str, files: &[crate::ReportFile]) -> Result<Report, String> {
		let address = crate::server_address(address)?;
		Ok(Report(Sending::open(&address, files)?))
	}

	/// Whether the server kept it, or nothing yet.
	pub fn poll(&mut self) -> Option<Result<(), String>> {
		self.0.poll()
	}
}

/// The open rooms of the common server, asked once.
pub struct Rooms(Listing<Socket>);

impl Rooms {
	/// Asks the server at `address` for its open rooms.
	pub fn ask(address: &str) -> Result<Rooms, String> {
		let address = crate::server_address(address)?;
		Ok(Rooms(Listing::open(&address)?))
	}

	/// The rooms, an error, or nothing yet.
	pub fn poll(&mut self) -> Option<Result<Vec<crate::RoomRow>, String>> {
		self.0.poll()
	}
}

/// A guest looking for a code (the relay asks the network).
pub struct Join<M: Talk> {
	pub code: String,
	way: HostWay,
	said: PhantomData<fn() -> M>,
}

impl<M: Talk> Join<M> {
	pub fn start(code: &str) -> Result<Join<M>, String> {
		let socket = Socket::open(
			&Socket::relay()?,
			serde_json::json!({ "join": code }).to_string(),
			NO_RELAY,
			LEFT,
		)?;
		Ok(Join {
			code: code.to_string(),
			way: HostWay::Relay(Some(socket)),
			said: PhantomData,
		})
	}

	/// Joins the game `code` on the common server at `address`, as the player `id`, with
	/// the room's password (empty: none).
	pub fn online(address: &str, code: &str, id: &str, pass: &str) -> Result<Join<M>, String> {
		let address = crate::server_address(address)?;
		if code.len() != ONLINE_CODE_LEN || crate::clean_code(code, ONLINE_CODE_LEN) != code {
			return Err("a code is six letters".into());
		}
		Ok(Join {
			code: code.to_string(),
			way: HostWay::Online(Calling::open(
				&address,
				Some(code),
				id,
				&Room {
					name: String::new(),
					pass: pass.to_string(),
				},
			)?),
			said: PhantomData,
		})
	}

	pub fn poll(&mut self) -> Option<Result<Link<M>, String>> {
		match &mut self.way {
			HostWay::Relay(socket) => Socket::meet(socket),
			// A guest is given no code: what the server would call one is dropped.
			HostWay::Online(calling) => online(calling, &mut String::new()),
		}
	}
}
