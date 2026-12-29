# Contributing to Arbiter X

Arbiter X is a card-game rules engine in Rust, its graphical client (AxTable) and the games
built on them. The code is under the MIT license (`LICENSE`). A game is a folder of
`games/`: Lantern Duel, the example, is here, and a larger game is a repository of its own,
cloned there, with its own notices for what is its publisher's
([docs/kernel/BUILD_YOUR_OWN_GAME.md](docs/kernel/BUILD_YOUR_OWN_GAME.md)).

This page is the short way in. The full working notes are [CLAUDE.md](CLAUDE.md); every
document is listed in [docs/README.md](docs/README.md).

## Setup

Python 3.9 or later is the one tool to install by hand: macOS has it after
`xcode-select --install` (3.9.6), Debian and Ubuntu have it, Windows: `scoop install python`
(`python` there if `python3` is missing). One script checks every other tool and installs
what is missing (Homebrew on macOS, apt on Debian or Ubuntu, scoop on Windows); run it again
until it says "All set". Every script runs in any terminal (PowerShell too):

```bash
xcode-select --install             # macOS, once: compiler, git, Python (https://brew.sh too)
git clone https://github.com/bitsycore/arbiter-x && cd arbiter-x
python3 ax.py setup                # Rust 1.100+, rustfmt, clippy, CMake, Ninja,
                                   # checks that a commit identity is set
python3 ax.py setup --all          # also the browser and Android builds (--web,
                                   # --android); --check only reports
export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"   # macOS: add to ~/.zshrc
python3 ax.py verify               # every check a commit needs
python3 ax.py table desktop          # the graphical client in a play folder
```

What the script leaves to you: Homebrew or scoop themselves, Xcode's tools, the Android SDK
licenses (`sdkmanager` asks), a phone with USB debugging on, and a game's art pack (built by
the game's own script; never committed, its publisher owns the art; the client plays without
it).

Windows needs the Visual Studio Build Tools for the MSVC toolchain. If Rust was installed
after the shell started:

```bash
export CARGO_HOME=~/scoop/persist/rustup/.cargo RUSTUP_HOME=~/scoop/persist/rustup/.rustup \
    PATH=~/scoop/apps/rustup/current/.cargo/bin:$PATH
```

Each platform's tools: [tools/README.md](tools/README.md) and
[docs/table/PLATFORMS.md](docs/table/PLATFORMS.md).

## Where things are

| Part | Folder | Read first |
| --- | --- | --- |
| The kernel | `kernel/` | [docs/kernel/ARCHITECTURE.md](docs/kernel/ARCHITECTURE.md) |
| A game on the kernel | `games/lantern/` | [games/lantern/README.md](games/lantern/README.md), [docs/kernel/BUILD_YOUR_OWN_GAME.md](docs/kernel/BUILD_YOUR_OWN_GAME.md) |
| A game with a repository of its own | `games/<id>/` (cloned there) | its `README.md`, then its working notes (`games/<id>/CLAUDE.md`) |
| The graphical client | `table/` | [docs/table/TABLE.md](docs/table/TABLE.md), then [DESIGN](docs/table/DESIGN.md) before a change |
| The relay server | `relay/server/` | [relay/server/README.md](relay/server/README.md) |

## Conventions

- **Rust**: edition 2024, hard tabs (`rustfmt.toml`). `cargo fmt --all` before a commit, in the workspace of what
  changed (the root, `table`, a game's own and its client's);
  clippy clean with `-D warnings`. Let-chains are the norm. No `unsafe` in `kernel/` and
  `relay/server/`.
- **Line endings**: every text file is LF (`.gitattributes`, which also marks the binary
  types). With CRLF, every scenario snapshot reports "outcome changed". A Python script
  that writes text opens it with `newline='\n'`.
- **Names**: the three parts are AxKernel, AxTable and AxRelay. Every crate is
  `arbiter-x-PART` (`arbiter-x-kernel`), a game's `arbiter-x-PART-GAME`
  (`arbiter-x-kernel-lantern`).
- **Rules are cited by key**, not by official number: every new mechanic gets a key in
  its game's index, and the rules tests point to keys.
- **Data**: a publisher's data is loaded at runtime from packs, never compiled in. Card art
  is never committed. Win rates from bot games are never published.
- **No backward compatibility while in development**: a renamed block is changed in every
  pack, scenario and test in place, with no alias for the old name.
- **Documents**: Markdown, A4, American English, short sentences, rule numbers in
  parentheses. They describe what exists; history is `git log` (there is no changelog file).
- **Commits**: one per feature. The message says what changed; a change to the cards adds
  the pack's coverage move. No attribution trailers.

## How a feature is built

- **The kernel** (`kernel/`, `pack/`): what is generic goes there; a game keeps its own
  checks, targets, effects and keywords.
- **A game** follows its own notes (`games/<id>/CLAUDE.md`, in its repository). A change
  that needs the kernel, the shell or the scripts is this repository's commit first, then
  the game's.
- **The client** follows [docs/table/DESIGN.md](docs/table/DESIGN.md).
- **The server** keeps `relay/server/tests/relay.rs` passing and adds the hostile case of what it
  touches.
- **Documents** describe what exists; an item is removed from its to-do list once done.

## Verify

All clean before a commit:

```bash
python3 ax.py verify     # fmt, clippy -D warnings, tests, release build, then each game's checks
python3 ax.py selfplay   # engine or bot changes: self-play with rule checks, 0 errors
```

`selfplay` prints its seed first; a failing game prints its own. A client change: `cd table &&
cargo test`, clippy, and a look at the screens ([docs/table/CODE.md](docs/table/CODE.md),
section 1).

## Report a bug

Open an issue on <https://github.com/bitsycore/arbiter-x/issues>. Say:

- which build (the version on the hub of AxTable, or the commit), and which system;
- what you did, what you expected, what happened;
- for a rules bug: the cards, and the rule or ruling you read; the game's seed if you have
  it, or the saved game (History, in the client);
- for the client: a screenshot, and `AxTable.log` from the player's folder (Settings, "Open
  folder").

A report about a game's rules, cards or table is an issue of that game's repository. A rules
bug becomes a test of the game first, then a fix.

A security problem is not an issue: see [SECURITY.md](SECURITY.md).
