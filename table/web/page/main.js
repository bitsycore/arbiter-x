// The browser host of AxTable: loads the module and the packs, forwards the canvas size,
// pointer, wheel and keys to `WebApp` (src/web.rs) and copies each frame into the canvas.
// Packs are fetched from the page's server or picked by the player; none is part of the page.
// The build writes on `<body>` which game here has packs and the names of their files
// (`data-game`, `data-pack`, `data-art`); a page built with no such game asks for none. An
// art pack may hold only the address of each card image on another host (`data-art-host`,
// the only one the page asks): the page then fetches each as the game asks for it
// (`fetchArt`).
//
// A page put on a public site (`<body data-hosted>`, written by `ax.py table release-web`) plays
// one game only, offers no game on the local network (it has no relay beside it) and asks the
// browser to keep the player's files (decks, settings, games: `localStorage`) for good.
//
// Frames are drawn on the GPU (WebGPU, else WebGL2), and on the CPU when the browser has neither.
//
// URL options: ?gpu=webgpu|webgl|off (one way to draw only), ?seed=N, ?deck=NAME&vs=NAME (start
// a game at once), ?bot=easy, ?scale=N (device pixels drawn per page pixel; default the screen's,
// at most 2 on the GPU and 1.5 on the CPU, where a frame at 2 costs four times one at 1),
// ?stats (logs the time spent drawing every few seconds).

import init, { Gpu, WebApp } from "./pkg/axtable.js";

const params = new URLSearchParams(location.search);
let canvas = document.getElementById("table");
const panel = document.getElementById("panel");
const status = document.getElementById("status");
const file = document.getElementById("file");
const hosted = document.body.dataset.hosted !== undefined;
/// The game whose packs the page loads, and their files' names (none: no pack is asked for).
const packed = document.body.dataset.game ?? "";
const packFile = document.body.dataset.pack ?? "";
const artFile = document.body.dataset.art ?? "";

const say = (text) => { status.textContent = text; };

// ==================
// MARK: Install
// ==================

/// The page as an app on the device (Settings, "Install"). A browser that can install it
/// says so (`beforeinstallprompt`) and its own dialog is opened on the player's click; an
/// iPhone or iPad has no such dialog, so the page says where the menu entry is. Nothing is
/// offered once the page runs as the installed app.
const install = (() => {
	const standalone = matchMedia("(display-mode: standalone)").matches || navigator.standalone === true;
	const apple = /iPad|iPhone|iPod/.test(navigator.userAgent) || (navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1);
	let offer = null, done = standalone;
	addEventListener("beforeinstallprompt", (event) => {
		event.preventDefault();
		offer = event;
	});
	addEventListener("appinstalled", () => { offer = null; done = true; });
	// A browser gives a page its worker on https and on the machine itself only.
	if ("serviceWorker" in navigator) navigator.serviceWorker.register("sw.js").catch(() => {});
	return {
		possible: () => !done && (offer !== null || apple),
		async ask() {
			if (offer) {
				const asked = offer;
				offer = null;
				asked.prompt();
				const { outcome } = await asked.userChoice;
				if (outcome === "accepted") done = true;
			} else if (apple) {
				const note = document.getElementById("install");
				note.hidden = false;
				document.getElementById("install-close").onclick = () => { note.hidden = true; };
			}
		},
	};
})();

/// The bytes of a file the server has, or null.
async function fetchBytes(name) {
	try {
		const response = await fetch(name);
		if (!response.ok) return null;
		return new Uint8Array(await response.arrayBuffer());
	} catch {
		return null;
	}
}

/// The bytes of a file the player picks.
function pickBytes(accept) {
	return new Promise((resolve) => {
		file.accept = accept;
		file.value = "";
		file.onchange = async () => {
			const chosen = file.files[0];
			resolve(chosen ? new Uint8Array(await chosen.arrayBuffer()) : null);
		};
		file.click();
	});
}

function addArt(app, bytes) {
	try {
		const count = app.add_art(bytes);
		document.getElementById("art").hidden = true;
		console.log(`art: ${count} cards`);
	} catch (error) {
		alert(`Card art not loaded: ${error}`);
	}
}

/// The bots think in a worker (`bot.js`: the same module on its own thread, handed over
/// compiled when the browser allowed it, so it is neither fetched nor compiled twice), so
/// the page keeps drawing meanwhile. Returns what carries the game's questions there, to
/// call every frame; the answers come back on their own. Without a worker, or once it
/// failed, the bots think on the page as before.
function startBots(app, pack, game, compiled) {
	let worker;
	try {
		worker = new Worker(new URL("./bot.js", import.meta.url), { type: "module" });
	} catch {
		return () => {};
	}
	let ready = false;
	const stop = () => {
		ready = false;
		app.bot_worker(false);
		worker.terminate();
	};
	worker.onmessage = ({ data }) => {
		if (data.ready) {
			ready = true;
			app.bot_worker(true);
		} else if (typeof data.answer === "string") {
			app.bot_answered(data.answer);
		} else if (data.failed) {
			console.warn(`bot worker: ${data.failed}`);
			stop();
		}
	};
	worker.onerror = stop;
	worker.postMessage(compiled ? { module: compiled, pack, game } : { pack, game });
	return () => {
		if (!ready) return;
		for (const question of app.bot_asks()) worker.postMessage({ question });
	};
}

/// Card images an art pack only has the address of: the game asks for a few at a time
/// (`art_wanted`: a key, then its address), the page fetches them and hands each back
/// (`art_fetched`). An image host often sends no cross-origin header, so a page of another site
/// cannot read its images: the page's own server is tried first, under `art/` (a proxy to
/// that host, table/web/README.md), then the address itself. A way that fails three times in a
/// row is left; with none left, cards stay drawn and the page tries again later (after half
/// a minute, then twice as long each time, up to ten minutes): a network that came back.
let artFetched = false;
function fetchArt(app) {
	// Once: a pack of addresses chosen by hand after the server's own asks again.
	if (artFetched) return;
	artFetched = true;
	// The one host images may come from, written by the build (`data-art-host`): none, and
	// no image is fetched.
	const HOST = document.body.dataset.artHost ?? "";
	if (!HOST.startsWith("https://")) return;
	const LARGEST = 4 << 20;
	const TRIES = 3;
	const ways = [
		{ address: (url) => "art/" + url.slice(HOST.length), failed: 0 },
		{ address: (url) => url, failed: 0 },
	];
	async function image(url) {
		if (!url.startsWith(HOST)) return null;
		for (const way of ways) {
			if (way.failed >= TRIES) continue;
			try {
				const response = await fetch(way.address(url), { credentials: "omit", referrerPolicy: "no-referrer" });
				const type = response.headers.get("content-type") ?? "";
				if (response.ok && type.startsWith("image/")) {
					const bytes = new Uint8Array(await response.arrayBuffer());
					if (bytes.length > 0 && bytes.length <= LARGEST) {
						way.failed = 0;
						pause = 30_000;
						return bytes;
					}
				}
			} catch {
				// Refused (no cross-origin header) or no network: counted below.
			}
			way.failed += 1;
		}
		return null;
	}
	let pause = 30_000;
	let resting = false;
	setInterval(() => {
		if (resting) return;
		if (ways.every((way) => way.failed >= TRIES)) {
			console.warn(`card images can't be fetched from here: cards stay drawn (next try in ${pause / 1000} s)`);
			resting = true;
			setTimeout(() => {
				// One failure is enough to rest again; one image that comes clears it.
				for (const way of ways) way.failed = TRIES - 1;
				resting = false;
			}, pause);
			pause = Math.min(pause * 2, 600_000);
			return;
		}
		const wanted = app.art_wanted();
		for (let index = 0; index + 1 < wanted.length; index += 2) {
			const key = wanted[index];
			image(wanted[index + 1]).then((bytes) => app.art_fetched(key, bytes ?? undefined));
		}
	}, 100);
}

/// Card images are decoded by the browser, off the page's one thread, where it can
/// (`createImageBitmap`): the game hands over each file it needs (`art_jobs`: a ticket, then
/// the bytes) and gets its pixels back (`art_decoded`), so a frame never stops to decode. An
/// image the browser cannot decode is answered without pixels, and the game decodes it.
/// Returns what hands the jobs over, to call every frame.
function decodeArt(app) {
	if (typeof createImageBitmap !== "function") return () => {};
	let surface = null;
	async function pixels(bytes) {
		const bitmap = await createImageBitmap(new Blob([bytes]));
		try {
			const { width, height } = bitmap;
			surface ??= typeof OffscreenCanvas === "function" ? new OffscreenCanvas(width, height) : document.createElement("canvas");
			surface.width = width;
			surface.height = height;
			const context = surface.getContext("2d", { willReadFrequently: true });
			context.clearRect(0, 0, width, height);
			context.drawImage(bitmap, 0, 0);
			const data = context.getImageData(0, 0, width, height).data;
			return { width, height, data: new Uint8Array(data.buffer, data.byteOffset, data.byteLength) };
		} finally {
			bitmap.close();
		}
	}
	app.page_decodes();
	return () => {
		const jobs = app.art_jobs();
		for (let index = 0; index + 1 < jobs.length; index += 2) {
			const ticket = jobs[index];
			pixels(jobs[index + 1]).then(
				(image) => app.art_decoded(ticket, image.width, image.height, image.data),
				() => app.art_decoded(ticket, 0, 0, undefined),
			);
		}
	};
}

/// The player is called (their move in a game against a person, `take_alert`): while the page
/// is not the one in front its title blinks and, when the player allowed it, a notification
/// shows; a short chime plays when `sound`.
/// The page's sound output, made at the first sound or the first press (a browser gives
/// none before the player touched the page); none where the browser has no sound.
let audio = null;
function speaker() {
	try {
		audio = audio ?? new (window.AudioContext || window.webkitAudioContext)();
		if (audio.state === "suspended") audio.resume();
	} catch {
		audio = null;
	}
	return audio;
}
// A browser lets a page be heard only after the player acted on it, and a phone counts a
// finger lifted, not a finger put down: every kind is listened to until the sound runs.
const UNLOCKS = ["pointerdown", "pointerup", "touchend", "click", "keydown"];
const unlock = () => {
	if (speaker()?.state !== "running") return;
	for (const kind of UNLOCKS) window.removeEventListener(kind, unlock, true);
};
for (const kind of UNLOCKS) window.addEventListener(kind, unlock, true);

/// Plays what the game asked to be heard this frame (`take_sounds`: each sound's number, then
/// how loud). A sound's samples are asked once and kept as a buffer.
const sounds = new Map();
function hear(app) {
	// The page says whether it is in front: the player may want sounds only when it is not.
	const asked = app.take_sounds(!document.hidden && document.hasFocus());
	if (!asked.length) return;
	// A sound calls the player: the title blinks while the page is not in front.
	call(false);
	const out = speaker();
	if (!out || out.state !== "running") return;
	for (let index = 0; index + 1 < asked.length; index += 2) {
		const cue = asked[index];
		let buffer = sounds.get(cue);
		if (buffer === undefined) {
			const samples = app.sound_samples(cue);
			buffer = null;
			if (samples.length) {
				buffer = out.createBuffer(1, samples.length, app.sound_rate());
				const data = buffer.getChannelData(0);
				for (let at = 0; at < samples.length; at++) data[at] = samples[at] / 32768;
			}
			sounds.set(cue, buffer);
		}
		if (!buffer) continue;
		const source = out.createBufferSource();
		const level = out.createGain();
		source.buffer = buffer;
		level.gain.value = asked[index + 1];
		source.connect(level).connect(out.destination);
		source.start();
	}
}

const call = (() => {
	const title = document.title;
	let blinking = null;
	let shown = null;
	const front = () => !document.hidden && document.hasFocus();
	const calm = () => {
		if (blinking) clearInterval(blinking);
		blinking = null;
		document.title = title;
		if (shown) shown.close();
		shown = null;
	};
	window.addEventListener("focus", calm);
	document.addEventListener("visibilitychange", () => { if (front()) calm(); });
	function chime() {
		try {
			if (!speaker()) return;
			// Two soft notes, as on the desktop (src/alert.rs).
			for (const [pitch, start] of [[659.25, 0], [987.77, 0.11]]) {
				const tone = audio.createOscillator();
				const level = audio.createGain();
				const at = audio.currentTime + start;
				tone.frequency.value = pitch;
				level.gain.setValueAtTime(0, at);
				level.gain.linearRampToValueAtTime(0.16, at + 0.006);
				level.gain.exponentialRampToValueAtTime(0.001, at + 0.3);
				tone.connect(level).connect(audio.destination);
				tone.start(at);
				tone.stop(at + 0.32);
			}
		} catch {
			// No sound here: the title still blinks.
		}
	}
	return (sound) => {
		if (sound) chime();
		if (front()) return;
		if (!blinking) {
			let lit = false;
			const blink = () => {
				lit = !lit;
				document.title = lit ? "\u25CF Your move \u2014 " + title : title;
			};
			blink();
			blinking = setInterval(blink, 1000);
		}
		if ("Notification" in window && Notification.permission === "granted" && !shown) {
			try {
				shown = new Notification("AxTable", { body: "Your move", icon: "icon.png", tag: "axtable-move" });
				shown.onclick = () => { window.focus(); calm(); };
			} catch {
				// Some browsers only show notifications from a service worker: the title blinks.
			}
		}
	};
})();

async function main() {
	// `?game=ID` opens one game; a link to a deck and a page on a public site open the game
	// that has the pictures. The one file of packs holds those of every game here.
	const game = hosted ? packed : params.get("game") ?? (params.get("deck") ? packed : "");
	const packless = !packFile;
	const pictured = !packless && artFile !== "" && (game === "" || game === packed);
	// The pack and the art are asked for at once, with the module: three downloads side by side.
	const packAsked = packless ? null : fetchBytes(packFile);
	const artAsked = pictured ? fetchBytes(artFile) : null;
	// Compiled once, here: the bots' worker is handed the same compiled module.
	let compiled = null;
	try {
		compiled = await WebAssembly.compileStreaming(fetch(new URL("./pkg/axtable_bg.wasm", import.meta.url)));
	} catch {
		// A server that names the file's type wrongly, an old browser: each loads its own.
	}
	const wasm = await init(compiled ? { module_or_path: compiled } : undefined);
	say("Loading the card pack…");
	let pack = packless ? new Uint8Array() : await packAsked;
	if (!pack) {
		say(`The server has no ${packFile}. Open it from your own files.`);
		document.getElementById("pick-pack").textContent = `Open ${packFile}`;
		document.getElementById("pick").hidden = false;
		document.getElementById("pick-art").hidden = true;
		pack = await new Promise((resolve) => {
			document.getElementById("pick-pack").onclick = async () => resolve(await pickBytes(".axpak,.zip"));
		});
		if (!pack) return say("No card pack: reload the page to try again.");
	}
	const seed = Number(params.get("seed") ?? Date.now() % 10000);
	let app;
	try {
		app = new WebApp(pack, seed, game);
	} catch (error) {
		return say(`The game could not be opened: ${error}`);
	}
	if (hosted) {
		app.set_hosted();
		// The player's files are the page's storage: ask that the browser never clears it
		// to make room (it may still say no).
		if (navigator.storage && navigator.storage.persist) navigator.storage.persist().catch(() => {});
	}
	say("Loading the card art…");
	const art = await artAsked;
	if (art) {
		addArt(app, art);
		fetchArt(app);
	} else if (pictured) {
		document.getElementById("art").hidden = false;
	}
	document.getElementById("art-button").onclick = async () => {
		const bytes = await pickBytes(".axpak,.zip");
		if (bytes) {
			addArt(app, bytes);
			fetchArt(app);
		}
	};
	document.getElementById("art-close").onclick = () => { document.getElementById("art").hidden = true; };
	if (params.get("deck") && params.get("vs")) {
		try {
			app.start_game(params.get("deck"), params.get("vs"), params.get("bot") === "easy");
		} catch (error) {
			console.error(error);
		}
	}
	say("Starting the GPU…");
	await useGpu(app);
	// The bots' worker starts once the first frames are drawn (they compile the GPU's
	// programs: a second thread reading the packs then would only slow them), and the
	// message stays up until the first frame is there.
	let bots = () => {};
	const shown = () => {
		panel.hidden = true;
		if (packless) return;
		setTimeout(() => { bots = startBots(app, pack, game, compiled); }, 400);
	};
	const decoding = packless ? () => {} : decodeArt(app);
	run(app, wasm.memory, () => { bots(); decoding(); }, shown);
}

/// Whether frames are drawn on the GPU, and what draws them, in a word.
let gpuOn = false;
let drawnBy = "CPU";

/// The device pixels drawn per page pixel.
function density() {
	const fixed = Number(params.get("scale"));
	return fixed > 0 ? fixed : Math.min(window.devicePixelRatio || 1, gpuOn ? 2 : 1.5);
}

/// Sets up GPU drawing: WebGPU first, then WebGL2. A canvas keeps the first kind of context it
/// was asked for, so a failed attempt leaves a fresh canvas for the next.
async function useGpu(app) {
	const asked = params.get("gpu");
	const order = asked === "off" ? [] : asked ? [asked] : ["webgpu", "webgl"];
	for (const backend of order) {
		if (backend === "webgpu" && !navigator.gpu) continue;
		gpuOn = true;
		canvas.width = Math.max(1, Math.round(canvas.clientWidth * density()));
		canvas.height = Math.max(1, Math.round(canvas.clientHeight * density()));
		try {
			const gpu = await Gpu.create(canvas, backend);
			console.log(`drawing on the GPU: ${gpu.description()}`);
			app.use_gpu(gpu);
			drawnBy = backend;
			return;
		} catch (error) {
			console.warn(`no ${backend}: ${error}`);
			const fresh = canvas.cloneNode(false);
			canvas.replaceWith(fresh);
			canvas = fresh;
		}
	}
	gpuOn = false;
	console.log("drawing on the CPU");
}

function run(app, memory, bots, shown) {
	const context = app.on_gpu() ? null : canvas.getContext("2d");
	const stats = params.has("stats") ? { frames: 0, time: 0, since: performance.now() } : null;
	let image = null;

	/// Draws a frame when something changed; true when it did. On the CPU the frame is then
	/// copied to the canvas; a GPU frame is on it already.
	function paint() {
		const drew = app.frame();
		if (drew && context) {
			const length = canvas.width * canvas.height * 4;
			// The module's memory may have grown (a new buffer), so the view is made each frame.
			const bytes = new Uint8ClampedArray(memory.buffer, app.pixels(), length);
			if (!image || image.data.length !== length) image = new ImageData(canvas.width, canvas.height);
			image.data.set(bytes);
			context.putImageData(image, 0, 0);
		}
		return drew;
	}

	function resize() {
		const ratio = density();
		const width = Math.max(1, Math.round(canvas.clientWidth * ratio));
		const height = Math.max(1, Math.round(canvas.clientHeight * ratio));
		const changed = canvas.width !== width || canvas.height !== height;
		if (changed) {
			canvas.width = width;
			canvas.height = height;
			image = null;
		}
		app.resize(width, height, ratio);
		// A canvas given a new size is cleared: its frame is drawn here, before the browser
		// shows the page again, not at the next animation frame (the page would flash).
		if (changed) paint();
	}
	new ResizeObserver(resize).observe(canvas);
	resize();

	const at = (event) => {
		const box = canvas.getBoundingClientRect();
		return [event.clientX - box.left, event.clientY - box.top];
	};
	canvas.addEventListener("contextmenu", (event) => event.preventDefault());
	// A finger on the table is the game's alone: the browser starts no selection, loupe or
	// menu from it (each would cancel the pointer, and the card held would go back).
	for (const kind of ["touchstart", "touchmove"]) {
		canvas.addEventListener(kind, (event) => event.preventDefault(), { passive: false });
	}
	// A touch held still opens the card sheet: the game times it (App::touched).
	// One pointer plays at a time: while it is down, another finger is not the game's.
	let held = null;
	// When the browser or the system last took the pointer from the game.
	let stolen = -1e9;
	canvas.addEventListener("pointermove", (event) => {
		if (held !== null && event.pointerId !== held) return;
		app.pointer_move(...at(event));
	});
	canvas.addEventListener("pointerdown", (event) => {
		if (event.button === 0) {
			if (held !== null) return;
			held = event.pointerId;
			try {
				canvas.setPointerCapture(event.pointerId);
			} catch {
				// No live pointer (a synthetic event): nothing to capture.
			}
			app.pointer_down(...at(event), event.pointerType === "touch");
		}
	});
	// The browser took the pointer for a gesture of its own: the press ends without acting.
	canvas.addEventListener("pointercancel", (event) => {
		if (event.pointerId !== held) return;
		held = null;
		stolen = performance.now();
		app.pointer_cancel();
	});
	canvas.addEventListener("pointerleave", (event) => {
		if (held === null || event.pointerId === held) app.pointer_leave();
	});
	canvas.addEventListener("pointerup", (event) => {
		if (event.pointerId === held) {
			// The press ends with the last button let go, whichever it is: with two down, a
			// browser tells of that one only, and a card would stay on the pointer.
			held = null;
			if (event.button === 0) app.pointer_up(...at(event));
			else app.pointer_cancel();
		} else if (event.button === 2) app.right_click(...at(event));
		// Before a game against a person, ask once for leave to show notifications (a
		// browser wants the question to follow a click).
		if (app.alerts_wanted() && "Notification" in window && Notification.permission === "default") {
			try {
				Notification.requestPermission();
			} catch {
				// An old browser: the title blinks all the same.
			}
		}
		// A click may give a field the keyboard or take it away.
		wantsText = !app.wants_text();
		followFocus();
	});
	// Wheel: one notch per 100 pixels (a line counts 40), up positive as on the desktop. A
	// touchpad sends parts of a notch, and the page scrolls as far as the fingers went.
	canvas.addEventListener("wheel", (event) => {
		event.preventDefault();
		const pixels = event.deltaMode === 0 ? event.deltaY : event.deltaY * 40;
		if (pixels !== 0) app.wheel(...at(event), -pixels / 100);
	}, { passive: false });
	// While a field has the keyboard, a hidden input takes the text (keyboards, IMEs, phones,
	// pasted text); keys that act (Escape, Backspace, Enter) still go through keydown.
	const typing = document.getElementById("typing");
	typing.addEventListener("input", () => {
		if (typing.value) app.text(typing.value);
		typing.value = "";
	});
	// Text pasted while no field takes it (a deck list for Import).
	window.addEventListener("paste", (event) => {
		const text = event.clipboardData && event.clipboardData.getData("text");
		if (text) {
			app.paste(text);
			event.preventDefault();
		}
	});
	// The browser's Back (a phone's button or swipe) goes back in the game, as Escape does. On
	// the first screen there is nothing to go back to, and the page is left.
	// A swipe from the screen's edge that began on a card is a drag the system took (the
	// pointer was canceled a moment before): the card went back, and that Back does no more.
	const goBack = () => (held !== null || performance.now() - stolen < 800 ? true : app.back());
	let followBack = () => {};
	if ("CloseWatcher" in window && /Android/.test(navigator.userAgent)) {
		// Android's own way (its Back shows what it will do before it does it): a watcher
		// waits while something is open, and none on the first screen, where Back leaves.
		let watcher = null;
		followBack = () => {
			if (app.at_home()) {
				if (watcher) watcher.destroy();
				watcher = null;
			} else if (!watcher) {
				try {
					watcher = new CloseWatcher();
					watcher.onclose = () => {
						watcher = null;
						goBack();
						followBack();
					};
				} catch {
					watcher = null;
				}
			}
		};
	} else {
		// Elsewhere an entry of the page's own is kept in the history to catch it.
		// (A Back on the first screen spends it; it is put again once something is open,
		// so a page with nothing before it in the history still catches the next one.)
		let kept = true;
		history.pushState({ axtable: true }, "");
		window.addEventListener("popstate", () => {
			kept = goBack();
			if (kept) history.pushState({ axtable: true }, "");
			else history.back();
		});
		followBack = () => {
			if (kept || app.at_home()) return;
			kept = true;
			history.pushState({ axtable: true }, "");
		};
	}
	// The keys that act again while held down where no field has the keyboard.
	const REPEATS = new Set(["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "PageUp", "PageDown"]);
	window.addEventListener("keydown", (event) => {
		if (event.isComposing) return;
		// Tab stays in the game: the next field of the screen.
		if (event.key === "Tab" && !event.ctrlKey && !event.metaKey && !event.altKey) {
			app.tab(event.shiftKey);
			event.preventDefault();
			return;
		}
		// A held key types and edits on in a field; elsewhere only the keys that move do
		// (a held Return or letter acts once).
		if (event.repeat && (event.key === "Escape" || (!app.wants_text() && !REPEATS.has(event.key)))) return;
		// A shortcut is its key's place on a layout that writes no Latin letter there
		// (Ctrl+C on a Cyrillic or Greek one).
		const command = event.ctrlKey || event.metaKey;
		const key = command && !/^[a-z]$/i.test(event.key) && /^Key[A-Z]$/.test(event.code) ? event.code.slice(3) : event.key;
		// In a field: the keys that move the caret, select, delete, copy and cut.
		if (app.edit_key(key, event.shiftKey, command, event.altKey)) {
			event.preventDefault();
			// Copying selects a text area of its own for a moment: the hidden input has the
			// keyboard again.
			if (app.wants_text() && document.activeElement !== typing) typing.focus({ preventScroll: true });
			return;
		}
		if (event.ctrlKey || event.metaKey || event.altKey) return;
		if (app.wants_text() && event.key.length === 1) {
			// Typed into the hidden input when it has focus; otherwise taken from the key.
			if (document.activeElement !== typing) {
				app.text(event.key);
				event.preventDefault();
			}
		} else if (app.key(event.key)) {
			event.preventDefault();
		}
	});
	let wantsText = false;
	const followFocus = () => {
		if (app.wants_text() === wantsText) return;
		wantsText = app.wants_text();
		if (wantsText) typing.focus({ preventScroll: true });
		else canvas.focus({ preventScroll: true });
	};

	// A screen keyboard covers the page's bottom: the canvas slides up so the field typed in
	// stays above it.
	let lifted = 0;
	function liftForKeyboard() {
		const view = window.visualViewport;
		let lift = 0;
		if (view && wantsText) {
			const bottom = app.text_focus_bottom();
			if (bottom >= 0) lift = Math.max(0, Math.round(bottom + 12 - (view.offsetTop + view.height)));
		}
		if (lift === lifted) return;
		lifted = lift;
		canvas.style.transform = lift ? `translateY(${-lift}px)` : "";
	}

	function frame() {
		if (app.quit()) {
			panel.hidden = false;
			document.getElementById("pick").hidden = true;
			return say("Game closed. Reload the page to play again.");
		}
		followFocus();
		followBack();
		liftForKeyboard();
		const cursor = app.cursor();
		if (canvas.style.cursor !== cursor) canvas.style.cursor = cursor;
		const start = performance.now();
		const drew = paint();
		if (drew && shown) {
			shown();
			shown = null;
		}
		bots();
		hear(app);
		const alert = app.take_alert();
		if (alert) call(alert === 2);
		app.set_installable(install.possible());
		if (app.take_install()) install.ask();
		if (stats && drew) {
			stats.frames += 1;
			stats.time += performance.now() - start;
			if (start - stats.since > 3000) {
				const line = `${stats.frames} frames in ${((start - stats.since) / 1000).toFixed(1)} s, ${(stats.time / stats.frames).toFixed(1)} ms each (${drawnBy}, ${canvas.width}x${canvas.height}, x${density()})`;
				console.log(line);
				// On the page too: a phone shows no console.
				if (!stats.shown) {
					stats.shown = document.createElement("div");
					stats.shown.style.cssText = "position:fixed;left:4px;top:4px;z-index:9;font:11px monospace;color:#fff;background:#000a;padding:2px 5px;pointer-events:none";
					document.body.append(stats.shown);
				}
				stats.shown.textContent = line;
				Object.assign(stats, { frames: 0, time: 0, since: start });
			}
		}
		requestAnimationFrame(frame);
	}
	requestAnimationFrame(frame);
	// Back in front: a frame, whatever the canvas kept while the page was hidden.
	document.addEventListener("visibilitychange", () => { if (!document.hidden) app.shown(); });
	// A hidden page gets no animation frame: a slow timer keeps a game against a person
	// going there (the other player's moves, the call for yours).
	setInterval(() => {
		if (!document.hidden || app.quit()) return;
		paint();
		hear(app);
		const alert = app.take_alert();
		if (alert) call(alert === 2);
	}, 500);
}

main().catch((error) => {
	console.error(error);
	panel.hidden = false;
	say(`The page could not start: ${error}`);
});
