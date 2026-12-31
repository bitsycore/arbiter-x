# Deploying AxTable's web page

How to put the page for a public site online (see `README.md`, "A public site"). The names
below are examples: use your own domain and paths, and your game's id for `GAME`.

The page is static files. The server runs nothing of it, keeps no data and needs no secret:
the player's decks, settings and games stay in the player's browser. Where card images come
from is each game's choice: its own documents say what its page asks of the server.

## 1. Build

With the tools of `python3 ax.py setup --web`, from the root of the repository:

```bash
python3 ax.py table release-web FOLDER    # default: ~/Desktop/AxTable/AxTable-web-release
```

The page holds one game: the one whose `ax_game.py` says `HOSTED` (of several, the one `AX_GAME` names, else the first). The folder holds:

| File | What it is |
|---|---|
| `index.html`, `main.js`, `icon.png` | The page. |
| `manifest.webmanifest`, `icon-192.png`, `sw.js` | What lets a browser install the page as an app (the browser's own menu; on an iPhone, Share then "Add to Home Screen"). `sw.js` is the page's service worker: it asks the server first for every file, so a new build shows at once, and answers from its last copy only when the server can't be reached. It needs HTTPS and must be served from the page's own folder. |
| `bot.js` | The page's worker: the bots think there, on their own thread. It loads `pkg/` a second time. Without it the page still works; the bots then think on the page, which stops while they do. |
| `pkg/axtable.js`, `pkg/axtable_bg.wasm` | The client, with that one game. |
| `GAME.axpak` | All the game's packs but the pictures, in one file (`PACK`). |
| `GAME-arts.axpak` | The game's pack of image addresses (`ART`, from `ART_LINKS`). **No card image.** |

The command fails if the art pack is larger than 2 MB: a full art pack must never go
online. Never deploy `target/web` or an `export-web` folder: those hold it.

## 2. Serve the files

Copy the folder to the server and serve it under one path (`/GAME/` here), over HTTPS.

- `.wasm` must be sent as `application/wasm` (the page refuses another type).
- Compress `.wasm` and `.js` (gzip, zstd or brotli): the module is less than half its size
  then.
- Better, send the files the build compressed: with a brotli tool on the machine that
  builds (`pip install brotli`, or a `brotli` program on the PATH), `release-web` writes
  `NAME.br` beside the module, its `.js`, `main.js` and each pack it can shrink (brotli at
  its best, once, so the server spends nothing on a request). It prints each size, or one
  line when it found no tool. The answer keeps the type of the plain file
  (`application/wasm`) and adds `Content-Encoding: br`. Always replace a file and its
  `.br` together: a server sends the `.br` it finds, even an old one.
- `Cache-Control: no-cache` on the files: the names do not change with a build, so a browser
  must check each time (it downloads again only what changed).
- The path ends with a slash: redirect `/GAME` to `/GAME/` (the page asks for its files
  beside itself).
- Online games use the common server on its own path (`../../relay/server/DEPLOY.md`). Nothing
  here depends on it.

## 3. Reverse proxy

With Caddy, inside the site's block:

```
redir /GAME /GAME/ 308

handle_path /GAME/* {
	root * /srv/axtable/GAME
	encode zstd gzip
	header Cache-Control "no-cache"
	file_server {
		precompressed br
	}
}
```

`precompressed br` sends `NAME.br` when it is there and the browser takes brotli; `encode`
stays for the other files and the other browsers (it leaves an answer already compressed
alone).

With nginx, inside the `server` block that has the certificate:

```nginx
location = /GAME { return 308 /GAME/; }

location /GAME/ {
	alias /srv/axtable/GAME/;
	gzip on;
	gzip_types application/wasm application/javascript;
	# brotli_static on;    # the .br files; only with the ngx_brotli module
	add_header Cache-Control "no-cache";
}
```

Both examples were written for this guide and not run as they are: check them on your server
(section 4). A game whose images pass through the server adds its own blocks (its
documents).

## 4. Check

```bash
curl -sI https://YOUR.DOMAIN/GAME/ | head -1                       # 200
curl -sI https://YOUR.DOMAIN/GAME/pkg/axtable_bg.wasm | grep -i content-type   # application/wasm
curl -sI -H "Accept-Encoding: br" https://YOUR.DOMAIN/GAME/pkg/axtable_bg.wasm | grep -i -E "content-(encoding|length)"   # br, and the size of the .br file
```

Then open the page:

- it opens on the game, with no choice of a game;
- a deck saved, then the page reloaded: the deck is still there.

## 5. Update

Build again and replace the folder's files, the `.br` files with them (delete those a new
build no longer has).
Players keep their files: they are in their browser, under the site's address. A change of
domain or path leaves them behind.
