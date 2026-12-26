# AxTable: the graphical client

AxTable (`gui/`, crate `axtable`) is the graphical client of Arbiter X: SDL3 for the window,
input and sound, Skia for drawing, on the GPU. It runs on the desktop (Windows, macOS,
Linux), Android, iOS and in a browser. It is a host of the engine: it reads the viewer's
redacted view, shows the events and sends one choice from the engine's legal list. It never
decides what is legal. A4, American English.

## The documents

- [DESIGN.md](DESIGN.md): the rules every table follows: the look (the "Midnight gold"
  theme), how a table lets a player act, the code decisions, sound. Read it before a change
  to the client.
- [CODE.md](CODE.md): how the shell is built: the workspace and its crates, files and
  layers (the shell, `trait Client`, the kit, the card layer, a game's crate), the toolkit,
  drawing, the icon, tests.
- [PLATFORMS.md](PLATFORMS.md): the wrapper crates, what a build may hold, shipping, and
  each platform: desktop, Android, iOS, the browser.
- A game's table (its screens, its decisions, its art, its games with another player) is
  described in that game's documents.
- Beside the code: `gui/scripts/README.md` (`ax.py gui`), `gui/web/README.md` and
  `gui/web/DEPLOY.md` (the browser build and its page), `gui/assets/sounds/README.md`.

## Not built

What the plan still holds. The work queue and its order are `docs/TODO.md` ("Graphical
client"); this list keeps the detail of the smaller items, as the plan listed them: check
the code before starting one.

**The code**

- The gradient helpers on Skia's `gradient` module (they use the deprecated
  `gradient_shader`).
- What a second large game would share with the first: an art pack reader, a settings
  file, the transport of games with another player, the player's folder.

**Platforms**

- Android: a pack picker (the packs come in the APK), the x86_64 emulator build, a release
  key, the screen keyboard's real height, the start color of the theme (`styles.xml` has
  `#15110D`, the table is `#0C0F18`).
- iOS: the simulator build, a launch screen in the table's color.
- macOS: a signature with a developer identity (the app has an ad hoc one).
- Desktop: Graphite, or Vulkan and Direct3D (it draws with Ganesh on OpenGL and Metal).
- The sound heard on a phone and in Safari.
