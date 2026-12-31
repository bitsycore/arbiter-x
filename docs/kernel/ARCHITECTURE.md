# Arbiter X: architecture

What exists, and where it is. A4, American English. Every name here is a name in the code.

## 1. Principles

- **The engine is the authority.** A choice is applied only if it is in the list of legal
  choices; an illegal one is refused with an error that names a rule key, and nothing changed.
- **Decision-driven.** The engine never calls out to a player. It runs until someone must
  decide, stops, and waits for an answer taken from a list.
- **Deterministic.** The same rules, setup, seed and choices give the same game on every
  platform: one seeded generator (`GameRng`, ChaCha8), a journal that replays, and a state
  hash that does not depend on the platform (`StableHasher`).
- **Hidden information by construction.** State leaves the engine only as a view made for
  one viewer; events are redacted for a viewer too.
- **No I/O in the rules.** The kernel and the rulesets read no file, no clock and no network.
  Hosts do that. `kernel` and `server` forbid `unsafe` code.
- **Data apart from rules.** A game's cards and decks are loaded at runtime from packs; the
  engine compiles none of a publisher's data in.

## 2. Workspace

```
arbiter-x/
├─ kernel/              arbiter-x-kernel          the kernel: Ruleset, Engine, Sim, search, generic bots
├─ pack/                arbiter-x-pack            the pack container: manifest, folders, zipped *.axpak
├─ scenario/            arbiter-x-scenario        rules tests written as data: expectations, snapshots, coverage
├─ games/
│  ├─ lantern/engine/   arbiter-x-kernel-lantern  Lantern Duel: a small game, its cards in a pack
│  └─ <id>/             a game with a repository of its own, cloned here (ignored by this
│                       one): its workspaces (rules, bots, tools; its table) and its data
├─ relay/server/        arbiter-x-relay-server    AxRelay (`axrelay`): the relay
├─ relay/client/        arbiter-x-relay-client    a client's side of the relay, for any client
├─ table/               arbiter-x-table           the graphical client (its own workspace)
│  └─ play/             arbiter-x-play            what any client needs below its screen: files, saves, a bot's thread
├─ tools/               ax.py setup, verify, selfplay
└─ ax.py                the one entry for every script
```

The root workspace is the kernel's: `kernel`, `pack`, `scenario`, `relay` and Lantern Duel's rules.
A game with a repository of its own is cloned into `games/<id>` and has a workspace of its
own there (`games/<id>/Cargo.toml`), which names the kernel by path with the version it was
written for. The root does not name it and builds without it. Both build into `target`.

Dependencies go one way. `kernel` and `pack` depend on no other crate here. A game's
engine depends on `kernel` (and on `pack` if it has packs). Bots, tools and the client depend
on `kernel` and on a game's engine. `table/play` depends on `kernel` and `relay/client`, and draws
nothing. `scenario` depends on `kernel`, and only tests and tools use it. The server depends on none of them: it knows no game.
A tool that builds a game's data (reading card text, say) is run at build time only; the
engine never links it.

Each game is one folder under `games/` with its libraries, rule keys and tests.
`games/<game>/data/` is the only place that holds material owned by the game's publisher.

## 3. The kernel (`kernel/src`)

A game implements `Ruleset` (`ruleset.rs`) and runs inside `Engine<R>` (`engine.rs`).

### 3.1 `Ruleset`

Its types: `Setup`, `State` (`Clone + Hash`, the full state), `Decision`, `Choice`, `Event`,
`View`, `SetupError`. Its functions:

| Function | What it does |
| --- | --- |
| `setup` | Builds the first state from a setup and the generator. |
| `advance` | Runs what needs no player, until a decision or the end. Called twice at a decision, it changes nothing. |
| `legal_choices` | Every legal answer to a decision: complete, finite, in a fixed order. |
| `normalize` | A choice's canonical form, so equal intents compare equal. |
| `apply_choice` | Applies an answer from that list. |
| `rule_for` | The rule key cited when an answer to a decision is illegal. |
| `concede`, `active_players` | A player leaves; who is still in, in turn order. |
| `view`, `redact` | The state and an event as one viewer may see them. |
| `imagine` | A state a player cannot tell from the real one, its hidden part drawn again from a seed. None: no bot searches this game. |
| `apply_table_op`, `validate`, `resync` | Tabletop mode: apply a manual edit, list the broken rules of a state, find what the game waits for once it is strict again. |

Rules are pure functions of the state, the generator and the input.

### 3.2 `Engine`

`Engine::new(rules, setup, seed, policy)` builds a game and runs it to its first decision
(`with_shared_rules` shares the rules between games). What it adds to any ruleset:

| Feature | In the code |
| --- | --- |
| What is asked | `pending()` gives a `Pending`: `Awaiting { player, decision }` or `GameOver { winner }`. |
| Strict play | `legal_choices(player)`; `apply(player, choice)` refuses a choice that is not in the list. |
| Views | `view(viewer)`, `events_for(events, viewer)`. |
| Journal | Every input is a `JournalEntry` (`Choice`, `Concede`, `Table`, `Enforcement`). `Engine::replay(rules, setup, seed, policy, journal)` rebuilds the game; `state_hash()` proves it. |
| Undo | Each input keeps the frame before it (state, generator, pending decision, mode), within `Policy::max_history`. An undo restores a frame, the generator too, so the same draws come again. `undo_range()` says how far. |
| Tabletop mode | `Enforcement::Strict` or `Tabletop`. In tabletop mode legal choices still work and `table(player, op)` applies a `TableOp`: `MoveObject`, `SetPoints`, `SetCounter`, `SetFlag`, `SetController`, `Shuffle`, `Draw`, `SetTurn`, `Reveal`, `Custom`, `Note` (`table.rs`; zones and phases are strings each ruleset reads). Back to strict only when `validate` finds no issue. |
| Consent | `Policy { tabletop, undo, max_history }`, each a `Permission` (`Disabled`, `Consent`, `Free`): `competitive()`, `casual()`, `solo()`. `propose(by, ProposalKind)` runs at once or waits; `respond(player, id, approve)` answers. |
| Logs | `log()` (the game's events), `meta_log()` (`MetaEvent`: proposals, mode changes, undos, edits), `status()`. |

### 3.3 `Sim` and `search`

`Sim` (`sim.rs`) is a game to search on: a state, its generator and the rules, with no
journal, no undo and no consent. `legal()`, `apply(choice)`, `fork()`. `Engine::sim()` gives
the real game (for tools and tests: it knows every hidden card); `Engine::imagine(player,
seed)` gives one the player cannot tell from it, and `imaginer(player)` the same for another
thread.

`search.rs` finds a line of play for any game. A game gives an `Evaluator` (how good a state
is, where a line ends), a `Prior` (which answers to try first) and `Ruleset::imagine`.
`turn_search` follows the deciding player's answers from a `Sim` to the end of its turn,
within a `Budget`; it is anytime. `SearchBot` searches on a few imagined worlds, plays the
answer best on average and can explain it (`Explanation`); a `Level` is how weak it is made.
Scores are whole numbers and a budget in nodes reads no clock, so a seed gives the same game
everywhere. A budget in time lets a first line end, up to four times that time, then the
search stops with what it has; it is read on the system's clock, or on the one a host
gives where there is none (`SearchBot::timed_by`: a browser). A host can end a search early: `Decider::stop_when` gives a
bot a `Stop` (a function another thread may answer), read every 16 nodes; a search that was
told to stop keeps no plan.

A `Level` is data: a `Budget` (nodes or time, how wide and how deep), the worlds searched,
`noise` (out of 100 decisions, how many take the second best answer on purpose), `slip`
(the most such a mistake may lose, by the evaluator's score), `rethink`
(search again at every answer instead of following the line chosen at the first), and three
dials for weighing what follows the turn (`reply`, `guesses`, `answer`). A game's levels
can be one bot, weakened: a few hundred nodes and much noise for the easiest, thousands of
nodes, no noise and `rethink` for the strongest. What a game's bots know beyond the rules
(which cards a deck of some kind usually holds) can be a pack of its own kind
(`PackKind::Knowledges`), which its `imagine` guesses the other players' hidden cards from.

### 3.4 `bot.rs`

```rust
pub trait Decider<R: Ruleset> {
	/// The index of the chosen option in `legal` (never empty).
	fn decide(&mut self, view: &R::View, legal: &[R::Choice]) -> usize;
}
```

A decider gets its player's view and the legal choices, nothing else. `decide_with` also
hands it imagined worlds (a searching bot). In the same file: `RandomBot`; `play`,
`play_checked` (the rules' invariants after every N decisions), `play_watched` (a hook
on every answer) and `play_until` (a hook on every decision before it is asked, a `Waiting`,
which can stop the game there); `check_replay` and `check_imagined`; `PairScore`; `run_jobs`, the parallel
game runner of self-play and tournaments.

### 3.5 The rest

`vocab.rs` holds the card vocabulary every game shares: `Side` (any, friendly, enemy),
`Bounds` ("N or more", "N or fewer") and `Logic<A>` (one check, or not / all / any of
conditions). A game brings its own checks, targets, effects and keywords. `decks.rs`: helpers for
deck building, which the kernel itself never calls (`lines` reads a deck list, `over_limit` counts
copies, `BanList`, `swap` and `same_cards` for a sideboard): a game writes its own check with those
that fit. `ids.rs`:
`PlayerId`, `ObjectId`, `CardId`. `hash.rs`: `StableHasher`, and `Hashed<T>`, a part of a state
with its hash kept until it is changed (`change`): a search that keys every position it meets
hashes only what its last answer changed. `prof.rs`: scoped timers behind
the `prof` feature.

## 4. Decisions

A decision is small and has a finite list of answers. A complex action is a sequence of
them. Playing a card, in a game with targets and costs, starts with one choice (the card);
the next decisions then ask one step at a time (where it goes, each target, each optional
cost). A step with one answer need not be asked, only answers that leave a play that can be
finished and paid are offered, and one answer takes the play back.

One question is open at a time; a game's state keeps the rest of a sequence it interrupted.
Bots, the client and a game's tests only pick from the list, so none of them can make an
illegal move.

## 5. Hidden information and views

`Viewer` is `Player(id)`, `Spectator` (public information only) or `Omniscient` (tests,
replays after a game). `Privacy` is `Public`, `Private(player)` or `Secret`;
`Viewer::sees(privacy, known_to)` decides, `known_to` holding the players a card was shown
to (`viewer.rs`).

A ruleset builds each viewer's view and redacts events (`Ruleset::view`, `redact`); a test
of the game checks that no view leaks a hidden card. `Ruleset::imagine` builds the states
bots search on, from what the viewer may know only: the cards really there are not read.

Today both clients of a network game hold the whole state and check each other
(`relay/server/README.md`, "What a relay does not protect").

## 6. Rulesets and rule keys

- A rule is named by a stable key (`RuleKey("combat.damage")`), never by an official number:
  a publisher renumbers rules at an update. A game keeps its keys as constants and, in a
  data file, each key's summary and its official numbers for a rules version.
- `Ruleset::ruleset_id` names the rules version a game runs. A game records what that
  version is (the dates and sources of its rules, errata and ban lists) in its own files.

## 7. Scenarios

The kernel has no scenario format: a game brings its own steps and files. What they share is in
`scenario` (`arbiter-x-scenario`), over any `Engine<R>`: `Expect` and `unmet` (values at dotted
paths of a view, the winner, the question asked), `snapshot`, `Coverage` (the rule keys with a
scenario, and those no index knows) and `find`. The shape that works
for a large game is files, one per behavior: a setup, a seed, scripted choices and
expectations (the final state, events, the list of legal choices at a point, a viewer's
view, or an expected error), naming the rule keys it covers. Its runner writes a normalized
snapshot of each outcome and reports every outcome that changed, so a rules change shows
which situations it moved.

Beside them: unit tests in each crate and self-play (`ax.py selfplay` runs each game's:
random legal play, invariants checked with `Ruleset::validate`, replays compared by hash;
`play_checked`, `check_replay` and `run_jobs` in `bot.rs` are the kernel's part).

## 8. Errors

```rust
pub enum RuleError {
	NotYourDecision { expected: PlayerId },
	Illegal { rule: RuleKey, reason: String },
	GameOver,
}
```

`EngineError` (`error.rs`) holds those and the kernel's own: `NotTabletop`,
`PermissionDenied`, `NotAPlayer`, `NoSuchProposal`, `CannotAnswer`, `InvalidState { issues }`,
`UndoOutOfRange`, `AlreadyInMode`. Every engine operation is transactional: on an error,
nothing changed. A broken invariant inside the rules is a bug, which self-play is there to
find.

## 9. Packs

`arbiter-x-pack` is the container every game shares. A pack is a folder with a
`manifest.yaml` (`Manifest<B>`: `format`, `kind`, `id`, `name`, `version`, `ruleset` (the
game it is for), `requires`, `uses`, `notes`) and its files. `PackKind`: `Cards`, `Decks`,
`Arts`, `Knowledges`. A `*.axpak` is one or several packs zipped (`zip_packs`), each YAML
file written again as JSON: a program built without the `yaml` feature reads built packs
only and holds no YAML reader.

What a pack's files mean is each game's. `B` is what a game's packs require of its engine
(the names of the effects and keywords its cards use, say), so a pack that needs something
the engine lacks is told so. The card format is the game's.

A game needs one file, `ID.axpak`: its card list (`ID.cards`), usually with its starter decks
(`ID-starter.decks`). Every other file adds to it: decks, pictures, what bots know, more cards.
Where they are found: `docs/table/CODE.md` section 2.

## 10. How a game plugs in

`games/lantern/` is the example: Lantern Duel, thirteen cards in a pack
(`games/lantern/README.md`). One type implements `Ruleset`; the kernel then gives strict
play, the journal, replay, undo and a searching bot (the game adds an `Evaluator`).
`docs/kernel/BUILD_YOUR_OWN_GAME.md` lists what to write.

A large game is the same shape: one type implements `Ruleset`, its `Game` is an `Engine`
of it, and a game starts from a setup and a card pool loaded from packs. Such a game is a
repository of its own, cloned into `games/<id>` (section 1 of that guide).

## 11. How the client calls a game

The client's shell (`table/`, its own workspace) is a library that knows no game. Its window
hosts know a game only through `trait Client` (`table/src/client.rs`): the window
(`set_frame`, `close`), frames (`tick`, `draw`, `animating`), the pointer (`pressed`,
`released`, `pointer_moved`, `touched`, `wheel`), the keyboard (`key`, `text`, `escape`),
files, and what a browser's page hands over. Each game's client implements it (the example:
`Table` in `games/lantern/client`), and so does the screen that chooses a game
(`chooser.rs`).

A game's client crate depends on the shell and gives one `Entry` (`table/src/games.rs`): its
name, its files, and how it opens on a desktop, a phone and a page. The program that
links the shell with its games lists them once (`arbiter_x_table::games!(...)`, which defines
the function the shell reads them from), and the build writes that program from the games
it finds (`ax.py table`), so no manifest names a game that may be missing.
Only a game's client crate names its engine. How the client is built: `docs/table/CODE.md`.

## 12. The server

`arbiter-x-relay-server` is a relay: two clients meet by a code and it passes each one's frames
to the other, unread. The clients run the game in lockstep and compare state hashes. Its
protocol, limits and what it does not protect: `relay/server/README.md`.

## 13. License

The code is under the MIT license (`LICENSE`). This repository holds no publisher's
material. A game's repository says whose its game, card names and card text are, and what
of it the license does not cover (its `data/` folder).

## Not built

- The server as the authority of a game (each client sent only its own view).
- Bindings for other languages: none exists.
