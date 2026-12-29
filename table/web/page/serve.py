#!/usr/bin/env python3
"""Plays the browser build of AxTable: serves this folder on this computer only (127.0.0.1)
and opens it in the default browser. Browsers can't run the app from a file:// page, so it
needs this small local server. Python 3 only, nothing to install; any platform.

    python3 serve.py              (or: python serve.py, or a double-click where .py runs Python)
    python3 serve.py 8080         (another port; the default is the first free one from 8000)
    python3 serve.py --no-browser (serve only)

It also carries the page's games on the local network: a browser can't search the network or
connect to another machine, so the page talks to this server over a WebSocket (/lan) and the
server does both, as the desktop client does (a UDP query for the five-letter code on ports
47842 to 47845, then one TCP connection, one JSON message per line). To the other player it
looks like a desktop client: browser and desktop players meet both ways.

The page's side of /lan (text frames): first {"host": "CODE"} or {"join": "CODE"}; the server
answers {"connected": true} once the other player is linked, or {"error": "..."}. After that,
each frame is one game message, passed through as is.

Every request must name this server in its Host header (127.0.0.1:PORT or localhost:PORT; the
bare names on port 80), so no other web site can reach it by pointing its own name at
127.0.0.1 (DNS rebinding). Only this server's own page may open /lan (its Origin must be
http://127.0.0.1:PORT or http://localhost:PORT). The other player never comes through here: the
relay reaches them over its own UDP and TCP sockets. A frame or a game message over 64 KiB
closes that connection; one broken or hostile client never stops the others or the server.

Close the window (or press Ctrl-C) to stop it. A local server: never put it online.
"""

import base64
import functools
import hashlib
import http.server
import json
import os
import select
import socket
import struct
import sys
import threading
import time
import webbrowser

HOST = "127.0.0.1"
LAN_PORTS = (47842, 47843, 47844, 47845)
LAN_VERSION = 9
ASK_EVERY = 0.4
GIVE_UP = 600.0
# The largest frame from the page and the longest game message from the other player (bytes).
MAX_MESSAGE = 64 * 1024


def free_port(first):
	for port in range(first, first + 50):
		with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as probe:
			if probe.connect_ex((HOST, port)) != 0:
				return port
	sys.exit(f"no free port from {first} to {first + 49}")


# ==================
# MARK: WebSocket
# ==================


class Closed(Exception):
	pass


class TooBig(Closed):
	"""A frame (or a message from its fragments) over MAX_MESSAGE."""


def read_exact(sock, size):
	data = b""
	while len(data) < size:
		chunk = sock.recv(size - len(data))
		if not chunk:
			raise Closed()
		data += chunk
	return data


def read_frame(sock):
	"""The next text message from the page (pings answered, fragments joined)."""
	parts = []
	while True:
		head = read_exact(sock, 2)
		fin, opcode = head[0] & 0x80, head[0] & 0x0F
		size = head[1] & 0x7F
		if size == 126:
			size = struct.unpack(">H", read_exact(sock, 2))[0]
		elif size == 127:
			size = struct.unpack(">Q", read_exact(sock, 8))[0]
		if size + sum(len(part) for part in parts) > MAX_MESSAGE:
			try:
				send_frame(sock, struct.pack(">H", 1009), opcode=8)  # 1009: message too big
			except OSError:
				pass
			raise TooBig()
		mask = read_exact(sock, 4) if head[1] & 0x80 else b"\0\0\0\0"
		payload = bytes(b ^ mask[i % 4] for i, b in enumerate(read_exact(sock, size)))
		if opcode == 8:
			raise Closed()
		if opcode == 9:
			send_frame(sock, payload, opcode=10)
			continue
		if opcode in (0, 1, 2):
			parts.append(payload)
			if fin:
				return b"".join(parts).decode("utf-8")


def send_frame(sock, data, opcode=1):
	if isinstance(data, str):
		data = data.encode("utf-8")
	size = len(data)
	if size < 126:
		head = struct.pack(">BB", 0x80 | opcode, size)
	elif size < 65536:
		head = struct.pack(">BBH", 0x80 | opcode, 126, size)
	else:
		head = struct.pack(">BBQ", 0x80 | opcode, 127, size)
	sock.sendall(head + data)


# ==================
# MARK: Local network
# ==================


def own_address():
	"""This machine's address on its main network (nothing is sent)."""
	try:
		with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as probe:
			probe.connect(("192.168.255.255", 9))
			own = probe.getsockname()[0]
			return None if own.startswith(("0.", "127.")) else own
	except OSError:
		return None


def ask(code):
	return f"AXTABLE FIND {LAN_VERSION} {code}".encode()


def answer(code, port):
	return f"AXTABLE HERE {LAN_VERSION} {code} {port}".encode()


def host_game(code, page, stop):
	"""Answers queries for the code until a player connects; their socket."""
	listener = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
	listener.bind(("0.0.0.0", 0))
	listener.listen(1)
	listener.settimeout(0.1)
	port = listener.getsockname()[1]
	udp = None
	for lan_port in LAN_PORTS:
		try:
			udp = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
			udp.bind(("0.0.0.0", lan_port))
			break
		except OSError:
			udp.close()
			udp = None
	if udp is None:
		listener.close()
		raise OSError("every code port is in use (another game is hosted here)")
	udp.setblocking(False)
	try:
		started = time.monotonic()
		while not stop.is_set() and time.monotonic() - started < GIVE_UP:
			try:
				while True:
					data, sender = udp.recvfrom(256)
					if data == ask(code):
						udp.sendto(answer(code, port), sender)
			except (BlockingIOError, ConnectionResetError):
				pass
			try:
				peer, _ = listener.accept()
				peer.settimeout(None)
				return peer
			except socket.timeout:
				pass
		return None
	finally:
		udp.close()
		listener.close()


def join_game(code, stop):
	"""Asks the network for the code until a host answers; the connected socket."""
	udp = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
	udp.setsockopt(socket.SOL_SOCKET, socket.SO_BROADCAST, 1)
	udp.bind(("0.0.0.0", 0))
	udp.settimeout(ASK_EVERY)
	hosts = ["255.255.255.255", "127.0.0.1"]
	own = own_address()
	if own:
		hosts.append(".".join(own.split(".")[:3] + ["255"]))
	prefix = f"AXTABLE HERE {LAN_VERSION} {code} ".encode()
	try:
		started = time.monotonic()
		while not stop.is_set() and time.monotonic() - started < GIVE_UP:
			for host in hosts:
				for port in LAN_PORTS:
					try:
						udp.sendto(ask(code), (host, port))
					except OSError:
						pass
			deadline = time.monotonic() + ASK_EVERY
			while time.monotonic() < deadline:
				try:
					data, sender = udp.recvfrom(256)
				except (socket.timeout, ConnectionResetError):
					break
				if data.startswith(prefix):
					try:
						port = int(data[len(prefix):])
					except ValueError:
						continue
					if 0 < port < 65536:
						return socket.create_connection((sender[0], port), timeout=2)
		return None
	finally:
		udp.close()


def relay(page, peer):
	"""Passes game messages both ways until one side leaves."""
	peer.settimeout(None)
	peer.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
	send_frame(page, json.dumps({"connected": True}))

	def from_peer():
		buffer = b""
		try:
			while True:
				chunk = peer.recv(65536)
				if not chunk:
					break
				buffer += chunk
				while b"\n" in buffer:
					line, buffer = buffer.split(b"\n", 1)
					if len(line) > MAX_MESSAGE:
						return
					if line.strip():
						send_frame(page, line)
				if len(buffer) > MAX_MESSAGE:
					return
		except OSError:
			pass
		finally:
			try:
				send_frame(page, b"", opcode=8)
			except OSError:
				pass
			page.close()

	threading.Thread(target=from_peer, daemon=True).start()
	try:
		while True:
			peer.sendall(read_frame(page).encode("utf-8") + b"\n")
	except (Closed, OSError, ValueError):
		pass
	finally:
		try:
			peer.shutdown(socket.SHUT_RDWR)
		except OSError:
			pass
		peer.close()


class PageLeft:
	"""Whether the page left (or canceled) while the search runs: it sends nothing between its
	first message and {"connected": true}, so anything to read (or the end) means stop. Nothing
	is read, so no game message can be lost."""

	def __init__(self, page):
		self.page = page

	def is_set(self):
		try:
			readable, _, _ = select.select([self.page], [], [], 0)
		except (OSError, ValueError):
			return True
		return bool(readable)


def lan_session(page):
	"""One page's game on the local network, from its first message to the end."""
	try:
		hello = json.loads(read_frame(page))
	except (Closed, OSError, ValueError):
		return
	stop = PageLeft(page)
	try:
		if "host" in hello:
			peer = host_game(str(hello["host"]), page, stop)
		elif "join" in hello:
			peer = join_game(str(hello["join"]), stop)
		else:
			send_frame(page, json.dumps({"error": "unknown request"}))
			return
	except OSError as error:
		send_frame(page, json.dumps({"error": str(error)}))
		return
	if peer is None or stop.is_set():
		if peer is not None:
			peer.close()
		return
	relay(page, peer)


# ==================
# MARK: Server
# ==================


class Handler(http.server.SimpleHTTPRequestHandler):
	extensions_map = {
		**http.server.SimpleHTTPRequestHandler.extensions_map,
		".wasm": "application/wasm",
		".js": "text/javascript",
		".axpak": "application/octet-stream",
	}

	def own_host(self):
		"""Whether the request names this server (its Host header): blocks DNS rebinding."""
		port = self.server.server_address[1]
		hosts = {f"127.0.0.1:{port}", f"localhost:{port}"}
		if port == 80:
			hosts |= {"127.0.0.1", "localhost"}
		return self.headers.get("Host", "").strip().lower() in hosts

	def refuse_host(self):
		"""Answers 403 to a request for another host name; True when it did."""
		if self.own_host():
			return False
		self.send_error(403, "unknown host name")
		return True

	def do_HEAD(self):
		if self.refuse_host():
			return
		super().do_HEAD()

	def own_origin(self):
		"""Whether the request comes from this server's own page (its Origin header)."""
		port = self.server.server_address[1]
		return self.headers.get("Origin", "") in (f"http://127.0.0.1:{port}", f"http://localhost:{port}")

	def do_GET(self):
		if self.refuse_host():
			return
		if self.path.split("?")[0] == "/lan" and "websocket" in self.headers.get("Upgrade", "").lower():
			if not self.own_origin():
				self.send_error(403, "only this server's own page may use /lan")
				return
			key = self.headers.get("Sec-WebSocket-Key", "")
			accept = base64.b64encode(
				hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()
			).decode()
			# Written by hand: the server's own status line says HTTP/1.0, which Firefox
			# refuses for a WebSocket (the page then reports no relay).
			self.wfile.write(
				(
					"HTTP/1.1 101 Switching Protocols\r\n"
					"Upgrade: websocket\r\n"
					"Connection: Upgrade\r\n"
					f"Sec-WebSocket-Accept: {accept}\r\n\r\n"
				).encode()
			)
			self.wfile.flush()
			self.close_connection = True
			try:
				lan_session(self.connection)
			except Exception:
				# One client's failure ends its own session only, quietly.
				pass
			return
		super().do_GET()

	def end_headers(self):
		# A new build is always picked up (no stale module from the browser's cache).
		self.send_header("Cache-Control", "no-cache")
		super().end_headers()

	def log_message(self, format, *args):
		pass

	def handle_one_request(self):
		try:
			super().handle_one_request()
		except (OSError, ValueError):
			self.close_connection = True


def main():
	folder = os.path.dirname(os.path.abspath(__file__))
	if not os.path.exists(os.path.join(folder, "index.html")):
		sys.exit(f"no index.html in {folder}")
	args = [arg for arg in sys.argv[1:] if not arg.startswith("--")]
	port = int(args[0]) if args else free_port(8000)
	handler = functools.partial(Handler, directory=folder)
	server = http.server.ThreadingHTTPServer((HOST, port), handler)
	server.daemon_threads = True
	url = f"http://{HOST}:{port}/"
	print(f"AxTable: {url}  (this computer only; close this window or press Ctrl-C to stop)", flush=True)
	if "--no-browser" not in sys.argv:
		threading.Timer(0.5, lambda: webbrowser.open(url)).start()
	try:
		server.serve_forever()
	except KeyboardInterrupt:
		pass
	finally:
		server.server_close()


if __name__ == "__main__":
	main()
