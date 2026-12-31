# AxTable: platforms

Building, packaging and shipping the graphical client: the desktop (Windows, macOS, Linux),
Android, iOS and the browser. The scripts are `ax.py table ...` (`table/scripts/README.md`). The
look: [DESIGN.md](DESIGN.md); the code: [CODE.md](CODE.md). A4, American English.

Contents:

1. [Crates](#1-crates)
2. [What a build may hold](#2-what-a-build-may-hold)
3. [Ship](#3-ship)
4. [Desktop](#4-desktop)
5. [Android](#5-android)
6. [iOS](#6-ios)
7. [Browser](#7-browser)
8. [No CI](#8-no-ci)

## 1. Crates

The client's shell is a library (`table`, `arbiter-x-table`: the SDL window loop, the hosts, the
screen that chooses a game) and each platform a thin program crate that lists its games
(`arbiter_x_table::games!(...)`), starts the shell and is packaged. The ones beside the shell hold
Lantern Duel alone. `ax.py table` builds a copy of them, written into
`target/gui-programs/<kind>` with every game found in `games/` (`AX_GAME=ID[,ID]` names
the games instead; a phone's program holds Lantern Duel only when it is the one game
there; a public page holds one game). What a platform's package takes (the manifest, the
Java activity, the page, the icons) is in `table/`:

| Wrapper | Crate | What it holds | Built by |
| --- | --- | --- | --- |
| `table/desktop` | `arbiter-x-table-desktop` (program `AxTable`) | `main` calls `run_desktop` (the command line), the Windows icon, `windowed` | `cargo build`, `ax.py table desktop`, `ax.py table desktop --universal` |
| `table/android` | `arbiter-x-table-android` (`libmain.so`) | `SDL_main`, the app's storage, the packs copied out of the APK, the Java activity, the manifest | `ax.py table apk` |
| `table/ios` | `arbiter-x-table-ios` | `SDL_RunApp`, the packs in the bundle, the files in Documents | `ax.py table ios` |
| `table/web` | `arbiter-x-table-web` (the module `axtable`) | the client's `WebApp`, the page (`page/`: `index.html`, `main.js`, `bot.js` the bots' worker, `serve.py`) | `ax.py table web` |

The library's entry points: `run_desktop(args)`, `run_phone(files, packs)` (a phone or
tablet: the player's files, and where the packs are once the loading screen shows), the web
module's `WebApp`, `android::main` and `ios::main`; with `note`, `locate` and SDL (`sdl3`)
for a game's own calls. Each game names its files (`Entry::pack_file`, `art_file`)
and what its packs mean, and says the one it needs (`Entry::needs`; [CODE.md](CODE.md),
section 2); `games::holds` says which games the program holds.

## 2. What a build may hold

- A publisher's data is loaded at runtime from packs, never compiled in: no card data, no
  API key.
- Card art is never committed, and a build that is given away never holds an art pack (the
  owner's decision of 2026-12-16). `ax.py table desktop` and `ax.py table
  ship` refresh a local play folder, which holds the art pack of each game that built one:
  that folder is not a release.
- The page for a public site (`ax.py table release-web`) holds no card image either
  (`table/web/README.md`, "A public site").

What it means for a game (its publisher's policy, where its art comes from, its notice) is
in that game's documents.

## 3. Ship

`python3 ax.py table version` gives the build version: `X.Y.Z+COMMITS-BRANCH-HASH[-dirty]`
from the last `table-v*` tag, shown on the hub too. Only the commits that touch what a program
is built from are counted (`table`, `kernel`, `pack`, `relay/client`, `games/lantern`, without the
scripts and the documents): a commit to the server, a document or a script leaves the version
as it was. A game that is a repository of its own follows, by its own tags and its own list
(`TAG` and `BUILT_FROM` in its `ax_game.py`): `0.16.2+mygame-0.4.1` on both tags.

| Command | What it makes |
| --- | --- |
| `ax.py table desktop` | The play folder of this system: `~/Desktop/AxTable/AxTable-VERSION-windows` (or `-linux`, `-macos`), with the program, each game's packs in `packs/ID/` (`ID.axpak`, which it needs, the files that add to it, and its art pack when it is built). The build before it is renamed and built over. `--universal` on a Mac: both architectures. |
| `ax.py table ship [--install]` | On a Mac, every local build in `~/Desktop/AxTable`: `AxTable-X.Y.Z-macos/AxTable.app` (universal, ad hoc signature), `AxTable-X.Y.Z-web/`, `AxTable-X.Y.Z.apk`, `AxTable-X.Y.Z-ios.app`. Older builds of those names go to the Trash. `--install` puts the APK on the phone `AX_PHONE` names, or the only one connected. |
| `ax.py table export-web` | A self-contained web folder with `serve.py`. |
| `ax.py table release-web` | The page for a public site (`table/web/README.md`, `table/web/DEPLOY.md`). |
| `ax.py table apk`, `ax.py table ios` | Sections 5 and 6. |

## 4. Desktop

Windows (x86_64 MSVC), macOS (aarch64 and x86_64), Linux (x86_64 and aarch64, glibc 2.31 or
later for the prebuilt Skia). `skia-safe` downloads a prebuilt Skia for each; SDL is built
from source (`build-from-source`, which needs CMake), and `SDL3.dll` sits next to the program
on Windows, which needs the Visual Studio Build Tools (the MSVC toolchain). `python3 ax.py
setup` checks and installs the tools.

Drawing is on the GPU (OpenGL; Metal on a Mac), with the CPU as the fallback
([CODE.md](CODE.md), section 4).

**The player's files** (settings, decks, the running game, finished games, installed packs) are
in the system's folder for the user's app data on a desktop (`SDL_GetPrefPath("bitsycore",
"AxTable")`: `%APPDATA%\bitsycore\AxTable` on Windows, `~/Library/Application
Support/bitsycore/AxTable` on macOS, `~/.local/share/bitsycore/AxTable` on Linux;
`--decks DIR` to choose another), in the app's own storage on Android and in its Documents on
iOS. "Open folder" opens it. Builds hold none of them.

Errors, `note` lines and panics also go to `AxTable.log` in that folder
([DESIGN.md](DESIGN.md), section 3).

## 5. Android

Arm64 phones. A local build holds the games' packs and their art packs: never give it away
with the art (section 2). One command builds, signs and installs it:

```bash
python3 ax.py table apk --install    # target/apk/AxTable.apk, then adb install + start
```

How it is made (no Gradle, no Android Studio project):

- The Android program (`table/android`, `arbiter-x-table-android`, written again with the games
  found; `[lib] name = "main"`, `crate-type = ["cdylib"]`) gives `SDL_main`, which calls `arbiter_x_table::android::main`: the app's private
  storage and the packs copied out of the APK, then `arbiter_x_table::run_phone`.
  Its target folder is `target/gui-android`.
- `cargo ndk -t arm64-v8a -P 24 build --profile dist` makes `libmain.so` (Skia's prebuilt binaries
  exist for `aarch64-linux-android`) and, through `sdl3` with `build-from-source`, SDL as
  `libSDL3.so`. SDL's CMake build needs `CMAKE_TOOLCHAIN_FILE` set to the NDK's
  `build/cmake/android.toolchain.cmake` and `CMAKE_GENERATOR=Ninja` (else CMake picks Visual
  Studio on Windows; a failed first try leaves a CMake cache that must be deleted:
  `target/gui-android/aarch64-linux-android/dist/build/sdl3-sys-*/out/build`). Both
  libraries need only Android's system libraries (no `libc++_shared.so`; the script adds it if
  that changes).
- SDL's Java sources (`org.libsdl.app`, from the `sdl3-src` crate's `SDL/android-project`,
  untouched) and the client's own activity (`table/android/java`,
  `org.arbiterx.axtable.AxTableActivity`, a subclass of `SDLActivity`) are compiled with
  `javac --release 11` against the platform's `android.jar`, then `d8` makes `classes.dex`.
  The manifest is `table/android/AndroidManifest.xml` (package `org.arbiterx.axtable`, the
  activity `AxTableActivity`, the theme `@style/AxTable`, network permissions for LAN games,
  `extractNativeLibs`).

- **Auto Backup**: `allowBackup` stays on, with rules
  (`table/android/res/xml/backup_rules.xml` up to Android 11, `data_extraction_rules.xml` for
  backup and device transfer after): the player's files in `decks/` (settings, decks, kept
  games, the running game) go along; the packs copied out of the APK into internal storage
  (each game's `ID.axpak`, the others of its files and `ID-arts.axpak`: tens of MB, over the 25 MB a backup holds, which
  would stop it; the build writes their names in the two rule files), the installed packs (`decks/packs`, installed again from their files), what a game
  downloads again by itself (its `BACKUP_SKIP`: the pictures it fetched) and the log stay behind.
- **Start without black**: the window theme (`table/android/res/values*/styles.xml`, `AxTable`)
  gives the window and Android 12's splash screen a dark color (`#15110D`; the table's own,
  `theme::table()` in Midnight gold, is `#0C0F18`). `AxTableActivity` keeps the splash up (a pre-draw listener that
  cancels the window's drawing) until the client says its first frame, the loading screen
  (`loading.rs`), is on screen: `desktop::run_window` draws it, then sends
  `SDL_SendAndroidMessage(0x8000, 0)`, which reaches `onUnhandledMessage` as `COMMAND_USER`. The
  splash never stays more than 4 s. SDL's own files are not patched, so an SDL update needs
  nothing here.
- `aapt2` links the manifest, the icon (`assets/icon/icon.png` as `mipmap/ic_launcher`), the
  theme (`table/android/res`) and the assets (each game's packs, zipped by its own tool, and its art pack
  when built); the dex and the libraries are added
  with Python's `zipfile`; `zipalign -P 16` and `apksigner` with the debug key
  (`~/.android/debug.keystore`, else one made in `target/apk`). Version code: the number in
  `table/android/VERSION_CODE`, one more for each APK given away.
- At start, `arbiter_x_table::android::main` (`table/src/android.rs`) copies each game's files into the
  app's internal storage (`SDL_GetAndroidInternalStoragePath`) when the size differs, loads the
  packs from there, keeps the settings, decks and history there, and runs the same SDL window
  loop as the desktop (`desktop::run_window`).

Phone behavior (Android and iOS):

- **Edge to edge**: never fullscreen on Android. SDL reports the safe area
  (`Window::safe_area`, in pixels there; density 1), whose top and bottom insets are the status
  and gesture bars; upright, its side insets are only the screen's rounded corners and are
  ignored. A game fills the whole screen: `place` (in `lib.rs`, shared with screenshots and
  tests) fits the design area to the window and gives the app the insets in design units
  (`App::set_frame`), and the phone layout (`board::layout(width, safe)`) moves its bands
  clear of them while its two bar rows run on under the system bars. Menus stay inside the
  safe area. Every background fills the whole window.
- **Redraws**: every window event draws, and frames go on for 0.6 s after one
  (`desktop::SETTLE`), as a phone back from the background may take its first frame late; a
  renderer reset makes the texture again. A pointer move that changes nothing never cancels
  a frame another event of the same batch asked for.
- **Presses**: a finger lights only what it pressed, and only while it is on it; slid onto
  something else, nothing lights and lifting does nothing (`App::finger_down`,
  `Front::finger_down`), as phones do.
- **Touch**: SDL turns touches into mouse events. A finger lifted clears the hover
  (`App::pointer_gone`, on `SDL_TOUCH_MOUSEID`), so nothing stays lit or zoomed. A fling's
  speed is measured over at least 12 ms between samples renewed every 0.1 s and capped at 3,500
  units per second (`table/kit/src/scroll.rs`): several touch moves arrive per frame, nearly at the same
  instant, and two of them made every flick a full-speed fling.
- **End turn** sits at the right end of the buttons row as "Hold to end turn": held, it fills
  and ends the turn once full (`app::END_HOLD`, 1 s); let go or slid off, nothing happens. The
  main answer stands in the middle of the row.
- **Question window**: in the middle of the board first, then at the top, then above the hand
  (whichever covers the fewest answers); hidden, its pill sits at the top of the board.
- **Decks**: the deck boxes keep their smallest size and the size slider is not shown.
- **Typing**: tapping a field that has the focus brings back a keyboard put away
  (`desktop::run_window` restarts text input). While the screen keyboard is up, the table
  slides up until the field typed in (`App::text_focus_rect`: a front field or the chat field)
  ends above 55% of the screen height (`KEYBOARD_LINE`; SDL does not give the keyboard's
  height). The mulligan question says "Pick … then confirm" (no side named).

Set up a machine once: `python3 ax.py setup --android` checks and installs all of it
(Homebrew, apt or scoop; `sdkmanager` asks you to accept the SDK licenses), then plug in a
phone with USB debugging on and accept the computer's key on it. By hand (Windows; the same
tools elsewhere):

1. The Android SDK (Android Studio's, in `%LOCALAPPDATA%\Android\Sdk`, or `ANDROID_HOME`) with
   build-tools and the platform `ax.py setup` names (android-36, also the APK's target level;
   build-tools 36).
2. The NDK: `scoop install android-clt` gives `sdkmanager`, then
   `sdkmanager --sdk_root=<the SDK> "ndk;28.2.13676358"` (`ANDROID_NDK_HOME` picks another).
3. `rustup target add aarch64-linux-android x86_64-linux-android`, `cargo install cargo-ndk`,
   `scoop install cmake ninja`; a JDK (`javac`, `keytool`; OpenJDK 25 used) and Python 3.
4. A phone with USB debugging on; accept the computer's key on the phone once
   (`adb devices` shows `device`, not `unauthorized`). Logs: `adb logcat -s SDL/APP`.

The packs come in the APK; it is signed with a debug key; the lift for the screen keyboard
uses a fixed line; Android's Back is Escape.

## 6. iOS

Arm64 iPad and iPhone. A local build holds the games' packs and their art packs: never give
it away with the art (section 2).

```bash
rustup target add aarch64-apple-ios        # once
python3 ax.py table ios --install    # target/ios/AxTable.app, then install + start
```

How it is made (no Xcode project, no framework):

- **The program** is the iOS program crate (`table/ios`, `arbiter-x-table-ios`, written again with
  the games found) built for
  `aarch64-apple-ios` (prebuilt Skia; SDL from source as a static library, the
  `build-from-source-static` feature for `target_os = "ios"` in `table/Cargo.toml`), so the
  app is one executable. `main` calls `SDL_RunApp`, which starts UIKit and then `start`
  (`table/src/ios.rs`), which calls `arbiter_x_table::run_phone`.
- **Files**: the packs are read from the app's bundle (next to the program); the settings,
  the decks and the games are in the app's Documents, which the Files app shows
  (`UIFileSharingEnabled`).
- **Drawing**: Metal (`metal.rs`, as on macOS; OpenGL ES 3 with `AX_GL=1`, passed with
  `devicectl`'s `--environment-variables`); the safe area, touch and the
  screen keyboard are the Android paths. Nothing is drawn while another app is in front, and
  the running game is saved when the app leaves the screen (`desktop.rs`).
- **The bundle** (`ax.py table ios`): the program, each game's packs (and its art
  pack when built), icons made from `assets/icon/icon.png` with `sips`, and an `Info.plist` written
  by the script (id `com.bitsycore.axtable`, `IOS_BUNDLE_ID` changes it; an iPhone stays upright,
  an iPad turns every way; iOS 14 or later, Skia's minimum).
- **Signing** needs a valid "Apple Development" certificate in the keychain and a development
  provisioning profile that names it, the device and the app's id (a wildcard team profile is
  enough). Xcode makes both the first time: any app project with automatic signing, your
  team and this id, built once with `xcodebuild -allowProvisioningUpdates
  -allowProvisioningDeviceRegistration -destination generic/platform=iOS build` (an empty
  `main.c` is enough; the project is thrown away). The script then picks them
  (`IOS_IDENTITY`, `IOS_PROFILE` choose others), signs with `codesign`, installs and starts
  the app with `xcrun devicectl` (`IOS_DEVICE` picks a device). Logs: `xcrun devicectl device
  process launch --console --device DEVICE com.bitsycore.axtable`.

`ax.py table ship` copies the signed app to `~/Desktop/AxTable/AxTable-X.Y.Z-ios.app` (no
install).

## 7. Browser

The same `arbiter-x-table` built for `wasm32-unknown-unknown`. Frames are drawn on the GPU (Skia's
Graphite on `wgpu`: the browser's WebGPU, else WebGL2), and on the CPU raster when the browser
has neither, copied into the `<canvas>` by the small JavaScript host (`table/web/page/main.js`).
Build and serve on localhost: `python3 ax.py table web --serve`, then <http://127.0.0.1:8000>
(`table/web/README.md`). The page for a public site: section 2.

How it is built:

- **rust-skia on `wasm32-unknown-unknown`**: `skia-bindings` 0.159 builds Skia with
  the WASI SDK 33 (its clang and libc++), and supplies the few C library functions a WASI host
  would (`wasm_libc.rs`), so the module imports only wasm-bindgen's glue. No prebuilt binaries:
  the first build compiles Skia from source (ninja; about a minute on 14 cores). `skia-safe`
  pulls in `wasm-bindgen` on this target, so the host uses it too (`#[wasm_bindgen] WebApp`,
  `wasm-bindgen-cli` at the crate's version).
- **GPU** (`src/gpu.rs`):
  `skia-safe`'s `wgpu` feature runs Graphite's Dawn backend on a `wgpu` device (the shim
  `skia-wgpu`; no Dawn linked), set up as rust-skia's `wasm-wgpu-example` does: a `wgpu`
  surface on the canvas, the canvas texture wrapped as a Skia surface each frame, the recording
  submitted, the texture presented. On WebGL2, whose canvas texture cannot be read, Skia draws
  into an offscreen target and copies it. Graphite draws no raster image without an image
  provider: `Uploads` uploads the card art with mipmaps and keeps the 160 last used. The page
  tries WebGPU, then WebGL2 (a fresh canvas after a failure: a canvas keeps its first context),
  then the CPU; `?gpu=webgpu|webgl|off` forces one. The first frame compiles shaders (0.1 s on
  WebGPU, 1.1 s on WebGL2).
- **Speed** (Chrome, M5 Max, `?stats` logs it): a game frame takes about 5 ms of page time on
  WebGPU at 2048×1536 and 6 ms on WebGL2 at 1024×768, against about 40 ms on the CPU at
  2048×1536 plus the copy into the canvas. Frames are drawn only when something changed or
  moves. The CPU path is built with WebAssembly SIMD (`-msimd128` for Skia and the bindings,
  `+simd128` for Rust; set only by the build script, as `SKIA_GN_ARGS` would turn off the
  desktop's prebuilt Skia): in Node, 17 ms at 1600×900 with SIMD, 82 ms without. The page draws
  at most 2 device pixels per page pixel on the GPU and 1.5 on the CPU (`?scale=N`).

What differs from the desktop, all below the host:

- **Host**: `src/web.rs` (`WebApp`: `resize`, `pointer_move` / `down` / `up`, `right_click`,
  `wheel`, `key` by `KeyboardEvent.key`, `text`, `frame`, `pixels`) instead of `desktop.rs`
  (`run_window`, the SDL loop). Both use `fit` and `App` unchanged. Typing goes through a hidden
  text field while a field of the game has the keyboard (IMEs, phones, pasted text).
- **`src/platform.rs`**: the clock (`Instant` from `performance.now()`; `std::time::Instant`
  panics on this target), a random seed (no process id) and the player's files.
- **Fonts**: every build embeds the theme's faces, Inter and Fraunces (`table/kit/assets/fonts/`,
  `fonts::bundled` of the kit). The web has no system fonts: Inter stands for the system's, and
  the build also embeds the parts of Noto Sans Symbols 2 and Noto Sans Math the page needs (SIL
  Open Font License, the same folder, about 0.4 MB, cut by `ax.py table fonts`) for the signs
  the theme's faces lack (`fonts::fallback`). Text is unhinted with exact advances: hinted, FreeType snapped each advance
  before the canvas scale and words showed gaps.
- **Packs**: fetched by the page from the local server, or picked from the player's files:
  the packs of the game the build wrote on the page (`ID.axpak`; art packs in it are used
  too) and its private art pack (`ID-arts.axpak`, `WebApp::add_art`, which adds to the art
  already loaded). Neither is compiled in or published. A page whose games have no pack
  asks for none.
- **The player's decks**: in the browser's local storage (`axtable:decks/<name>.txt`), saved,
  listed and deleted like the desktop's files.
- **Quit** shows a note (a tab is closed by hand).

The module is about 16 MB as compiled, with Graphite and `wgpu`, and about 13 MB once the
build has run `wasm-opt -Oz` on it, both before the server's compression. Without `wasm-opt`
(Binaryen) installed the build says so and leaves the module as compiled.

## 8. No CI

There is no CI (off since 2026-12-17, its workflow removed 2026-12-26). A release is
checked locally: `ax.py verify`, `ax.py selfplay`, `ax.py table ship`.
