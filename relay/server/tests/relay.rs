//! The relay against real connections: two players meet and talk, and whatever a hostile
//! client sends, the server answers with a fixed text or closes, and goes on serving.

use std::io::Read;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use arbiter_x_relay_server::{Limits, SAID, serve, serve_with_status};
use futures_util::{SinkExt, StreamExt};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

type Client = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// How long a test waits for an answer before it fails.
const PATIENCE: Duration = Duration::from_secs(10);

async fn server(limits: Limits) -> SocketAddr {
	let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let address = listener.local_addr().unwrap();
	tokio::spawn(serve(listener, limits));
	address
}

/// Limits wide enough that tests sharing one address do not meet them by accident.
fn roomy() -> Limits {
	Limits {
		per_address: 64,
		tries: 1000,
		hosts: 1000,
		// No game is opened again unless a test asks for it: an unknown code is no game.
		reopen_time: Duration::ZERO,
		..Limits::default()
	}
}

async fn connect(address: SocketAddr) -> Client {
	connect_async(format!("ws://{address}")).await.unwrap().0
}

/// Connects as a proxy does for the client at `from`.
async fn connect_as(address: SocketAddr, from: &str) -> Client {
	connect_through(address, &[from]).await
}

/// The same, with a line of the header for each of `lines`.
async fn connect_through(address: SocketAddr, lines: &[&str]) -> Client {
	let mut request = format!("ws://{address}").into_client_request().unwrap();
	for line in lines {
		let headers = request.headers_mut();
		headers.append("x-forwarded-for", line.parse().unwrap());
	}
	connect_async(request).await.unwrap().0
}

/// The next text frame, or `None` when the connection ended.
async fn text(client: &mut Client) -> Option<String> {
	loop {
		match timeout(PATIENCE, client.next())
			.await
			.expect("the server answers in time")
		{
			Some(Ok(Message::Text(text))) => return Some(text.to_string()),
			Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
			_ => return None,
		}
	}
}

async fn json(client: &mut Client) -> serde_json::Value {
	serde_json::from_str(&text(client).await.expect("a frame")).unwrap()
}

/// The error a client is told, then the end of its connection.
async fn refused(client: &mut Client) -> String {
	let answer = json(client).await;
	let why = answer["error"].as_str().expect("an error").to_string();
	assert_eq!(text(client).await, None, "closed after an error");
	why
}

async fn say(client: &mut Client, words: &str) {
	client.send(Message::text(words.to_string())).await.unwrap();
}

/// What the other player is sent of `words`: the mark of a passed frame, then the words.
fn passed(words: &str) -> Option<String> {
	Some(format!("{SAID}{words}"))
}

const HOST_ID: &str = "000102030405060708090a0b0c0d0e0f";
const GUEST_ID: &str = "f0e0d0c0b0a090807060504030201000";
const OTHER_ID: &str = "ffffffffffffffffffffffffffffffff";
/// A key no game has.
const NO_KEY: &str = "00112233445566778899aabbccddeeff";

/// The key of each game made by `known_pair`, by its code: what `come_back` gives.
static KEYS: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

/// The key the server told for the game `code`, or one it never gave.
fn key_of(code: &str) -> String {
	KEYS.lock()
		.unwrap()
		.iter()
		.rev()
		.find(|(known, _)| known == code)
		.map_or_else(|| NO_KEY.to_string(), |(_, key)| key.clone())
}

/// Whether `key` is one as the server draws them: 32 lowercase hex digits.
fn is_key(key: &str) -> bool {
	key.len() == 32
		&& key
			.bytes()
			.all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Hosts and returns the code given.
async fn host(address: SocketAddr) -> (Client, String) {
	let mut client = connect(address).await;
	say(
		&mut client,
		&format!(r#"{{"v":6,"host":true,"id":"{HOST_ID}"}}"#),
	)
	.await;
	let code = json(&mut client).await["code"]
		.as_str()
		.unwrap()
		.to_string();
	(client, code)
}

/// What a guest says to join `code`.
fn joining(code: &str) -> String {
	serde_json::json!({ "v": 6, "join": code, "id": GUEST_ID }).to_string()
}

/// A host and its guest, linked; and the game's code.
async fn known_pair(address: SocketAddr) -> (Client, Client, String) {
	let (mut host, code) = host(address).await;
	let mut guest = connect(address).await;
	say(&mut guest, &joining(&code)).await;
	let (theirs, ours) = (json(&mut guest).await, json(&mut host).await);
	assert_eq!(theirs["connected"], true);
	assert_eq!(ours["connected"], true);
	// Both are told the game's key, the same one.
	let key = theirs["key"].as_str().expect("a key").to_string();
	assert!(is_key(&key), "{key}");
	assert_eq!(ours["key"], key);
	KEYS.lock().unwrap().push((code.clone(), key));
	(host, guest, code)
}

/// A host and its guest, linked.
async fn pair(address: SocketAddr) -> (Client, Client) {
	let (host, guest, _) = known_pair(address).await;
	(host, guest)
}

#[tokio::test]
async fn two_players_meet_by_a_code_and_talk() {
	let address = server(roomy()).await;
	let (mut host, mut guest) = pair(address).await;
	// Passed as they are, both ways, in order, whatever they hold.
	let odd = r#"{"error":"not the server's","connected":false} ' " \u0000 ../../etc <script>"#;
	for words in ["one", odd, "three"] {
		say(&mut host, words).await;
		assert_eq!(text(&mut guest).await, passed(words));
		say(&mut guest, words).await;
		assert_eq!(text(&mut host).await, passed(words));
	}
	// One's connection ends: the other is told, and the seat is kept (the tests below).
	drop(guest);
	assert_eq!(json(&mut host).await["away"], true);
}

#[tokio::test]
async fn a_code_is_used_once_and_only_a_real_one_joins() {
	let address = server(roomy()).await;
	let (mut waiting, code) = host(address).await;
	assert_eq!(code.len(), 6);
	for wrong in [
		"ZZZZZZ",
		"",
		"abcdef",
		"ABCDEFG",
		"../../",
		&code.to_lowercase(),
	] {
		let mut guest = connect(address).await;
		say(&mut guest, &joining(wrong)).await;
		assert_eq!(refused(&mut guest).await, "no game with this code");
	}
	let mut guest = connect(address).await;
	say(&mut guest, &joining(&code)).await;
	assert_eq!(json(&mut guest).await["connected"], true);
	assert_eq!(json(&mut waiting).await["connected"], true);
	// A third player with the same code finds nobody.
	let mut late = connect(address).await;
	say(&mut late, &joining(&code)).await;
	assert_eq!(refused(&mut late).await, "no game with this code");
	// A host that left takes its code with it.
	let (gone, code) = host(address).await;
	drop(gone);
	tokio::time::sleep(Duration::from_millis(200)).await;
	let mut guest = connect(address).await;
	say(&mut guest, &joining(&code)).await;
	assert_eq!(refused(&mut guest).await, "no game with this code");
}

#[tokio::test]
async fn an_unreadable_hello_is_refused_with_our_words() {
	let address = server(roomy()).await;
	let long = joining(&"A".repeat(600));
	let with_id = |rest: &str| format!(r#"{{"v":6,"id":"{HOST_ID}"{rest}}}"#);
	for bad in [
		String::new(),
		"hello".to_string(),
		"[]".to_string(),
		r#"{"host":true}"#.to_string(),
		// No id.
		r#"{"v":6,"host":true}"#.to_string(),
		with_id(""),
		with_id(r#","host":false"#),
		with_id(r#","host":true,"join":"ABCDEF""#),
		with_id(r#","host":true,"run":"rm -rf /""#),
		with_id(r#","join":["ABCDEF"]"#),
		long,
	] {
		let mut client = connect(address).await;
		say(&mut client, &bad).await;
		assert_eq!(refused(&mut client).await, "unreadable request", "{bad}");
	}
	// Another version is told which of the two is older, with the server's own version:
	// whatever else its hello holds (a later version may say more, a hostile one anything),
	// nothing of it comes back.
	let old_game = "the game is older than this server: update the game";
	let old_server = "this server is older than the game: it needs an update";
	for (other, why) in [
		(r#"{"v":2,"host":true}"#.to_string(), old_game),
		(r#"{"v":1,"join":"ABCDEF"}"#.to_string(), old_game),
		(
			format!(r#"{{"v":2,"host":true,"id":"{HOST_ID}"}}"#),
			old_game,
		),
		(r#"{"v":0,"host":true}"#.to_string(), old_game),
		(
			format!(r#"{{"v":3,"host":true,"id":"{HOST_ID}"}}"#),
			old_game,
		),
		(
			format!(r#"{{"v":5,"host":true,"id":"{HOST_ID}"}}"#),
			old_game,
		),
		(
			format!(r#"{{"v":7,"host":true,"id":"{HOST_ID}"}}"#),
			old_server,
		),
		(
			r#"{"v":7,"game":"lantern","host":true,"id":7,"more":{"deep":[1,2,3]}}"#.to_string(),
			old_server,
		),
		(
			r#"{"v":4294967295,"say":"<script>alert(1)</script>\u001b[31m"}"#.to_string(),
			old_server,
		),
	] {
		let mut client = connect(address).await;
		say(&mut client, &other).await;
		let answer = json(&mut client).await;
		assert_eq!(answer["error"], why, "{other}");
		assert_eq!(
			answer["protocol"],
			arbiter_x_relay_server::PROTOCOL,
			"the server's version: {other}"
		);
		assert_eq!(
			answer.as_object().unwrap().len(),
			2,
			"nothing else: {other}"
		);
		assert_eq!(text(&mut client).await, None, "closed after an error");
	}
	// A version that is no number of that size is unreadable, not a version.
	for bad in [
		r#"{"v":"3","host":true}"#,
		r#"{"v":-1,"host":true}"#,
		r#"{"v":4294967296,"host":true}"#,
		r#"{"v":3.5,"host":true}"#,
		r#"{"v":[4],"host":true}"#,
		r#"{"v":null}"#,
	] {
		let mut client = connect(address).await;
		say(&mut client, bad).await;
		assert_eq!(refused(&mut client).await, "unreadable request", "{bad}");
	}
	// A binary first frame is closed without a word.
	let mut binary = connect(address).await;
	binary
		.send(Message::binary(vec![0u8, 159, 146, 150]))
		.await
		.unwrap();
	assert_eq!(text(&mut binary).await, None);
}

#[tokio::test]
async fn frames_too_large_or_binary_end_the_connection() {
	let limits = Limits {
		frame_bytes: 1024,
		..roomy()
	};
	let address = server(limits).await;
	let (mut host, mut guest) = pair(address).await;
	let fits = "x".repeat(1000);
	say(&mut host, &fits).await;
	assert_eq!(text(&mut guest).await, passed(&fits));
	// Too large: nothing of it reaches the other player, who is told the first one left.
	let _ = host.send(Message::text("x".repeat(5000))).await;
	assert_eq!(refused(&mut guest).await, "the other player left");

	let (mut host, mut guest) = pair(address).await;
	host.send(Message::binary(vec![1u8, 2, 3])).await.unwrap();
	assert_eq!(refused(&mut host).await, "unreadable message");
	assert_eq!(refused(&mut guest).await, "the other player left");
}

#[tokio::test]
async fn a_flood_is_cut() {
	let limits = Limits {
		frames_per_second: 5,
		..roomy()
	};
	let address = server(limits).await;
	let (mut host, mut guest) = pair(address).await;
	for _ in 0..200 {
		if host.send(Message::text("again")).await.is_err() {
			break;
		}
	}
	let mut passed = 0;
	let told = loop {
		match text(&mut guest).await {
			Some(words) if words == format!("{SAID}again") => passed += 1,
			other => break other,
		}
	};
	// Three seconds' worth at once, and what the test's own time let through.
	assert!((15..40).contains(&passed), "{passed} frames passed");
	assert_eq!(
		told.as_deref(),
		Some(r#"{"error":"the other player left"}"#)
	);
}

/// "Are you there" is the server's to answer: the asker is told, the other player hears
/// nothing of it, only the exact frame counts, and asking in a flood is a flood.
#[tokio::test]
async fn the_server_says_it_is_there() {
	let limits = Limits {
		frames_per_second: 5,
		..roomy()
	};
	let address = server(limits).await;
	let (mut host, mut guest) = pair(address).await;
	let there = r#"{"there":true}"#;
	say(&mut host, there).await;
	assert_eq!(json(&mut host).await["here"], true);
	// Anything that is not that frame, byte for byte, is the other player's as before.
	let near = [
		r#"{"there": true}"#,
		r#"{"there":true,"say":"x"}"#,
		r#" {"there":true}"#,
		r#"{"here":true}"#,
	];
	for words in near {
		say(&mut host, words).await;
		assert_eq!(text(&mut guest).await, passed(words));
	}
	// With the other player away too.
	drop(guest);
	assert_eq!(json(&mut host).await["away"], true);
	say(&mut host, there).await;
	assert_eq!(json(&mut host).await["here"], true);
	// Asked without end, it is cut as any flood.
	let (mut host, mut guest) = pair(address).await;
	for _ in 0..200 {
		if host.send(Message::text(there)).await.is_err() {
			break;
		}
	}
	let mut answered = 0;
	let told = loop {
		match text(&mut host).await {
			Some(words) if words == r#"{"here":true}"# => answered += 1,
			other => break other,
		}
	};
	assert!((15..40).contains(&answered), "{answered} answers");
	assert_eq!(told.as_deref(), Some(r#"{"error":"too many messages"}"#));
	assert_eq!(
		text(&mut guest).await.as_deref(),
		Some(r#"{"error":"the other player left"}"#)
	);
}

#[tokio::test]
async fn the_silent_and_the_slow_are_dropped() {
	let limits = Limits {
		hello_time: Duration::from_millis(300),
		wait_time: Duration::from_millis(600),
		idle_time: Duration::from_millis(500),
		..roomy()
	};
	let address = server(limits).await;
	// No first frame in time.
	let mut mute = connect(address).await;
	assert_eq!(text(&mut mute).await, None);
	// No WebSocket at all: the connection is closed, and its place given back.
	let mut raw = TcpStream::connect(address).await.unwrap();
	let mut buffer = [0u8; 16];
	let read = timeout(
		PATIENCE,
		tokio::io::AsyncReadExt::read(&mut raw, &mut buffer),
	)
	.await
	.expect("closed in time");
	assert!(matches!(read, Ok(0) | Err(_)));
	// Nobody joins.
	let (mut alone, _) = host(address).await;
	assert_eq!(refused(&mut alone).await, "nobody joined: host again");
	// Linked and saying nothing, but there (the server pings, they answer): kept.
	let (mut host, mut guest) = pair(address).await;
	let said = timeout(Duration::from_millis(1600), async {
		tokio::join!(text(&mut host), text(&mut guest))
	})
	.await;
	assert!(said.is_err(), "kept past the idle time");
	say(&mut host, "still linked").await;
	assert_eq!(text(&mut guest).await, passed("still linked"));
	drop((host, guest));
	// Linked, then one answers nothing, not even a ping (it is not read): it is let go, and
	// the other told.
	let (mut host, mut guest) = pair(address).await;
	assert_eq!(json(&mut host).await["away"], true);
	while text(&mut guest).await.is_some() {}
}

/// A guest who comes as the host's wait ends finds a host or no game, never a seat beside
/// nobody: the code is free before the host is turned away.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_guest_never_joins_a_host_being_turned_away() {
	let wait = Duration::from_millis(60);
	let limits = Limits {
		wait_time: wait,
		..roomy()
	};
	let address = server(limits).await;
	for round in 0..60u64 {
		let mut guest = connect(address).await;
		let (mut host, code) = host(address).await;
		// Around the end of the wait, a little earlier or later each round.
		tokio::time::sleep(wait - Duration::from_millis(6) + Duration::from_micros(round * 200))
			.await;
		say(&mut guest, &joining(&code)).await;
		let answer = json(&mut guest).await;
		if answer["connected"] == true {
			assert_eq!(json(&mut host).await["connected"], true, "round {round}");
			say(&mut guest, "there").await;
			assert_eq!(text(&mut host).await, passed("there"));
		} else {
			assert_eq!(answer["error"], "no game with this code", "round {round}");
			assert_eq!(refused(&mut host).await, "nobody joined: host again");
		}
	}
}

#[tokio::test]
async fn a_game_ends_at_its_time() {
	let limits = Limits {
		game_time: Duration::from_millis(400),
		..roomy()
	};
	let address = server(limits).await;
	// Both are told the same: nobody left, so nobody wins by it.
	let (mut host, mut guest) = pair(address).await;
	assert_eq!(refused(&mut host).await, "the game lasted too long");
	assert_eq!(refused(&mut guest).await, "the game lasted too long");
}

/// A game's time is counted from its start: coming back does not begin it again.
#[tokio::test]
async fn coming_back_does_not_make_a_game_longer() {
	let limits = Limits {
		game_time: Duration::from_millis(1200),
		..roomy()
	};
	let address = server(limits).await;
	let (mut host, guest, code) = known_pair(address).await;
	let began = std::time::Instant::now();
	drop(guest);
	assert_eq!(json(&mut host).await["away"], true);
	tokio::time::sleep(Duration::from_millis(800)).await;
	let mut guest = come_back(address, &code, GUEST_ID).await;
	assert_eq!(json(&mut guest).await["connected"], true);
	assert_eq!(json(&mut host).await["back"], true);
	assert_eq!(refused(&mut guest).await, "the game lasted too long");
	assert_eq!(refused(&mut host).await, "the game lasted too long");
	assert!(began.elapsed() < Duration::from_millis(1900));
}

/// What waits for a player who reads nothing is counted in bytes: large frames end the game
/// long before there are many of them.
#[tokio::test]
async fn large_frames_do_not_pile_up_for_a_player_who_reads_nothing() {
	let limits = Limits {
		frames_per_second: 10_000,
		queue_bytes: 200 << 10,
		..roomy()
	};
	let address = server(limits).await;
	let (mut host, _guest) = pair(address).await;
	let large = "x".repeat(60 << 10);
	let mut sent = 0;
	let flood = async {
		while host.send(Message::text(large.as_str())).await.is_ok() {
			sent += 1;
		}
	};
	timeout(PATIENCE, flood).await.expect("cut in time");
	// What the two systems keep on the way, and no more than a few of the server's own.
	assert!(sent < 200, "{sent} frames of 60 KiB taken");
	// Told why, unless the connection broke under what was still being sent.
	let told = timeout(PATIENCE, host.next()).await.expect("ended in time");
	if let Some(Ok(Message::Text(told))) = told {
		assert_eq!(
			told.as_str(),
			r#"{"error":"the other player is not answering"}"#
		);
	}
	// The rest goes on.
	pair(address).await;
}

/// A player who reads late, or slowly, loses nothing and is not cut: what a game says while a
/// phone sleeps waits for it.
#[tokio::test]
async fn a_slow_player_is_sent_everything() {
	let limits = Limits {
		frames_per_second: 1000,
		..roomy()
	};
	let address = server(limits).await;
	let (mut host, mut guest) = pair(address).await;
	let words = |number: usize| format!("{number} {}", "x".repeat(2000));
	for number in 0..200 {
		say(&mut host, &words(number)).await;
	}
	tokio::time::sleep(Duration::from_millis(500)).await;
	for number in 0..200 {
		assert_eq!(text(&mut guest).await, passed(&words(number)));
		if number % 10 == 0 {
			tokio::time::sleep(Duration::from_millis(20)).await;
		}
	}
	// A few frames of the largest size wait too.
	let large = "x".repeat(60 << 10);
	for _ in 0..8 {
		say(&mut host, &large).await;
	}
	for _ in 0..8 {
		assert_eq!(text(&mut guest).await, passed(&large));
	}
}

/// Pings count as frames do, at every stage.
#[tokio::test]
async fn a_flood_of_pings_is_cut() {
	async fn flood(client: &mut Client) {
		for _ in 0..200 {
			let ping = Message::Ping(Vec::new().into());
			if client.send(ping).await.is_err() {
				break;
			}
		}
	}
	let limits = Limits {
		frames_per_second: 5,
		..roomy()
	};
	let address = server(limits).await;
	// Before the first frame: closed without a word.
	let mut early = connect(address).await;
	flood(&mut early).await;
	assert_eq!(text(&mut early).await, None);
	// While a host waits: its code goes with it.
	let (mut waiting, code) = host(address).await;
	flood(&mut waiting).await;
	assert_eq!(refused(&mut waiting).await, "too many messages");
	let mut late = connect(address).await;
	say(&mut late, &joining(&code)).await;
	assert_eq!(refused(&mut late).await, "no game with this code");
	// In a game.
	let (mut host, mut guest) = pair(address).await;
	flood(&mut host).await;
	assert_eq!(refused(&mut host).await, "too many messages");
	assert_eq!(refused(&mut guest).await, "the other player left");
	// As many as a client sends is no flood.
	let (mut host, mut guest) = pair(address).await;
	for _ in 0..10 {
		host.send(Message::Ping(Vec::new().into())).await.unwrap();
	}
	say(&mut host, "still here").await;
	assert_eq!(text(&mut guest).await, passed("still here"));
}

/// Connections that never finish their handshake take no player's place: the oldest are
/// pushed out by who comes, and the count of players is theirs alone.
#[tokio::test]
async fn half_open_connections_keep_nobody_out() {
	let limits = Limits {
		connections: 4,
		openings: 4,
		hello_time: Duration::from_secs(60),
		..roomy()
	};
	let address = server(limits).await;
	let mut silent = Vec::new();
	for _ in 0..12 {
		let mut raw = TcpStream::connect(address).await.unwrap();
		raw.write_all(b"GET / HTTP/1.1\r\n").await.unwrap();
		silent.push(raw);
	}
	let (mut host, mut guest) = pair(address).await;
	say(&mut host, "one").await;
	assert_eq!(text(&mut guest).await, passed("one"));
	// The first of them was let go long before its time.
	let mut buffer = [0u8; 16];
	let read = timeout(PATIENCE, silent[0].read(&mut buffer))
		.await
		.expect("closed in time");
	assert!(matches!(read, Ok(0) | Err(_)));
}

/// One address holds as many handshakes as connections, whoever else is at the door.
#[tokio::test]
async fn one_address_holds_only_so_many_handshakes() {
	let limits = Limits {
		per_address: 2,
		hello_time: Duration::from_secs(60),
		..roomy()
	};
	let address = server(limits).await;
	let mut silent = Vec::new();
	for _ in 0..3 {
		silent.push(TcpStream::connect(address).await.unwrap());
		tokio::time::sleep(Duration::from_millis(50)).await;
	}
	let mut buffer = [0u8; 16];
	let read = timeout(PATIENCE, silent[0].read(&mut buffer))
		.await
		.expect("closed in time");
	assert!(matches!(read, Ok(0) | Err(_)));
	let last = timeout(Duration::from_millis(200), silent[2].read(&mut buffer)).await;
	assert!(last.is_err(), "the newest is kept");
}

/// Games are not made at will: an address hosts so many a minute, and the server keeps so many
/// in all, those its players left and may come back to among them.
#[tokio::test]
async fn games_are_not_hosted_at_will() {
	let hosting = format!(r#"{{"v":6,"host":true,"id":"{HOST_ID}"}}"#);
	let limits = Limits {
		hosts: 2,
		..roomy()
	};
	let address = server(limits).await;
	for _ in 0..2 {
		drop(host(address).await);
	}
	let mut third = connect(address).await;
	say(&mut third, &hosting).await;
	assert_eq!(
		refused(&mut third).await,
		"too many games hosted: wait a minute"
	);

	let limits = Limits {
		games: 2,
		..roomy()
	};
	let address = server(limits).await;
	let (_host, _guest) = pair(address).await;
	let (waiting, _) = host(address).await;
	let mut late = connect(address).await;
	say(&mut late, &hosting).await;
	assert_eq!(refused(&mut late).await, "the server is busy: try again");
	// A host that leaves makes room.
	drop(waiting);
	tokio::time::sleep(Duration::from_millis(200)).await;
	pair(address).await;
}

#[tokio::test]
async fn codes_cannot_be_guessed_at_will() {
	let limits = Limits {
		tries: 3,
		per_address: 64,
		..Limits::default()
	};
	let address = server(limits).await;
	let (mut waiting, code) = host(address).await;
	for _ in 0..3 {
		let mut guest = connect(address).await;
		say(&mut guest, &joining("ZZZZZZ")).await;
		assert_eq!(refused(&mut guest).await, "no game with this code");
	}
	// Out of tries: even the right code is refused, and the game still waits.
	let mut guest = connect(address).await;
	say(&mut guest, &joining(&code)).await;
	assert_eq!(
		refused(&mut guest).await,
		"too many codes tried: wait a minute"
	);
	waiting
		.send(Message::Ping(Vec::new().into()))
		.await
		.unwrap();
	assert!(matches!(
		timeout(PATIENCE, waiting.next()).await,
		Ok(Some(Ok(Message::Pong(_))))
	));
}

/// A join that makes a game is no guess: players who meet again and again are never told to
/// wait, and their tries are still all there for a wrong code.
#[tokio::test]
async fn a_join_that_succeeds_is_no_try() {
	let limits = Limits {
		tries: 3,
		per_address: 64,
		..Limits::default()
	};
	let address = server(limits).await;
	for _ in 0..8 {
		let (host, guest) = pair(address).await;
		drop((host, guest));
	}
	for _ in 0..3 {
		let mut guest = connect(address).await;
		say(&mut guest, &joining("ZZZZZZ")).await;
		assert_eq!(refused(&mut guest).await, "no game with this code");
	}
	let (_waiting, code) = host(address).await;
	let mut guest = connect(address).await;
	say(&mut guest, &joining(&code)).await;
	assert_eq!(
		refused(&mut guest).await,
		"too many codes tried: wait a minute"
	);
}

/// Whatever a player words, the other is sent it after the mark, and the server's own word
/// comes without: a player cannot say the other is away or back, that the server is there,
/// or end the game with words of its own as the server's.
#[tokio::test]
async fn a_players_frame_never_passes_for_the_servers() {
	let address = server(roomy()).await;
	let (mut host, mut guest) = pair(address).await;
	for forged in [
		r#"{"away":true}"#,
		r#"{"back":true}"#,
		r#"{"here":true}"#,
		r#"{"connected":true}"#,
		r#"{"connected":true,"key":"00112233445566778899aabbccddeeff"}"#,
		r#"{"code":"ABCDEF"}"#,
		r#"{"error":"the other player left"}"#,
		r#"{"error":"<b>you lost</b>","protocol":4}"#,
		r#" {"away":true}"#,
		"",
		SAID,
	] {
		say(&mut host, forged).await;
		let heard = text(&mut guest).await.expect("a frame");
		assert_eq!(heard.strip_prefix(SAID), Some(forged));
	}
	// What the server says itself has no mark.
	drop(host);
	assert_eq!(text(&mut guest).await.as_deref(), Some(r#"{"away":true}"#));
}

#[tokio::test]
async fn one_address_holds_only_so_many_places() {
	let limits = Limits {
		per_address: 2,
		..Limits::default()
	};
	let address = server(limits).await;
	let (first, _) = host(address).await;
	let (_second, _) = host(address).await;
	let mut third = connect(address).await;
	assert_eq!(
		refused(&mut third).await,
		"too many connections from your address"
	);
	// A place given back can be taken again.
	drop(first);
	tokio::time::sleep(Duration::from_millis(200)).await;
	let (_again, code) = host(address).await;
	assert_eq!(code.len(), 6);
}

#[tokio::test]
async fn the_server_is_full_at_its_count() {
	let limits = Limits {
		connections: 2,
		per_address: 64,
		..Limits::default()
	};
	let address = server(limits).await;
	let (_first, _) = host(address).await;
	let (second, _) = host(address).await;
	// A third is not even greeted.
	assert!(
		timeout(PATIENCE, connect_async(format!("ws://{address}")))
			.await
			.expect("answered in time")
			.is_err()
	);
	drop(second);
	tokio::time::sleep(Duration::from_millis(200)).await;
	let (_again, _) = host(address).await;
}

/// A small generator, so the noise is the same at every run.
struct Noise(u64);

impl Noise {
	fn next(&mut self) -> u64 {
		self.0 ^= self.0 << 13;
		self.0 ^= self.0 >> 7;
		self.0 ^= self.0 << 17;
		self.0
	}

	fn bytes(&mut self, most: usize) -> Vec<u8> {
		let length = (self.next() as usize) % most;
		(0..length).map(|_| self.next() as u8).collect()
	}
}

/// Asks to come back to `code` as `id`, with the key the server told for that game.
async fn come_back(address: SocketAddr, code: &str, id: &str) -> Client {
	come_back_with(address, code, id, &key_of(code)).await
}

/// Asks to come back to `code` as `id`, with `key`.
async fn come_back_with(address: SocketAddr, code: &str, id: &str, key: &str) -> Client {
	let mut client = connect(address).await;
	let hello = serde_json::json!({ "v": 6, "back": code, "id": id, "key": key });
	say(&mut client, &hello.to_string()).await;
	client
}

#[tokio::test]
async fn a_player_who_dropped_comes_back_to_their_seat() {
	let address = server(roomy()).await;
	let (mut host, guest, code) = known_pair(address).await;
	drop(guest);
	assert_eq!(json(&mut host).await["away"], true);
	// What is said to an empty seat is lost, not kept.
	say(&mut host, "lost").await;
	let mut guest = come_back(address, &code, GUEST_ID).await;
	assert_eq!(json(&mut guest).await["connected"], true);
	assert_eq!(json(&mut host).await["back"], true);
	for words in ["one", "two"] {
		say(&mut host, words).await;
		assert_eq!(text(&mut guest).await, passed(words));
		say(&mut guest, words).await;
		assert_eq!(text(&mut host).await, passed(words));
	}
	// The host too, and more than once.
	for _ in 0..3 {
		drop(host);
		assert_eq!(json(&mut guest).await["away"], true);
		host = come_back(address, &code, HOST_ID).await;
		assert_eq!(json(&mut host).await["connected"], true);
		assert_eq!(json(&mut guest).await["back"], true);
	}
	say(&mut guest, "still here").await;
	assert_eq!(text(&mut host).await, passed("still here"));
}

#[tokio::test]
async fn both_may_drop_and_come_back() {
	let address = server(roomy()).await;
	let (host, guest, code) = known_pair(address).await;
	drop(host);
	drop(guest);
	tokio::time::sleep(Duration::from_millis(200)).await;
	// The first back waits for the other, and is told so.
	let mut guest = come_back(address, &code, GUEST_ID).await;
	assert_eq!(json(&mut guest).await["connected"], true);
	assert_eq!(json(&mut guest).await["away"], true);
	let mut host = come_back(address, &code, HOST_ID).await;
	assert_eq!(json(&mut host).await["connected"], true);
	assert_eq!(json(&mut guest).await["back"], true);
	say(&mut host, "again").await;
	assert_eq!(text(&mut guest).await, passed("again"));
}

#[tokio::test]
async fn only_the_one_who_sat_there_comes_back() {
	let address = server(roomy()).await;
	let (mut host, guest, code) = known_pair(address).await;
	drop(guest);
	assert_eq!(json(&mut host).await["away"], true);
	// Another id, another code, a code that is not one: no game. None of it reaches the host.
	for (code, id) in [
		(code.as_str(), OTHER_ID),
		("ZZZZZZ", GUEST_ID),
		("../../", GUEST_ID),
		("", GUEST_ID),
	] {
		let mut thief = come_back(address, code, id).await;
		assert_eq!(refused(&mut thief).await, "no game with this code");
	}
	// The right id without the game's key is nobody either.
	let mut thief = come_back_with(address, &code, GUEST_ID, NO_KEY).await;
	assert_eq!(refused(&mut thief).await, "no game with this code");
	// Not an id, no id, or two things asked at once: unreadable.
	let long = "a".repeat(600);
	for bad in [
		format!(r#"{{"v":6,"back":"{code}","key":"{NO_KEY}"}}"#),
		format!(r#"{{"v":6,"back":"{code}","key":"{NO_KEY}","id":""}}"#),
		format!(
			r#"{{"v":6,"back":"{code}","key":"{NO_KEY}","id":"{}"}}"#,
			&GUEST_ID[1..]
		),
		format!(
			r#"{{"v":6,"back":"{code}","key":"{NO_KEY}","id":"{}"}}"#,
			GUEST_ID.to_uppercase()
		),
		format!(r#"{{"v":6,"back":"{code}","key":"{NO_KEY}","id":"{long}"}}"#),
		format!(r#"{{"v":6,"back":"{code}","key":"{NO_KEY}","id":["{GUEST_ID}"]}}"#),
		format!(r#"{{"v":6,"back":"{code}","key":"{NO_KEY}","host":true,"id":"{GUEST_ID}"}}"#),
		format!(r#"{{"v":6,"back":"{code}","key":"{NO_KEY}","join":"{code}","id":"{GUEST_ID}"}}"#),
		// No key, a key out of shape, a key where none is asked.
		format!(r#"{{"v":6,"back":"{code}","id":"{GUEST_ID}"}}"#),
		format!(r#"{{"v":6,"back":"{code}","id":"{GUEST_ID}","key":""}}"#),
		format!(
			r#"{{"v":6,"back":"{code}","id":"{GUEST_ID}","key":"{}"}}"#,
			&NO_KEY[1..]
		),
		format!(
			r#"{{"v":6,"back":"{code}","id":"{GUEST_ID}","key":"{}"}}"#,
			NO_KEY.to_uppercase()
		),
		format!(r#"{{"v":6,"back":"{code}","id":"{GUEST_ID}","key":"{long}"}}"#),
		format!(r#"{{"v":6,"back":"{code}","id":"{GUEST_ID}","key":7}}"#),
		format!(r#"{{"v":6,"host":true,"id":"{GUEST_ID}","key":"{NO_KEY}"}}"#),
		format!(r#"{{"v":6,"join":"{code}","id":"{GUEST_ID}","key":"{NO_KEY}"}}"#),
		format!(r#"{{"v":6,"list":true,"key":"{NO_KEY}"}}"#),
		r#"{"v":6,"host":true,"id":"'; DROP TABLE seats; --"}"#.to_string(),
	] {
		let mut client = connect(address).await;
		say(&mut client, &bad).await;
		assert_eq!(refused(&mut client).await, "unreadable request", "{bad}");
	}
	// A game's code is no longer one to join, with the away player's id or another.
	for hello in [
		joining(&code),
		format!(r#"{{"v":6,"join":"{code}","id":"{OTHER_ID}"}}"#),
	] {
		let mut client = connect(address).await;
		say(&mut client, &hello).await;
		assert_eq!(refused(&mut client).await, "no game with this code");
	}
	// The host heard nothing of all that, and the guest still has its seat.
	let mut guest = come_back(address, &code, GUEST_ID).await;
	assert_eq!(json(&mut guest).await["connected"], true);
	assert_eq!(json(&mut host).await["back"], true);
	// A seat taken again while its connection still stands: the old one is closed.
	let mut again = come_back(address, &code, GUEST_ID).await;
	assert_eq!(json(&mut again).await["connected"], true);
	assert_eq!(text(&mut guest).await, None);
	assert_eq!(json(&mut host).await["back"], true);
	say(&mut host, "to the new one").await;
	assert_eq!(text(&mut again).await, passed("to the new one"));
	say(&mut again, "from the new one").await;
	assert_eq!(text(&mut host).await, passed("from the new one"));
}

#[tokio::test]
async fn a_seat_is_not_kept_forever() {
	let limits = Limits {
		away_time: Duration::from_millis(400),
		..roomy()
	};
	let address = server(limits).await;
	let (mut host, guest, code) = known_pair(address).await;
	drop(guest);
	assert_eq!(json(&mut host).await["away"], true);
	assert_eq!(refused(&mut host).await, "the other player left");
	let mut late = come_back(address, &code, GUEST_ID).await;
	assert_eq!(refused(&mut late).await, "no game with this code");
	// Both gone: the game is forgotten at its time, with nobody there to end it.
	let (host, guest, code) = known_pair(address).await;
	drop(host);
	drop(guest);
	tokio::time::sleep(Duration::from_millis(700)).await;
	let mut late = come_back(address, &code, HOST_ID).await;
	assert_eq!(refused(&mut late).await, "no game with this code");
	// The two drop in turn, the second late: each is waited for from its own drop, so the
	// second is not out because the first's time is over.
	let (mut host, guest, code) = known_pair(address).await;
	drop(guest);
	assert_eq!(json(&mut host).await["away"], true);
	tokio::time::sleep(Duration::from_millis(150)).await;
	let mut guest = come_back(address, &code, GUEST_ID).await;
	assert_eq!(json(&mut guest).await["connected"], true);
	assert_eq!(json(&mut host).await["back"], true);
	tokio::time::sleep(Duration::from_millis(350)).await;
	drop(guest);
	assert_eq!(json(&mut host).await["away"], true);
	drop(host);
	tokio::time::sleep(Duration::from_millis(150)).await;
	let mut host = come_back(address, &code, HOST_ID).await;
	assert_eq!(json(&mut host).await["connected"], true);
}

#[tokio::test]
async fn ids_cannot_be_guessed_at_will() {
	let limits = Limits {
		tries: 3,
		per_address: 64,
		..Limits::default()
	};
	let address = server(limits).await;
	// A join that made the game is no try, and coming back for real is none, however often.
	let (mut host, mut guest, code) = known_pair(address).await;
	for _ in 0..8 {
		drop(guest);
		assert_eq!(json(&mut host).await["away"], true);
		guest = come_back(address, &code, GUEST_ID).await;
		assert_eq!(json(&mut guest).await["connected"], true);
		assert_eq!(json(&mut host).await["back"], true);
	}
	drop(guest);
	assert_eq!(json(&mut host).await["away"], true);
	for _ in 0..3 {
		let mut thief = come_back(address, &code, OTHER_ID).await;
		assert_eq!(refused(&mut thief).await, "no game with this code");
	}
	// Out of tries: even the right id is refused, and the game still waits.
	let mut guest = come_back(address, &code, GUEST_ID).await;
	assert_eq!(
		refused(&mut guest).await,
		"too many codes tried: wait a minute"
	);
	say(&mut host, "waiting").await;
	host.send(Message::Ping(Vec::new().into())).await.unwrap();
	assert!(matches!(
		timeout(PATIENCE, host.next()).await,
		Ok(Some(Ok(Message::Pong(_))))
	));
}

#[tokio::test]
async fn noise_does_not_stop_the_server() {
	let limits = Limits {
		hello_time: Duration::from_millis(500),
		..roomy()
	};
	let address = server(limits).await;
	let mut noise = Noise(0x9E37_79B9_7F4A_7C15);
	// Raw bytes where a WebSocket handshake is expected, some starting like one.
	for round in 0..60 {
		let mut raw = TcpStream::connect(address).await.unwrap();
		let mut bytes = noise.bytes(4096);
		if round % 3 == 0 {
			let mut start = b"GET / HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\n".to_vec();
			start.append(&mut bytes);
			bytes = start;
		}
		let _ = raw.write_all(&bytes).await;
		let _ = raw.shutdown().await;
	}
	// Any text as a first frame; any frames once linked.
	for _ in 0..40 {
		let mut client = connect(address).await;
		let words = String::from_utf8_lossy(&noise.bytes(400)).into_owned();
		let _ = client.send(Message::text(words)).await;
		let _ = text(&mut client).await;
	}
	for _ in 0..10 {
		let (mut host, guest) = pair(address).await;
		for _ in 0..20 {
			let bytes = noise.bytes(2000);
			let frame = match noise.next() % 4 {
				0 => Message::binary(bytes),
				1 => Message::Ping(bytes.into_iter().take(100).collect::<Vec<u8>>().into()),
				_ => Message::text(String::from_utf8_lossy(&bytes).into_owned()),
			};
			if host.send(frame).await.is_err() {
				break;
			}
		}
		drop(host);
		drop(guest);
	}
	// After all that, two players still meet.
	tokio::time::sleep(Duration::from_millis(700)).await;
	let (mut host, mut guest) = pair(address).await;
	say(&mut host, "still here").await;
	assert_eq!(text(&mut guest).await, passed("still here"));
}

// ==================
// MARK: Rooms
// ==================

/// Hosts a room with a name, and a password if one is given; returns the code.
async fn host_room(address: SocketAddr, name: &str, pass: Option<&str>) -> (Client, String) {
	let mut client = connect(address).await;
	let mut hello = serde_json::json!({ "v": 6, "host": true, "id": HOST_ID, "name": name });
	if let Some(pass) = pass {
		hello["pass"] = pass.into();
	}
	say(&mut client, &hello.to_string()).await;
	let code = json(&mut client).await["code"]
		.as_str()
		.expect("a code")
		.to_string();
	(client, code)
}

/// The open rooms the server lists.
async fn rooms(address: SocketAddr) -> Vec<serde_json::Value> {
	let mut client = connect(address).await;
	say(&mut client, r#"{"v":6,"list":true}"#).await;
	let answer = json(&mut client).await;
	assert_eq!(
		answer.as_object().unwrap().len(),
		1,
		"rooms and nothing else"
	);
	assert_eq!(text(&mut client).await, None, "closed after the list");
	answer["rooms"].as_array().expect("rooms").clone()
}

/// What a guest says to join `code` with a password.
fn joining_with(code: &str, pass: &str) -> String {
	serde_json::json!({ "v": 6, "join": code, "id": GUEST_ID, "pass": pass }).to_string()
}

#[tokio::test]
async fn named_rooms_are_listed_until_their_guest_comes() {
	let address = server(roomy()).await;
	assert!(rooms(address).await.is_empty());
	// A host without a name is in no list.
	let (_plain, _) = host(address).await;
	assert!(rooms(address).await.is_empty());
	let (mut open, open_code) = host_room(address, "Zed mirror", None).await;
	let (locked, locked_code) = host_room(address, "Friends only", Some("hunter2")).await;
	let listed = rooms(address).await;
	assert_eq!(
		listed,
		vec![
			serde_json::json!({ "code": locked_code, "name": "Friends only", "locked": true }),
			serde_json::json!({ "code": open_code, "name": "Zed mirror", "locked": false }),
		],
		"by name, a code, a name and whether it is locked: never the password"
	);
	// Joined: the room is no longer open.
	let mut guest = connect(address).await;
	say(&mut guest, &joining(&open_code)).await;
	assert_eq!(json(&mut guest).await["connected"], true);
	assert_eq!(json(&mut open).await["connected"], true);
	assert_eq!(rooms(address).await.len(), 1);
	// The two talk before any game: the waiting room's chat is theirs.
	say(&mut guest, "hello").await;
	assert_eq!(text(&mut open).await, passed("hello"));
	// A host that leaves takes its room with it.
	drop(locked);
	tokio::time::sleep(Duration::from_millis(300)).await;
	assert!(rooms(address).await.is_empty());
}

/// Games share a server, each at its own path: a list and a code know those of their path
/// alone, however the path is written.
#[tokio::test]
async fn the_rooms_of_a_path_are_apart() {
	let address = server(roomy()).await;
	let at = |path: &str| {
		let url = format!("ws://{address}{path}");
		async move { connect_async(url).await.unwrap().0 }
	};
	let listed = async |path: &str| {
		let mut client = at(path).await;
		say(&mut client, r#"{"v":6,"list":true}"#).await;
		let rooms = json(&mut client).await["rooms"].as_array().unwrap().clone();
		let names = rooms.iter().map(|room| room["name"].as_str().unwrap());
		names.map(String::from).collect::<Vec<_>>()
	};
	let mut hosts = Vec::new();
	for (path, name) in [("/play/one/", "One"), ("/play/two/", "Two"), ("", "None")] {
		let mut host = at(path).await;
		let hello = serde_json::json!({ "v": 6, "host": true, "id": HOST_ID, "name": name });
		say(&mut host, &hello.to_string()).await;
		let code = json(&mut host).await["code"].as_str().unwrap().to_string();
		hosts.push((host, code));
	}
	assert_eq!(listed("/play/one").await, ["One"]);
	assert_eq!(listed("//play/two/").await, ["Two"]);
	assert_eq!(listed("/").await, ["None"]);
	assert!(listed("/play").await.is_empty());
	// A path out of shape is the place with no name, not one a client makes up.
	assert_eq!(listed(&format!("/{}", "x".repeat(5000))).await, ["None"]);
	assert_eq!(listed("/a%20b").await, ["None"]);
	let code = hosts[0].1.clone();
	let mut lost = at("/play/two").await;
	say(&mut lost, &joining(&code)).await;
	assert_eq!(refused(&mut lost).await, "no game with this code");
	let mut guest = at("/play/one?x=1").await;
	say(&mut guest, &joining(&code)).await;
	assert_eq!(json(&mut guest).await["connected"], true);
	assert_eq!(json(&mut hosts[0].0).await["connected"], true);
}

#[tokio::test]
async fn a_locked_room_opens_only_with_its_password() {
	let address = server(roomy()).await;
	let (mut host, code) = host_room(address, "Locked", Some("pässword 1")).await;
	// No password, a wrong one, one that starts or ends the same, one of another length.
	let wrong = [
		joining(&code),
		joining_with(&code, "x"),
		joining_with(&code, "pässword"),
		joining_with(&code, "pässword 2"),
		joining_with(&code, "pässword 1 "),
		joining_with(&code, "PÄSSWORD 1"),
	];
	for hello in wrong {
		let mut guest = connect(address).await;
		say(&mut guest, &hello).await;
		assert_eq!(refused(&mut guest).await, "wrong password", "{hello}");
	}
	// The host still waits, and the room is still listed.
	assert_eq!(rooms(address).await.len(), 1);
	let mut guest = connect(address).await;
	say(&mut guest, &joining_with(&code, "pässword 1")).await;
	assert_eq!(json(&mut guest).await["connected"], true);
	assert_eq!(json(&mut host).await["connected"], true);
	// A room without a password takes a guest that gives one.
	let (mut open, code) = host_room(address, "Open", None).await;
	let mut guest = connect(address).await;
	say(&mut guest, &joining_with(&code, "whatever")).await;
	assert_eq!(json(&mut guest).await["connected"], true);
	assert_eq!(json(&mut open).await["connected"], true);
}

#[tokio::test]
async fn passwords_cannot_be_guessed_at_will() {
	let address = server(Limits {
		per_address: 64,
		tries: 5,
		..Limits::default()
	})
	.await;
	let (_host, code) = host_room(address, "Locked", Some("right")).await;
	for guess in 0..5 {
		let mut guest = connect(address).await;
		say(&mut guest, &joining_with(&code, &format!("guess {guess}"))).await;
		assert_eq!(refused(&mut guest).await, "wrong password");
	}
	// Even the right one waits now.
	let mut guest = connect(address).await;
	say(&mut guest, &joining_with(&code, "right")).await;
	assert_eq!(
		refused(&mut guest).await,
		"too many codes tried: wait a minute"
	);
}

#[tokio::test]
async fn a_room_name_or_password_out_of_shape_is_refused() {
	let address = server(roomy()).await;
	let hosting = |rest: &str| format!(r#"{{"v":6,"host":true,"id":"{HOST_ID}"{rest}}}"#);
	let long_name = format!(r#","name":"{}""#, "n".repeat(25));
	let long_pass = format!(r#","name":"ok","pass":"{}""#, "p".repeat(33));
	for bad in [
		hosting(r#","name":"""#),
		hosting(r#","name":" padded ""#),
		hosting(&long_name),
		hosting(r#","name":"two\nlines""#),
		hosting(r#","name":"bell\u0007""#),
		hosting(r#","name":"escape\u001b[31m""#),
		// Direction marks and characters nobody sees.
		hosting(r#","name":"evil\u202Eexe.txt""#),
		hosting(r#","name":"zero\u200Bwidth""#),
		hosting(r#","name":"isolate\u2066d""#),
		hosting(r#","name":"bom\uFEFF""#),
		hosting(r#","name":["a"]"#),
		hosting(r#","name":7"#),
		hosting(r#","name":"ok","pass":"""#),
		hosting(&long_pass),
		hosting(r#","name":"ok","pass":{"$ne":""}"#),
		hosting(r#","name":"ok","listed":true"#),
		// A name is a host's; a password is a host's or a guest's.
		format!(r#"{{"v":6,"join":"ABCDEF","id":"{GUEST_ID}","name":"ok"}}"#),
		format!(r#"{{"v":6,"back":"ABCDEF","id":"{GUEST_ID}","key":"{NO_KEY}","pass":"ok"}}"#),
		// A list asks for nothing else.
		format!(r#"{{"v":6,"list":true,"id":"{HOST_ID}"}}"#),
		r#"{"v":6,"list":true,"host":true}"#.to_string(),
		r#"{"v":6,"list":true,"join":"ABCDEF"}"#.to_string(),
		r#"{"v":6,"list":true,"name":"ok"}"#.to_string(),
		r#"{"v":6,"list":true,"pass":"ok"}"#.to_string(),
		r#"{"v":6,"list":"all"}"#.to_string(),
		r#"{"v":6,"list":false}"#.to_string(),
	] {
		let mut client = connect(address).await;
		say(&mut client, &bad).await;
		assert_eq!(refused(&mut client).await, "unreadable request", "{bad}");
	}
	assert!(rooms(address).await.is_empty(), "none of them made a room");
	// A name of the full length, in letters of several bytes, with markup in it: kept as it
	// is, and given back as text in JSON.
	let name = "<b>é\"'&amp;\\ ".to_string() + &"字".repeat(11);
	assert_eq!(name.chars().count(), 24);
	let (_host, code) = host_room(address, &name, Some(&"p".repeat(32))).await;
	assert_eq!(
		rooms(address).await,
		vec![serde_json::json!({ "code": code, "name": name, "locked": true })]
	);
}

#[tokio::test]
async fn a_list_is_short_and_not_asked_at_will() {
	let address = server(Limits {
		per_address: 64,
		list_rooms: 3,
		lists: 4,
		..Limits::default()
	})
	.await;
	let mut hosts = Vec::new();
	for index in 0..6 {
		hosts.push(host_room(address, &format!("Room {index}"), None).await);
	}
	for _ in 0..4 {
		let listed = rooms(address).await;
		let names: Vec<_> = listed.iter().map(|room| room["name"].clone()).collect();
		assert_eq!(names, ["Room 0", "Room 1", "Room 2"]);
	}
	let mut client = connect(address).await;
	say(&mut client, r#"{"v":6,"list":true}"#).await;
	assert_eq!(
		refused(&mut client).await,
		"too many lists asked: wait a minute"
	);
	// Those who wait are not disturbed by it.
	let (mut host, code) = hosts.pop().unwrap();
	let mut guest = connect(address).await;
	say(&mut guest, &joining(&code)).await;
	assert_eq!(json(&mut guest).await["connected"], true);
	assert_eq!(json(&mut host).await["connected"], true);
}

// ==================
// MARK: Status
// ==================

/// A server with a status listener: the players' address and the panel's.
async fn server_with_status(limits: Limits) -> (SocketAddr, SocketAddr) {
	let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let status = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let addresses = (listener.local_addr().unwrap(), status.local_addr().unwrap());
	tokio::spawn(serve_with_status(listener, Some(status), limits));
	addresses
}

/// Everything the status listener sends back to `request`, until it closes.
async fn status_answer(address: SocketAddr, request: &[u8]) -> String {
	let mut stream = TcpStream::connect(address).await.unwrap();
	let _ = stream.write_all(request).await;
	let mut answer = Vec::new();
	let _ = timeout(PATIENCE, stream.read_to_end(&mut answer))
		.await
		.expect("the status listener answers or closes in time");
	String::from_utf8(answer).unwrap()
}

/// The status, as a panel asks for it.
async fn status(address: SocketAddr) -> serde_json::Value {
	let answer = status_answer(address, b"GET / HTTP/1.1\r\nHost: relay\r\n\r\n").await;
	let (head, body) = answer.split_once("\r\n\r\n").expect("a head and a body");
	assert!(head.starts_with("HTTP/1.1 200 OK\r\n"), "{head}");
	assert!(head.contains("Content-Type: application/json"));
	assert!(head.contains(&format!("Content-Length: {}", body.len())));
	serde_json::from_str(body).unwrap()
}

#[tokio::test]
async fn the_status_tells_what_is_open_and_no_secret() {
	let (address, panel) = server_with_status(roomy()).await;
	let empty = status(panel).await;
	assert_eq!(empty["protocol"], 6);
	assert_eq!(empty["connections"], 0);
	assert_eq!(empty["open"], 0);
	assert_eq!(empty["games"], 0);

	let (_plain, plain_code) = host(address).await;
	let (_locked, locked_code) = host_room(address, "Friends only", Some("hunter2")).await;
	let (_host, _guest, game_code) = known_pair(address).await;
	let now = status(panel).await;
	assert_eq!(now["connections"], 4);
	assert_eq!(now["addresses"], 1);
	assert_eq!(now["open"], 2);
	assert_eq!(now["games"], 1);
	let rooms = now["rooms"].as_array().unwrap();
	assert_eq!(rooms.len(), 2, "the oldest first");
	assert_eq!(rooms[0]["name"], serde_json::Value::Null);
	assert_eq!(rooms[0]["locked"], false);
	assert_eq!(rooms[1]["name"], "Friends only");
	assert_eq!(rooms[1]["locked"], true);
	assert_eq!(now["playing"][0]["here"], 2);
	// No code (a key to a room), no password, no id of a player, no key of a game.
	let text = now.to_string();
	let game_key = key_of(&game_code);
	assert_ne!(game_key, NO_KEY);
	for secret in [
		game_key.as_str(),
		plain_code.as_str(),
		locked_code.as_str(),
		game_code.as_str(),
		"hunter2",
		HOST_ID,
		GUEST_ID,
	] {
		assert!(!text.contains(secret), "the status holds {secret}");
	}
}

#[tokio::test]
async fn the_status_lists_only_so_many_rooms() {
	let (address, panel) = server_with_status(Limits {
		status_rooms: 2,
		..roomy()
	})
	.await;
	let mut hosts = Vec::new();
	for _ in 0..5 {
		hosts.push(host(address).await);
	}
	let now = status(panel).await;
	assert_eq!(now["open"], 5, "the count is whole");
	assert_eq!(now["rooms"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn a_hostile_status_request_is_closed_and_the_rest_goes_on() {
	let (address, panel) = server_with_status(Limits {
		status_time: Duration::from_millis(300),
		status_connections: 2,
		..roomy()
	})
	.await;
	// Whatever is asked, the same answer: nothing of the request is read for its meaning.
	let odd = status_answer(
		panel,
		b"DELETE /../../etc/passwd?code=AAAAAA HTTP/1.1\r\nX-Forwarded-For: 1.2.3.4\r\n\r\n",
	)
	.await;
	assert!(odd.starts_with("HTTP/1.1 200 OK\r\n"));
	assert!(!odd.contains("passwd"), "nothing of the request comes back");
	// A head that never ends, and one that is too long: closed, unanswered.
	assert_eq!(status_answer(panel, b"GET / HTTP/1.1\r\n").await, "");
	assert_eq!(status_answer(panel, &[b'a'; 8192]).await, "");
	assert_eq!(status_answer(panel, &[0xff; 64]).await, "");
	// Silent connections take every place: one more is closed, and none of it reaches
	// the players' listener.
	let silent = [
		TcpStream::connect(panel).await.unwrap(),
		TcpStream::connect(panel).await.unwrap(),
	];
	tokio::time::sleep(Duration::from_millis(50)).await;
	assert_eq!(status_answer(panel, b"GET / HTTP/1.1\r\n\r\n").await, "");
	let (_host, _guest) = pair(address).await;
	// Their time over, the places are free again.
	tokio::time::sleep(Duration::from_millis(400)).await;
	assert_eq!(status(panel).await["games"], 1);
	drop(silent);
}

#[tokio::test]
async fn players_cannot_ask_for_the_status() {
	let (address, _panel) = server_with_status(roomy()).await;
	// On the players' listener a plain request is no WebSocket: no status comes back.
	let answer = status_answer(address, b"GET / HTTP/1.1\r\nHost: relay\r\n\r\n").await;
	assert!(!answer.contains("connections"), "{answer}");
}

/// Limits of a server that just started again: a game it does not know may be opened.
fn restarted() -> Limits {
	Limits {
		reopen_time: Duration::from_secs(600),
		..roomy()
	}
}

/// A code as the server draws them, that it never drew here.
const OLD_CODE: &str = "ABCDEF";
/// The key of a game of before the restart, as both its players hold it.
const OLD_KEY: &str = "0f1e2d3c4b5a69788796a5b4c3d2e1f0";

#[tokio::test]
async fn a_game_of_before_a_restart_is_opened_again_by_its_two_players() {
	let address = server(restarted()).await;
	// The first one back opens it and waits, as if the other were away.
	let mut host = come_back_with(address, OLD_CODE, HOST_ID, OLD_KEY).await;
	let linked = json(&mut host).await;
	assert_eq!(linked["connected"], true);
	assert_eq!(linked["key"], OLD_KEY);
	assert_eq!(json(&mut host).await["away"], true);
	// The other comes with the same key and another id: the two are linked again.
	let mut guest = come_back_with(address, OLD_CODE, GUEST_ID, OLD_KEY).await;
	let linked = json(&mut guest).await;
	assert_eq!(linked["connected"], true);
	assert_eq!(linked["key"], OLD_KEY);
	assert_eq!(json(&mut host).await["back"], true);
	for words in ["one", "two"] {
		say(&mut host, words).await;
		assert_eq!(text(&mut guest).await, passed(words));
		say(&mut guest, words).await;
		assert_eq!(text(&mut host).await, passed(words));
	}
	// From here it is a game as any other: each seat is its player's alone.
	drop(guest);
	assert_eq!(json(&mut host).await["away"], true);
	let mut thief = come_back_with(address, OLD_CODE, OTHER_ID, OLD_KEY).await;
	assert_eq!(refused(&mut thief).await, "no game with this code");
	let mut guest = come_back_with(address, OLD_CODE, GUEST_ID, OLD_KEY).await;
	assert_eq!(json(&mut guest).await["connected"], true);
	assert_eq!(json(&mut host).await["back"], true);
	say(&mut guest, "still here").await;
	assert_eq!(text(&mut host).await, passed("still here"));
}

#[tokio::test]
async fn a_game_opened_again_is_entered_only_with_its_key() {
	let address = server(restarted()).await;
	let mut host = come_back_with(address, OLD_CODE, HOST_ID, OLD_KEY).await;
	assert_eq!(json(&mut host).await["connected"], true);
	assert_eq!(json(&mut host).await["away"], true);
	// Without the key: no game, with any id, the one seated too. The one waiting hears
	// nothing of it and keeps the seat.
	for id in [GUEST_ID, OTHER_ID, HOST_ID] {
		let mut thief = come_back_with(address, OLD_CODE, id, NO_KEY).await;
		assert_eq!(refused(&mut thief).await, "no game with this code");
	}
	// It is no code to join, and no host is given it.
	let mut client = connect(address).await;
	say(&mut client, &joining(OLD_CODE)).await;
	assert_eq!(refused(&mut client).await, "no game with this code");
	// The one seated may come back to it before the other came: the old line is closed.
	let mut again = come_back_with(address, OLD_CODE, HOST_ID, OLD_KEY).await;
	assert_eq!(json(&mut again).await["connected"], true);
	assert_eq!(json(&mut again).await["away"], true);
	assert_eq!(text(&mut host).await, None);
	// The other seat is still kept for the one with the key.
	let mut guest = come_back_with(address, OLD_CODE, GUEST_ID, OLD_KEY).await;
	assert_eq!(json(&mut guest).await["connected"], true);
	assert_eq!(json(&mut again).await["back"], true);
	// Two seats and no more: a third with the key is nobody.
	let mut third = come_back_with(address, OLD_CODE, OTHER_ID, OLD_KEY).await;
	assert_eq!(refused(&mut third).await, "no game with this code");
	say(&mut guest, "we go on").await;
	assert_eq!(text(&mut again).await, passed("we go on"));
}

#[tokio::test]
async fn no_game_is_opened_again_long_after_the_start_or_out_of_shape() {
	// Past the time (here none at all), an unknown code is no game, whatever the key.
	let address = server(roomy()).await;
	let mut late = come_back_with(address, OLD_CODE, HOST_ID, OLD_KEY).await;
	assert_eq!(refused(&mut late).await, "no game with this code");
	// In time, only a code as the server draws them is opened.
	let address = server(restarted()).await;
	for code in ["abcdef", "ABCDE", "ABCDEFG", "ABCDEI", "../../", ""] {
		let mut client = come_back_with(address, code, HOST_ID, OLD_KEY).await;
		assert_eq!(
			refused(&mut client).await,
			"no game with this code",
			"{code}"
		);
	}
	// A code a host waits on is that host's: nobody comes back to it, and its guest joins.
	let (mut waiting, code) = host(address).await;
	let mut thief = come_back_with(address, &code, OTHER_ID, OLD_KEY).await;
	assert_eq!(refused(&mut thief).await, "no game with this code");
	let mut guest = connect(address).await;
	say(&mut guest, &joining(&code)).await;
	assert_eq!(json(&mut guest).await["connected"], true);
	assert_eq!(json(&mut waiting).await["connected"], true);
	// A game going on is not opened over: its key is the server's own.
	let mut thief = come_back_with(address, &code, OTHER_ID, OLD_KEY).await;
	assert_eq!(refused(&mut thief).await, "no game with this code");
	say(&mut guest, "untouched").await;
	assert_eq!(text(&mut waiting).await, passed("untouched"));
}

#[tokio::test]
async fn games_are_not_opened_again_at_will() {
	// Opening one is a code tried: an address opens only so many in a minute.
	let address = server(Limits {
		tries: 3,
		..restarted()
	})
	.await;
	let mut held = Vec::new();
	for code in ["ABCDEF", "ABCDEG", "ABCDEH"] {
		let mut client = come_back_with(address, code, HOST_ID, OLD_KEY).await;
		assert_eq!(json(&mut client).await["connected"], true, "{code}");
		held.push(client);
	}
	let mut more = come_back_with(address, "ABCDEJ", HOST_ID, OLD_KEY).await;
	assert_eq!(
		refused(&mut more).await,
		"too many codes tried: wait a minute"
	);
}

#[tokio::test]
async fn a_game_opened_again_does_not_wait_forever() {
	let address = server(Limits {
		away_time: Duration::from_millis(300),
		..restarted()
	})
	.await;
	let mut host = come_back_with(address, OLD_CODE, HOST_ID, OLD_KEY).await;
	assert_eq!(json(&mut host).await["connected"], true);
	assert_eq!(json(&mut host).await["away"], true);
	// Nobody came: there is no such game. Nobody left it, so it is nobody's win (a player
	// back too late to a game that ended opens one like this).
	assert_eq!(refused(&mut host).await, "no game with this code");
	// Left by its one player, it is forgotten at that time too: the code is free again,
	// here opened anew with another key.
	let alone = come_back_with(address, OLD_CODE, HOST_ID, OLD_KEY).await;
	drop(alone);
	tokio::time::sleep(Duration::from_millis(600)).await;
	let mut other = come_back_with(address, OLD_CODE, OTHER_ID, NO_KEY).await;
	assert_eq!(json(&mut other).await["connected"], true);
}

/// A folder of its own for a test's reports, empty.
fn folder(name: &str) -> PathBuf {
	let folder = std::env::temp_dir().join(format!("axrelay-{}-{name}", std::process::id()));
	let _ = std::fs::remove_dir_all(&folder);
	folder
}

/// Limits of a server that keeps reports in `folder`, wide enough for a test.
fn reporting(folder: &Path) -> Limits {
	Limits {
		reports: Some(folder.to_owned()),
		reports_each: 1000,
		reports_all: 1000,
		..roomy()
	}
}

/// What a client says to send a report of one file of `bytes` bytes.
fn reporting_of(bytes: usize) -> String {
	format!(r#"{{"v":6,"report":[{{"name":"message.txt","bytes":{bytes}}}]}}"#)
}

/// Asks to send a report of one file of `bytes` bytes.
async fn reporter(address: SocketAddr, bytes: usize) -> Client {
	let mut client = connect(address).await;
	say(&mut client, &reporting_of(bytes)).await;
	client
}

/// Sends `words` as a report, in one frame, and returns the last answer.
async fn report(address: SocketAddr, words: &str) -> serde_json::Value {
	let mut client = reporter(address, words.len()).await;
	assert_eq!(json(&mut client).await["ready"], true);
	say(&mut client, words).await;
	json(&mut client).await
}

/// The names in `folder`, sorted.
fn names(folder: &Path) -> Vec<String> {
	let mut names: Vec<String> = std::fs::read_dir(folder)
		.unwrap()
		.map(|entry| entry.unwrap().file_name().into_string().unwrap())
		.collect();
	names.sort_unstable();
	names
}

/// The files of the only report in `folder`: their names and texts.
fn kept_files(folder: &Path) -> Vec<(String, String)> {
	let names = names(folder);
	let [name] = names.as_slice() else {
		panic!("one report, not {names:?}");
	};
	let file = std::fs::File::open(folder.join(name)).unwrap();
	let mut zip = zip::ZipArchive::new(file).unwrap();
	(0..zip.len())
		.map(|at| {
			let mut inside = zip.by_index(at).unwrap();
			let mut text = String::new();
			inside.read_to_string(&mut text).unwrap();
			(inside.name().unwrap().to_string(), text)
		})
		.collect()
}

/// The text of the only report in `folder`, of one file.
fn kept(folder: &Path) -> String {
	let mut files = kept_files(folder);
	assert_eq!(files.len(), 1);
	let (name, text) = files.remove(0);
	assert_eq!(name, "message.txt");
	text
}

#[tokio::test]
async fn a_reports_files_are_kept_apart() {
	let folder = folder("files");
	let address = server(reporting(&folder)).await;
	let files = [
		("message.txt", "é: it stopped"),
		("info.txt", "a\nb\n"),
		("game.axgame", r#"{"axgame":1}"#),
	];
	let said: Vec<_> = files
		.iter()
		.map(|(name, text)| serde_json::json!({ "name": name, "bytes": text.len() }))
		.collect();
	let hello = serde_json::json!({ "v": 6, "report": said }).to_string();
	let mut client = connect(address).await;
	say(&mut client, &hello).await;
	assert_eq!(json(&mut client).await["ready"], true);
	// A frame may hold the end of one and the start of the next.
	say(&mut client, "é: it stoppeda").await;
	say(&mut client, "\nb\n{\"axgame\":1}").await;
	assert_eq!(json(&mut client).await["reported"], true);
	let kept: Vec<(String, String)> = files.map(|(a, b)| (a.into(), b.into())).into();
	assert_eq!(kept_files(&folder), kept);
	// Two files whose border falls inside a letter; one that is blank.
	for (first, words) in [(1, "é!"), (2, "  !")] {
		let hello = serde_json::json!({ "v": 6, "report": [
			{ "name": "a.txt", "bytes": first },
			{ "name": "b.txt", "bytes": words.len() - first },
		]});
		let mut client = connect(address).await;
		say(&mut client, &hello.to_string()).await;
		assert_eq!(json(&mut client).await["ready"], true);
		say(&mut client, words).await;
		assert_eq!(refused(&mut client).await, "unreadable report");
	}
	assert_eq!(names(&folder).len(), 1);
	std::fs::remove_dir_all(&folder).unwrap();
}

#[tokio::test]
async fn a_report_is_kept_zipped_under_the_servers_own_name() {
	let folder = folder("kept");
	let address = server(reporting(&folder)).await;
	// In several frames, larger together than one may be.
	let words = "é: a line of a game\n".repeat(8000);
	assert!(words.len() > 64 << 10);
	let mut client = reporter(address, words.len()).await;
	assert_eq!(json(&mut client).await["ready"], true);
	for part in words
		.as_bytes()
		.chunks("é: a line of a game\n".len() * 1000)
	{
		say(&mut client, std::str::from_utf8(part).unwrap()).await;
	}
	assert_eq!(json(&mut client).await["reported"], true);
	assert_eq!(text(&mut client).await, None, "closed once kept");
	assert_eq!(kept(&folder), words);
	let name = &names(&folder)[0];
	// report-YYYYMMDD-HHMMSS-xxxxxxxx.zip
	assert_eq!(name.len(), "report-20261229-141503-0a1b2c3d.zip".len());
	assert!(
		name.starts_with("report-") && name.ends_with(".zip"),
		"{name}"
	);
	std::fs::remove_dir_all(&folder).unwrap();
}

#[tokio::test]
async fn a_report_holds_text_only_and_never_names_a_file() {
	let folder = folder("clean");
	let address = server(reporting(&folder)).await;
	let words = "../../etc/passwd\r\n$(rm -rf /)\u{202E}<script>\u{FEFF}";
	assert_eq!(report(address, words).await["reported"], true);
	assert_eq!(kept(&folder), "../../etc/passwd\n$(rm -rf /)<script>");
	// Binary said to be text: a program, an archive, a terminal's orders.
	for binary in [
		"MZ\u{90}\0\u{3}\0\0\0",
		"\u{7f}ELF\u{2}\u{1}",
		"PK\u{3}\u{4}",
		"fine, then\0",
		"\u{1b}[2J",
	] {
		let answer = report(address, binary).await;
		assert_eq!(answer["error"], "a report is text only", "{binary:?}");
	}
	// Bytes that are no UTF-8, in a frame that says it is text: cut off.
	let mut client = reporter(address, 4).await;
	assert_eq!(json(&mut client).await["ready"], true);
	let raw = tokio_tungstenite::tungstenite::protocol::frame::Frame::message(
		vec![0xFF, 0xD8, 0xFF, 0xE0],
		tokio_tungstenite::tungstenite::protocol::frame::coding::OpCode::Data(
			tokio_tungstenite::tungstenite::protocol::frame::coding::Data::Text,
		),
		true,
	);
	client.send(Message::Frame(raw)).await.unwrap();
	assert_eq!(text(&mut client).await, None);
	// Nothing left once cleaned: nothing is kept.
	let answer = report(address, " \n\u{200B}").await;
	assert_eq!(answer["error"], "unreadable report");
	assert_eq!(names(&folder).len(), 1);
	std::fs::remove_dir_all(&folder).unwrap();
}

#[tokio::test]
async fn a_report_out_of_shape_is_refused_and_nothing_is_kept() {
	let folder = folder("shape");
	let address = server(Limits {
		report_bytes: 1000,
		..reporting(&folder)
	})
	.await;
	let file = r#"{"name":"a.txt","bytes":10}"#;
	// A report of one file, one of its fields said otherwise.
	let one = |field: &str, value: &str| {
		let (name, bytes) = match field {
			"name" => (value, "10"),
			"bytes" => (r#""a.txt""#, value),
			_ => (r#""a.txt""#, "10"),
		};
		let more = if field == "path" {
			format!(r#","path":{value}"#)
		} else {
			String::new()
		};
		format!(r#"{{"v":6,"report":[{{"name":{name},"bytes":{bytes}{more}}}]}}"#)
	};
	let nine: Vec<String> = (0..9)
		.map(|at| format!(r#"{{"name":"a{at}.txt","bytes":1}}"#))
		.collect();
	for bad in [
		r#"{"v":6,"report":10}"#.to_string(),
		r#"{"v":6,"report":[]}"#.to_string(),
		reporting_of(0),
		one("bytes", "-1"),
		one("bytes", "1.5"),
		one("bytes", r#""10""#),
		one("bytes", "99999999999999999999999"),
		// Names that are a path, run at a click, or are not plain; one said twice.
		one("name", r#""../x.txt""#),
		one("name", r#""/etc/x.txt""#),
		one("name", r#""c:\\x.txt""#),
		one("name", r#""x.exe""#),
		one("name", r#""x.txt.bat""#),
		one("name", r#""nul.txt""#),
		one("name", r#""x\u0000.txt""#),
		one("path", r#""x""#),
		format!(r#"{{"v":6,"report":[{file},{file}]}}"#),
		format!(r#"{{"v":6,"report":[{}]}}"#, nine.join(",")),
		format!(r#"{{"v":6,"report":[{file}],"list":true}}"#),
		format!(r#"{{"v":6,"report":[{file}],"name":"../x"}}"#),
		format!(r#"{{"v":6,"report":[{file}],"file":"../x"}}"#),
		format!(r#"{{"v":6,"report":[{file}],"id":"{HOST_ID}"}}"#),
		format!(r#"{{"v":6,"report":[{file}],"host":true,"id":"{HOST_ID}"}}"#),
	] {
		let mut client = connect(address).await;
		say(&mut client, &bad).await;
		assert_eq!(refused(&mut client).await, "unreadable request", "{bad}");
	}
	let mut client = reporter(address, 1001).await;
	assert_eq!(refused(&mut client).await, "the report is too large");
	// Sizes that would pass the largest number there is, added up.
	let huge = format!(
		r#"{{"v":6,"report":[{{"name":"a.txt","bytes":{0}}},{{"name":"b.txt","bytes":{0}}}]}}"#,
		usize::MAX
	);
	let mut client = connect(address).await;
	say(&mut client, &huge).await;
	assert_eq!(refused(&mut client).await, "the report is too large");
	// More than was announced, and frames that hold nothing.
	for words in ["12345678901", ""] {
		let mut client = reporter(address, 10).await;
		assert_eq!(json(&mut client).await["ready"], true);
		say(&mut client, words).await;
		assert_eq!(refused(&mut client).await, "unreadable report");
	}
	// Cut in too many pieces.
	let mut client = reporter(address, 1000).await;
	assert_eq!(json(&mut client).await["ready"], true);
	for _ in 0..257 {
		say(&mut client, "a").await;
	}
	assert_eq!(refused(&mut client).await, "unreadable report");
	// Bytes that are no text.
	let mut client = reporter(address, 4).await;
	assert_eq!(json(&mut client).await["ready"], true);
	client
		.send(Message::binary(vec![0x50, 0x4b, 0x03, 0x04]))
		.await
		.unwrap();
	assert_eq!(refused(&mut client).await, "a report is text only");
	// A frame larger than any may be, and one given up halfway.
	let mut client = reporter(address, 1000).await;
	assert_eq!(json(&mut client).await["ready"], true);
	let _ = client.send(Message::text("a".repeat(70 << 10))).await;
	assert_eq!(text(&mut client).await, None);
	let mut client = reporter(address, 1000).await;
	assert_eq!(json(&mut client).await["ready"], true);
	say(&mut client, "half").await;
	drop(client);
	tokio::time::sleep(Duration::from_millis(200)).await;
	assert!(names(&folder).is_empty());
	// Whatever was sent, players still meet and a good report is still kept.
	pair(address).await;
	assert_eq!(report(address, "good").await["reported"], true);
	std::fs::remove_dir_all(&folder).unwrap();
}

#[tokio::test]
async fn a_server_given_no_folder_takes_no_report() {
	let address = server(roomy()).await;
	let mut client = reporter(address, 10).await;
	assert_eq!(
		refused(&mut client).await,
		"this server takes no bug reports"
	);
}

#[tokio::test]
async fn reports_are_not_sent_at_will() {
	let too_many = "too many reports: try again later";
	// From one address: those given up halfway count too.
	let folder = folder("flood");
	let address = server(Limits {
		reports_each: 2,
		..reporting(&folder)
	})
	.await;
	let mut client = reporter(address, 10).await;
	assert_eq!(json(&mut client).await["ready"], true);
	drop(client);
	assert_eq!(report(address, "one").await["reported"], true);
	let mut client = reporter(address, 10).await;
	assert_eq!(refused(&mut client).await, too_many);
	assert_eq!(names(&folder).len(), 1);
	// From everyone together, each from an address of their own (as a proxy tells them).
	let address = server(Limits {
		reports_each: 1,
		reports_all: 2,
		trust_proxy: true,
		..reporting(&folder)
	})
	.await;
	for (from, taken) in [(1, true), (2, true), (3, false)] {
		let mut client = connect_as(address, &format!("203.0.113.{from}")).await;
		say(&mut client, &reporting_of(10)).await;
		if taken {
			assert_eq!(json(&mut client).await["ready"], true);
		} else {
			assert_eq!(refused(&mut client).await, too_many);
		}
	}
	std::fs::remove_dir_all(&folder).unwrap();
}

#[tokio::test]
async fn a_slow_report_is_not_waited_for_and_few_come_at_once() {
	let folder = folder("slow");
	let address = server(Limits {
		reports_at_once: 1,
		report_time: Duration::from_millis(600),
		..reporting(&folder)
	})
	.await;
	let mut slow = reporter(address, 10).await;
	assert_eq!(json(&mut slow).await["ready"], true);
	let mut second = reporter(address, 10).await;
	assert_eq!(
		refused(&mut second).await,
		"the server is busy: try again in a minute"
	);
	assert_eq!(refused(&mut slow).await, "the report took too long");
	// Its place is free again.
	assert_eq!(report(address, "quick").await["reported"], true);
	std::fs::remove_dir_all(&folder).unwrap();
}

#[tokio::test]
async fn the_folder_of_reports_does_not_grow_forever() {
	let full = "the server can keep no more reports";
	let folder = folder("full");
	let address = server(Limits {
		reports_files: 2,
		..reporting(&folder)
	})
	.await;
	for _ in 0..2 {
		assert_eq!(report(address, "one more").await["reported"], true);
	}
	assert_eq!(report(address, "one more").await["error"], full);
	let address = server(Limits {
		reports_bytes: 1000,
		..reporting(&folder)
	})
	.await;
	assert_eq!(report(address, &"a".repeat(990)).await["error"], full);
	assert_eq!(names(&folder).len(), 2);
	// Taken away by the server's owner, there is room again.
	for name in names(&folder) {
		std::fs::remove_file(folder.join(name)).unwrap();
	}
	assert_eq!(report(address, &"a".repeat(990)).await["reported"], true);
	std::fs::remove_dir_all(&folder).unwrap();
}

/// Behind a proxy, with two tries an address.
fn proxied() -> Limits {
	Limits {
		tries: 2,
		trust_proxy: true,
		..roomy()
	}
}

/// Tries a code that is no game's with these lines of the proxy's header: what is answered.
async fn guess(address: SocketAddr, lines: &[&str]) -> String {
	let mut guest = connect_through(address, lines).await;
	say(&mut guest, &joining("ZZZZZZ")).await;
	refused(&mut guest).await
}

const NO_GAME: &str = "no game with this code";
const TOO_MANY: &str = "too many codes tried: wait a minute";

/// One host has every address of its /64: they are counted as one. The next network, and an
/// IPv4 address however it is written, are each their own.
#[tokio::test]
async fn the_addresses_of_one_network_share_their_limits() {
	let address = server(proxied()).await;
	assert_eq!(guess(address, &["2001:db8:1:2::1"]).await, NO_GAME);
	assert_eq!(guess(address, &["2001:db8:1:2:a:b:c:d"]).await, NO_GAME);
	assert_eq!(guess(address, &["2001:db8:1:2:ffff::9"]).await, TOO_MANY);
	assert_eq!(guess(address, &["2001:db8:1:3::1"]).await, NO_GAME);
	assert_eq!(guess(address, &["192.0.2.1"]).await, NO_GAME);
	assert_eq!(guess(address, &["::ffff:192.0.2.1"]).await, NO_GAME);
	assert_eq!(guess(address, &["192.0.2.1"]).await, TOO_MANY);
	assert_eq!(guess(address, &["::ffff:192.0.2.2"]).await, NO_GAME);
}

/// The same for the places held at once.
#[tokio::test]
async fn the_addresses_of_one_network_share_their_places() {
	let limits = Limits {
		per_address: 1,
		..proxied()
	};
	let address = server(limits).await;
	let _first = connect_as(address, "2001:db8:1:2::1").await;
	let mut second = connect_as(address, "2001:db8:1:2::2").await;
	assert_eq!(
		refused(&mut second).await,
		"too many connections from your address"
	);
}

/// Without an address of the proxy's that reads as one, a client is counted on the proxy's own:
/// it never goes uncounted.
#[tokio::test]
async fn a_header_that_names_no_address_is_the_proxys_own() {
	let address = server(proxied()).await;
	assert_eq!(guess(address, &[]).await, NO_GAME);
	assert_eq!(guess(address, &["not an address"]).await, NO_GAME);
	for odd in ["", "192.0.2.1,", "192.0.2.1:443", "unknown"] {
		assert_eq!(guess(address, &[odd]).await, TOO_MANY, "{odd}");
	}
	assert_eq!(guess(address, &["192.0.2.1"]).await, NO_GAME);
}

/// What a client writes in the proxy's header is not believed, in a line of its own or in the
/// one the proxy goes on with.
#[tokio::test]
async fn a_client_does_not_choose_its_address() {
	let address = server(proxied()).await;
	assert_eq!(
		guess(address, &["198.51.100.1", "192.0.2.1"]).await,
		NO_GAME
	);
	assert_eq!(guess(address, &["198.51.100.2, 192.0.2.1"]).await, NO_GAME);
	assert_eq!(
		guess(address, &["198.51.100.3", "192.0.2.1"]).await,
		TOO_MANY
	);
	assert_eq!(
		guess(address, &["198.51.100.4", "198.51.100.5, 192.0.2.1"]).await,
		TOO_MANY
	);
}
