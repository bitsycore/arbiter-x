//! The desktop's side of games with another player: on the local network, UDP code queries
//! and one TCP link; online, one connection to the common server (`online.rs`).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::mpsc::{Receiver, TryRecvError, sync_channel};
use std::time::Duration;

use std::marker::PhantomData;

use crate::clock::Instant;
use crate::conn::Conn;
use crate::report::Sending;
use crate::steady::{APART, Calling, Kept, Listing, Standing, Steady, UNREADABLE, WENT_APART};
use crate::{ONLINE_CODE_LEN, Room, Talk};

/// How often a guest asks again.
const ASK_EVERY: Duration = Duration::from_millis(400);

/// The longest message line read, in bytes: a game's setup (two decks) takes a few KB, a choice
/// far less; a longer line ends the link instead of filling the memory.
const LINE_MAX: usize = 1 << 20;

/// How many messages may wait unread, each of `LINE_MAX` bytes at most. Past that the reader
/// takes no more from the other player until some are read, so a flood fills no memory.
const UNREAD_MAX: usize = 16;

/// How long a message may wait for a player who takes none: the link ends then. A send is made
/// where the game is drawn, and what is sent is small: it waits only once much was left unread.
const SEND_TIME: Duration = Duration::from_secs(3);

fn ask<M: Talk>(code: &str) -> String {
	format!("AXTABLE FIND {} {code}", M::VERSION)
}

fn answer<M: Talk>(code: &str, port: u16) -> String {
	format!("AXTABLE HERE {} {code} {port}", M::VERSION)
}

/// The connection to the other player. A thread reads what comes into a channel; `poll` hands
/// it over without waiting.
pub struct Link<M: Talk> {
	wire: Wire<M>,
	/// The connection ended (or a message was unreadable); nothing more comes.
	pub lost: Option<String>,
}

/// What a link's messages travel on.
enum Wire<M> {
	/// One TCP connection to the other player, a message per line.
	Tcp {
		stream: TcpStream,
		incoming: Receiver<Result<M, String>>,
	},
	/// The common server, which passes each frame to the other player.
	Online(Box<Steady<Conn>>),
}

impl<M: Talk> std::fmt::Debug for Link<M> {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match &self.wire {
			Wire::Tcp { stream, .. } => write!(f, "Link({:?})", stream.peer_addr().ok()),
			Wire::Online(_) => write!(f, "Link(online)"),
		}
	}
}

impl<M: Talk> Link<M> {
	fn new(stream: TcpStream) -> Result<Link<M>, String> {
		stream
			.set_nonblocking(false)
			.and_then(|()| stream.set_nodelay(true))
			.and_then(|()| stream.set_write_timeout(Some(SEND_TIME)))
			.map_err(|error| error.to_string())?;
		let reader = stream.try_clone().map_err(|error| error.to_string())?;
		let (send, incoming) = sync_channel(UNREAD_MAX);
		std::thread::spawn(move || {
			let mut reader = BufReader::new(reader);
			loop {
				let mut line = Vec::new();
				// One byte more than allowed tells a line that is too long.
				let read = (&mut reader)
					.take(LINE_MAX as u64 + 1)
					.read_until(b'\n', &mut line);
				let message = match read {
					Ok(0) => break,
					Ok(_) if line.len() > LINE_MAX => Err("a message too long".to_string()),
					Ok(_) => match std::str::from_utf8(&line) {
						Ok(text) if text.trim().is_empty() => continue,
						Ok(text) if text.trim() == APART => Err(WENT_APART.to_string()),
						// Nothing of what they wrote is kept as why the link ended.
						Ok(text) => {
							serde_json::from_str::<M>(text).map_err(|_| UNREADABLE.to_string())
						}
						Err(_) => Err(UNREADABLE.to_string()),
					},
					Err(error) => Err(error.to_string()),
				};
				let stop = message.is_err();
				if send.send(message).is_err() || stop {
					return;
				}
			}
			let _ = send.send(Err("the other player left".into()));
		});
		Ok(Link {
			wire: Wire::Tcp { stream, incoming },
			lost: None,
		})
	}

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
			Wire::Tcp { stream, .. } => {
				let _ = stream.write_all(format!("{APART}\n").as_bytes());
			}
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
			Wire::Tcp { .. } => Standing::Up,
			Wire::Online(steady) => steady.standing(),
		}
	}

	/// Whether the link ended because the other player left. Online only the server can
	/// tell: any other end there is this side's connection, and nobody's win. Games out of
	/// step are nobody's leaving.
	pub fn other_left(&self) -> bool {
		match &self.wire {
			Wire::Tcp { .. } => self.lost.is_some() && !self.went_apart(),
			Wire::Online(steady) => steady.other_left(),
		}
	}

	/// Sends a message; a failure marks the link lost (online: starts coming back).
	pub fn send(&mut self, message: &M) {
		if self.lost.is_some() {
			return;
		}
		match &mut self.wire {
			Wire::Tcp { stream, .. } => {
				let mut line = serde_json::to_string(message).unwrap_or_default();
				line.push('\n');
				if let Err(error) = stream.write_all(line.as_bytes()) {
					self.lost = Some(error.to_string());
				}
			}
			Wire::Online(steady) => {
				steady.send(message);
				self.lost.clone_from(&steady.lost);
			}
		}
	}

	/// Cuts this side's connection as a network would (tests; online only).
	#[cfg(any(test, feature = "testing"))]
	pub fn cut(&mut self) {
		if let Wire::Online(steady) = &mut self.wire {
			steady.cut();
		}
	}

	/// Sends `text` as it is (tests: what no client would send).
	#[cfg(any(test, feature = "testing"))]
	pub fn send_raw(&mut self, text: &str) {
		match &mut self.wire {
			Wire::Tcp { stream, .. } => {
				let _ = stream.write_all(text.as_bytes());
			}
			Wire::Online(steady) => steady.send_raw(text),
		}
	}

	/// The next message, if one came.
	pub fn poll(&mut self) -> Option<M> {
		if self.lost.is_some() {
			return None;
		}
		match &mut self.wire {
			Wire::Tcp { incoming, .. } => match incoming.try_recv() {
				Ok(Ok(message)) => Some(message),
				Ok(Err(reason)) => {
					self.lost = Some(reason);
					None
				}
				Err(TryRecvError::Empty) => None,
				Err(TryRecvError::Disconnected) => {
					self.lost = Some("the other player left".into());
					None
				}
			},
			Wire::Online(steady) => {
				let message = steady.poll();
				self.lost.clone_from(&steady.lost);
				message
			}
		}
	}
}

impl<M: Talk> Drop for Link<M> {
	fn drop(&mut self) {
		if let Wire::Tcp { stream, .. } = &self.wire {
			let _ = stream.shutdown(std::net::Shutdown::Both);
		}
	}
}

/// Waits for the server to link the other player: the link, an error, or nothing yet. The
/// code the server gives a host goes into `code`.
fn meet<M: Talk>(
	calling: &mut Calling<Conn>,
	code: &mut String,
) -> Option<Result<Link<M>, String>> {
	Some(calling.poll(code)?.map(|steady| Link {
		wire: Wire::Online(Box::new(steady)),
		lost: None,
	}))
}

/// A hosted game waiting for its guest.
pub struct Host<M: Talk> {
	/// The code to give the guest. Online it comes from the server: empty until then.
	pub code: String,
	way: HostWay,
	said: PhantomData<fn() -> M>,
}

enum HostWay {
	/// Answers code queries and accepts the connection.
	Lan {
		udp: UdpSocket,
		listener: TcpListener,
	},
	/// Waits on the server; its connection becomes the guest's link.
	Online(Calling<Conn>),
}

impl<M: Talk> Host<M> {
	/// Hosts on the common server at `address`, as the player `id` (`player_id`).
	pub fn online(address: &str, id: &str, room: &Room) -> Result<Host<M>, String> {
		let address = crate::server_address(address)?;
		Ok(Host {
			code: String::new(),
			way: HostWay::Online(Calling::open(&address, None, id, room)?),
			said: PhantomData,
		})
	}

	pub fn open(entropy: u64) -> Result<Host<M>, String> {
		let code = crate::new_code(entropy);
		let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0))
			.map_err(|error| format!("can't open a game port: {error}"))?;
		listener
			.set_nonblocking(true)
			.map_err(|error| error.to_string())?;
		let udp = M::PORTS
			.iter()
			.find_map(|port| UdpSocket::bind((Ipv4Addr::UNSPECIFIED, *port)).ok())
			.ok_or("every code port is in use (another game is hosted here)")?;
		udp.set_nonblocking(true)
			.map_err(|error| error.to_string())?;
		Ok(Host {
			code,
			way: HostWay::Lan { udp, listener },
			said: PhantomData,
		})
	}

	/// Answers queries for this code; the guest's link once it connected.
	pub fn poll(&mut self) -> Option<Result<Link<M>, String>> {
		let (udp, listener) = match &mut self.way {
			HostWay::Lan { udp, listener } => (udp, listener),
			HostWay::Online(calling) => return meet(calling, &mut self.code),
		};
		let port = listener.local_addr().map_or(0, |address| address.port());
		let mut buffer = [0u8; 256];
		while let Ok((size, from)) = udp.recv_from(&mut buffer) {
			if buffer[..size] == *ask::<M>(&self.code).as_bytes() {
				let _ = udp.send_to(answer::<M>(&self.code, port).as_bytes(), from);
			}
		}
		match listener.accept() {
			Ok((stream, _)) => Some(Link::new(stream)),
			Err(_) => None,
		}
	}

	/// Waits for another guest after one was turned away. On the local network the port
	/// stays open: nothing to do. Online the connection became that guest's link, so the game
	/// is hosted again, with a new code.
	pub fn rearm(&mut self) -> Result<(), String> {
		if let HostWay::Online(calling) = &mut self.way
			&& calling.done()
		{
			self.code.clear();
			calling.again()?;
		}
		Ok(())
	}
}

/// A bug report on its way to the common server.
pub struct Report(Sending<Conn>);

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
pub struct Rooms(Listing<Conn>);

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

/// A guest looking for a code.
pub struct Join<M: Talk> {
	pub code: String,
	way: JoinWay,
	said: PhantomData<fn() -> M>,
}

enum JoinWay {
	Lan {
		udp: UdpSocket,
		targets: Vec<SocketAddr>,
		asked: Option<Instant>,
	},
	Online(Calling<Conn>),
}

impl<M: Talk> Join<M> {
	/// Joins the game `code` on the common server at `address`, as the player `id`, with
	/// the room's password (empty: none).
	pub fn online(address: &str, code: &str, id: &str, pass: &str) -> Result<Join<M>, String> {
		let address = crate::server_address(address)?;
		if code.len() != ONLINE_CODE_LEN || crate::clean_code(code, ONLINE_CODE_LEN) != code {
			return Err("a code is six letters".into());
		}
		Ok(Join {
			code: code.to_string(),
			way: JoinWay::Online(Calling::open(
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

	pub fn start(code: &str) -> Result<Join<M>, String> {
		let udp = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
			.map_err(|error| format!("can't search the network: {error}"))?;
		udp.set_nonblocking(true)
			.and_then(|()| udp.set_broadcast(true))
			.map_err(|error| error.to_string())?;
		let mut hosts = vec![Ipv4Addr::BROADCAST, Ipv4Addr::LOCALHOST];
		// The broadcast address of this machine's main network (Windows sends 255.255.255.255
		// on one adapter only, which may be a virtual one).
		if let Some(own) = own_address() {
			let [a, b, c, _] = own.octets();
			hosts.push(Ipv4Addr::new(a, b, c, 255));
		}
		let targets = hosts
			.iter()
			.flat_map(|host| M::PORTS.iter().map(|port| SocketAddr::from((*host, *port))))
			.collect();
		Ok(Join {
			code: code.to_string(),
			way: JoinWay::Lan {
				udp,
				targets,
				asked: None,
			},
			said: PhantomData,
		})
	}

	/// Asks again now and then; the link once a host answered and the connection is made.
	pub fn poll(&mut self) -> Option<Result<Link<M>, String>> {
		let (udp, targets, asked) = match &mut self.way {
			JoinWay::Lan {
				udp,
				targets,
				asked,
			} => (udp, targets, asked),
			// A guest is given no code: what the server would call one is dropped.
			JoinWay::Online(calling) => return meet(calling, &mut String::new()),
		};
		if asked.is_none_or(|asked| asked.elapsed() >= ASK_EVERY) {
			for target in targets.iter() {
				let _ = udp.send_to(ask::<M>(&self.code).as_bytes(), target);
			}
			*asked = Some(Instant::now());
		}
		let mut buffer = [0u8; 256];
		while let Ok((size, from)) = udp.recv_from(&mut buffer) {
			let text = String::from_utf8_lossy(&buffer[..size]);
			let prefix = format!("AXTABLE HERE {} {} ", M::VERSION, self.code);
			let Some(port) = text
				.strip_prefix(&prefix)
				.and_then(|port| port.parse::<u16>().ok())
			else {
				continue;
			};
			let address = SocketAddr::new(from.ip(), port);
			return Some(
				TcpStream::connect_timeout(&address, Duration::from_secs(2))
					.map_err(|error| format!("found the game but can't join it: {error}"))
					.and_then(Link::new),
			);
		}
		None
	}
}

/// This machine's address on its main network: the one a route to the internet would use
/// (nothing is sent).
fn own_address() -> Option<Ipv4Addr> {
	let probe = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
	probe.connect((Ipv4Addr::new(192, 168, 255, 255), 9)).ok()?;
	match probe.local_addr().ok()?.ip() {
		std::net::IpAddr::V4(own) if !own.is_unspecified() && !own.is_loopback() => Some(own),
		_ => None,
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::said::Message;
	use crate::{CODE_LEN, clean_code, new_code};

	type Link = super::Link<Message>;
	type Host = super::Host<Message>;
	type Join = super::Join<Message>;

	/// A number that differs from run to run.
	fn entropy() -> u64 {
		u64::from(crate::clock::unix_seconds() as u32) ^ (u64::from(std::process::id()) << 32)
	}

	/// A line longer than `LINE_MAX` ends the link (its reader stops), whatever comes after.
	#[test]
	fn a_line_too_long_ends_the_link() {
		let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
		let port = listener.local_addr().unwrap().port();
		let mut other = TcpStream::connect(("127.0.0.1", port)).unwrap();
		let (stream, _) = listener.accept().unwrap();
		let mut link = Link::new(stream).unwrap();
		let writer = std::thread::spawn(move || {
			let chunk = vec![b'x'; 64 << 10];
			let mut sent = 0;
			while sent <= LINE_MAX {
				if other.write_all(&chunk).is_err() {
					break;
				}
				sent += chunk.len();
			}
			other
		});
		let started = std::time::Instant::now();
		while link.lost.is_none() {
			assert!(link.poll().is_none());
			assert!(started.elapsed() < Duration::from_secs(10), "never ended");
			std::thread::sleep(Duration::from_millis(5));
		}
		assert_eq!(link.lost.as_deref(), Some("a message too long"));
		drop(writer.join());
	}

	/// What ends a link on the local network is said in fixed words, never the other
	/// player's; games out of step are told apart from leaving.
	#[test]
	fn an_unreadable_line_and_games_apart_end_the_link_in_our_words() {
		let pair = || {
			let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
			let port = listener.local_addr().unwrap().port();
			let other = TcpStream::connect(("127.0.0.1", port)).unwrap();
			let (stream, _) = listener.accept().unwrap();
			(Link::new(stream).unwrap(), Link::new(other).unwrap())
		};
		let lost = |link: &mut Link| {
			let started = std::time::Instant::now();
			while link.lost.is_none() {
				assert!(link.poll().is_none());
				assert!(started.elapsed() < Duration::from_secs(10), "never ended");
				std::thread::sleep(Duration::from_millis(5));
			}
			link.lost.clone().unwrap_or_default()
		};
		let (mut link, mut other) = pair();
		other.send_raw("{\"say\":\"chat\",\"text\":[\"<their words>\"]}\n");
		assert_eq!(lost(&mut link), UNREADABLE);
		assert!(link.other_left() && !link.went_apart());
		let (mut link, mut other) = pair();
		other.apart();
		drop(other);
		assert_eq!(lost(&mut link), WENT_APART);
		assert!(link.went_apart() && !link.other_left());
	}

	#[test]
	fn codes_use_the_code_letters() {
		let code = new_code(17);
		assert_eq!(code.len(), CODE_LEN);
		assert_eq!(clean_code(&code.to_lowercase(), CODE_LEN), code);
		assert_ne!(new_code(17), new_code(18));
		assert_eq!(clean_code("ab-c0 de f", CODE_LEN), "ABCDE");
		assert_eq!(clean_code("ab-c0 de f", ONLINE_CODE_LEN), "ABCDEF");
	}

	#[test]
	fn a_guest_finds_the_host_by_its_code() {
		let mut host = Host::open(entropy()).expect("host");
		let mut join = Join::start(&host.code).expect("join");
		let started = std::time::Instant::now();
		let (mut guest, mut hosted) = (None, None);
		while (guest.is_none() || hosted.is_none()) && started.elapsed() < Duration::from_secs(5) {
			if guest.is_none() {
				guest = join.poll().map(|link| link.expect("guest link"));
			}
			if hosted.is_none() {
				hosted = host.poll().map(|link| link.expect("host link"));
			}
			std::thread::sleep(Duration::from_millis(10));
		}
		let (mut guest, mut hosted) = (guest.expect("found"), hosted.expect("accepted"));
		guest.send(&Message::Pick { first: 1 });
		let started = std::time::Instant::now();
		let message = loop {
			if let Some(message) = hosted.poll() {
				break message;
			}
			assert!(started.elapsed() < Duration::from_secs(5), "no message");
			std::thread::sleep(Duration::from_millis(5));
		};
		assert!(matches!(message, Message::Pick { first: 1 }));
		drop(guest);
		let started = std::time::Instant::now();
		while hosted.lost.is_none() && started.elapsed() < Duration::from_secs(5) {
			hosted.poll();
			std::thread::sleep(Duration::from_millis(5));
		}
		assert!(hosted.lost.is_some());
	}

	const HOST_ID: &str = "000102030405060708090a0b0c0d0e0f";
	const GUEST_ID: &str = "f0e0d0c0b0a090807060504030201000";

	/// Polls until `step` gives something.
	fn until<T>(what: &str, mut step: impl FnMut() -> Option<T>) -> T {
		let started = std::time::Instant::now();
		loop {
			if let Some(found) = step() {
				return found;
			}
			assert!(started.elapsed() < Duration::from_secs(10), "{what}");
			std::thread::sleep(Duration::from_millis(5));
		}
	}

	/// Two clients meet on the common server by the code it gives the host, talk both ways,
	/// go on after a cut with nothing lost, and one sees the other leave for good.
	#[test]
	fn two_clients_meet_on_the_common_server() {
		let address = crate::test_server_with(arbiter_x_relay_server::Limits {
			away_time: Duration::from_secs(2),
			..arbiter_x_relay_server::Limits::default()
		});
		let chat = |text: &str| Message::Chat { text: text.into() };
		let mut host = Host::online(&address, HOST_ID, &Default::default()).expect("host");
		assert!(host.code.is_empty());
		until("no code", || {
			assert!(host.poll().is_none());
			(!host.code.is_empty()).then_some(())
		});
		assert_eq!(host.code.len(), ONLINE_CODE_LEN);
		let mut join = Join::online(&address, &host.code, GUEST_ID, "").expect("join");
		let mut guest = until("not joined", || join.poll()).expect("guest link");
		let mut hosted = until("no guest", || host.poll()).expect("host link");
		guest.send(&Message::Pick { first: 1 });
		assert!(matches!(wait(&mut hosted), Message::Pick { first: 1 }));
		hosted.send(&Message::Chat {
			text: "hello".into(),
		});
		assert!(matches!(wait(&mut guest), Message::Chat { text } if text == "hello"));
		// The guest's connection is cut: the host is told and waits, and the guest comes
		// back by itself. What both said meanwhile arrives, once and in order.
		guest.cut();
		assert_eq!(guest.standing(), Standing::Rejoining);
		until("the cut unseen", || {
			hosted.poll();
			(hosted.standing() == Standing::Away).then_some(())
		});
		hosted.send(&chat("one"));
		hosted.send(&chat("two"));
		guest.send(&chat("from the guest"));
		let (mut to_guest, mut to_host) = (Vec::new(), Vec::new());
		until("not caught up", || {
			for (link, heard) in [(&mut guest, &mut to_guest), (&mut hosted, &mut to_host)] {
				if let Some(Message::Chat { text }) = link.poll() {
					heard.push(text);
				}
				assert!(link.lost.is_none(), "lost: {:?}", link.lost);
			}
			(to_guest.len() == 2 && to_host.len() == 1).then_some(())
		});
		assert_eq!(to_guest, ["one", "two"]);
		assert_eq!(to_host, ["from the guest"]);
		assert_eq!(guest.standing(), Standing::Up);
		assert_eq!(hosted.standing(), Standing::Up);
		hosted.send(&chat("three"));
		assert!(matches!(wait(&mut guest), Message::Chat { text } if text == "three"));
		// What no client says ends the link of the one who hears it, and is nobody's win.
		guest.send_raw("{\"say\":\"nothing known\"}");
		until("still linked", || {
			hosted.poll();
			hosted.lost.clone()
		});
		assert!(!hosted.other_left());
		// The host is gone: the guest waits for it, then is told by the server it left.
		drop(hosted);
		let why = until("the host left unseen", || {
			guest.poll();
			guest.lost.clone()
		});
		assert_eq!(why, "the other player left");
		assert!(guest.other_left());
		// The host waits again, with a new code, for the next guest.
		let old = host.code.clone();
		host.rearm().unwrap();
		until("no new code", || {
			assert!(host.poll().is_none());
			(!host.code.is_empty()).then_some(())
		});
		assert_ne!(host.code, old);
	}

	/// A server on `port` (0: any) that stops when `stop` is set, every connection with it:
	/// its port, and the thread to wait for.
	fn stoppable_server(
		port: u16,
		stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
	) -> (u16, std::thread::JoinHandle<()>) {
		// The port a server just left may take a moment to be free again.
		let listener = until("the port stays taken", || {
			std::net::TcpListener::bind(("127.0.0.1", port)).ok()
		});
		listener.set_nonblocking(true).unwrap();
		let port = listener.local_addr().unwrap().port();
		let thread = std::thread::spawn(move || {
			let runtime = tokio::runtime::Builder::new_current_thread()
				.enable_all()
				.build()
				.unwrap();
			runtime.block_on(async {
				let listener = tokio::net::TcpListener::from_std(listener).unwrap();
				let limits = arbiter_x_relay_server::Limits::default();
				tokio::spawn(arbiter_x_relay_server::serve(listener, limits));
				while !stop.load(std::sync::atomic::Ordering::Relaxed) {
					tokio::time::sleep(Duration::from_millis(10)).await;
				}
			});
		});
		(port, thread)
	}

	/// The server stops and starts again, knowing no game: the two clients come back by
	/// themselves, the first opens the game again and the other joins it by its key, and
	/// what was said meanwhile arrives, once and in order.
	#[test]
	fn a_game_goes_on_after_the_server_started_again() {
		use std::sync::Arc;
		use std::sync::atomic::{AtomicBool, Ordering};
		let chat = |text: &str| Message::Chat { text: text.into() };
		let stop = Arc::new(AtomicBool::new(false));
		let (port, server) = stoppable_server(0, stop.clone());
		let address = format!("ws://127.0.0.1:{port}");
		let mut host = Host::online(&address, HOST_ID, &Default::default()).expect("host");
		until("no code", || {
			assert!(host.poll().is_none());
			(!host.code.is_empty()).then_some(())
		});
		let mut join = Join::online(&address, &host.code, GUEST_ID, "").expect("join");
		let mut guest = until("not joined", || join.poll()).expect("guest link");
		let mut hosted = until("no guest", || host.poll()).expect("host link");
		guest.send(&chat("before"));
		assert!(matches!(wait(&mut hosted), Message::Chat { text } if text == "before"));
		// The server goes, with all it knew.
		stop.store(true, Ordering::Relaxed);
		server.join().unwrap();
		until("the server's end unseen", || {
			hosted.poll();
			guest.poll();
			(hosted.standing() == Standing::Rejoining && guest.standing() == Standing::Rejoining)
				.then_some(())
		});
		hosted.send(&chat("one"));
		hosted.send(&chat("two"));
		guest.send(&chat("from the guest"));
		// It starts again at the same address.
		let stop = Arc::new(AtomicBool::new(false));
		let (_, server) = stoppable_server(port, stop.clone());
		let (mut to_guest, mut to_host) = (Vec::new(), Vec::new());
		let started = std::time::Instant::now();
		while to_guest.len() < 2 || to_host.is_empty() {
			for (link, heard) in [(&mut guest, &mut to_guest), (&mut hosted, &mut to_host)] {
				if let Some(Message::Chat { text }) = link.poll() {
					heard.push(text);
				}
				assert!(link.lost.is_none(), "lost: {:?}", link.lost);
			}
			assert!(
				started.elapsed() < Duration::from_secs(30),
				"not caught up: {to_guest:?} {to_host:?}"
			);
			std::thread::sleep(Duration::from_millis(5));
		}
		assert_eq!(to_guest, ["one", "two"]);
		assert_eq!(to_host, ["from the guest"]);
		until("not both up", || {
			hosted.poll();
			guest.poll();
			(hosted.standing() == Standing::Up && guest.standing() == Standing::Up).then_some(())
		});
		hosted.send(&chat("three"));
		assert!(matches!(wait(&mut guest), Message::Chat { text } if text == "three"));
		stop.store(true, Ordering::Relaxed);
		server.join().unwrap();
	}

	/// Two players who say nothing for longer than this client takes for a dead server (and
	/// than the server's own pings are apart) stay linked: the pings are answered. Slow.
	#[test]
	#[ignore = "slow: waits 45 seconds"]
	fn a_quiet_link_stays_up() {
		let address = crate::test_server();
		let mut host = Host::online(&address, HOST_ID, &Default::default()).expect("host");
		until("no code", || {
			assert!(host.poll().is_none());
			(!host.code.is_empty()).then_some(())
		});
		let mut join = Join::online(&address, &host.code, GUEST_ID, "").expect("join");
		let mut guest = until("not joined", || join.poll()).expect("guest link");
		let mut hosted = until("no guest", || host.poll()).expect("host link");
		let started = std::time::Instant::now();
		while started.elapsed() < Duration::from_secs(45) {
			for link in [&mut guest, &mut hosted] {
				assert!(link.poll().is_none());
				assert_eq!(link.standing(), Standing::Up);
				assert!(link.lost.is_none(), "lost: {:?}", link.lost);
			}
			std::thread::sleep(Duration::from_millis(50));
		}
		guest.send(&Message::Pick { first: 1 });
		assert!(matches!(wait(&mut hosted), Message::Pick { first: 1 }));
	}

	/// A wrong code, a wrong address and a server that is not one are said, not waited for.
	#[test]
	fn a_wrong_code_or_server_is_said() {
		let address = crate::test_server();
		let mut join = Join::online(&address, "ZZZZZZ", GUEST_ID, "").expect("join");
		let refused = until("no answer", || join.poll());
		assert_eq!(refused.unwrap_err(), "no game with this code");
		assert!(Join::online(&address, "ZZZ", GUEST_ID, "").is_err());
		assert!(Join::online(&address, "abcdef", GUEST_ID, "").is_err());
		assert!(Host::online("ws://example.org", HOST_ID, &Default::default()).is_err());
		assert!(Host::online("http://example.org", HOST_ID, &Default::default()).is_err());
		// A port that speaks something else.
		let other = TcpListener::bind(("127.0.0.1", 0)).unwrap();
		let port = other.local_addr().unwrap().port();
		std::thread::spawn(move || {
			if let Ok((mut stream, _)) = other.accept() {
				let _ = stream.write_all(b"220 mail.example.org ESMTP\r\n");
			}
		});
		let mut host = Host::online(
			&format!("ws://127.0.0.1:{port}"),
			HOST_ID,
			&Default::default(),
		)
		.expect("host");
		let refused = until("no answer", || host.poll());
		assert_eq!(
			refused.unwrap_err(),
			"this address did not answer as a game server"
		);
		// Nothing listens there.
		let free = TcpListener::bind(("127.0.0.1", 0))
			.unwrap()
			.local_addr()
			.unwrap()
			.port();
		let mut host = Host::online(
			&format!("ws://127.0.0.1:{free}"),
			HOST_ID,
			&Default::default(),
		)
		.expect("host");
		let refused = until("no answer", || host.poll());
		assert_eq!(refused.unwrap_err(), "can't reach the server");
	}

	/// A browser's side of `web/page/serve.py`'s relay (`/lan`): a bare WebSocket client.
	struct Page {
		stream: TcpStream,
	}

	impl Page {
		fn open(port: u16) -> Page {
			let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("relay");
			write!(
				stream,
				"GET /lan HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
			)
			.unwrap();
			let mut head = Vec::new();
			let mut byte = [0u8; 1];
			while !head.ends_with(b"\r\n\r\n") {
				std::io::Read::read_exact(&mut stream, &mut byte).unwrap();
				head.push(byte[0]);
			}
			let head = String::from_utf8_lossy(&head);
			assert!(
				head.starts_with("HTTP/1.1 101") || head.starts_with("HTTP/1.0 101"),
				"{head}"
			);
			assert!(head.contains("s3pPLMBiTxaQ9kYGzzhZRbK+xOo="), "{head}");
			Page { stream }
		}

		fn send(&mut self, text: &str) {
			let data = text.as_bytes();
			let mut frame = vec![0x81u8];
			if data.len() < 126 {
				frame.push(0x80 | data.len() as u8);
			} else {
				frame.push(0x80 | 126);
				frame.extend_from_slice(&(data.len() as u16).to_be_bytes());
			}
			let mask = [1u8, 2, 3, 4];
			frame.extend_from_slice(&mask);
			frame.extend(data.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
			self.stream.write_all(&frame).unwrap();
		}

		/// The next text frame; `None` once the relay closed.
		fn read(&mut self) -> Option<String> {
			use std::io::Read;
			let mut head = [0u8; 2];
			self.stream.read_exact(&mut head).ok()?;
			let mut size = u64::from(head[1] & 0x7F);
			if size == 126 {
				let mut more = [0u8; 2];
				self.stream.read_exact(&mut more).ok()?;
				size = u64::from(u16::from_be_bytes(more));
			} else if size == 127 {
				let mut more = [0u8; 8];
				self.stream.read_exact(&mut more).ok()?;
				size = u64::from_be_bytes(more);
			}
			let mut data = vec![0u8; size as usize];
			self.stream.read_exact(&mut data).ok()?;
			(head[0] & 0x0F == 1).then(|| String::from_utf8_lossy(&data).into_owned())
		}
	}

	/// Polls `link` until a message comes.
	fn wait(link: &mut Link) -> Message {
		let started = std::time::Instant::now();
		loop {
			if let Some(message) = link.poll() {
				return message;
			}
			assert!(link.lost.is_none(), "lost: {:?}", link.lost);
			assert!(started.elapsed() < Duration::from_secs(10), "no message");
			std::thread::sleep(Duration::from_millis(5));
		}
	}

	/// The relay in `web/page/serve.py` lets a browser page meet a desktop client both ways: it
	/// hosts a code a desktop guest finds, joins a desktop host's code, and passes messages
	/// through until one side leaves. Skipped when Python is not installed.
	#[test]
	fn the_web_relay_meets_desktop_clients() {
		let script =
			std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../table/web/page/serve.py");
		let port = TcpListener::bind(("127.0.0.1", 0))
			.unwrap()
			.local_addr()
			.unwrap()
			.port();
		let Some(mut server) = ["python3", "python"].iter().find_map(|python| {
			std::process::Command::new(python)
				.arg(&script)
				.arg(port.to_string())
				.arg("--no-browser")
				.stdout(std::process::Stdio::null())
				.stderr(std::process::Stdio::null())
				.spawn()
				.ok()
		}) else {
			eprintln!("no python: relay test skipped");
			return;
		};
		let started = std::time::Instant::now();
		while TcpStream::connect(("127.0.0.1", port)).is_err() {
			assert!(
				started.elapsed() < Duration::from_secs(10),
				"relay did not start"
			);
			std::thread::sleep(Duration::from_millis(50));
		}
		// The page hosts, a desktop client joins.
		let code = new_code(entropy());
		let mut page = Page::open(port);
		page.send(&format!("{{\"host\": \"{code}\"}}"));
		let mut join = Join::start(&code).unwrap();
		let started = std::time::Instant::now();
		let mut guest = loop {
			if let Some(link) = join.poll() {
				break link.unwrap();
			}
			assert!(
				started.elapsed() < Duration::from_secs(10),
				"the page's game was not found"
			);
			std::thread::sleep(Duration::from_millis(10));
		};
		assert_eq!(page.read().as_deref(), Some("{\"connected\": true}"));
		guest.send(&Message::Pick { first: 1 });
		let text = page.read().unwrap();
		assert!(
			matches!(serde_json::from_str(&text), Ok(Message::Pick { first: 1 })),
			"{text}"
		);
		page.send(&serde_json::to_string(&Message::Concede).unwrap());
		assert!(matches!(wait(&mut guest), Message::Concede));
		drop(page);
		let started = std::time::Instant::now();
		while guest.lost.is_none() {
			guest.poll();
			assert!(
				started.elapsed() < Duration::from_secs(10),
				"the page left unseen"
			);
			std::thread::sleep(Duration::from_millis(5));
		}
		// A desktop client hosts, the page joins.
		let mut host = Host::open(entropy()).unwrap();
		let mut page = Page::open(port);
		page.send(&format!("{{\"join\": \"{}\"}}", host.code));
		let started = std::time::Instant::now();
		let mut hosted = loop {
			if let Some(link) = host.poll() {
				break link.unwrap();
			}
			assert!(
				started.elapsed() < Duration::from_secs(10),
				"the page found no game"
			);
			std::thread::sleep(Duration::from_millis(10));
		};
		assert_eq!(page.read().as_deref(), Some("{\"connected\": true}"));
		page.send(&serde_json::to_string(&Message::Pick { first: 0 }).unwrap());
		assert!(matches!(wait(&mut hosted), Message::Pick { first: 0 }));
		hosted.send(&Message::Concede);
		assert!(page.read().unwrap().contains("concede"));
		drop(hosted);
		assert_eq!(
			page.read(),
			None,
			"the host left: the relay closes the page"
		);
		let _ = server.kill();
	}

	/// Another player's program that stays connected and reads nothing ends the link: it does
	/// not hold this one.
	#[test]
	fn a_player_who_reads_nothing_does_not_hold_this_program() {
		let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
		let port = listener.local_addr().unwrap().port();
		let other = TcpStream::connect(("127.0.0.1", port)).unwrap();
		let (stream, _) = listener.accept().unwrap();
		let mut link = Link::new(stream).unwrap();
		let (done, wait) = std::sync::mpsc::channel();
		std::thread::spawn(move || {
			let text = "x".repeat(LINE_MAX / 2);
			for _ in 0..200 {
				link.send(&Message::Chat { text: text.clone() });
				if link.lost.is_some() {
					break;
				}
			}
			let _ = done.send(link.lost.clone());
		});
		let lost = wait.recv_timeout(Duration::from_secs(20)).expect("held");
		assert!(lost.is_some());
		drop(other);
	}
}
