// The page's worker: the module again on its own thread, where the bots think while the
// page draws (a browser's page has one thread). `main.js` posts the packs once, with the
// module it compiled when it has one (else this thread fetches and compiles its own),
// then each question the game has (`WebApp.bot_asks`); the answers go back to
// `WebApp.bot_answered`. Nothing else is done here: no drawing, no storage, no network.

import init, { BotWorker } from "./pkg/axtable.js";

let loaded = null;
let bots = null;

onmessage = async ({ data }) => {
	try {
		loaded ??= init(data.module ? { module_or_path: data.module } : undefined);
		await loaded;
		if (data.pack) {
			bots = new BotWorker(data.pack, data.game ?? "");
			postMessage({ ready: true });
		} else if (bots && typeof data.question === "string") {
			postMessage({ answer: bots.think(data.question) });
		}
	} catch (error) {
		// A module that failed stays failed: the page lets the bots think there again.
		postMessage({ failed: String(error) });
	}
};
