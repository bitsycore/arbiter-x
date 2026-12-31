# Arbiter X

A strict, deterministic, embeddable **card game engine** in Rust, a graphical client that runs
on desktop, phone, tablet and browser, and what a game needs to be built on them. Lantern
Duel, a small example game, is here; a larger game is a repository of its own, cloned into
`games/`.

## What it is

- **AxKernel** (`kernel`): game-agnostic. A game implements the `Ruleset` trait; the kernel gives it
  strict play, a tabletop mode (manual edits, back to strict once the state is valid),
  undo and rollback, consent policies, replay and a stable hash, plus generic bots (`Decider`,
  `RandomBot`, self-play).
- **Games** (`games/`): each one a `Ruleset` that stops at every decision, lists every legal
  choice and gives each player a redacted view, with its own bots, rules tests (scenarios) and
  tools. Cards and decks are data, loaded at runtime from packs.
- **AxTable** (`table`), the graphical client: a shell that knows no game, with one thin program per
  platform (Windows, macOS, Linux, Android, iOS, the browser); each game's table is a crate
  in its own folder (`games/<id>/client`). Packs are turned on and off per game.
- **AxRelay** (`relay`), the common server: where two players meet by a code, from anywhere. Today a
  relay that passes their messages unread: no game in it.

## Layout

```
arbiter-x/
├─ kernel/                  arbiter-x-kernel          generic kernel: Ruleset, Engine, undo, replay, generic bots
├─ pack/                    arbiter-x-pack            the pack container: manifest, folders, zipped *.axpak
├─ scenario/                arbiter-x-scenario        rules tests written as data: expectations, snapshots, rule coverage
├─ games/
│  ├─ lantern/              arbiter-x-kernel-lantern  Lantern Duel: a small game with its cards in a pack (README inside)
│  └─ <id>/                 a game with a repository of its own, cloned here (below)
├─ table/                   arbiter-x-table           the graphical client's shell, no game in it (its own workspace)
│  ├─ play/                 arbiter-x-play            what any client needs below its screen, no window or toolkit: files, saves, a match, a bot's thread
│  ├─ kit/                  arbiter-x-kit             AxKit: the reusable Skia toolkit, no game code
│  ├─ kit-card/             arbiter-x-kit-card        AxKitCard: what card games share on a table: held cards, drops, glides, effects, the hand, piles, menus
│  ├─ kit-demo/             AxKitDemo                 the toolkit's gallery
│  ├─ desktop/ android/ ios/ web/  one program per platform; the build adds the games found
│  ├─ assets/               icon and logo (the fonts are in kit/assets/fonts)
│  └─ scripts/              build, package and ship the client (README inside)
├─ relay/
│  ├─ server/               arbiter-x-relay-server    AxRelay: the relay two players meet on by a code (README inside)
│  └─ client/               arbiter-x-relay-client    a client's side of it, for any client: host, join, a link that outlives a cut
├─ tools/                   ax.py setup, verify, selfplay (README inside)
├─ ax.py                    the one entry for every script (python3 ax.py -h)
└─ docs/                    to-do; kernel/, table/ (index inside)
```

## Quick start

```bash
python3 ax.py setup            # checks and installs the tools (macOS, Linux, Windows)
python3 ax.py verify           # every check a commit needs
cd table && cargo run --release -p arbiter-x-table-desktop   # AxTable, with Lantern Duel
```

The client in a browser, locally: `python3 ax.py table web --serve`, then open
<http://127.0.0.1:8000> (tools needed once: `table/web/README.md`).

## Adding a game

A game is a folder of `games/`, found by what is in it: its rules (a `Ruleset`), an
`ax_game.py` that tells the scripts what it adds, and a client crate that gives the shell
one entry. A game with a repository of its own is cloned there (this repository ignores
every folder of `games/` but the example's; nothing here needs it, and with it the scripts
and the build find the game):

```bash
git clone https://github.com/YOU/arbiter-x-mygame games/mygame
python3 ax.py verify                                     # now with the game's checks
python3 ax.py table desktop                                # AxTable with every game found
```

The whole of it, step by step: [BUILD_YOUR_OWN_GAME](docs/kernel/BUILD_YOUR_OWN_GAME.md).

## Documents

Every document, by part: [docs/README.md](docs/README.md). To start:

- [ARCHITECTURE](docs/kernel/ARCHITECTURE.md): the engine's design
- [BUILD_YOUR_OWN_GAME](docs/kernel/BUILD_YOUR_OWN_GAME.md): adding a game: its rules, its
  repository, its table, its packs
- [GUI](docs/table/TABLE.md): the graphical client ([DESIGN](docs/table/DESIGN.md),
  [CODE](docs/table/CODE.md), [PLATFORMS](docs/table/PLATFORMS.md))

To contribute: [CONTRIBUTING.md](CONTRIBUTING.md) (setup, conventions, how a feature is built
and verified, how to report a bug); the full working notes are [CLAUDE.md](CLAUDE.md). A
security problem is reported privately: [SECURITY.md](SECURITY.md).

## License and notices

The code is under the [MIT license](LICENSE). The fonts in `table/kit/assets/fonts/` are under the
SIL Open Font License (their license files are beside them). The sound in
`table/assets/sounds/` is a recording by HaelDB (OpenGameArt), under CC0.

This repository holds no publisher's material: no card data, no card art. A game's
repository says whose its game, card names and card text are, and what of it the MIT license
does not cover.
