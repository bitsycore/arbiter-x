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

- What players report: the repository's issues on GitHub (`CONTRIBUTING.md`, "Report a
  bug").

A game has its own to-do and issues, in its repository.

## AxKernel (`kernel/`, the game-agnostic kernel)

- [kernel/ARCHITECTURE.md](kernel/ARCHITECTURE.md): the architecture that exists: the workspace,
  the kernel, decisions, hidden information, rule keys, scenarios, errors, packs, how a game
  plugs in and how the client calls it.
- [kernel/BUILD_YOUR_OWN_GAME.md](kernel/BUILD_YOUR_OWN_GAME.md): adding a game: where it lives
  (a repository of its own, cloned into `games/`), its `Ruleset`, its `ax_game.py`, its
  table in AxTable, its packs and its public page.
- [games/lantern/README.md](../games/lantern/README.md): Lantern Duel, the example game: its
  rules, its files, what a game owes the kernel and the client.

## AxRelay (`relay/server/`, the common server)

- [relay/server/README.md](../relay/server/README.md): AxRelay, where two players meet by a code: how
  to run it, its protocol, its limits and what it does and does not protect.
- [relay/server/DEPLOY.md](../relay/server/DEPLOY.md): putting it on a host.

## AxTable (`table/`, the graphical client)

- [table/TABLE.md](table/TABLE.md): the index of the client's documents, and what is not built.
- [table/DESIGN.md](table/DESIGN.md): the rules every table follows: the look, how a table lets
  a player act, the code decisions, sound.
- [table/CODE.md](table/CODE.md): how the shell is built: workspace, files and layers, the
  toolkit, drawing, the icon, tests.
- [table/PLATFORMS.md](table/PLATFORMS.md): building, packaging and shipping: desktop, Android,
  iOS, the browser.
- [table/web/README.md](../table/web/README.md): the client in a browser, and
  [table/web/DEPLOY.md](../table/web/DEPLOY.md): its page on a public site.
- [table/scripts/README.md](../table/scripts/README.md): `ax.py table`, building, packaging and
  shipping the client.

## Tools

- [tools/README.md](../tools/README.md): `ax.py` and the project's own commands (setup,
  verify, selfplay).

## Games (`games/`)

Each game keeps its documents in its folder.

- [games/lantern/README.md](../games/lantern/README.md): Lantern Duel, the example game,
  which stays in this repository.
- A game with a repository of its own is cloned into `games/<id>`: its `README.md` there
  is the index of its documents (its working notes, its formats, its to-do). How one is added: [kernel/BUILD_YOUR_OWN_GAME.md](kernel/BUILD_YOUR_OWN_GAME.md).
