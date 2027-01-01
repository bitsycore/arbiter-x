# AxTable: code

How the graphical client's shell is built: its workspace, files and layers, the toolkit, how
a frame is drawn, the icon, tests. What a game's table does with it (its screens, its art,
its games with another player) is in that game's own documents. The look and the decisions:
[DESIGN.md](DESIGN.md); building for each platform: [PLATFORMS.md](PLATFORMS.md). A4,
American English.

AxTable is a host of an engine: a game's client reads the viewer's redacted view, shows the
events and sends one choice from the engine's legal list. It never decides what is legal.

Contents:

1. [Workspace and build](#1-workspace-and-build)
2. [Files and layers](#2-files-and-layers)
3. [The toolkit](#3-the-toolkit)
4. [Drawing](#4-drawing)
5. [The icon](#5-the-icon)
6. [Tests](#6-tests)

## 1. Workspace and build

`table/` is its own Cargo workspace, so the main workspace's commands do not build SDL and Skia
(`ax.py verify` checks the client too; `--no-table` skips it). Its members: the shell
(`arbiter-x-table`, a library that knows no game), `arbiter-x-play` (no window, no toolkit), `arbiter-x-kit`, `arbiter-x-kit-demo`, `arbiter-x-kit-card`, Lantern Duel
below its screen (`../games/lantern/play`, `arbiter-x-play-lantern`), its
table (`../games/lantern/client`, `arbiter-x-table-lantern`) and one program crate per platform
(`desktop`, `android`, `ios`, `web`), which hold Lantern Duel alone. `cargo build`, `test`
and `run` in `table` mean the desktop program (the default members). A game with a repository
of its own has its table in a workspace of its own, `games/<id>/client` (its own lock file,
the same target folder, profiles and lints). The program with every game is one more
workspace, written into `target/gui-programs/` by `ax.py table` (below).
`table/.cargo/config.toml` sends builds to `target/gui`.
`table/Cargo.toml` says once what the crates share: the version (the client's, which its four
wrappers inherit; the kit, the card layer and the gallery have their own), the edition, the
dependencies several ask for and the clippy lints (`[workspace.lints]`, the same list as the
main workspace's).

```bash
cd table
cargo build --release                       # first build: SDL3 from source, prebuilt Skia
cargo test
cd ..
./target/gui/release/AxTable                # Lantern Duel's table
./target/gui/release/AxTable 7 --shot board.png --after 3 --size 1920x1080
```

`--shot FILE` draws the client offscreen and writes a PNG, without a window (`--size WxH`,
`--insets TOP,BOTTOM` for a phone's bars), and changes none of the player's files (`shot.rs`).
`--decks DIR` is the folder of the player's files in place of the system's
(`arbiter_x_table::user_dir`). The rest of the line is the game's (a seed, `--after N`: after N of your
decisions).

What it is built on (`table/Cargo.toml`):

| Crate | Version | Use |
| --- | --- | --- |
| `sdl3` | 0.23 | the window, events, touch, text input, audio, file dialogs; built from source (`build-from-source`; static on iOS) |
| `skia-safe` | 0.159 | drawing, text (`textlayout`), image decoding, PNG encoding; `gl` off the browser, `metal` on Apple systems, `wgpu` in the browser |
| `objc2-metal`, `objc2-quartz-core` | 0.3 | the Metal device, queue and drawable on Apple systems |
| `image-webp` | 0.2 | WebP card art, for the games that ask for it (`arbiter-x-kit-card`, feature `webp`) |
| `wgpu`, `wasm-bindgen`, `web-sys` | 31, 0.2, 0.3 | the browser host |

Working on it:

- Build and test: `cargo test` in `table` (the shell, the kit, the card layer, Lantern Duel).
  Clippy clean: `cargo clippy --workspace --all-targets -- -D warnings`, and wasm (`cargo
  clippy -p arbiter-x-table-web --target wasm32-unknown-unknown -- -D warnings`, with `ax.py table
  web`'s WASI SDK settings).
- Look before and after: `--shot FILE.png` (above), and the gallery's (`cargo run -p
  arbiter-x-kit-demo -- --shot FILE.png --page N`).
- Ship: [PLATFORMS.md](PLATFORMS.md), section 3.

## 2. Files and layers

The client's shell is the library `arbiter-x-table` in `table/` (its own workspace): it knows no game.
Its reusable Skia toolkit, with no game code, is `table/kit/` (`arbiter-x-kit`), and what card
games share on a table is the layer above it, `table/kit-card/` (`arbiter-x-kit-card`, no game
code either). A game's client is a crate in its game's folder that depends on the shell and
gives one `Entry` (`games.rs`): `games/lantern/client` is one (`arbiter-x-table-lantern`, with
`arbiter-x-kernel-lantern`). A program crate per platform links the shell with its games and
lists them once, `arbiter_x_table::games!(...)`. The shell's own (`table/desktop`, `android`, `ios`,
`web`) hold Lantern Duel alone. The one people get is written by the build: `ax.py table ...`
(`scripts/build.py`, `program`) copies the shell's program of that platform into
`target/gui-programs/<kind>` with every game found in `games/` (those whose `ax_game.py`
gives `CLIENT` and `CLIENT_CRATE`; `AX_GAME=ID[,ID]` names them instead) in its manifest and
its list, in a workspace that takes the shell's version, lints and profiles, each game's
profile entries, and the lock file that pins the most. A game's client is linked without
its default features (they are for its own tests). The list is a function the program defines
and the shell declares; no manifest in git can name a game that may be missing, since
Cargo reads every dependency's manifest, an optional one too. Each file's header says what
it does:

```
table/src/
	lib.rs         where the player's files are, the entries each platform calls, a client as a PNG
	client.rs      what a window host asks of a game (trait Client): draw, pointer, keys, time
	games.rs       what a game gives the shell (Entry), the program's list (games!), how each
	               host opens one (asked for, alone, or chosen) and how a game goes back to
	               the choice
	android.rs, ios.rs   a phone's start: the packs copied out of the APK, SDL_RunApp
	chooser.rs     the first screen of a build with several games: one panel a game, scrolled
	               where they do not all fit
	packs.rs       the packs of its games: which can be played, what is installed for each,
	               a pack file picked, dropped and installed
	about.rs       what a program is built from (build, system, drawing, every library's
	               version_info), as text and as an About page's body (`page`: the facts in
	               a panel that scrolls, buttons under them, a note)
	shot.rs        a screenshot from the command line: its options, for every game
	report.rs      a bug report as files (the words, the facts, the game), from what a
	               game's client knows of it
	desktop.rs     the desktop and phone host: SDL3 window, GPU or CPU frames, events
	web.rs         the browser host (page in web/page/main.js); gpu.rs: Graphite on wgpu
	gl.rs, metal.rs   Skia on OpenGL (desktop, Android) and on Metal (Apple systems)
	platform.rs    links, the clipboard (`Wait`: its text, when it comes, for what asked
	               for it), the player's time zone: what differs between desktop and browser;
	               the clock, randomness and files of `play`, named here too
	design.rs      the canvases: a table's (900 units high, scaled to fit, or bent where a
	               bar would stand) and a page's (it follows the window at the player's
	               UI size, down to 560 units of height)
	(arbiter-x-kit)       theme: colors, sizes, type scale; text: the fonts and plain text; ui: the
	               shared widgets; scroll: scroll areas (table/kit/src, named here crate::theme,
	               crate::text, crate::ui)
	(arbiter-x-kit-card) hold: a held card, its drops, the aiming arrow; moves: cards gliding to
	               their places; fx: damage, a kill, a flight, an arrow to a target, a
	               stamp, a gain, flights in turn and what waits for them; stage: the
	               three together, a change, a flight, a strike and back, a tick; hand: the fan, the lifted
	               card, a centered row; menu: the answers of one place; piles: a deck
	               as backs, a pile's empty place, a hand seen from the other side;
	               banner: a word across the table as a turn begins; spent: cards on
	               their side; shown: a popup of revealed cards and when it is put
	               away (`Peek`), a pile opened to be read,
	               where the large card goes; pictures: card pictures
	               decoded off the frame at the size drawn, within a budget; art: a game's
	               art packs, and the pictures fetched one by one for the cards that have
	               only an address; rules: a card's text
	               with its keywords as tags, and the wheel on it; log: what happened,
	               line by line, with card names to point at; ask: a question's panel over
	               the table; sheet: a game's end and the pause menu over it dimmed;
	               history: the choices to go back to; timeline: a watched game's bar; records:
	               the rows of the games kept; stats: what a page of statistics is made of;
	               decks: a wall of cards, a deck in rows, a deck's tile, its costs;
	               rooms: where two players find each other, and what they say there;
	               report: the page of a bug report;
	               chat: the talk over a table
	               (table/kit-card/src, named here crate::cardkit)
	(play)         below the screen, for any client (arbiter-x-play, `table/play`):
	               files.rs, host.rs, time.rs; autosave.rs: background saves; store.rs:
	               games kept on disk; series.rs: a match; tally.rs: scores,
	               some games summed up, the cards played, turning points; words.rs: card
	               names in a text, a count with its word; settings.rs: the lines of a
	               settings file, the size of the pages, the server chosen; journal.rs: a game played again;
	               undo.rs: choices taken back, and played again (`Redo`); replay.rs: a game
	               watched both ways, timeline.rs: its marks; exported.rs: a game as a file;
	               summaries.rs: a line a game for the statistics; decks.rs: a deck's file
	               and its costs counted; meeting.rs: two players find each other and
	               agree on a game (`Party`), rooms.rs: what their page holds and does
	               (`Desk`, `Act`), its fields, the dialog for another server; chat.rs: what they say;
	               report.rs: the bug report being written, and its way to the server;
	               lockstep.rs: the checks on what the other one's program sends;
	               peer.rs: the other player of a game under way, on those checks (`Peer`);
	               remote.rs: images that are somewhere else, which are asked first and
	               what is kept of them; fetch.rs: those fetched by a thread from
	               a game's one host; thinker.rs:
	               a game's bot off the drawing thread: its own thread, or a browser's
	               worker (`post`, `Brain`); a game gives its bots and how its games are
	               dealt again (`Replayed`, from a `Script`); a question taken back (`cancel`, a new `ask`,
	               the thinker dropped) ends its search, and a bot silent for 20 seconds
	               is hurried, then replaced by one that answers here
	(relay/client) how two players reach each other (arbiter-x-relay-client, in the root's
	               workspace, tied to no client): a code on the local network (native.rs;
	               web.rs through the page's relay), the common server (conn.rs: a
	               WebSocket, TLS), a link that outlives a cut (steady.rs); a game gives
	               its messages (`Talk`) and gets `Host`, `Join`, `Link`; a bug report
	               sent to that server (report.rs)
	loading.rs     the first frame while a game loads; logfile.rs: AxTable.log
	alert.rs       the window's call when a game waits for the player; sound.rs: its one sound
games/lantern/client/src/   Lantern Duel's table, the example of a game's client: its files are
                   listed in games/lantern/README.md; what it needs below its screen: games/lantern/play
table/assets/        our own icons, the sounds (sounds/, CC0); nothing of a publisher's (the
                   fonts: table/kit/assets/fonts, OFL)
```

**The shell and the game**. The shell names no game. A host (`desktop.rs`, `web.rs`) holds a
`Box<dyn Client>` and only calls the trait; the keys it passes are plain (`Key::Confirm`,
`Key::Letter('u')`) and the game says what they do. The shared tools draw without a game:
`Text` (fonts, one line in a box, labels, a cache of drawn layers) is what `ui.rs` takes; a
game with more to draw (rules text with icons, card art, card faces) wraps it in a painter
of its own. A game is a crate with its own `Client`: `games/lantern/client` is one (Lantern
Duel, `games/lantern/README.md`), and the steps for another are at the end of that README.

**Three layers**. The kit is the base: Skia, the theme, text, widgets, hit areas, easing;
nothing of cards. The card layer (`arbiter-x-kit-card`) is what any card game wants on a table and no
game's own: `hold::Hold<T>` (a card held by the pointer, its `Drop<T>`s, the places that refuse
it, and their drawing), `moves::Moves<K>` (cards gliding to their new places, new ones fading
in), `fx` (a `Span` of time, and damage, a kill, a flight, an arrow to a target, a word stamped
across a place, something gained at a plate; `Lanes` for flights that leave in turn and
`Waits<K, V>` for what waits until they land), `stage::Stage<K, F>` (the `Moves`, the `Effects`
and the cards that wait for a flight, kept together: `drawn` gives where the cards are before a
change, `change` starts its glides, `fly` starts a flight in its turn, has the card it flies to
wait until it lands and not glide or fade in meanwhile, `tick` forgets what is over, `draw`
plays an effect where its card is drawn now), `hand` (the fan, the card lifted under the
pointer; `Hand<K>` says how each card stands (`pose`), draws the lifted one last (`order`) and a
held one faint (`alpha`); `row` and `even_row` line cards up centered, overlapping where they do
not fit), `menu::Menu<I>` (the answers of one place), `spent` (the place a card on its side takes in a row, its marks and
shade, `draw` for one that turns), `shown::beside` and `above` (where the large card goes, kept in
its room), `pictures::Pictures` (a card's
picture by its key, decoded in eighths of its file's size by worker threads or by a browser's
page, then a GPU texture, the least recently used dropped past a budget; each call is given a
function that says where the file is, `Found`; what is not there yet is asked for and `poll`
says when it came; a face kept as an image is made again while `waited` changes under it, once
per `arrived`), `art::CardArt` (the art packs of a game, `Pictures`, and what is fetched for a
card that has only an address: a game gives a `Source`, the page or a thread takes `wanted` and
gives back `deliver`), `rules` (a rules text in `Piece`s, its keywords as colored tags; `Flow` lays it in
a card's room, around the mark in its corner, cut between lines and read from a later one; `Scrolled` keeps the line the wheel brought a card
to), `log` (a `Line` with its kind, its mark in the gutter and the cards
it names, a small card before each name, drawn in a `Ui::scroll_log`; `Heights` keeps each line's
height, so a long log is laid out once),
`ask::lay` (where a question's icon, title, card, answers and fold button go), `sheet` (`end` and
`pause`: where the panel of a game's end or of the pause menu and its buttons are, then `draw`,
`line` and `note`) and `history` (`lay` a list of `Step`s, newest first, with where the game is now and
its turns, those undo took back above; `question` lists some alone), `timeline` (`lay`, then `draw` a
watched game's `Now` with its `Mark`s), `records` (`draw` the `Row`s of the games kept, each with its
`Act`s, signs for words on a narrow screen) and `stats` (`overview`, a page that sums some
games up: `tiles`, `last_games`, averages, `parts` of a whole; `score_row`; of one game the curve of who was
ahead, `lead`, its `sides` and its `standouts`, the cards that did most) and `decks` (`gallery`, a
wall of cards that draws only those in view, `deck` in rows of `Line`s, a deck's `tile`, the `curve` of its
costs), `rooms` (`meet`: the code to type or to give; `dialog`: opening a room, its password, the
open rooms; `server`: another online server, after a warning; `talk`: the room's chat) and `chat`
(the button with what is unread, the panel, the last word in a bubble). It is written as the kit is: a hold and
its drops are built in a chain (`Drop::on(rect, what).ghost(..)`,
`Hold::new(..).aimed(..).refusing(..).above(..)`), its words have looks (`arbiter_x_kit_card::looks`), and
a table draws its effects with `Stage::draw`. A game's module holds the rest: what a drop sends
(`T`), its card faces (passed as a closure where the layer draws a card), its layout.
Lantern Duel's drag is a `Hold<Choice>`; a larger table's holds the element and card too.
Before adding to a game's module, ask which layer it belongs to. A game keeps which of its
events show what and where (between which piles a card flies, which event stamps a place).

**Several games in a build**. `games.rs` lists the games compiled in and opens
one for each host. On the desktop, `--game ID` names it (`--game lantern`); with one game in the
build it opens; with several and none named, the window opens on `chooser.rs`, and the game
chosen takes the window: the hosts ask `Client::next` after every tick and swap the client
when it gives one. A game goes back the same way: `games::several()` says whether to show a
button for it, and `games::choice(fullscreen)`, given by its `Client::next`, is the choice again.
The shell's theme and sound level are put back then, as when a game does not open, and the
window stays full screen or not. A game puts its own running game away first. The rest of the command
line is the game's (named by `--game`, it is that game's alone). A screenshot without `--game`
is the first game's (`--game choose --shot` draws the choice; `--game lantern [SEED] --shot
FILE.png --after N --size WxH` the example's table). A phone and the browser open the same
way (`?game=lantern` in the address). Opening a game may fail (a pack it does not read): the
choice says so and stays.

Under the games, the choice says the version of each game's rules in the program
(`Entry::kernel`) and the kernel's, with "(no pack)" for a game that is not offered.

**The packs of every game** (`packs.rs`, over `arbiter_x_pack::installed`). A game that cannot be
played without a pack says which (`Entry::needs`: a kind and a ruleset): its **base pack**, the
card list, with or without deck lists beside it (every game here has one, the example too). It is on the choice only where that pack is,
beside the program (`Entry::shipped`) or installed; named by `--game` without it, it says what
it lacks. Any other pack of the ruleset (decks, pictures, what bots know) is an extra: it is
kept and listed without the base, and of no use until the base comes. On a computer the choice
is there as soon as the program holds a second game, or one whose pack is missing, since a pack
can be installed on it: "Install a pack" opens the system's file dialog, and a file dropped on
the window does the same. The manifest's `ruleset` says which game it is for; the pack is checked
(`Entry::reads`), copied into `packs/RULESET/` in the player's folder, and the game is there at
once. **Packs** lists what each game has, says which pack is required, and removes an installed
one once the player confirms. A game reads the packs of its ruleset only (`installed::Shelf`), so
a pack of another, or a broken file, never keeps it from its own. An installed pack takes the
place of the one of the same name (`id.kind`).

| Where a pack is found | What is there |
|---|---|
| Beside the program | Any `*.axpak`. |
| `packs/` beside the program | Any `*.axpak` or pack folder, directly in it or in a folder of it. A build puts each game's in `packs/GAME/`. |
| `packs/` in the player's folder | The same. An install goes to `packs/RULESET/`. |

A pack folder is a pack that is not zipped (`mygame.cards/`, `mygame-starter.decks/`,
`mygame.arts/`): what makes it one is its manifest, not its name. A file's name says nothing
either: the manifest does.

A pack to install is a stranger's file: a broken one, one of a newer format, one with a name that
leaves its folder, a link, or more files, bytes or packs than the limits is refused, and nothing
is written. Nothing is written or removed outside `packs/`.

**Games with another player** are on shared parts, each optional. `table/play/src/meeting.rs` holds the
code or the room, the version check, the decks brought and the agreement; a game gives its
messages and what it brings (`trait Party`), its ports on the local network and its server's
address. `rooms.rs` is the page behind its drawing (`arbiter_x_kit_card::rooms`). During the game each
program plays the choices of both, and only the choices are sent: `lockstep.rs` refuses one that
does not fit the rules, the place it was made at or the state after it, and says what an undo asked by
the other may do. `peer.rs` is the other player on top of those checks, for a game that wants it
whole: their choices, an undo asked and answered, the chat, the two games compared after one of
them came back, a seat taken in a game under way, and how the link ends. A game keeps its own
messages and says which are the words of a game in step (`trait Speaks`), gives its engine to
every call, and tells in its own log what `Peer::hears` says moved (`Heard`); Lantern Duel's is
`games/lantern/play/src/session/remote.rs`. A game with its own steps takes `lockstep.rs` alone.
The limit of both: each program holds the whole game, so a changed one could read what is
hidden (`relay/server/README.md`).

A game's alone: how it reads its packs and art, its settings file, what its players agree on
before a game, its folder among the player's files.

## 3. The toolkit

Three crates, from the most general: `arbiter-x-kit` (any Skia client), `arbiter-x-kit-card`
(any card table), and a game's client (section 2, "Three layers").

**`arbiter-x-kit`** (`table/kit`, a crate of its own with no game code; only `skia-safe`, and
`js-sys` / `web-sys` on wasm). What any Skia client needs:

- `place`: the canvas a screen asks for (`Canvas`: its least and most size, an upright
  layout under a width, a low one under a height in density-independent pixels, the
  player's UI size, or the height it is scaled to fit), fitted
  in a window (`fit`), and `place` with
  the window's insets (`Insets`, `Placement`: the canvas's size, scale, corner, the whole
  window and the safe band, in design units, and `zoom`); what a canvas is like, in three
  steps a side (`SizeClass`, `Classes`: compact, medium, expanded).
- `memo`: what is kept while its values do not change. `Memo` keeps a value by its key (a
  layout's boxes); `Scene` keeps what a part draws as a recorded picture and plays it, so
  the part's code does not run (no pixels kept; hits are added beside it).
- `cache`: `ImageCache`, pictures drawn once at their size on screen and blitted at whole
  device pixels after; least recently used dropped first past a byte budget; made on the GPU
  when the canvas draws there.
- `hits`: `Hits<T>`, rectangles registered while drawing, the topmost found under a point.
- `scroll`: `Scroll` (wheel, drag with inertia, a scroll bar) and its colors (`ScrollStyle`).
  The wheel is an `f32` of notches (a touchpad sends parts of one); at its end
  an area returns false and the area around it takes the wheel; `page` and `jump` are the
  Page, Home and End keys (`input::Key`).
- What a frame costs the allocator is measured, not guessed: `cargo test
  --release -p arbiter-x-kit-demo frame_allocations -- --ignored --nocapture` prints the
  allocations and the time of a frame of each gallery page, and the time of the table, a
  panel and buttons alone. A widget added to the kit keeps a page under twenty: no `Vec`,
  `String` or `format!` for a call made at every frame (an iterator, a part of the text, a
  hash as a name).
- `anim`: easings, `spring`, `progress`, `lerp`; the press `ripple` (a circle grown from the
  finger, clipped to the pressed shape); `FrameStats` (frame times every N frames).
- `draw`: `with_alpha`, `fill`, `stroke`, `rounded`, `vertical` gradients, `shadow`.
- `time`: `Instant` on every target (`performance.now` in a browser).
- `layout`: `Cut`, a box cut piece by piece down or across; `Area` on a rect
  (`pad`, `trim`, strips, `middle_strip`, `place`); `Flow` and `Grid`; `tool_strip`. Spacing
  by name in the theme (`GAP_S`, `PAD_PANEL`, ...). A box split at once:
  `let [icon, name, button] = cols!(row, 8.0; 40.0, FILL, 84.0);` and `rows!`, each piece
  a size or a share of what is left; an array, so the count is checked at build time and
  nothing is allocated.
- Text looks: `text::Look` is a size, a color, a face and an alignment, a
  plain value; the theme names them in its colors (`theme::look::body()`, `note()`, `head()`, ...) and a
  screen changes what differs (`look::note().center()`). Text is drawn as `ui.text(rect,
  words, look)`; a new look is a line in `theme::look`, not seven arguments at a call.
  It is the only way: `Text::draw(canvas, words, rect, look)` in a box, `Text::draw_at`
  on a baseline, `Text::width(words, size, face)` to measure.
- Keys: what a key means is `kit::keys` (`Named`, `Mods`, `in_text`,
  `on_screen`), the same for the desktop host, AxKitDemo and the browser; a host only names
  the key it was given. `client::key_down` is the order: Tab, Escape, the focused text,
  the game.
- A card table's marks and sizes are the card layer's (`arbiter_x_kit_card::marks`, `arbiter_x_kit_card::sizes`);
  the kit's `ui` is six files by kind under `kit/src/ui/` (`buttons`, `controls`, `fields`,
  `icons`, `surface`, `words`), all reached as `ui::NAME`.
- How a page is written: its box, `ui.top_bar`, then
  `trim`, `cols!`, `rows!` and `Cut` down to each widget's rect. No left, top or gap is
  summed by hand; a number in a page is a size from the design, named where it repeats.
  A page of settings is a list of `Setting` (its title, its help, how it is chosen: `Pick`) that
  `Ui::settings` draws, the choices beside the help or under it, scrolled where they pass the
  page; a game keeps what they say and what they do.
  Parts that return (a setting's row, a list's entry, an empty list, a code's boxes, keys)
  are `Ui`'s.
- A builder says in its type what must be given: `Dialog::new(title)` is a dialog nothing
  closes and `Ui::dialog` does not take it; a `button`, `outside` or `anywhere` makes it
  one that closes.
- `para`: wrapped text, runs, measured and kept, read back for a selection.
- `input` (`input.rs` and `input/`: `pointer`, `focus`, `menus`, `host`) and `widgets`:
  `Input<H>` keeps a screen's input and `Ui` is what it draws through, a
  widget one call (`ui.button(rect, label, style, hit)`); dialogs, dropdowns, menus, toasts,
  tooltips, Tab order and disabled widgets come with them. A new screen is written this way (the
  example to read: `table/kit-demo/src/gallery.rs`, the program AxKitDemo: `cargo run -p
  arbiter-x-kit-demo`).
- The gallery's tabs: after Controls, Text, Lists and Pages, **Surfaces** shows a
  page's `top_bar` with the page's own things in the rect it returns (a button, `close`), a
  `titled` group of `setting_stacked`, a `caption`, and what goes over a page: a `sheet` the
  screen lays out (with `on_keys`), a dialog closed by a click `anywhere`, one with
  `button_left` and `button_if`, a plate that takes a click (`block`) and a tile drawn by
  the screen (`spot`, `pressed`); **Marks** shows `act_ring`, `pick_ring`, `hover_glow`,
  `ornament`, `banner`, and an `art_frame` with `embers`, `glass_chip` and `count_pill`;
  **Icons** shows every icon of `ui/icons.rs`, on buttons, by size and in several inks.
  The card layer has its tab, **Cards**, in a build with the `cards` feature (off by
  default: AxKitDemo stays the kit, Skia and SDL3 only): `cargo run -p arbiter-x-kit-demo
  --features cards` shows `arbiter_x_kit_card::marks` (die, medallion, crossed swords, a badge for
  each `AskIcon`, the points track, the picked chip, the tray) and a small table of plain
  cards where a button plays each effect of `fx::Effects` (damage, kill, fly, aim, stamp,
  gain). A picture of a tab: `--shot FILE.png --page N` (4 to 6, and 7 for Cards, where
  every effect is caught part of the way), with `--over sheet|note|form` for what is laid
  over Surfaces. The tabs are tested in both builds: `cargo test -p arbiter-x-kit-demo`,
  then with `--features cards`. In a window as narrow as a phone the tabs stand on two
  rows and these tabs' panels are cut at their edge.

## 4. Drawing

**Drawing on the GPU** (`src/gl.rs`): Skia's Ganesh on the window's OpenGL context (OpenGL
ES 3 on Android, a 3.3 core profile on macOS), every pixel at full resolution, frames at the
screen's refresh. When any step fails (no context, no interface), the window falls back to
the CPU raster copied into an SDL texture. A game's settings can ask for the CPU (read when
the window opens, so it takes effect at the next start). The first
line on stderr (logcat on Android) says which one draws. Checks: `AX_FRAMES=1` prints
frame times every 120 frames; `AX_GL_SHOT=FILE.png` saves the 60th GPU frame read
back.

On Apple systems (macOS, iPad, iPhone) the GPU is **Metal** (`src/metal.rs`):
Ganesh's Metal backend on the `CAMetalLayer` of the view SDL makes for the window
(`SDL_Metal_CreateView`), a device, a command queue and each frame's drawable through the
`objc2-metal` and `objc2-quartz-core` crates. OpenGL is deprecated there; `AX_GL=1`
still asks for it, to compare. The stderr line says "GPU (Metal)" or "GPU (OpenGL)".

A game's table draws through the same canvas: what it keeps (drawn card faces, decoded art,
a wall behind its pages) is its own.

## 5. The icon

`table/assets/icon/` holds the icon (two fanned cards on the table, the front one with a
diamond), drawn by `ax.py table icon` (Pillow) as `icon.png` and `icon.ico`.
`build.rs` puts the `.ico` in the Windows executable (`embed-resource`, `assets/icon/axtable.rc`);
the desktop window sets `icon.png` (`desktop.rs` `set_icon`); the web build copies it as the
page's icon.

## 6. Tests

`cd table && cargo test` runs the shell's tests, the toolkit's, the card layer's, the
gallery's and Lantern Duel's table's; a game with a workspace of its own runs its table's
there. `ax.py verify` runs fmt, clippy and tests in each (`--no-table` skips them). The slow
ones are ignored by default (`-- --ignored`).

Layouts are checked without a window: the draw code takes a `&Canvas`, so a test draws a
screen on a raster surface. Tests avoid pixel-exact pictures, which break with each Skia or
font change, and check the elements instead (what is drawn where, what a click reaches).
