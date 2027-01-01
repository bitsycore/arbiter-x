# Tools

Everything outside cargo starts at one entry, `ax.py` at the repository's root
(`python3 ax.py -h` lists every command). It only hands a command to its part:

- here, the project's own commands: `ax.py setup`, `ax.py verify`, `ax.py selfplay`
  (`setup.py`, `verify.py`, `selfplay.py`);
- [../table/scripts/](../table/scripts/README.md): `ax.py table ...`, building, packaging and
  shipping the graphical client (`build.py`);
- in a game's folder, when it has a command of its own: `ax.py COMMAND ...` runs the script
  its `ax_game.py` names (`COMMAND`, `SCRIPT`), and `ax.py -h` shows its help.

`artpack.py` is not a command: a game's art script takes it to fetch its pictures, make them
small and write its art pack, in the format `arbiter_x_pack::art` reads.

A part's own entry also runs by itself (`python3 table/scripts/build.py desktop` is `python3
ax.py table desktop`); the docs name `ax.py` only.

No script here names a game. The games are the folders of `games/` that hold an
`ax_game.py` (read by `axgames.py`, which lists what the file may give): the game's command
and its block of `ax.py -h`, its checks for `ax.py verify`, its long runs for `ax.py
selfplay`, and what a client build takes from it (its client's crate, which the program is
written with, its packs zipped into one file, its art pack, whether a public page holds
it). `ax.py -h` ends with the games found. A new game adds that one file; Lantern Duel's is
the least there is (`games/lantern/ax_game.py`). How a game is added:
`docs/kernel/BUILD_YOUR_OWN_GAME.md`.

Every script runs on Python 3.9 or later (`python3 ax.py verify`; `python` on Windows if
`python3` is missing), in any terminal, PowerShell included. Every command runs from any
directory: each part finds the repository from its own place. Python is the one tool to
install by hand: macOS has it after `xcode-select --install` (3.9.6), Debian and Ubuntu have
it, Windows: `scoop install python`.
`ax.py table icon` also needs Pillow; a game's scripts say what they need.

| Command | What it does |
|---|---|
| `ax.py setup [--web] [--android] [--all] [--check]` | Sets up a machine: checks every tool the builds need and installs what is missing (Homebrew, apt or scoop): Rust 1.100+ with rustfmt and clippy, Python 3, CMake, Ninja, a commit identity set; with `--web` the wasm target, the WASI SDK and `wasm-bindgen-cli` at the client's version; with `--android` a JDK, the SDK (platform, build-tools, NDK; `sdkmanager` asks for the licenses), the Android Rust target and `cargo-ndk`. `--check` only reports. Ends with what is left to do by hand. |
| `ax.py verify [--no-table]` | Every check a commit needs: that every workspace has the same list of lints, the scripts' tests (`tools/tests/`, below), fmt, clippy, tests, release build of the root workspace, then each game's own (the same four in its workspace, then what only it has: its scripts' tests, its rules tests, a pack check), then the client in `table/` (fmt, clippy, tests in release) and what ships compiled (`ax.py table check`: the program that links the shell with every game found, and the browser's where its tools are; no test builds either); `--no-table` skips the client and that. Cargo runs with `--locked`: after a crate's version changed, `cargo update -p CRATE` in each workspace that names it. |
| `ax.py verify --slow` | Only the slow tests the other runs leave out (`#[ignore]`): here the relay client's 45-second quiet link, then each game's own (`verify_slow` in its `ax_game.py`). Minutes; before a release. A measurement, or a test that needs a device, is run by hand. |
| `ax.py audit [--list]` | Before a release: `cargo audit`, then `cargo deny check` with the root's `deny.toml`, in every workspace (the root's, `table/`, and each game that is a workspace of its own with its client's; `--list` prints them). Every workspace is checked even after one failed. Needs `cargo install cargo-audit cargo-deny` and the network (the advisory database). |
| `ax.py selfplay [SEED]` | Each game's long runs (games played by bots, each checked for crashes and for the rules: what a game runs is in its notes). All must report 0 errors; it exits 1 otherwise. Each run takes a random seed (printed first); `ax.py selfplay 17` replays a run, and a failing game prints its own seed. It also writes `target/runs/selfplay.log`, ending with `== done`, so a background shell can wait for it. |

On Windows, a Python script that writes files must use `newline='\n'`: the repository is
LF only.

**Tests of the scripts**: `python3 -m unittest discover -s tools/tests` (`test_*.py`, the
standard library alone). They check what the scripts work out and build nothing: the build
version with a game's commit, the Android backup lines, the one place for the games in each
program, the workspaces `audit` finds, what every `ax_game.py` owes, an art pack's
files. A game keeps its own beside its scripts.
