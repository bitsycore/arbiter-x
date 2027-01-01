# Arbiter X: working notes (read first)

A deterministic, decision-driven card-game rules engine in Rust (AxKernel), its graphical
client (AxTable) and a relay server (AxRelay), with the games built on them in `games/`. Open source
under the MIT license (`LICENSE`; decided 2026-12-22). This file is the handoff for any agent
or person who picks the work up: layout, conventions, how a change is verified, where things
stand and what comes next.

Each game has its own notes, to read before any work on it:

- A game with a repository of its own is cloned into `games/<id>`, which this repository
  ignores (every folder of `games/` but `games/lantern`): `ls games` says which are here.
  Its notes: `games/<id>/CLAUDE.md` (how its engine works, how a feature is built, its
  checks, its status). Nothing here needs its folder; with it, `ax.py` finds the game, its
  checks and its table.
- Lantern Duel, the example game, which stays here: `games/lantern/README.md`.

This repository names no game but the example. How a game is added:
`docs/kernel/BUILD_YOUR_OWN_GAME.md`.

What each change did is its commit's message (`git log`): there is no changelog file. Setup
on a new machine: `CONTRIBUTING.md` ("Setup"). Details live in `docs/` (index:
`docs/README.md`): `kernel/ARCHITECTURE.md` (design), `table/CODE.md` (the client). What players report is a GitHub issue of the repository it is about (this one, or
a game's): there is no bug report file. A game's documents are in its folder (`games/<id>/docs/`).

## Layout

Two Cargo workspaces here, each with its lock file: the kernel's at the root (`kernel`,
`pack`, `scenario`, `relay/server`, `relay/client`, Lantern Duel's rules) and the client's shell (`table`). A game with a
repository of its own adds two: its rules, bots and tools (`games/<id>`) and its table
(`games/<id>/client`). The root names no game and builds without any. The kernel's and a
game's rules build into `target`, the clients into `target/gui` (`.cargo/config.toml` at
the root, in `table` and in a table's folder). A cargo command for a game's crates runs in
`games/<id>`, or from the root with `--manifest-path games/<id>/Cargo.toml`. A game names
the kernel by path with the version it was written for (`arbiter-x-kernel = { path =
"../../kernel", version = "0.11" }`): Cargo refuses another.

- `kernel/`: the generic kernel (`arbiter-x-kernel`: `Engine`, `Ruleset`, `Pending`, journal,
  undo, policies, table edits, `Sim`, `search`, the state revisions, a kept hash: `Hashed`) and the card vocabulary
  every game shares (`kernel/src/vocab.rs`: `Side`, `Bounds`, `Logic<A>`), with `decks` (`kernel/src/decks.rs`: a deck list read, copies over their
  limit, a ban list, a sideboard's swaps; optional, the kernel uses none of it). `kernel/src/bot.rs`
  holds the generic `Decider`, `RandomBot`, `play`, `play_checked`, `play_watched`,
  `play_until` (with `Waiting`: stops before a decision is asked) and the parallel runner
  `run_jobs`. What is generic goes there; a game keeps its own checks, targets, effects and
  keywords.
- `pack/`: the pack container every game shares (`arbiter-x-pack`: `Manifest<B>`, pack
  folders and zipped `*.axpak`; `art`: the pictures of an art pack; `installed`: a game's packs,
  those beside the program and those the player installs and removes). What a pack's files mean
  is each game's.
- `scenario/` (`arbiter-x-scenario`): what rules tests written as data share: expectations on a
  game's views, the snapshot of an outcome, which rule keys have a test. For tests and tools
  only; the steps and the file format are each game's.
- `relay/client/` (`arbiter-x-relay-client`): the client's side of games with another
  player, for any client (no window, no toolkit): a code on the local network, or the relay
  from anywhere, with a link that outlives a cut connection. It carries a game's messages
  (`Talk`) and reads none; what it receives is a stranger's (limits on sizes and counts,
  names cut to plain letters).
- `relay/server/`: AxRelay (`arbiter-x-relay-server`, program `axrelay`), a relay two players meet on
  by a code; it passes their messages unread and keeps the seat of a player whose connection
  ended. Built against hostile input: no `unsafe`, nothing received is run or logged, nothing
  is stored but bug reports (`--reports FOLDER`, off by default: `src/reports.rs` keeps them
  as cleaned text, zipped, and never reads what they say),
  a limit on every size, time, rate and count (`relay/server/README.md`). A change there keeps
  `relay/server/tests/relay.rs` passing and adds the hostile case of what it touches.
  `--status ADDRESS:PORT` (off by default) answers what is open now as JSON, for the
  machine's own panel and never a port players reach (`serve_with_status`).
- `games/lantern/`: Lantern Duel (`arbiter-x-kernel-lantern`), 22 cards in a pack: how a
  game plugs in (`games/lantern/README.md`). Below its screen: `games/lantern/client/play/`
  (`arbiter-x-play-lantern`); its table: `games/lantern/client/` (`arbiter-x-table-lantern`); both
  members of the client's workspace.
- `games/<id>/` (another repository, when one is cloned there): a game in two workspaces
  of its own: its rules, bots and tools, and its table in AxTable (`client/`). Everything
  about it: `games/<id>/CLAUDE.md`. `git status` here says nothing of it: a change there
  is committed there.
- `table/` (`arbiter-x-table`, SDL3 + Skia on the GPU, its own workspace): the shell, a library that
  knows no game (the window hosts, the screen that chooses a game and installs their packs, the
  player's files, the
  one sound, what a program is built from for an About page:
  `about.rs`, a bug report as text: `report.rs`), with `play/` (`arbiter-x-play`: what any game's client
  needs below its screen, for any client: no window, no toolkit, no SDL or Skia behind it; the player's files,
  a clock and randomness on every system, background saves, games kept on disk (`store`), a match of several
  games (`series`), scores (`tally`), card names in a text (`words`), a bot's thread (`thinker`), a journal
  played again (`journal`), games with another player (`meeting`, `rooms`, `chat`, `lockstep`; feature
  `online`), images that are somewhere else (`remote`) and fetched from one host (feature `fetch`); what draws nothing goes there, or in the game's own
  crate of the kind, and a client holds only what it draws), `kit/` (`arbiter-x-kit`: the Skia toolkit,
  no game code), `kit-card/` (`arbiter-x-kit-card`: what card games share on a table, no game
  code), `kit-demo/`
  (program `AxKitDemo`, the toolkit's gallery), `scripts/` (`ax.py table`) and the page of the
  browser build (`table/web/page/`). A game's client is a crate in its game's folder
  (`games/<id>/client`) that depends on the shell and gives one `arbiter_x_table::games::Entry`;
  the shell calls it only through that and `client.rs` (`trait Client`). The program that
  links the shell with the games is written by the build, from the games found:
  `ax.py table ...` copies the shell's program of that platform (`table/desktop`, `web`,
  `android`, `ios`: a few lines, with Lantern Duel alone) into `target/gui-programs/` with
  every game's `ENTRY` in its `arbiter_x_table::games!(...)` (`build.py`, `program`; `AX_GAME=ID[,ID]`
  names the games instead). A build's version is the shell's, then the version of each game
  that is a repository of its own, from its tags (`ax.py table version`:
  `0.16.1+mygame-0.4.1` on both tags, `0.16.1+15-main-17525e5.mygame-0.4.1-3-be54531` after them); a plain `cargo` build shows the shell's alone. No manifest in git names a game that may be missing. What is
  plain UI goes in the kit, what any card game would want goes in the card layer, and only
  what is one game's stays in its client (`docs/table/CODE.md` section 2).
- `ax.py`: the one entry for everything outside cargo (`python3 ax.py -h`): `ax.py setup`,
  `verify`, `selfplay`, `audit` (`tools/`, their tests in `tools/tests/`), `ax.py table ...` (`table/scripts/build.py`), and a game's own
  command when it has one (`ax.py -h` lists them). Every command runs from any directory. No
  script names a game: each game says what it adds in `games/<id>/ax_game.py` (its command
  and help, its checks, its long runs, its client's crate and what a build takes;
  `tools/axgames.py`). That, the client's seam (the shell names no game) and a workspace
  per game are what let a game be a repository of its own.

The player's files (decks, settings, games, installed packs) are in the system's folder for
the user's app data (`SDL_GetPrefPath`), not in the repo.

## Conventions

- **Names** (decided 2026-12-29): the project is **Arbiter X**, in three parts, each with the
  name people read: **AxKernel** (the rules' engine: `kernel/`, crate `arbiter-x-kernel`),
  **AxTable** (the client: `table/`, crates `arbiter-x-table` and one per platform,
  `arbiter-x-table-desktop`) and **AxRelay** (the server two players meet on: `relay/server/`,
  crate `arbiter-x-relay-server`, program `axrelay`; a client's side of it,
  `arbiter-x-relay-client`). The table's toolkit is **AxKit** (`table/kit/`, crate
  `arbiter-x-kit`), with **AxKitCard** (`arbiter-x-kit-card`) and the gallery **AxKitDemo**
  (`arbiter-x-kit-demo`). Every crate is `arbiter-x-PART`, a game's
  `arbiter-x-PART-GAME`: `arbiter-x-kernel-lantern` for its rules, `arbiter-x-table-lantern`
  for its table, `arbiter-x-play-GAME` for what its clients need below the screen. What a player's device or a site keeps has its own names: files `AxTable.*`,
  packs `.axpak`, environment variables `AX_*`, the app ids (`org.arbiterx.axtable`), the page's
  `pkg/axtable.js`. The org (`bitsycore`) and the commit identity (Bitsy) are not the
  project's name and stay.
- **Rust**: edition 2024, `rust-version` 1.100 (set once in each workspace's `Cargo.toml`),
  resolver 3. Let-chains (`if let Some(x) = a && cond`) are the norm: clippy rejects the
  nested form. Hard tabs (`rustfmt.toml`); `cargo fmt --all` before committing. Clippy clean:
  `cargo clippy --workspace --all-targets -- -D warnings`; the extra lints are set once per
  workspace (`[workspace.lints]` in `Cargo.toml` and `table/Cargo.toml`, copied by a game's
  two: let-else, inline format arguments, method paths, nested or-patterns, no implicit clone).
- **Version info**: every library says what it is, `version_info()` (its crate's name and
  version; a new crate gets one). A program lists them with its build, its system and how
  it draws (`arbiter_x_table::about`: the shell's own, then each game's, `Entry::libraries`): the
  About of the screen that chooses a game, and of a game's menu, with a Copy for a report.
  `axrelay --version` prints the server's.
- **Line endings**: `.gitattributes` keeps every text file LF and marks the binary types.
  With CRLF, a game's snapshots report every outcome as changed. Python on Windows writes
  CRLF in text mode: open files with `newline='\n'` (or as bytes).
- **Docs**: Markdown, A4, American English. Short sentences; rule numbers in parentheses
  ("rules 179-187"). They describe what exists.
- **No backward compatibility while in development**: a renamed or merged block is changed
  in every pack, scenario and test in place, with no alias for the old name.
- **Commits**: one per feature, as Conventional Commits (since 2026-12-27):
  `type(scope): summary` (`feat`, `fix`, `docs`, `test`, `refactor`, `perf`, `build`,
  `chore`; the scope a part of the project: `kernel`, `pack`, `relay`, `table`, `kit`,
  `lantern`, `tools`), a short imperative subject, the details in the body, a `!` and a
  `BREAKING CHANGE:` footer for a break (the relay's protocol, what a game calls). A game
  adds what its notes ask for. Commit with `git add -A` (`.claude/` is ignored: **never commit
  it**), then push to `main`. A game's repository is committed and pushed the same way, in
  its folder.
- **Commit identity**: `Bitsy <bitsydoge@proton.me>` (check `git config user.email`). No
  attribution lines of any kind (no co-author trailers, no "generated with"); naming the file
  CLAUDE.md in a message is fine.
- **Releases**: one annotated tag per component, component first: `table-vX.Y.Z`,
  `kernel-vX.Y.Z`, `relay-vX.Y.Z` (a game has its own, in its
  repository). The versions live in `table/Cargo.toml` (`[workspace.package]`: the shell and
  its four programs), `kernel/Cargo.toml` and `relay/server/Cargo.toml`. Cutting one:
  `python3 ax.py audit` (`cargo audit` and `cargo deny check` in each workspace, the root's
  `deny.toml`), the checks below with `ax.py verify --slow`, the version set and committed
  (a kernel version raised: `cargo update -p arbiter-x-kernel` in each workspace, a game's
  two too, or `--locked` fails), then `git tag -a table-vX.Y.Z -m "..."` and the tag pushed; a tag a game
  needs comes before the game's. An APK that is given away: `table/android/VERSION_CODE`
  raised by one first. There is no releases page: what a release holds is `git log`.
- **Data policy**: a publisher's data is loaded at runtime from packs, never compiled in;
  card art is never committed; a build that is given away never holds an art pack (asked
  2026-12-16: `ax.py table desktop|apk|ios|ship --no-art` puts the pack of image addresses
  in its place, `release-web` always does); win rates from bot games are never published. What it means for a game:
  its notes.
- **No teaching** (decided 2026-12-23): no tutorial, no first-game guide in the client.
- **No CI** (off since 2026-12-17, its workflow removed 2026-12-26: unused, it would not
  have stayed true): a release is checked locally (`ax.py verify`, `ax.py selfplay`,
  `ax.py table ship`).

## How a change is built

- **The kernel** (`kernel/`, `pack/`): what is generic goes there, a game keeps its own checks,
  targets, effects and keywords. A change to `Ruleset` or to what a game calls is made with
  the games that use it: this repository's commit first, then the game's in its own, which
  raises the version it names beside the kernel's path when it needs the newer one. Both
  are checked together before either is pushed (`ax.py verify` covers the games found).
- **The client** follows `docs/table/DESIGN.md`: plain UI in the kit, what any card game would
  want in the card layer, only what is one game's in its client.
- **The server** keeps `relay/server/tests/relay.rs` passing and adds the hostile case of what it
  touches.
- **A game** follows its own notes (`games/<id>/CLAUDE.md`).
- **Docs** describe what exists.

## Verification (all must be clean before a commit)

```bash
python3 ax.py verify     # the scripts' tests, fmt, clippy -D warnings, tests, release
                         # build of the root workspace, then each game's own checks,
                         # then the client and what ships compiled (--no-table skips both)
python3 ax.py verify --slow   # before a release: only the slow tests the others leave
                         # out (#[ignore]: here the 45-second network test, then each
                         # game's own), minutes
python3 ax.py selfplay   # engine or bot changes: each game's long runs (thousands of
                         # bot games with rule checks, 0 errors: minutes)
```

Each selfplay run takes a random seed (printed first; `ax.py selfplay 17` replays it), and a
failing game prints its own seed. Both run in any terminal and from any directory. Each
command of `ax.py verify` can also be run alone (`tools/verify.py`).

- **The client**: `cd table && cargo test` (the shell, `arbiter-x-play`, the toolkit, the card
  layer, the gallery, Lantern Duel's play crate and table) and `cargo test` in a
  game's `client` (its table's);
  in both, `cargo fmt --all` and clippy (`--workspace --all-targets`); the program with
  every game and the wasm code, which no test links, are compiled by `ax.py table check`
  (the last step of `verify`: an error or a warning fails; the browser's is left out where
  its tools are missing) and built by `ax.py table desktop` and `ax.py table web`; screenshots (`AxTable --game ID --shot FILE.png`; the gallery: `cargo run -p
  arbiter-x-kit-demo`, `--shot` too).

## Status (numbers of 2026-12-28)

- Latest tags: `table-v0.24.0`, `kernel-v0.11.0`, `relay-v0.10.1` (a game's: its notes). Up to
  0.18.1 and 0.8.0 they were named `gui-v`, `core-v` and `server-relay-v`.
- **Games**: Lantern Duel, the example, and the games cloned into `games/`. AxTable holds
  every game found and asks which at its start when there are several; `--game ID` opens
  one, and a build can hold some only (`AX_GAME=ID[,ID] python3 ax.py table desktop`; `cd table
  && cargo run -p arbiter-x-table-desktop` is AxTable with Lantern Duel alone, the only one cargo
  builds without the script).
- **Graphical client**: read `docs/table/DESIGN.md` before a GUI change (section 1 the look's
  rules, section 2 what every table keeps, section 3 the code decisions, section 4 sound;
  a game's table has its own design page beside its notes) and `docs/table/PLATFORMS.md` ("Not built") for what comes next. In
  short: colors and sizes only from a theme (the kit's `theme.rs` for what any screen uses:
  a `Theme` each game may replace with its own constant, `Entry::theme`;
  `arbiter_x_kit_card::sizes` and `arbiter_x_kit_card::theme` for a card table's, a game's own `theme.rs` and
  `sizes.rs` for what only it has); shared elements only from the kit's `ui` (a new one
  goes there first); one gold accent for "you can act here"; card actions by drag
  and drop (a card of the table may also open a menu of what it can do, beside it:
  `arbiter_x_kit_card::menu`); Inter and Fraunces built in (`table/kit/assets/fonts/`, OFL). One sound only
  (2026-12-25, the owner's call: more was too much): the game calls you, and the window
  blinks if it is not in front. Apple systems draw with Metal (`table/src/metal.rs`; `AX_GL=1`
  for OpenGL), the others with OpenGL. Building, packaging and each platform:
  `docs/table/PLATFORMS.md`, `table/scripts/README.md`, `table/web/README.md`.
- **Hosts**: the graphical client (the same in a browser: `python3 ax.py table web --serve`,
  local only); the agent protocol and MCP server were removed (2026-12-16, too early).

## Next steps

There is no list of what is left in this repository: what is open is an issue on GitHub.
The order: what players report comes first, then the server's redeploy and the online game
tried end to end, the size and speed of the programs (the goal is small programs, little
memory and a cheap frame), the client's toolkit, the kernel. A game keeps its own queue (its
table, its bots, its engine) in its repository.

## Working in this repo with an agent

- Write edit scripts with a file tool, not a shell heredoc (heredocs can lose the tabs);
  `cargo fmt` may reflow code afterward.
- Long runs (fuzz, real decks, long builds, a game's long tool) go in a visible terminal
  tab, so the user sees the progress. A tab gives no signal when it ends: `ax.py selfplay` also writes
  `target/runs/selfplay.log`, ending with `== done`; wait for that line in a background
  shell (`until grep -q "== done" target/runs/selfplay.log; do sleep 3; done`), then read
  the results there.
- After each finished feature: verify (`ax.py verify`, and what its game's notes ask for) and commit as
  Bitsy. Long runs come once many features have accumulated, not per card (asked
  2026-12-13); after a clean long run, push to `main`.
- After each finished feature (committed and pushed), refresh the play folder and say so:
  `python3 ax.py table ship` on a Mac (`--install` puts the APK on the phone `AX_PHONE` names
  and the app on a connected iPad or iPhone; asked 2026-12-15), `python3 ax.py table desktop`
  elsewhere (default `~/Desktop/AxTable/AxTable-VERSION-SYSTEM`, the build version in its
  name). A graphical client change is shipped the same way (asked 2026-12-14 and 15). The
  play folder holds the art pack: it is not a release.
