# Arbiter X documents

The project's notes for whoever works on it next (start with `CONTRIBUTING.md` and
`CLAUDE.md` at the top of the repository). One folder per part; the project's plans at this
level. History is `git log`.

## At the root

- [README.md](../README.md): what the project is, its layout, license and notices.
- [CONTRIBUTING.md](../CONTRIBUTING.md): setup, conventions, how a feature is built and
  verified, how to report a bug.
- [SECURITY.md](../SECURITY.md): what is in scope, how to report a problem privately, what
  not to do against the live server.
- [CLAUDE.md](../CLAUDE.md): the full working notes: layout, conventions, verification,
  status (a game's own are in its folder).

## The project

- [TODO.md](TODO.md): what is left of the kernel, the client and the relay (open items only).
- What players report: the repository's issues on GitHub (`CONTRIBUTING.md`, "Report a
  bug").

A game has its own to-do and issues, in its repository.

## Core (`core/`, the game-agnostic kernel)

- [core/ARCHITECTURE.md](core/ARCHITECTURE.md): the architecture that exists: the workspace,
  the kernel, decisions, hidden information, rule keys, scenarios, errors, packs, how a game
  plugs in and how the client calls it.
- [core/BUILD_YOUR_OWN_GAME.md](core/BUILD_YOUR_OWN_GAME.md): adding a game: where it lives
  (a repository of its own, cloned into `games/`), its `Ruleset`, its `ax_game.py`, its
  table in AxTable, its packs and its public page.
- [games/lantern/README.md](../games/lantern/README.md): Lantern Duel, the example game: its
  rules, its files, what a game owes the kernel and the client.

## Common server (`server/`)

- [server/README.md](../server/README.md): AxServer, where two players meet by a code: how
  to run it, its protocol, its limits and what it does and does not protect.
- [server/DEPLOY.md](../server/DEPLOY.md): putting it on a host.

## Graphical client (`gui/`)

- [gui/GUI.md](gui/GUI.md): the index of the client's documents, and what is not built.
- [gui/DESIGN.md](gui/DESIGN.md): the rules every table follows: the look, how a table lets
  a player act, the code decisions, sound.
- [gui/CODE.md](gui/CODE.md): how the shell is built: workspace, files and layers, the
  toolkit, drawing, the icon, tests.
- [gui/PLATFORMS.md](gui/PLATFORMS.md): building, packaging and shipping: desktop, Android,
  iOS, the browser.
- [gui/web/README.md](../gui/web/README.md): the client in a browser, and
  [gui/web/DEPLOY.md](../gui/web/DEPLOY.md): its page on a public site.
- [gui/scripts/README.md](../gui/scripts/README.md): `ax.py gui`, building, packaging and
  shipping the client.

## Tools

- [tools/README.md](../tools/README.md): `ax.py` and the project's own commands (setup,
  verify, selfplay).

## Games (`games/`)

Each game keeps its documents in its folder.

- [games/lantern/README.md](../games/lantern/README.md): Lantern Duel, the example game,
  which stays in this repository.
- A game with a repository of its own is cloned into `games/<id>`: its `README.md` there
  is the index of its documents (its working notes, its formats, its to-do). How one is added: [core/BUILD_YOUR_OWN_GAME.md](core/BUILD_YOUR_OWN_GAME.md).
