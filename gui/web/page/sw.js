// The installed app's service worker: the page's own files, always asked from the server
// first (a new build shows at once), and from the last copy kept only when the server can't
// be reached, so the app opens and plays a bot with no connection. Nothing from another
// site is kept (card images are the browser's own cache).

const KEPT = "axtable-1";

self.addEventListener("install", () => self.skipWaiting());

self.addEventListener("activate", (event) => {
	event.waitUntil((async () => {
		for (const name of await caches.keys()) {
			if (name !== KEPT) await caches.delete(name);
		}
		await self.clients.claim();
	})());
});

self.addEventListener("fetch", (event) => {
	const request = event.request;
	const url = new URL(request.url);
	// The page's folder only: not the relay, not the image proxy.
	const scope = new URL(self.registration.scope);
	if (request.method !== "GET" || url.origin !== scope.origin || !url.pathname.startsWith(scope.pathname)) return;
	if (url.pathname.includes("/art/") || url.search) return;
	event.respondWith((async () => {
		const cache = await caches.open(KEPT);
		try {
			const answer = await fetch(request);
			if (answer.ok) cache.put(request, answer.clone());
			return answer;
		} catch (error) {
			const kept = await cache.match(request);
			if (kept) return kept;
			throw error;
		}
	})());
});
