# AxTable in the browser

The graphical client built to WebAssembly by its browser program crate (`table/web`,
`arbiter-x-table-web`, which the build writes again with the games found), which exports the
shell's `WebApp`: the same game code and drawing as the desktop. Skia draws on the GPU (Graphite on `wgpu`: WebGPU, else WebGL2; `src/gpu.rs`), and on
the CPU when the browser has neither, `main.js` then copying each frame into the `<canvas>`.
`ax.py table web` and `export-web` build a folder for this computer, with the art pack: never
put those online. The page for a public site is another build, with no card image in it
("A public site" below; what a build may hold:
[docs/table/PLATFORMS.md](../../docs/table/PLATFORMS.md) section 2).

## Build and run

```bash
python3 ax.py table web --serve      # build into target/web, serve http://127.0.0.1:8000
```

Then open <http://127.0.0.1:8000>. The page opens on the choice of a game when the build
holds several. Options in the address: `?game=ID` opens a game directly (`?game=lantern`;
a game without packs fetches none), `?deck=NAME&vs=NAME` starts a game at once in the game
that has the packs (with `?bot=easy` for its easiest bot), `?seed=N`,
`?gpu=webgpu|webgl|off` (force one way to draw), `?scale=N` (device pixels per page pixel;
default the screen's, at most 2 on the GPU and 1.5 on the CPU), `?stats` (the drawing time
per frame, what draws and the canvas's size, every three seconds: in the console and at the
page's top left, for a phone).

Tools needed once: `python3 ax.py setup --web` checks and installs them all. By hand
(macOS; the build script names what is missing):

```bash
rustup target add wasm32-unknown-unknown
brew install ninja
# WASI SDK 33: https://github.com/WebAssembly/wasi-sdk/releases (unpack, set WASI_SDK_PATH,
# or put it in /opt/wasi-sdk or ~/.local/share/wasi-sdk-33.0-<arch>-<os>)
cargo install wasm-bindgen-cli --version 0.2.130 --locked   # the version in table/Cargo.lock
```

Skia has no prebuilt binaries for `wasm32-unknown-unknown`: the first build compiles it from
source with the WASI SDK's clang, with Graphite and the `wgpu` shim (about 75 seconds on 14
cores). No Emscripten is involved.

## Packs and art

No game's data is compiled into the module. The build writes on the page which game has
packs and their files' names (`PACK` and `ART` in its `ax_game.py`), and the page fetches
them from the server:

- `GAME.axpak`: the game's packs, zipped by its own tool (`zip_packs`); a page of several games
  has them all in `packs.axpak`. Without it, the page
  asks for the file.
- `GAME-arts.axpak`: the game's art pack, linked by the build script when the game built one
  (`ART_BUILT`). Art packs inside `GAME.axpak` are used too. Without any, cards are drawn,
  and the corner button adds an art pack from your own files (any `*.axpak` holding one).

A page whose games have no pack fetches none.

An art pack may hold, for a card, the address of its image in place of the image. The game
then asks the page for the images it draws, a few at a time (`WebApp::art_wanted`),
`main.js` fetches them (`fetchArt`) and hands each back (`art_fetched`); the browser's own
cache keeps them. Only addresses on the game's one host are asked (`ART_HOST`, written on
the page by the build; the game's client checks them too).

The player's own files (decks, settings, games) are kept in the browser's local storage for
this site (keys `axtable:…`).

## Files

- `page/`: the files shipped beside the module. `index.html`, `main.js`: the page;
  `bot.js`: its worker, a second copy of the module on its own thread where the bots think (`startBots` in `main.js` posts the packs once, then the
  questions of `WebApp::bot_asks`, and hands the answers to `WebApp::bot_answered`;
  `BotWorker` in `src/web.rs` answers them). Pointer, wheel and keys go to `WebApp` (`src/web.rs`);
  a hidden text field takes typing while a field of the game has the keyboard.
  `sw.js`, `manifest.webmanifest`: what installs the page as an app; `serve.py`: the local server
  `export-web` copies, which also relays games on the local network.
- Fonts (in `table/kit/assets/fonts/`): parts of Noto Sans Symbols 2 and Noto Sans
  Math (cut by `ax.py table fonts`), under the SIL Open Font License (`OFL-Noto.txt`), built into
  the web build as its fallback for glyphs the theme's faces lack. The theme's faces themselves, Inter and Fraunces,
  are there too and built into every build.

## A folder to play from

`python3 ax.py table export-web [FOLDER]` builds, then copies the web build into a
self-contained folder (default `~/Desktop/AxTable/web`): the page, the module, the packs (the
art pack copied, not linked) and `serve.py`, which serves the folder on 127.0.0.1 and opens it
(`python3 serve.py`, any platform; browsers can't run the module from `file://`). `--no-build`
copies the last build. Keep the folder on this computer: never put it online.

## A public site

`python3 ax.py table release-web [FOLDER]` (default `~/Desktop/AxTable/AxTable-web-release`)
builds the page for a public site, in a folder to put on a server as it is:

- **One game**: the one whose `ax_game.py` says `HOSTED` (of several, the one `AX_GAME` names, else the first). No other is in the module.
- **No card image.** `GAME-arts.axpak` is there the game's pack of addresses (`ART_LINKS`):
  where each card's image is, plus what has no address. The page streams each image as it
  is drawn. The command refuses to finish with an art pack larger than 2 MB.
- **No games on the local network** (the page has no relay beside it: `serve.py` is not in
  the folder). Online games go to the common server (`relay/server/README.md`).
- **The player's files stay in the browser** (local storage), and the page asks the browser
  to keep them for good (`navigator.storage.persist()`; a browser may refuse, and clearing
  the site's data still removes them: export a deck to keep it elsewhere).
- The loading panel shows the game's notice under the page's own (`NOTICE`), and the
  page's manifest says what the game says of itself (`ABOUT`).

What the server must do, step by step, with the checks: [DEPLOY.md](DEPLOY.md). What a
game's page adds (where its card images come from) is in that game's documents.
