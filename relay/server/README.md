# AxRelay

The common server two players meet on by a code, from anywhere (`arbiter-x-relay-server`, program
`axrelay`). It knows no game: any client built on Arbiter X can use it.

**Today it is a relay** (step 1 of 2). One client hosts and is given a code; the other joins
with it; from then on the server passes each message of one to the other, unread. The two
clients run the game and check each other, as on a local network. Step 2, the server running
the game and being its authority, is not built.

## Run it

```bash
cargo run --release -p arbiter-x-relay-server             # listens on 127.0.0.1:8765
./target/release/axrelay --listen 127.0.0.1:8765 --trust-proxy
./target/release/axrelay --help
./target/release/axrelay --version                       # axrelay X.Y.Z
```

It speaks plain WebSocket and listens on this machine only by default. **Put a reverse
proxy with TLS in front of it**: clients refuse a server without encryption (`wss://`; plain
`ws://` is accepted for `localhost` only, to try a server). With Caddy, which gets and renews
the certificate itself:

```
ax.bitsycore.com {
	handle /endpoints/GAME/* {
		reverse_proxy 127.0.0.1:8765
	}
}
```

Each game has its own path on one host (`/endpoints/mygame/`). The rooms of a path are apart:
the list holds those of the path it was asked at, and a code opens a game only where its host
connected. Several games can share one server; the proxy may give one its own.

Behind a proxy, start it with `--trust-proxy`: the limits per address then use the address
the proxy saw (the last entry of `X-Forwarded-For`). Never use that flag when clients reach
the server directly: they could then claim any address. Keep the proxy's own limits on
(connection counts, a request size limit); they come before the server's.

Run it as a user of its own with no rights (systemd: `DynamicUser=yes`, `NoNewPrivileges=yes`,
`ProtectSystem=strict`, `MemoryMax=`). It reads no file, and writes none but the bug reports
below.

### Bug reports

`--reports FOLDER` keeps what players report, one zip each, in that folder (made if it is
missing). Without the flag every report is refused.

```
report-20261229-141503-0a1b2c3d.zip     the time it came (UTC), eight random digits
├─ message.txt                          the files the client sent, as text
├─ info.txt
└─ game.axgame
```

To the server a report is a few files of text and no more: it does not parse them, and does
not know what they are about (the names above are AxTable's). A name is small letters,
digits and dashes, then `.txt`, `.json` or `.axgame`: no path, and nothing a click would
run. **Only text is kept**: a binary frame, bytes that are not UTF-8 or a control character
other than the end of a line and the tab (every program, archive and picture holds some)
refuse the whole report. Marks that hide or turn text are removed. The zip's name is the
server's own, and nothing it knows of the sender (an address) is kept. **What is in it is
still a stranger's words**: read it as text, run nothing from it, and show it on a page as
text, never as HTML. It holds what players send of themselves: keep the folder private, and
delete what is dealt with (a full folder refuses the next ones).

### What is open now, for the machine's own panel

`--status ADDRESS:PORT` opens a second listener that answers any HTTP request with what is
open at that moment, as JSON:

```
{"server":"0.10.1","protocol":6,"up":86400,"connections":4,"addresses":3,
 "open":1,"games":1,
 "rooms":[{"name":"Friends only","locked":true,"age":42}],
 "playing":[{"here":2,"age":613}]}
```

Ages and `up` are seconds; `rooms` are the hosts waiting (a name only if the room is
listed) and `playing` the games going on (`here`: players connected, the other is away),
the oldest first, 200 of each at most while the counts are whole. It never holds a code, a
password, a player's id or an address, and nothing of the request is used. A room's name is
a player's text: a page that shows it writes it as text, never as HTML.

It is not for players: bind it to this machine or to a private network only
(`--status 127.0.0.1:8766`), and put the panel that reads it behind a login. It is off
unless the flag is given.

The players' clients need its address. A game's client holds its default (one path per
game, `wss://HOST/endpoints/GAME/`, so one host serves several). A player can name another
in the game's settings, after a warning; one given as `https://…` is kept as `wss://…`.

## The protocol (version 6)

Text frames of JSON over one WebSocket.

1. The client's first frame, within 10 seconds, at most 512 bytes:
   `{"v":6,"host":true,"id":"…"}`, `{"v":6,"join":"ABCDEF","id":"…"}`,
   `{"v":6,"back":"ABCDEF","id":"…","key":"…"}` to come back to a game, or
   `{"v":6,"list":true}` for the open rooms. The id is the player's: 32
   lowercase hex digits the client drew once from a random source and keeps. The key is
   the game's: 32 hex digits the server drew when it linked the two players and told both
   (`{"connected":true,"key":"…"}`), and nobody else. Nothing else
   is accepted: an unknown field, another type or an id of another shape is refused.
   The version is read first, alone: a hello of another version, whatever else it holds,
   is answered `{"error":"…","protocol":6}`, the sentence saying which of the two is
   older and the number being this server's version, so the client can tell its player
   which one to update.
2. A host is answered `{"code":"ABCDEF"}` and waits (10 minutes at most). When a guest joins
   with that code, both are sent `{"connected":true}`. A code is joined once.
   **A room may have a name and a password.** A host that adds `"name":"…"` (24
   characters at most, no control character, no direction mark, no space at its ends) is in
   the list of open rooms until its guest comes or it leaves. One that adds `"pass":"…"`
   (32 bytes at most) is joined only by a guest whose join carries the same `"pass"`;
   another is answered "wrong password", which counts as a code tried and leaves the host
   waiting. `{"v":6,"list":true}`, with nothing else, is answered
   `{"rooms":[{"code":"ABCDEF","name":"…","locked":true}]}` (by name, 50 at most) and
   closed. What the two do before a game (AxTable: a waiting room where they talk, until
   the host starts) is theirs: to the server they are linked, as in a game.
3. From then on each text frame is passed to the other player with one character before
   it, `>`. The server does not read it. Its own notes (`away`, `back`, `connected`, an
   error) come bare, so a player can never write one in the server's name.
4. **A player whose connection ends is waited for, 5 minutes.** The other is sent
   `{"away":true}`. The player comes back with the game's code, the id they gave and the
   game's key (`back`): they are answered `{"connected":true,"key":"…"}` and the other is
   sent `{"back":true}`. Only that id with that key gets the seat; another is answered
   "no game with this code". What was sent
   to an empty seat is not kept: the clients catch up between themselves
   (a game's client does it). A player whose app closed comes
   back the same way, from the game their client saved. After 5 minutes the one who stayed is told "the
   other player left" and the game is forgotten.
   **A server that started again knows no game, and its players bring theirs back.** For
   10 minutes after its start, a `back` to a code the server does not know opens that game
   again with the key given: the player sits and waits as if the other were away, and the
   other seat is kept for the first who comes back to that code with the same key (their
   id is taken then). If nobody comes in 5 minutes the one waiting is told "no game with
   this code", not that somebody left: a player back too late to a game that ended opens
   such a room, and wins nothing by it. The clients do it by themselves, as after any cut. Nothing was
   stored: what the two clients hold is all it takes. A player turned away (a frame too large
   or not text, a flood) is not waited for: the other is told at once. A game that reached its
   longest time ends for both with the same words ("the game lasted too long"): nobody left.
5. **One frame is the server's to answer.** A client that sends `{"there":true}`, exactly
   that text, is answered `{"here":true}`; the other player hears nothing of it. A client
   asks when its line has been silent (AxTable: 10 seconds), and takes a line that does
   not answer for dead: a browser cannot ping and is told late that a connection died.
   The frame is compared whole, never read, and counts as any frame does (the rate).
6. **A bug report**: `{"v":6,"report":[{"name":"message.txt","bytes":N},…]}`, with nothing
   else, asks to send a report of those files. The server answers `{"ready":true}`; the
   client sends their texts one after the other, exactly that many bytes, as text frames;
   the server answers `{"reported":true}` once it is kept, and closes. More bytes than said,
   an empty frame, a binary one or more than 256 frames: refused, and nothing is kept.
7. Anything refused is answered `{"error":"…"}` and the connection is closed. The text is
   one of the server's own fixed sentences, never something a client sent. (A room's name
   in a list is the one text of a client the server itself sends to another.)

The id is a secret between a client and the server: the other player never sees it. It is
kept in memory while the game lasts, never logged or stored.

What a game holds, in memory and until it ends: its code, the two ids, the connection in
each seat and the time it waits for an empty one. While a host waits, and no longer: its
room's name and password, if it gave them (the password is compared in constant time and
sent to nobody). Per address: its connections, the codes it tried, the lists it asked
and the games it hosted in the last minute, and the reports it sent in the last hour. Nothing else, and nothing on
disk but the bug reports, if a folder was given for them.

**The server pings every connection of a game** (three times in the silence it allows), so a browser,
which cannot ping, is kept as long as it answers: only a dead connection is silent. A
client may ping too (AxTable on the desktop: every 10 seconds, to see a cut soon).

## Limits

All in `Limits` (`src/lib.rs`), with these defaults:

| Limit | Default |
| --- | --- |
| Connections at once | 2,000 (`--connections`) |
| Connections at once from one address | 8 (`--per-address`) |
| Connections still in their handshake, beside those | 256, and as many from one address as above: one more pushes the oldest out |
| Handshake and first frame | 10 seconds, 512 bytes |
| A hosted code waits | 10 minutes |
| Silence before a connection is closed | 120 seconds (the server pings every 40) |
| A player who dropped is waited for | 5 minutes |
| A game of before a restart may be opened again | for 10 minutes after the start |
| A game lasts | 8 hours from its start, whoever comes back |
| A relayed frame | 64 KiB |
| Frames from one client, pings too | 20 a second on average, 60 at once |
| Frames waiting for a slow player | 256, and 1 MiB in all, then the game ends |
| Hosts waiting and games, all told | 10,000 |
| Games hosted from one address | 30 a minute |
| Codes one address may try (joining, a wrong password, coming back with a wrong code, id or key, or opening a game again) | 10 a minute |
| A room's name, its password | 24 characters, 32 bytes |
| Rooms in a list, lists one address may ask | 50, 30 a minute |
| A bug report | 8 files, 2 MiB in all, 60 seconds; a file's name 32 letters |
| Bug reports from one address, from everyone (sent whole or not) | 5 an hour, 100 an hour |
| Bug reports received at once | 8 |
| The folder of bug reports | 5,000 files, 512 MiB: then refused |
| The status listener: connections at once, a request, rooms told | 8, 2 seconds and 2,048 bytes, 200 |

An address, for these limits, is an IPv4 address or an IPv6 network (its /64: one host has all
of it). Clients that reach the server directly are counted from the moment they connect; behind a
proxy their address is known once the handshake is read.

A code is six letters of 23 (148 million codes), drawn from the system's random source,
never reused while it waits. With 10 tries a minute an address, guessing one of 100 waiting
games takes about 100 days on average. Taking another player's seat needs their id as
well: 128 random bits, under the same limit on tries.

## What keeps it safe

- **Nothing a client sends is ever run, logged, used as a file path or given to a shell.**
  The server starts no program. It writes one thing, and only if it was given a folder for
  it: a bug report, cleaned to plain text, zipped by the server under a name of its own. A room's name and
  password are the only words of a client it keeps, in memory, while the host waits; a
  name is sent on as a JSON string and a client must draw it as text only. The only text it reads is the
  first frame, into a fixed shape (`serde`, unknown fields refused). The rest is passed on
  as bytes.
- **No `unsafe` code** (`#![forbid(unsafe_code)]`), in the server or in the client's
  network code. Memory safety is the compiler's.
- **Every size, time, rate and count has a limit** (above), so a client can't fill the
  memory, hold connections open or flood the other player.
- **It logs one line at its start and nothing after**: no address, no code, no message.
- **Errors are fixed sentences**, so a client can't make the server say something to the
  other player.
- Tests (`tests/relay.rs`, 54; rooms: those of a path are apart, a list holds names and never a password, a locked room opens only with its password, passwords and lists are not tried at will, names and passwords out of shape are refused): two players meet and talk both ways; wrong, malformed and
  used codes; an unreadable first frame in eleven shapes; another version told which of the two is older, with the server's version and nothing of what the hello held, a version that is no number refused as unreadable; frames too large and binary frames;
  a flood, of frames or of pings, at each stage; large frames for a player who reads nothing, and a slow one sent everything; connections that never finish their handshake, which take nobody's place; games hosted without end; a header of the proxy's that names no address; silence at each stage, and a quiet connection that answers pings kept; the limit
  on tries, per address and in all; random bytes in place of the handshake, of the first
  frame and of the game. Coming back: a player who dropped takes their seat again, more
  than once, and both may drop, and the game is no longer for it; another id, another code, an id of another shape, a game's
  code joined again are all refused and the other player hears nothing of it; a seat taken
  again closes the connection that held it; a seat is not kept past its time, and each
  drop is waited for from its own time; ids cannot be
  guessed at will while coming back for real is never counted. After a restart: a game is
  opened again by its two players and goes on as any other; it is entered only with its
  key, by two players and no more, and the one waiting hears nothing of who is refused;
  no game is opened long after the start, for a code out of shape, on a code a host waits
  on or over a game going on; opening counts as a code tried; a game opened again that
  nobody joins is forgotten at its time. A bug report: kept zipped and
  whole, as text only, never under a name a client chose, its files apart; refused with a
  file named as a path, a program or a device; refused out of shape, too large,
  longer than said, in too many pieces, binary (said to be or not), too slow, too many (from one address, from
  everyone, at once), with the folder full or none given. The server goes on serving after
  each.

## What a relay does not protect

- **A changed client can send the other player anything a client may say.** It cannot
  word a frame the other takes for the server's (that a player is away, an error, "the
  other player left"): since protocol 5 every frame passed from a player starts with a
  mark the server's own words never have (`SAID`). It can still stop the game, as it
  could by leaving.
- **A game opened again after a restart is taken on its player's word.** The server kept
  nothing, so the first to come back to a code it does not know sets that game's key. A
  stranger who names a code before its players do (one in 148 million, ten tries a
  minute, ten minutes after a start) holds a room nobody joins, and those two players
  are told there is no such game; nobody ever enters a game without its key.
- **The server sees the game.** It could read or change what passes. Players are told so
  before they name another server than the default.
- **The other player's client is trusted as on a local network.** Both clients hold the
  whole game, hidden cards included, and a changed client could read them. Each client does
  check every choice it receives against the rules and the state hash, checks the game it
  is offered (its own deck, nothing rigged), and reads messages with limits, so a changed
  client can cheat by looking, not by breaking the other. Closing this is step 2: the
  server holds the game and sends each player only their own view.
- **Denial of service** by many addresses is the proxy's and the host's to absorb.

A public server runs, behind a proxy that gives it TLS. Its dependencies (tokio,
tokio-tungstenite, serde, getrandom, zip; on the client tungstenite, rustls with ring,
webpki-roots) are checked with `cargo audit` and `cargo deny` before each release
(`python3 ax.py audit`).
