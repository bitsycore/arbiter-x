# Lantern Duel: the example game

A small two-player card game on the Arbiter X kernel. It shows what a game owes the kernel
and the client: small rules, and a whole table around them. Its cards are data, in a pack:
AxTable offers it only where its card list is.

## The rules

There is no deck to build.

- **Two pools** of 40 cards: the Low End (cheap cards) and the High End (strong ones). Each
  has 13 cards in three copies and one card alone. Each game deals them all: each player gets
  20 cards of each pool at random, never more than two copies of a card, shuffled together into
  one face-down pile of 40.
- **The start**: each player has 12 life and three Shields. Who goes first is drawn. That
  player's hand is 4 cards; the other's is 5.
- **A turn**: heal all your units, gain 1 Energy maximum (7 at most) and refill Energy, draw
  a card (not the first turn of the game), then play cards and attack with units, in any order,
  and end the turn.
- **Fewer units**: a player with fewer units than the other as its turn starts has 1 more Energy
  that turn.
- A player at 0 life loses. So does a player who must draw from an empty pile.

The four types of cards:

- A **Unit** stays on the field (5 at most). It attacks once a turn, not the turn it was
  played: an enemy unit, or the other player. Its strength is the damage it deals and the
  damage that kills it. Two units that fight damage each other at once. Damage stays
  until its player's next turn starts. Some do something when they enter the field.
- A **Spell** does what it says and goes to the discard pile.
- A **Gear** is given to a unit of its player's, which has its strength and its words until it
  dies. A unit carries one: a new Gear takes the place of the old one.
- A **Lantern** burns beside the field. It does what it says for some of its player's turns,
  then goes out. A player has one: a new one takes the place of the old one.

The words on them:

- **Guard**: while a player has a unit with Guard, units cannot attack that player: they attack
  its units. A spell that says it reaches the player still does.
- **Swift**: the unit may attack the turn it is played.
- **Sacrifice N**: playing the card takes N from its player's Energy maximum, which grows back
  one a turn. A player with a smaller maximum cannot play it.
- **Shields**: the first damage a player would take in a turn breaks one of its Shields
  instead: that player draws a card and takes no damage for the rest of that turn. With no
  Shield left, damage is taken.

### The Low End

| Card | Copies | Type | Cost | Strength | Text |
| --- | --- | --- | --- | --- | --- |
| Lantern Scout | 3 | Unit | 1 | 2 | |
| Candle Moth | 3 | Unit | 1 | 1 | Swift: may attack the turn it is played. |
| Gatekeeper | 3 | Unit | 2 | 3 | Guard: units must attack your units, not you. |
| Lamplighter | 3 | Unit | 2 | 2 | When it enters, draw a card. |
| Dusk Rider | 3 | Unit | 3 | 3 | Swift: may attack the turn it is played. |
| Ember Archer | 3 | Unit | 3 | 2 | When it enters, deal 2 damage to an enemy unit. |
| Hearth Keeper | 3 | Unit | 3 | 3 | When it enters, gain 3 life. |
| Spark | 3 | Spell | 1 | | Deal 2 damage to an enemy unit. |
| Insight | 3 | Spell | 1 | | Draw 2 cards. |
| Firebolt | 3 | Spell | 3 | | Deal 3 damage to the other player. |
| Bronze Blade | 3 | Gear | 1 | +1 | The unit that carries it has +1 strength. |
| Tower Shield | 3 | Gear | 1 | +1 | The unit that carries it has +1 strength and Guard. |
| Hearth Lantern | 3 | Lantern | 1 | burns 3 | At the start of your turn, gain 3 life. |
| Wick, the Stray Flame | 1 | Unit | 3 | 2 | Swift. When it enters, deal 1 damage to each enemy unit. |

### The High End

| Card | Copies | Type | Cost | Strength | Text |
| --- | --- | --- | --- | --- | --- |
| Stone Warden | 3 | Unit | 3 | 5 | Sacrifice 1. Guard: units must attack your units, not you. |
| Night Scholar | 3 | Unit | 4 | 3 | When it enters, draw 2 cards. |
| Hill Giant | 3 | Unit | 4 | 5 | |
| Storm Rider | 3 | Unit | 4 | 4 | Swift: may attack the turn it is played. |
| Dawn Priestess | 3 | Unit | 4 | 4 | When it enters, gain 3 life. |
| Flame Caller | 3 | Unit | 5 | 4 | When it enters, deal 3 damage to an enemy unit or to the other player. |
| Dark Bargain | 3 | Spell | 1 | | Sacrifice 1. Draw 3 cards. |
| Lightning | 3 | Spell | 3 | | Deal 4 damage to an enemy unit or to the other player. |
| Snuff Out | 3 | Spell | 3 | | Destroy an enemy unit. |
| Wildfire | 3 | Spell | 4 | | Deal 3 damage to each enemy unit. |
| Dawn Blade | 3 | Gear | 2 | +2 | The unit that carries it has +2 strength and Swift. |
| War Lantern | 3 | Lantern | 2 | +1, burns 3 | Your units have +1 strength. |
| Study Lantern | 3 | Lantern | 2 | burns 4 | At the start of your turn, draw one more card. |
| Vharn, the Last Dragon | 1 | Unit | 6 | 6 | When it enters, deal 2 damage to each enemy unit. |

A change of a card or of a number of the rules is weighed with games of the bot against
itself (who starts, each card, how often the stronger field goes on to win): `cargo run --release -p arbiter-x-kernel-lantern --example balance`. What it prints is for
that work and is not published.

## The files

```
games/lantern/engine/          arbiter-x-kernel-lantern
	src/cards.rs               what a card is, and the card list read from packs
	src/lib.rs                 the rules in words, the state, the question, its answers, the events
	src/rules.rs               the rules (impl Ruleset)
	src/bot.rs                 the bot: the kernel's search and how good a state is
	tests/games.rs             whole games (they end, replay, hide what they must), then each rule
	examples/balance.rs        how even the game is
games/lantern/data/packs/      lantern.axpak, unzipped: what a build zips
	lantern.cards/             the cards (cards/base.json)
games/lantern/play/            arbiter-x-play-lantern: a game below its screen, on table/play
	src/library.rs             the packs read
	src/session.rs             a game against the bot or a person: its log, undo and redo; one taken
	                           up or watched again (session/remote.rs: in step with the other program)
	src/online.rs              what two programs say to each other, the server's address
	src/words.rs               what is asked and done, in words; why a card can't be used
	src/record.rs, stats.rs, settings.rs   a game kept, in numbers; what the player chose
games/lantern/client/          arbiter-x-table-lantern: its table in AxTable, on the card layer (table/kit-card)
	src/entry.rs               ENTRY, what AxTable's shell asks of a game
	src/client.rs              the table as the shell drives it (impl Client): time, pointer, keys
	src/table.rs, pointer.rs   the game on the table: what is asked, held, picked, open
	src/layout.rs              where everything is, on a wide window and on an upright phone
	src/paint.rs, panels.rs    the table's drawing; the plates, the log, what is asked, the sheets
	src/card.rs, emblem.rs     a card's face: a frame, a window and an emblem for each type
	src/theme.rs               the look, "Fireside": wood and parchment
	src/moments.rs, look.rs    what moves, the spells the other player shows; a card shown whole
	src/pages.rs, setup.rs, kept.rs, history.rs, online.rs, report.rs   the pages before the table
	src/tests.rs, tests/       whole games by the pointer, every page, two tables on a server
```

## The table

What every table of AxTable has, on the parts they share: the log at the left, what is asked at
the right, dialogs over the table, cards dragged or tapped, attacks confirmed, undo and redo, the
list of the choices, games kept, watched and counted, a game with someone on the same network or
through a server, a bug report. On an upright phone the rails become strips and the log a sheet.

- A card's type is told by its color and the shape of its window: a Unit is steel blue under an
  arch, a Spell red in a circle, a Gear green in a hexagon, a Lantern amber in a diamond. A
  Unit's strength is on a shield, a Gear's on a plate, a Lantern's turns are flames.
- A right click, or a finger held, shows a card whole. A card that can't be used says why when it
  is clicked.

A game with someone passes through a relay (`relay/server`): both programs hold the whole game, and a
changed one could read the other hand. The usual server is `DEFAULT_SERVER` in `play/src/online.rs`;
another can be set in the settings.

## Its pack

`lantern.axpak` is the file the game needs. A card is an object of JSON:

```json
{"id": "archer", "name": "Ember Archer", "type": "unit", "tier": "low", "cost": 3, "strength": 2,
 "effect": {"damage": {"amount": 2, "aim": "unit"}}, "text": "When it enters, ..."}
```

- `type` is `unit`, `spell`, `gear` or `lantern`; `tier` is `low` or `high`; `copies` is 3 when it
  is left out.
- `cost`, `sacrifice`, `strength` (a unit's, or what a Gear or a Lantern adds), `guard`, `swift`,
  `burns` (a Lantern's turns).
- `effect` is `damage` (`aim`: `unit`, `player`, `any`, or `units` for each enemy unit), `draw`,
  `heal` or `destroy`.
- The cards must make two pools of 40, no more and no less. An installed pack that does not read,
  repeats a card or changes that count is left out, and the game opens with its own cards.

The files are JSON, which every program reads: YAML is for packs large enough to want comments,
and a game's tool writes it as JSON when it zips them.

## What a game owes the kernel

One type implements `arbiter_x_kernel::Ruleset` (`LanternDuel`):

- `setup` builds the first state from a seed. Card ids are given after the shuffle, so an id
  never says what a hidden card is.
- `advance` runs what needs no player (the start of a turn) and stops at a decision. Called
  twice at a decision, it changes nothing.
- `legal_choices` lists every legal answer. Hosts and bots only pick from that list.
- `apply_choice` applies one of them.
- `view` and `redact` give each viewer what it may see: the other hand's cards have no kind,
  a card the other player drew has none either.
- `imagine` deals again what a viewer does not see. The kernel's search plays on such states,
  never on the real one, so a bot cannot cheat.
- `validate` checks the state: each player still has its 40 cards, no more than two of one.

`LanternDuel` holds the card list; the state names a card by its place in it (`Kind`), so a state
stays small to copy and to hash.

The kernel then gives strict play, the journal, replay, undo and bots that search. The bot
(`bot.rs`) is the kernel's `SearchBot` with one thing of the game's: `Worth`, a score for a
state (life and Shields, units, cards in hand, Energy). Its two levels are data (`EASY`, `HARD`).

## Run it

```bash
cargo test -p arbiter-x-kernel-lantern                    # the rules
cd table && cargo test -p arbiter-x-play-lantern -p arbiter-x-table-lantern   # the game below its screen, the table
python3 ax.py table desktop                          # AxTable, which asks for a game at its start
target/gui/release/AxTable --game lantern          # straight to it
cd table && cargo run --release -p arbiter-x-table-desktop   # AxTable with Lantern Duel alone
```

A program run from this folder reads the packs in `data/packs`; anywhere else it needs
`packs/lantern/lantern.axpak` beside it, which a build writes.

`ax.py table desktop` writes the program with every game found in `games/`; the programs in
`table/` (`desktop`, `web`, `android`, `ios`) are what it starts from, and hold Lantern Duel
alone: they build with no other game's folder near. `AX_GAME=lantern python3 ax.py table
desktop` packages Lantern Duel alone. In a browser with several games: `?game=lantern`.

## A game of your own

1. A crate with a `Ruleset` (copy `games/lantern/engine`), and its tests.
2. What its client needs and does not draw, in a crate with no toolkit (`games/<id>/play`): the
   game in progress, its words, its records, on `arbiter-x-play`.
3. Its client, a crate in its folder (`games/<id>/client`) that depends on the shell
   (`arbiter-x-table`): a type that implements `arbiter_x_table::client::Client` (draw, pointer, keys,
   time) and one `arbiter_x_table::games::Entry` that opens it, as `games/lantern/client` does.
   The shell's manifest never names it.
4. In its `games/<id>/ax_game.py`, `CLIENT` and `CLIENT_CRATE` (`tools/axgames.py`):
   `ax.py table ...` then writes the program with it beside the other games found. The card
   layer (`table/kit-card`) gives it drag and drop, gliding cards, the hand's fan and the usual
   effects: the game says what each drop sends and draws its card faces.

Where such a game lives (a repository of its own, cloned into `games/<id>`), its packs, its
art and its public page: `docs/kernel/BUILD_YOUR_OWN_GAME.md`.
