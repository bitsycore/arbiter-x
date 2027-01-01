//! The desktop's and a phone's connection to the common server: one WebSocket on its own
//! thread (TLS by rustls, with the certificate authorities built in, so every system checks
//! the server the same way). What comes in waits in a channel of a fixed size; `poll` never
//! waits.

use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{
	Receiver, Sender, SyncSender, TryRecvError, TrySendError, channel, sync_channel,
};
use std::time::{Duration, Instant};

use tungstenite::protocol::WebSocketConfig;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Connector, Message as Frame};

/// How long the server has to take the connection, then to finish TLS and the handshake.
const CONNECT_TIME: Duration = Duration::from_secs(8);
const HANDSHAKE_TIME: Duration = Duration::from_secs(10);
/// How long the thread waits for a frame before it looks at what there is to send.
const TICK: Duration = Duration::from_millis(15);
/// A ping this often keeps the connection open (the server closes a silent one), and tells
/// soon that it is cut.
const PING_EVERY: Duration = Duration::from_secs(10);
/// A server not heard for this long (it answers every ping) is gone.
const QUIET_MAX: Duration = Duration::from_secs(35);
/// How long a connection let go waits for the server to close its side.
const CLOSE_TIME: Duration = Duration::from_secs(2);
/// The longest frame read, in bytes (a game's setup takes a few KB): a longer one ends the
/// connection instead of filling the memory.
const FRAME_MAX: usize = 1 << 20;
/// How many frames may wait unread (the server passes a player's at a limited rate, and the
/// game reads them every frame): with more, the connection is left instead of filling the
/// memory, and the game comes back on a new one.
const UNREAD_MAX: usize = 1024;

use crate::UNREAD_BYTES;
use crate::steady::{Event, Pipe};

type Socket = tungstenite::WebSocket<MaybeTlsStream<TcpStream>>;

/// A connection to the server. Dropping it closes it.
pub struct Conn {
	events: Receiver<Event>,
	/// The bytes of the frames waiting in `events`.
	unread: Arc<AtomicUsize>,
	outbox: Sender<String>,
}

impl Conn {
	/// Connects to `address` (checked by `server_parts`) and sends `first`. Never waits: a
	/// failure comes as `Event::Closed`.
	pub fn open(address: String, first: String) -> Conn {
		let (send, events) = sync_channel(UNREAD_MAX);
		let (outbox, texts) = channel();
		let unread = Arc::new(AtomicUsize::new(0));
		let waiting = unread.clone();
		std::thread::spawn(move || {
			let why = run(&address, first, (&send, &waiting), &texts);
			let _ = send.send(Event::Closed(why));
		});
		Conn {
			events,
			unread,
			outbox,
		}
	}

	/// Queues a frame; false once the connection ended.
	pub fn send(&self, text: String) -> bool {
		self.outbox.send(text).is_ok()
	}

	pub fn poll(&self) -> Option<Event> {
		match self.events.try_recv() {
			Ok(event) => {
				if let Event::Text(text) = &event {
					self.unread.fetch_sub(text.len(), Ordering::Relaxed);
				}
				Some(event)
			}
			Err(TryRecvError::Empty) => None,
			Err(TryRecvError::Disconnected) => Some(Event::Closed("the connection ended".into())),
		}
	}
}

impl Pipe for Conn {
	fn open(address: &str, first: String) -> Result<Conn, String> {
		Ok(Conn::open(address.to_string(), first))
	}

	fn send(&self, text: String) -> bool {
		Conn::send(self, text)
	}

	fn poll(&self) -> Option<Event> {
		Conn::poll(self)
	}
}

/// The rules of a TLS connection: the usual certificate authorities, nothing turned off.
fn tls() -> Result<Arc<rustls::ClientConfig>, String> {
	let roots = rustls::RootCertStore {
		roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
	};
	// ring: it builds wherever this client goes (a phone too) with a C compiler alone.
	#[allow(deprecated)]
	let provider = Arc::new(rustls::crypto::ring::default_provider());
	let config = rustls::ClientConfig::builder_with_provider(provider)
		.with_safe_default_protocol_versions()
		.map_err(|error| error.to_string())?
		.with_root_certificates(roots)
		.with_no_client_auth();
	Ok(Arc::new(config))
}

/// The connection's life; returns why it ended.
fn run(
	address: &str,
	first: String,
	(events, unread): (&SyncSender<Event>, &AtomicUsize),
	texts: &Receiver<String>,
) -> String {
	let server = match crate::server_parts(address) {
		Ok(server) => server,
		Err(why) => return why.to_string(),
	};
	let Ok(found) = (server.host.as_str(), server.port).to_socket_addrs() else {
		return "can't find the server (are you online?)".into();
	};
	let Some(stream) = found
		.take(4)
		.find_map(|found| TcpStream::connect_timeout(&found, CONNECT_TIME).ok())
	else {
		return "can't reach the server".into();
	};
	let _ = stream.set_nodelay(true);
	let _ = stream.set_read_timeout(Some(HANDSHAKE_TIME));
	let _ = stream.set_write_timeout(Some(HANDSHAKE_TIME));
	let connector = if server.secure {
		match tls() {
			Ok(config) => Connector::Rustls(config),
			Err(why) => return why,
		}
	} else {
		Connector::Plain
	};
	let config = WebSocketConfig::default()
		.max_message_size(Some(FRAME_MAX))
		.max_frame_size(Some(FRAME_MAX));
	let Ok((mut socket, _)) =
		tungstenite::client_tls_with_config(address, stream, Some(config), Some(connector))
	else {
		return "this address did not answer as a game server".into();
	};
	if socket.send(Frame::text(first)).is_err() {
		return "the connection ended".into();
	}
	// From here a wait lasts one tick only, so what there is to send never waits long.
	if tcp(&socket).is_none_or(|stream| stream.set_read_timeout(Some(TICK)).is_err()) {
		return "the connection ended".into();
	}
	let (mut pinged, mut heard) = (Instant::now(), Instant::now());
	loop {
		loop {
			match texts.try_recv() {
				Ok(text) => {
					if socket.send(Frame::text(text)).is_err() {
						return "the connection ended".into();
					}
				}
				Err(TryRecvError::Empty) => break,
				Err(TryRecvError::Disconnected) => return end(&mut socket, texts),
			}
		}
		if pinged.elapsed() >= PING_EVERY {
			pinged = Instant::now();
			if socket.send(Frame::Ping(Vec::new().into())).is_err() {
				return "the connection ended".into();
			}
		}
		match next(&mut socket) {
			Ok(Some(Frame::Text(text))) => {
				heard = Instant::now();
				let size = text.as_str().len();
				if unread.fetch_add(size, Ordering::Relaxed) + size > UNREAD_BYTES {
					return "too many messages unread".into();
				}
				match events.try_send(Event::Text(text.as_str().to_string())) {
					Ok(()) => {}
					Err(TrySendError::Full(_)) => return "too many messages unread".into(),
					Err(TrySendError::Disconnected(_)) => return end(&mut socket, texts),
				}
			}
			Ok(Some(Frame::Close(_))) | Err(_) => return "the connection ended".into(),
			Ok(Some(_)) => heard = Instant::now(),
			// Nothing came in this tick.
			Ok(None) => {}
		}
		if heard.elapsed() > QUIET_MAX {
			return "the server stopped answering".into();
		}
	}
}

/// The connection under the WebSocket.
fn tcp(socket: &Socket) -> Option<&TcpStream> {
	match socket.get_ref() {
		MaybeTlsStream::Plain(stream) => Some(stream),
		MaybeTlsStream::Rustls(stream) => Some(stream.get_ref()),
		_ => None,
	}
}

/// The next frame, or `None` when none is whole after one tick.
///
/// The wait is a peek, which takes nothing, and the read itself never waits: on a busy
/// Windows a read that runs out of time may fail with another error than a timeout
/// (`ERROR_IO_PENDING`), which would pass for a cut connection.
fn next(socket: &mut Socket) -> Result<Option<Frame>, tungstenite::Error> {
	let waits = |socket: &Socket, waits: bool| match tcp(socket) {
		Some(stream) => stream.set_nonblocking(!waits),
		None => Err(std::io::ErrorKind::NotConnected.into()),
	};
	waits(socket, false)?;
	let read = socket.read();
	waits(socket, true)?;
	match read {
		Ok(frame) => Ok(Some(frame)),
		Err(tungstenite::Error::Io(error)) if error.kind() == std::io::ErrorKind::WouldBlock => {
			// Whatever ended the wait, the next read says what there is.
			if let Some(stream) = tcp(socket) {
				let _ = stream.peek(&mut [0]);
			}
			Ok(None)
		}
		Err(error) => Err(error),
	}
}

/// The game let the connection go: what it last said (its goodbye) goes out, then the
/// connection is closed in order, reading until the server ends its side. A socket closed
/// with something unread is reset instead, and what was just sent can be lost with it.
fn end(socket: &mut Socket, texts: &Receiver<String>) -> String {
	while let Ok(text) = texts.try_recv() {
		if socket.send(Frame::text(text)).is_err() {
			return String::new();
		}
	}
	let _ = socket.close(None);
	let _ = socket.flush();
	let started = Instant::now();
	while started.elapsed() < CLOSE_TIME && next(socket).is_ok() {}
	String::new()
}

#[cfg(test)]
mod tests {
	use std::io::Write;
	use std::net::{TcpListener, TcpStream};

	use tungstenite::Message as Frame;
	use tungstenite::protocol::Role;
	use tungstenite::stream::MaybeTlsStream;

	/// A quiet line gives nothing and stays open; frames that come together are all read,
	/// and one that comes in two parts is read once whole.
	#[test]
	fn a_wait_cuts_no_connection_and_loses_no_frame() {
		let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
		let near = TcpStream::connect(listener.local_addr().expect("its address")).expect("open");
		let (mut far, _) = listener.accept().expect("the other end");
		near.set_read_timeout(Some(super::TICK)).expect("a tick");
		let mut socket =
			super::Socket::from_raw_socket(MaybeTlsStream::Plain(near), Role::Client, None);
		for _ in 0..5 {
			assert!(super::next(&mut socket).expect("open").is_none());
		}
		let heard = |socket: &mut super::Socket| loop {
			if let Some(frame) = super::next(socket).expect("open") {
				return frame;
			}
		};
		far.write_all(b"\x81\x01a\x81\x01b\x81\x02c").expect("sent");
		assert_eq!(heard(&mut socket), Frame::text("a"));
		assert_eq!(heard(&mut socket), Frame::text("b"));
		assert!(super::next(&mut socket).expect("open").is_none());
		far.write_all(b"d").expect("sent");
		assert_eq!(heard(&mut socket), Frame::text("cd"));
		drop(far);
		while let Ok(frame) = super::next(&mut socket) {
			assert!(frame.is_none());
		}
	}

	/// The TLS rules can be built: a provider, protocol versions and the authorities are there.
	#[test]
	fn the_tls_rules_are_complete() {
		let config = super::tls().expect("TLS rules");
		assert!(config.enable_sni);
		assert!(!webpki_roots::TLS_SERVER_ROOTS.is_empty());
	}

	/// A server that sends large frames to a game that reads none is left at the bytes allowed,
	/// long before there are many frames; what came before is still read.
	#[test]
	fn large_frames_unread_end_the_connection() {
		use super::{Conn, Event, Frame, UNREAD_BYTES};

		let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
		let address = format!("ws://localhost:{}/", listener.local_addr().unwrap().port());
		let server = std::thread::spawn(move || {
			let mut socket = tungstenite::accept(listener.accept().unwrap().0).unwrap();
			let large = "x".repeat(UNREAD_BYTES / 8);
			let mut sent = 0;
			while sent < 1000 && socket.send(Frame::text(large.as_str())).is_ok() {
				sent += 1;
			}
			sent
		});
		let conn = Conn::open(address, "hello".into());
		assert!(server.join().unwrap() < 1000);
		let mut read = 0;
		let why = loop {
			match conn.poll() {
				Some(Event::Text(text)) => read += text.len(),
				Some(Event::Closed(why)) => break why,
				None => std::thread::sleep(std::time::Duration::from_millis(5)),
			}
		};
		assert_eq!(why, "too many messages unread");
		assert_eq!(read, UNREAD_BYTES);
	}
}
