# Security

Arbiter X has one part that faces the internet: AxRelay, the relay two players meet on by a
code (`relay/server/`). A game's public page uses it for games online. This file says what is in
scope, how to report a problem, and what not to do against the live server.

## In scope

- **The relay** (`relay/server/`, `arbiter-x-relay-server`). What it is built to hold against, its limits
  and what a relay does not protect are in [relay/server/README.md](relay/server/README.md) ("Limits",
  "What keeps it safe", "What a relay does not protect"). A way past one of those limits, a
  way to make the server run, store or log what a client sent, to crash it, to take another
  player's seat, to read or join a room without its code or password, or to pass a frame off
  as the server's own word is a security problem.
- **The client's network code**: the page in `table/web/`, and in a game's client (its own
  repository) how it talks to the relay and to the other player and how it fetches card
  images. A message from the server or from the other player that makes a client crash, fill
  the memory, write outside the player's folder, run something, or fetch from a host it
  should not.
- **Packs and saved games** as files a player is handed: a pack, a deck list or a saved game
  that does more than be read.

## Known, and not a report

These are documented limits, not findings:

- Both clients of a game hold the whole game, hidden cards included. A changed client can
  read the other player's hidden cards. Closing this needs the server as the authority of
  the game, which is not built.
- Whoever runs a server sees the games that pass through it. A player is warned before
  naming another server than the default.
- A game on the local network is neither encrypted nor authenticated: play there with people
  you trust.
- A player can end a game by leaving it.
- Denial of service by many addresses is the proxy's and the host's to absorb.

## Report a problem

Report privately, through GitHub's private vulnerability reporting on the repository
[bitsycore/arbiter-x](https://github.com/bitsycore/arbiter-x): the "Security" tab, then
"Report a vulnerability". Do not open a public issue for it.

Say what you found, the commit or the build it was found on, and the steps or the code that
show it. A test in the shape of `relay/server/tests/relay.rs` is the best report for the relay.

## What not to do against the live server

- Try things against your own server, not the public one: `cargo run --release -p
  arbiter-x-relay-server` listens on this machine ([relay/server/README.md](relay/server/README.md), "Run it"),
  and a client takes its address in Settings.
- No flooding, no load test, no attempt to exhaust its connections, codes or rooms.
- No guessing of other players' codes, passwords or seats, and no joining a room you were
  not given.
- Do not read, keep or change other players' games, deck lists or chat.
- If you come upon something that works against the live server, stop there and report it.

A problem in a dependency is reported to that project; tell us too if it reaches the server
through this code.
