# Lantern Duel: the example game

A small two-player card game on the Arbiter X kernel. It shows what a game owes the kernel
and the client, in as few lines as a real game allows. Its cards are written in Rust: it has
no pack and no data file, so it plays with nothing beside the program.

## The rules

- Each player has 12 life and the same 20-card deck, shuffled, and draws 4 cards.
- A turn: gain 1 Energy (6 at most) and refill it, draw a card (not the first player's first
  turn), then play cards, attack with units, and end the turn.
- A unit costs Energy and stays on the field (5 units at most). It attacks once a turn, not
  the turn it was played: an enemy unit, or the other player.
- A unit's strength is the damage it deals and the damage that kills it. Two units that fight
  damage each other at once. Damage stays.
- **Guard**: while a player has a Guard, attacks on that side must aim at a Guard.
- **Swift**: the unit may attack the turn it is played.
- A spell does what it says and goes to the discard pile.
- A player at 0 life loses. So does a player who must draw from an empty deck.

| Card | Copies | Cost | Strength | Text |
| --- | --- | --- | --- | --- |
| Lantern Scout | 5 | 1 | 1 | |
| Gatekeeper | 4 | 2 | 3 | Guard |
| Dusk Rider | 3 | 3 | 3 | Swift |
| Hill Giant | 2 | 5 | 6 | |
| Spark | 4 | 1 | spell | Deal 2 damage to an enemy unit or to the other player. |
| Insight | 2 | 2 | spell | Draw 2 cards. |

## The files

```
games/lantern/engine/          arbiter-x-lantern
	src/cards.rs               the six cards and the deck
	src/lib.rs                 the state, the one decision, the rules (impl Ruleset)
	src/bot.rs                 the bot: the kernel's search and how good a state is
	tests/games.rs             whole games: they end, replay, and hide what they must
games/lantern/client/          axtable-lantern: its table in AxTable, on the card layer (gui/cardkit)
	src/lib.rs                 the table (a Client) and ENTRY, what AxTable's shell asks of a game
```

## What a game owes the kernel

One type implements `arbiter_x_core::Ruleset` (`LanternDuel`):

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
- `validate` checks the state: each player still has its 20 cards.

The kernel then gives strict play, the journal, replay, undo and bots that search. The bot
(`bot.rs`) is the kernel's `SearchBot` with one thing of the game's: `Worth`, a score for a
state (life, units, cards in hand). Its two levels are data (`EASY`, `HARD`).

## Run it

```bash
cargo test -p arbiter-x-lantern                    # the rules
python3 ax.py gui desktop                          # AxTable, which asks for a game at its start
target/gui/release/AxTable --game lantern          # straight to it
cd gui && cargo run --release -p axtable-desktop   # AxTable with Lantern Duel alone
```

`ax.py gui desktop` writes the program with every game found in `games/`; the programs in
`gui/` (`desktop`, `web`, `android`, `ios`) are what it starts from, and hold Lantern Duel
alone: they build with no other game's folder near. `AX_GAME=lantern python3 ax.py gui
desktop` packages Lantern Duel alone. In a browser with several games: `?game=lantern`.

## A game of your own

1. A crate with a `Ruleset` (copy `games/lantern/engine`), and its tests.
2. Its client, a crate in its folder (`games/<id>/client`) that depends on the shell
   (`axtable`): a type that implements `axtable::client::Client` (draw, pointer, keys,
   time) and one `axtable::games::Entry` that opens it, as `games/lantern/client` does.
   The shell's manifest never names it.
3. In its `games/<id>/ax_game.py`, `CLIENT` and `CLIENT_CRATE` (`tools/axgames.py`):
   `ax.py gui ...` then writes the program with it beside the other games found. The card
   layer (`gui/cardkit`) gives it drag and drop, gliding cards, the hand's fan and the usual
   effects: the game says what each drop sends and draws its card faces.

Where such a game lives (a repository of its own, cloned into `games/<id>`), its packs, its
art and its public page: `docs/core/BUILD_YOUR_OWN_GAME.md`.
