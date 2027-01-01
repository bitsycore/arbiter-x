# Adding a game to Arbiter X

`arbiter-x-kernel` knows no game, and neither do the client's shell, the relay or the scripts.
A game is a folder under `games/`, found by what is in it: nothing in this repository is
edited to add one. Lantern Duel (`games/lantern`, [its README](../../games/lantern/README.md))
is the example, small enough to read in one sitting. A4, American English.

Contents:

1. [Where a game lives](#1-where-a-game-lives)
2. [The rules: a `Ruleset`](#2-the-rules-a-ruleset)
3. [What the kernel gives](#3-what-the-kernel-gives)
4. [Rules of thumb](#4-rules-of-thumb)
5. [What the scripts take: `ax_game.py`](#5-what-the-scripts-take-ax_gamepy)
6. [Its table in AxTable](#6-its-table-in-axtable)
7. [Packs, art and a public page](#7-packs-art-and-a-public-page)
8. [Playing with someone else](#8-playing-with-someone-else)
9. [What is shared, and what may be](#9-what-is-shared-and-what-may-be)

## 1. Where a game lives

`games/<id>/`, where `<id>` is a short lowercase name (`lantern`): the id of `--game ID`,
`?game=ID`, `AX_GAME=ID` and of its packs' files.

**A repository of its own**, the usual way. This repository ignores every folder of `games/`
but `games/lantern`, so a game is cloned into its place and committed there:

```bash
git clone https://github.com/YOU/arbiter-x-mygame games/mygame
```

It builds only inside an Arbiter X checkout, and is laid out like this:

```
games/mygame/
	Cargo.toml        its workspace: rules, bots, tools (built into the root's target/)
	engine/           arbiter-x-kernel-mygame: the Ruleset
	client/           arbiter-x-table-mygame: its table, a workspace of its own (built into target/gui)
		play/         arbiter-x-play-mygame: what a client needs below the screen (section 6)
	ax_game.py        what the project's scripts take from it (section 5)
	data/             its publisher's material, when it has some: the only place for it
	docs/, README.md, CLAUDE.md, LICENSE, .gitattributes (text files LF)
```

- Its workspace names the kernel by path, with the version it was written for:
  `arbiter-x-kernel = { path = "../../kernel", version = "0.11" }` (and `arbiter-x-pack` when it
  has packs). Cargo refuses another version, so a kernel that moved on says so at once.
- Its client is another workspace (`client/Cargo.toml`), which names the shell, the kit and
  the card layer the same way (`arbiter-x-table = { path = "../../../table", version = "0.24" }`).
  The rules' workspace lists it in `exclude = ["client"]`: reading a crate asked for by
  path, Cargo takes the first workspace root it already read above it, before the nearest.
- It takes its edition, lints and profiles from this repository's (`Cargo.toml`,
  `table/Cargo.toml`) by copying them: a workspace cannot inherit from another.
- A change that needs the kernel, the shell or the scripts is this repository's commit
  first, then the game's, which raises the version beside the path when it needs the newer
  one. `ax.py verify` checks both together.

**Inside this repository**, as Lantern Duel is: its rules are a member of the root workspace
and its table a member of the client's (`table/Cargo.toml`). Only for a game that holds no
publisher's material and is small enough to be an example.

## 2. The rules: a `Ruleset`

One type implements `arbiter_x_kernel::Ruleset` (`kernel/src/ruleset.rs`). The smallest complete
one is "race to 10" in `kernel/tests/toy_game.rs` (the game is its first 200 lines); a real
card game, small: `games/lantern/engine`.

```rust
impl Ruleset for MyGame {
	type Setup = MySetup;        // decks, mode
	type State = MyState;        // Clone + Hash (fixed-width ints, ordered collections)
	type Decision = MyDecision;  // what a player is asked
	type Choice = MyChoice;      // an answer
	type Event = MyEvent;
	type View = MyView;          // redacted state for one viewer
	type SetupError = MyError;

	fn setup(...)          // build the initial state
	fn advance(...)        // run automatic steps until a decision (no-op at a decision point)
	fn legal_choices(...)  // complete, finite, deterministic order
	fn apply_choice(...)   // apply a legal choice
	fn view(...) / fn redact(...)
	fn apply_table_op(...) // manual edits for tabletop mode
	fn validate(...)       // invariants checked before returning to strict mode
	// + concede, active_players, rule_for, game_name, ruleset_id; resync, normalize and
	//   imagine (what a viewer does not see, dealt again: what the searching bots play on)
	//   have default implementations
}
```

## 3. What the kernel gives

| Feature | How |
|---------|-----|
| Strict play | `Engine::apply` accepts only choices from your `legal_choices` |
| Tabletop mode | `Engine::table(player, TableOp)` + your `apply_table_op`; back to strict only when your `validate` returns no issues |
| Consent | `Policy` (`competitive`, `casual`, `solo`) + `propose` / `respond` |
| Undo / rollback | history window of frames (state + RNG + pending + mode) |
| Replay | `setup + seed + journal` → `Engine::replay`, checked with `state_hash` |
| Determinism | `GameRng` (ChaCha8), `StableHasher` (same hash on wasm32 and x86_64) |
| Hidden information | your `view(viewer)` and `redact(event, viewer)` are the only outputs for clients |
| Bots | `arbiter_x_kernel::{Decider, RandomBot, play}` work with any `Ruleset`, and so does the searching bot (`arbiter_x_kernel::search::SearchBot`, given your `Evaluator`); your game's own bots go in a crate beside its engine |
| Self-play | `play_checked` (your invariants every N decisions), `check_replay`, `run_jobs` (every core) |

The design behind them: [ARCHITECTURE.md](ARCHITECTURE.md).

## 4. Rules of thumb

1. **Decompose decisions.** "Play card X targeting Y paying with Z" is three small decisions,
   each with a finite list. This keeps bots, agents and UIs simple and search cheap.
2. **Arena + ids.** Store objects in a `Vec`, refer to them by `ObjectId`; give a card a new id
   when it changes zones.
3. **No `HashMap` in state** (iteration order is random): use `Vec` or `BTreeMap`.
4. **All randomness from `GameRng`**, never from the OS or the clock.
5. **Stable rule keys** (`RuleKey("combat.damage")`) instead of official rule numbers.
6. **Scenarios first**: write the situation as a test, then implement.
7. **Data apart from rules.** A publisher's cards are loaded at runtime from packs, never
   compiled in; card art is never committed.

## 5. What the scripts take: `ax_game.py`

No script names a game. `ax.py`, `verify`, `selfplay` and the client's build read
`games/<id>/ax_game.py` of every game found, a plain Python file of names. Only `ID` and
`NAME` are owed; `tools/axgames.py` lists them all. Lantern Duel's is short
(`games/lantern/ax_game.py`).

| Names | What they add |
| --- | --- |
| `ID`, `NAME` | the folder's name, and the name people read |
| `COMMAND`, `SCRIPT`, `HELP`, `EXAMPLE`, `README` | a command of its own, `ax.py COMMAND ...`, and its place in `ax.py -h` |
| `verify(step)` | its checks in `ax.py verify`, after the root's: `axgames.workspace_checks(step, NAME, HERE)` (fmt, clippy, tests and the release build of its workspace), then what only it has (rules tests, a pack check) |
| `verify_client(step, count)` | its table's checks, after the shell's |
| `verify_slow(step, count)` | its slow tests, for `ax.py verify --slow` |
| `BACKUP_SKIP` | the parts of the player's folder an Android backup leaves out (what the game downloads again by itself) |
| `selfplay(runs)` | its long runs in `ax.py selfplay` |
| `CLIENT`, `CLIENT_CRATE`, `CLIENT_KINDS`, `RANK` | its table (section 6) |
| `TAG`, `BUILT_FROM` | its part of a build's version |
| `SETUP_NOTE` | a line `ax.py setup` ends with |
| `PACK`, `build_tools(run)`, `zip_packs(run, folders, out)` | its packs in a build (section 7) |
| `ART`, `ART_BUILT`, `ART_LINKS`, `ART_HOST`, `HOSTED`, `NOTICE`, `ABOUT` | its art and its public page (section 7) |

`ax.py verify` also checks the Python scripts of a game cloned into `games/`.

## 6. Its table in AxTable

A crate in the game's folder (`games/<id>/client`) that depends on the shell (`arbiter-x-table`),
the kit and the card layer:

1. A type that implements `arbiter_x_table::client::Client` (draw, pointer, keys, time): the shell's
   window hosts call nothing else.
2. One `pub const ENTRY` (`arbiter_x_table::games::Entry`): its id and name, its files, its theme if
   it has one (`Entry::theme`, a constant `arbiter_x_kit::theme::Theme`), the libraries it is
   built from for an About page (`Entry::libraries`: each crate's `version_info()`, a
   two-line function every library of the project has), and how it opens on a
   desktop, a phone and a page. The example: `games/lantern/client`
   (`src/client.rs` and `src/entry.rs`).
3. `#[cfg(test)] arbiter_x_table::games!(ENTRY);` in the library, so its tests link.
4. `CLIENT` and `CLIENT_CRATE` in `ax_game.py`.

`ax.py table ...` then writes the program that links the shell with every game found
(`target/gui-programs/`): no manifest in git names the game. With one game the program
opens on it; with several, on the screen that chooses (`RANK`: its place there).
`CLIENT_KINDS` names the programs that hold it beside other games (desktop, web, android,
ios; all when left out), and `AX_GAME=ID[,ID]` the games of one build.

What to draw with: plain UI from the kit (`table/kit`: theme, text, widgets, layout), what any
card table wants from the card layer (`table/kit-card`: a held card and its drops, gliding
cards, the hand's fan, the usual effects), and only what is the game's in its crate. The
rules every table follows: [../table/DESIGN.md](../table/DESIGN.md); the shell's code:
[../table/CODE.md](../table/CODE.md).

**Keep the client to what it draws.** What draws nothing goes in a crate with no toolkit:
the game's own (`games/<id>/play`, `arbiter-x-play-mygame`: a game in progress, its words, its
decks, its records) on top of `arbiter-x-play` (`table/play`), which has what every game shares: the player's
files, games kept on disk (`store::Kept` on your record), a match (`series::Series`), scores
(`tally`), a bot's thread (`thinker`), a journal played again (`journal`). `games/lantern/client/play` is
one. Another interface (a terminal, another toolkit) then takes that crate and leaves the table.

## 7. Packs, art and a public page

A game whose cards are data ships them as packs (`arbiter-x-pack`: a manifest and files,
zipped into one `*.axpak`; what the files mean is the game's).

- In its `Entry`: `needs` names its **base pack**, the kind (`cards`) and the ruleset (its id):
  the game is offered only where that pack is, beside the program or installed by the player.
  The base pack is the card list; deck lists may be beside it, and a base without any must still
  open the game. Every other pack (more decks, pictures) is an extra that needs it. `shipped` is
  where the packs are beside the program (left out: every pack beside it), `reads` whether the game can read
  a pack before it is installed.
- `arbiter_x_pack::installed::Shelf::read(places, user_dir, ruleset)` gives the game its packs,
  those of the program and those installed, and never another game's. A game may keep keys of
  its own in a manifest (`Manifest<B>`, `requires`) and folders it reads by name.
- **The required file**, `<id>.axpak`, holds two packs: `<id>.cards` (the card list and what the
  cards do) and `<id>-starter.decks` (the official starter decks). Only a card list that reads
  is required: a file with no deck is enough, and nothing says whether a list is the real one.
- **Any other file adds to it**: more cards (a pack of kind `cards` with the same `ruleset` and
  its own `id`), tournament decks (`<id>-meta-decks.axpak`), pictures (`<id>-arts.axpak`), what
  bots know. One that does not read is left out alone, and the game opens.
- **Its version**: `Entry::kernel` gives the `version_info()` of its rules, which the screen that
  chooses a game shows, also when the game's packs are missing.
- `PACK = "<id>.axpak"`, `PACKS` (the folder of its packs), `BASE` (the names of the packs in
  `PACK`), `EXTRAS` (the other files, each with its packs' names; the same names as
  `Entry::extra_files`), `build_tools(run)` and `zip_packs(run, folders, out)`: a client build asks
  the game to zip its packs into the build (the play folder, the APK's assets, the bundle). The
  browser's page fetches one file, with all of them.
- `ART = "<id>-arts.axpak"` with `ART_BUILT` (where a built art pack is, outside git) and
  `ART_LINKS` (a pack of image addresses, no image): a local build takes the art pack, and
  **a build that is given away never holds one**. `ART_HOST` is the one host a browser's
  page may fetch those addresses from.
- `arbiter_x_pack::art::Arts` reads art packs, a picture at a time: folders or zips of
  `kind: arts` for the game's `ruleset`, each with an `index.json` (`{"cards": {"<id>":
  {"file": "art/<id>.jpg", "url": "https://...", "artist": "..."}}}`: a file, an address or
  both). Several add up, a later one first. The game says which addresses it accepts, and
  reads its own keys of the index (`Part::extra`). `tools/artpack.py` writes such a pack for
  the game's art script. `arbiter_x_kit_card::art::CardArt` holds them with their pictures kept
  decoded, and has those with only an address fetched one by one. WebP is read with that crate's feature
  `webp` (`pictures::decode_webp`).
- `HOSTED = True` with `art_links`, `art_static` and `art_embedded`: `ax.py table release-web`
  builds the page for a public site with this one game and its pack of addresses (with several
  such games, `AX_GAME=ID` names it, else the first by `RANK`). `NOTICE`
  is the sentence the page shows under its own (whose the game and its cards are), `ABOUT`
  what the page's manifest says. What the server needs: `table/web/DEPLOY.md`.

## 8. Playing with someone else

The relay (`relay/server/`, AxRelay) knows no game: two clients meet by a code and it passes
their messages unread. A game's client runs both games in lockstep and compares state
hashes (`Engine::state_hash`); how its players meet and what its messages are is its own.
Each game uses its own path on a server (`/endpoints/<id>/`), so one host serves several.
The protocol and its limits: `relay/server/README.md`.

The same server keeps bug reports (`--reports FOLDER`): a client writes one with
`arbiter_x_table::report::Report` and sends it with `arbiter_x_relay_client::Report`.

## 9. What is shared, and what may be

Today the shared layer is the kernel plus a small card vocabulary, `arbiter_x_kernel::vocab`:
`Side` (whose objects), `Bounds` (a number between optional bounds) and `Logic<A>`
(conditions joined by `not`, `all` and `any` over your own checks `A`; `eval` takes your
check function). Use them in your card model so data reads the same across games.

Two more parts are there to take or leave, each alone:

- `arbiter_x_kernel::decks`: `lines` (a deck list, read), `over_limit` (copies), `BanList`, `swap` and
  `same_cards` (a sideboard). Sizes are `Bounds`. Your own check calls them and adds your rules.
- `arbiter-x-scenario`, a crate for your tests and tools: `Expect` and `unmet`, `snapshot`,
  `Coverage`, `find`. Your steps and your file format stay yours.

A game keeps its own checks, targets, effects and keywords. What two large games turn out to
share moves to the kernel once it carries no type of either:

- an object arena with zones, privacy levels and per-player knowledge bits;
- a chain or stack with priority passing;
- cost payment with resource pools;
- the skeleton of a card behavior language (`may`, `choose_one`, `if_done`, selectors,
  durations) with a per-game vocabulary.

What goes there depends on the next game: its turn structure, resources, zones, combat, and
how its timing works.
