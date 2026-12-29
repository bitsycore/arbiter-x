# Deploying AxServer

How to put the relay (`axserver`, see `README.md`) online. The names below are examples:
use your own domain and paths.

`axserver` speaks plain WebSocket. Clients refuse a server without TLS, so it always sits
behind a reverse proxy that holds the certificate. It keeps no data but the bug reports, if
it is given a folder for them, and needs no configuration file, no database and no secret.

## 1. Build

With the Rust version of `rust-toolchain.toml`, from the root of the repository:

```bash
cargo test --release --locked -p arbiter-x-relay-server
cargo build --release --locked -p arbiter-x-relay-server
```

The program is `target/release/axserver`. Built for a musl target it is a single static
file, which runs in an empty container image:

```dockerfile
FROM rust:alpine AS build
WORKDIR /src
COPY . .
RUN cargo test --release --locked -p arbiter-x-relay-server \
	&& cargo build --release --locked -p arbiter-x-relay-server

FROM scratch
COPY --from=build /src/target/release/axserver /axserver
USER 65534:65534
ENTRYPOINT ["/axserver"]
```

## 2. Run

```bash
axserver --listen 127.0.0.1:8765 --trust-proxy
```

- **Only the proxy may reach it.** Listen on the local machine, or on a private container
  network (`--listen 0.0.0.0:8765`, port not published). Never on a public address.
- `--trust-proxy`: the limits per address use the address the proxy saw. Without it, all
  players share one limit. Only behind a proxy.
- `--connections N`: keep it below what the proxy can hold (it uses two connections for
  each player).
- `--reports FOLDER`: keep the bug reports players send there. The one place the program
  writes: with a read-only file system, a volume of its own that its user (65534 above) may
  write to, on a disk with 512 MiB to spare. Without the flag, players are told this server
  takes none.
- Run it without rights: an unprivileged user, a read-only file system, no capabilities, a
  memory limit, a restart on failure.

## 3. Reverse proxy

It needs a domain, a certificate, and these rules:

- pass WebSocket upgrades on the game's path, and answer 404 elsewhere;
- **replace** `X-Forwarded-For` with the client's address;
- allow more than 120 seconds of silence, so the server's own limit decides;
- limit the connections and the request rate per address.

With nginx, inside the `server` block that has the certificate:

```nginx
location /endpoints/GAME/ {
	proxy_pass http://127.0.0.1:8765;
	proxy_http_version 1.1;
	proxy_set_header Upgrade $http_upgrade;
	proxy_set_header Connection "upgrade";
	proxy_set_header Host $host;
	proxy_set_header X-Forwarded-For $remote_addr;
	proxy_read_timeout 150s;
	proxy_send_timeout 150s;
}

location / {
	return 404;
}
```

With Caddy, which gets the certificate itself:

```
relay.example.com {
	handle /endpoints/GAME/* {
		reverse_proxy 127.0.0.1:8765
	}
	handle {
		respond 404
	}
}
```

The server does not look at the path: each game can have its own.

## 4. Check

- The log has one line, "listening on …" (a second one with `--reports`, naming its folder),
  and nothing after.
- From outside, the server's own port does not answer, and the domain answers 404 with a
  valid certificate.
- In AxTable, set the server's address, then Play, Online, Host a game: a six-letter code
  means everything works. Join with it from a second machine.
- With `--reports`: in the game, Report a bug, Send. A zip is in the folder.

## Updating

Build, test, replace the program, restart it. The games in progress go on (since 0.7.0,
protocol 6): each client comes back by itself and the two open their game again by its
key, for 10 minutes after the start. A game whose two players were both away at that
time, and a host still waiting for its guest, are lost.

When the protocol's version grows (`PROTOCOL` in `src/lib.rs`; 2 since AxServer 0.2.0: a
player's id, coming back after a cut; 3 since 0.3.0: the server answers "are you there"; 6 since 0.7.0: a game has a key, and is opened again after a restart), the server, the clients and the web page change
together: a server serves its own version only, and tells any other client which of the two is older, with its own version (since 0.4.0; the client shows it: "This server is older than the game: it speaks relay protocol 1 and the game needs 3").
Deploy the server, then the page, one after the other. Nothing changes in the proxy: the server pings every connection every 40 seconds, so
a proxy that closes idle WebSockets after a minute or more leaves the games alone.
