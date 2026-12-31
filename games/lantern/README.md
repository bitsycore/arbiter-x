# Lantern Duel: the example game

A small two-player card game on the Arbiter X kernel. It shows what a game owes the kernel
and the client, in as few lines as a real game allows. Its cards and its deck are data, in
packs: AxTable offers it only where its card list is.

## The rules

- Each player has 12 life, three Shields and the same 30-card deck, shuffled, and draws 4
  cards (the second player 5).
- A turn: gain 1 Energy maximum (6 at most) and refill Energy, draw a card (not the first
  player's first turn), then play cards, attack with units, and end the turn.
- A unit costs Energy and stays on the field (5 units at most). It attacks once a turn, not
  the turn it was played: an enemy unit, or the other player.
- A unit's strength is the damage it deals and the damage that kills it. Two units that fight
  damage each other at once. Damage stays.
- **Enter**: some units do something when they enter the field (damage, a card, life).
- A spell does what it says and goes to the discard pile. A spell that deals damage says
  what it is aimed at: an enemy unit, the other player, or either. The ones that reach the
  player cost more.
- **Guard**: while a player has a Guard, units cannot attack that player: they attack its
  units. A spell that says it reaches the player still does.
- **Shields**: the first damage a player would take in a turn breaks one of its Shields
  instead, and that player takes no damage for the rest of that turn. With no Shield left,
  damage is taken.
- **Sacrifice N**: playing the card takes N from its player's Energy maximum, which grows
  back one a turn. A player with a smaller maximum cannot play it.
- **Swift**: the unit may attack the turn it is played.
- A player at 0 life loses. So does a player who must draw from an empty deck.

| Card | Copies | Cost | Strength | Text |
| --- | --- | --- | --- | --- |
| Lantern Scout | 4 | 1 | 1 | |
| Gatekeeper | 3 | 2 | 3 | Guard |
| Lamplighter | 3 | 2 | 2 | Enter: draw a card. |
| Dusk Rider | 2 | 3 | 3 | Swift |
| Ember Archer | 3 | 3 | 2 | Enter: deal 2 damage to an enemy unit. |
| Hearth Keeper | 2 | 3 | 3 | Enter: gain 2 life. |
| Hill Giant | 2 | 5 | 6 | |
| Stone Warden | 2 | 3 | 7 | Sacrifice 2. Guard |
| Spark | 3 | 1 | spell | Deal 2 damage to an enemy unit. |
| Firebolt | 2 | 3 | spell | Deal 3 damage to the other player. |
| Lightning | 1 | 4 | spell | Deal 4 damage to an enemy unit or to the other player. |
| Insight | 2 | 2 | spell | Draw 2 cards. |
| Dark Bargain | 1 | 1 | spell | Sacrifice 1. Draw 3 cards. |

The table shows the bot's hand as backs, each player's deck and discard pile beside its
field (on a narrow window, the plate counts them), and the Shields on each plate. A card
with a Sacrifice carries a cracked Energy disc under its cost for each Energy it takes.

## The files

```
games/lantern/engine/          arbiter-x-kernel-lantern
	src/cards.rs               what a card is, and the card list and the deck read from packs
	src/lib.rs                 the state, the one decision, the rules (impl Ruleset)
	src/bot.rs                 the bot: the kernel's search and how good a state is
	tests/games.rs             whole games (they end, replay, hide what they must), then each rule
games/lantern/data/packs/      lantern.axpak, unzipped: what a build zips
	lantern.cards/             the thirteen cards (cards/base.json)
	lantern-starter.decks/     the deck both players play (decks/starter.txt)
games/lantern/client/          arbiter-x-table-lantern: its table in AxTable, on the card layer (table/kit-card)
	src/lib.rs                 the table (a Client) and ENTRY, what AxTable's shell asks of a game
```

## Its packs

`lantern.axpak` is the file the game needs. A card is a line of JSON:

```json
{"id": "archer", "name": "Ember Archer", "cost": 3, "strength": 2,
 "effect": {"damage": {"amount": 2, "aim": "unit"}}, "text": "When it enters, ..."}
```

- `cost`, `sacrifice`, `strength` (a unit's, 1 or more), `guard`, `swift`, `spell`; `effect` is
  `damage` (`aim`: `unit`, `player` or `any`), `draw` or `heal`.
- A deck list has 30 cards, a line for each (`4 Lantern Scout`). The first one that reads is
  played by both; with none, the cards in turn until there are 30.
- Another pack of kind `cards` with `"ruleset": "lantern"` adds its cards. One that does not
  read, or repeats a card, is left out alone.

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
- `validate` checks the state: each player still has its 30 cards.

`LanternDuel` holds the card list; the state names a card by its place in it (`Kind`), so a state
stays small to copy and to hash.

The kernel then gives strict play, the journal, replay, undo and bots that search. The bot
(`bot.rs`) is the kernel's `SearchBot` with one thing of the game's: `Worth`, a score for a
state (life and Shields, units, cards in hand, Energy). Its two levels are data (`EASY`, `HARD`).

## Run it

```bash
cargo test -p arbiter-x-kernel-lantern                    # the rules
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
2. Its client, a crate in its folder (`games/<id>/client`) that depends on the shell
   (`arbiter-x-table`): a type that implements `arbiter_x_table::client::Client` (draw, pointer, keys,
   time) and one `arbiter_x_table::games::Entry` that opens it, as `games/lantern/client` does.
   The shell's manifest never names it.
3. In its `games/<id>/ax_game.py`, `CLIENT` and `CLIENT_CRATE` (`tools/axgames.py`):
   `ax.py table ...` then writes the program with it beside the other games found. The card
   layer (`table/kit-card`) gives it drag and drop, gliding cards, the hand's fan and the usual
   effects: the game says what each drop sends and draws its card faces.

Where such a game lives (a repository of its own, cloned into `games/<id>`), its packs, its
art and its public page: `docs/kernel/BUILD_YOUR_OWN_GAME.md`.
