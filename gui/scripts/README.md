# Graphical client: build, package, ship

The client's part of `ax.py`, the project's one entry: `python3 ax.py gui COMMAND` (Python 3.9
or later, any terminal, Windows, Linux or macOS; `python` on Windows if `python3` is missing).
Run it from anywhere: it finds the repository root. `python3 ax.py gui -h` lists the
commands. The part is `build.py` here, beside the client it builds (it also runs by itself:
`python3 gui/scripts/build.py COMMAND`); `icon.py` draws the icon. What it builds holds the
packs of the games found and, when built, their art packs: never give a build away with an
art pack.

**Which games a build holds.** Every build command first writes the program it compiles:
the shell's program of that platform (`gui/desktop`, `web`, `android`, `ios`, which hold
Lantern Duel alone) copied into `target/gui-programs/` with every game found in `games/`
(those whose `ax_game.py` gives `CLIENT` and `CLIENT_CRATE`). With one game the program
opens on it; with several, on the screen that chooses. `AX_GAME=ID[,ID]` names the games
instead (`AX_GAME=lantern python3 ax.py gui desktop`). A phone's program leaves Lantern
Duel out when another game is there; the page for a public site holds one game. That
program's lock file is not kept in git: it starts from the shell's or a game's client's,
whichever pins the most, and cargo adds what the games bring.

| Command | What it does |
|---|---|
| `ax.py gui desktop [FOLDER]` | Builds the graphical client and refreshes a play folder (default `~/Desktop/AxTable/AxTable-VERSION-SYSTEM`, named with the build version, e.g. `AxTable-0.6.0+9-main-362728af-windows`; the build before it is renamed and built over): the program, SDL's library, each game's packs (`ID.axpak`, zipped by the game's own tool) and its art pack when it is built. On macOS they are one app, `AxTable.app` (the program and SDL in `Contents/MacOS`, the packs in `Contents/Resources`, an icon, an ad hoc signature): a bare program opens in Terminal from the Finder. On Windows the program is built `windowed` (no console window, so it prints nothing). The player's files are not in it: they are in the system's folder for the user's app data. |
| `ax.py gui desktop --universal [FOLDER]` | macOS: the play folder as universal programs (Apple silicon and Intel, joined with `lipo`): the graphical client with SDL's library, the games' packs and their art packs when built (the same default folder as `desktop`). Local only: never publish it. |
| `ax.py gui version` | Prints the client's build version: the last `gui-vX.Y.Z` tag's version, then `+COMMITS-BRANCH-HASH` and `-dirty` unless the code is exactly that tag (`0.1.0+26-main-6ce14a09`); `gui/build.rs` gives the program the same. |
| `ax.py gui ship [FOLDER] [--install]` | macOS: every local release in one folder (default `~/Desktop/AxTable`), named by the client's version: `AxTable-X.Y.Z-macos/AxTable.app` (`ax.py gui desktop --universal`), `AxTable-X.Y.Z-web/` (`ax.py gui export-web`), `AxTable-X.Y.Z.apk` (`ax.py gui apk`; `--install` puts it on the phone, `ax.py gui install-apk`), `AxTable-X.Y.Z-ios.app` (`ax.py gui ios`, skipped if signing fails). Older builds of this script's own names go to the Trash (other files in the folder stay). |
| `ax.py gui web [--serve [PORT]]` | Builds the graphical client for the browser into `target/web` (WebAssembly, Skia compiled from source with the WASI SDK, GPU drawing on WebGPU or WebGL2, SIMD for the CPU fallback) with the games' packs and a link to their private art packs, and with `--serve` serves it on 127.0.0.1 (default port 8000). Tools needed once and options: `gui/web/README.md`. Local only: never publish `target/web`. |
| `ax.py gui export-web [FOLDER] [--no-build]` | Builds the browser version (`ax.py gui web`) and copies it into a self-contained folder (default `~/Desktop/AxTable/web`) with the art pack copied and `serve.py` (`python3 serve.py`, any platform), which serves it on 127.0.0.1 and opens it. Local only: never publish it. |
| `ax.py gui release-web [FOLDER] [--art]` | The browser version for a public site (default `~/Desktop/AxTable/AxTable-web-release`): one game only (the one whose `ax_game.py` says `HOSTED`), no games on the local network, no `serve.py`, and as its art pack the pack of image addresses (written again by the command): no card image. Built apart, in `target/web-release`. `--art` adds the card images as files under `art/`, which the page then takes from its own server: only when the site's owner chose to host the art. What the server must do: `gui/web/DEPLOY.md`. |
| `ax.py gui apk [--install]` | Builds the graphical client as an Android APK, `target/apk/AxTable.apk` (arm64-v8a, debug-signed): `gui/android` (the client's Android wrapper, `libmain.so`, profile `dist`) with `cargo ndk`, SDL from source, SDL's Java activity compiled with `javac` and `d8`, packed with `aapt2`, `zipalign` and `apksigner` (no Gradle), with the games' packs and art packs as assets; the activity is `gui/android/java` (SDL's, holding the splash until the first frame) and the window theme `gui/android/res`. `--install` installs and starts it over `adb` (`ax.py gui install-apk`). Tools needed once: `ax.py setup --android` (`docs/gui/PLATFORMS.md` section 5). Local only: never publish the APK. |
| `ax.py gui install-apk APK` | Installs an APK over `adb` and starts it, only on the phone named by `AX_PHONE` or, unset, on the only device connected; it refuses otherwise. |
| `ax.py gui ios [--install]` | macOS: builds the graphical client as an iOS app, `target/ios/AxTable.app` (arm64 iPad and iPhone): the client's crate for `aarch64-apple-ios` with SDL static, the packs and icons in the bundle, an `Info.plist` written by the script, signed with a valid "Apple Development" certificate and a matching provisioning profile (no Xcode project). `--install` installs and starts it on the connected device with `devicectl`. `IOS_BUNDLE_ID`, `IOS_IDENTITY`, `IOS_PROFILE`, `IOS_DEVICE` choose others (`docs/gui/PLATFORMS.md` section 6). Local only: never publish the app. |
| `ax.py gui fonts FOLDER` | Cuts the browser's two symbol fonts again (`fonts.py`, needs fontTools) from the whole Noto Sans Symbols 2 and Noto Sans Math files in FOLDER, into `gui/ax-kit/assets/fonts`, which are committed. Only when a sign the page lacks is needed. |
| `ax.py gui icon` | Draws the icon and the hub's logo again (`icon.py`, needs Pillow): `gui/assets/icon/icon.png`, `icon-192.png`, `icon.ico` and `logo.png`, which are committed. Only after a change of the drawing. |
