//! The desktop's and a phone's connection to the common server: one WebSocket on its own
//! thread (TLS by rustls, with the certificate authorities built in, so every system checks
//! the server the same way). What comes in waits in a channel of a fixed size; `poll` never
//! waits.

use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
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

use crate::steady::{Event, Pipe};

/// A connection to the server. Dropping it closes it.
pub struct Conn {
	events: Receiver<Event>,
	outbox: Sender<String>,
}

impl Conn {
	/// Connects to `address` (checked by `server_parts`) and sends `first`. Never waits: a
	/// failure comes as `Event::Closed`.
	pub fn open(address: String, first: String) -> Conn {
		let (send, events) = sync_channel(UNREAD_MAX);
		let (outbox, texts) = channel();
		std::thread::spawn(move || {
			let why = run(&address, first, &send, &texts);
			let _ = send.send(Event::Closed(why));
		});
		Conn { events, outbox }
	}

	/// Queues a frame; false once the connection ended.
	pub fn send(&self, text: String) -> bool {
		self.outbox.send(text).is_ok()
	}

	pub fn poll(&self) -> Option<Event> {
		match self.events.try_recv() {
			Ok(event) => Some(event),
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
	events: &SyncSender<Event>,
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
	// From here a read waits one tick only, so what there is to send never waits long.
	let ticking = match socket.get_ref() {
		MaybeTlsStream::Plain(stream) => stream.set_read_timeout(Some(TICK)),
		MaybeTlsStream::Rustls(stream) => stream.get_ref().set_read_timeout(Some(TICK)),
		_ => return "the connection ended".into(),
	};
	if ticking.is_err() {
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
		match socket.read() {
			Ok(Frame::Text(text)) => {
				heard = Instant::now();
				match events.try_send(Event::Text(text.as_str().to_string())) {
					Ok(()) => {}
					Err(TrySendError::Full(_)) => return "too many messages unread".into(),
					Err(TrySendError::Disconnected(_)) => return end(&mut socket, texts),
				}
			}
			Ok(Frame::Close(_)) => return "the connection ended".into(),
			Ok(_) => heard = Instant::now(),
			// Nothing came in this tick.
			Err(tungstenite::Error::Io(error))
				if matches!(
					error.kind(),
					std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
				) => {}
			Err(_) => return "the connection ended".into(),
		}
		if heard.elapsed() > QUIET_MAX {
			return "the server stopped answering".into();
		}
	}
}

/// The game let the connection go: what it last said (its goodbye) goes out, then the
/// connection is closed in order, reading until the server ends its side. A socket closed
/// with something unread is reset instead, and what was just sent can be lost with it.
fn end(
	socket: &mut tungstenite::WebSocket<MaybeTlsStream<TcpStream>>,
	texts: &Receiver<String>,
) -> String {
	while let Ok(text) = texts.try_recv() {
		if socket.send(Frame::text(text)).is_err() {
			return String::new();
		}
	}
	let _ = socket.close(None);
	let _ = socket.flush();
	let started = Instant::now();
	while started.elapsed() < CLOSE_TIME {
		match socket.read() {
			Ok(_) => {}
			Err(tungstenite::Error::Io(error))
				if matches!(
					error.kind(),
					std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
				) => {}
			Err(_) => break,
		}
	}
	String::new()
}

#[cfg(test)]
mod tests {
	/// The TLS rules can be built: a provider, protocol versions and the authorities are there.
	#[test]
	fn the_tls_rules_are_complete() {
		let config = super::tls().expect("TLS rules");
		assert!(config.enable_sni);
		assert!(!webpki_roots::TLS_SERVER_ROOTS.is_empty());
	}
}
