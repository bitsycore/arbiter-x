//! `arbiter-x-table`: the graphical client as a library (SDL3 for the window and input, Skia for
//! drawing). Each platform is a thin wrapper crate beside it that only starts it: `desktop/`
//! (Windows, macOS, Linux: `run_desktop`, the command line), `android/` (`run_phone` from
//! `SDL_main`), `ios/` (`run_phone` from `SDL_RunApp`) and `web/` (the page drives `WebApp`).
//!
//! The shell names no game and depends on none: the hosts (`desktop.rs`, `web.rs`) call a
//! game through `client::Client`, and the shared tools (`theme`, `text`, `ui`, `design`) draw
//! without one. Each game's client is a crate of its own in its game's folder
//! (`games/<id>/client`), which depends on this one and gives a `games::Entry`; the program
//! that links them lists its games once (`games!`), and one with several opens on the screen
//! that chooses (`chooser`).

// The browser build (`wasm32`, see `web.rs`) shares everything but the host; the desktop's
// command line, files and window are left out of it.
#![cfg_attr(target_arch = "wasm32", allow(dead_code, unused_imports))]
// On a phone or tablet (`android/`, `ios/`) the desktop's command line stays unused.
#![cfg_attr(
	any(target_os = "android", target_os = "ios"),
	allow(dead_code, unused_imports)
)]

pub mod about;
#[cfg(not(target_arch = "wasm32"))]
mod alert;
#[cfg(target_os = "android")]
pub mod android;
mod chooser;
pub mod client;
pub mod design;
#[cfg(not(target_arch = "wasm32"))]
pub mod desktop;
pub mod games;
#[cfg(not(target_arch = "wasm32"))]
mod gl;
#[cfg(target_arch = "wasm32")]
mod gpu;
#[cfg(target_os = "ios")]
pub mod ios;
pub mod loading;
#[cfg(not(target_arch = "wasm32"))]
pub mod logfile;
#[cfg(any(target_os = "macos", target_os = "ios"))]
mod metal;
pub mod platform;
pub mod report;
pub mod sound;
#[cfg(target_arch = "wasm32")]
pub mod web;

pub use arbiter_x_play::{autosave, thinker};

use std::path::{Path, PathBuf};

pub(crate) use arbiter_x_kit::{text, theme, ui};
pub use games::{Entry, Game};

/// The build's version (`ax.py table version`, given by `build.rs`), for a game's own pages.
pub const BUILD: &str = env!("AX_BUILD");

/// The commit of each repository this program was built from (`arbiter-x 1c41c76, mygame
/// be54531`; empty without git): the version names tags, this names the exact sources.
pub const SOURCES: &str = env!("AX_SOURCES");

/// The program's logo (`ax.py table icon`), for a game's first page.
pub const LOGO: &[u8] = include_bytes!("../assets/icon/logo.png");

/// SDL, as the client builds it, for a wrapper's own calls (Android's storage and assets, iOS's
/// start).
#[cfg(not(target_arch = "wasm32"))]
pub use sdl3;

/// A line for whoever runs the program: stderr, or the system log on a phone (`adb logcat -s
/// SDL/APP`), where stderr goes nowhere; and the log file in the player's folder once it is
/// open (`logfile`).
pub fn note(line: &str) {
	#[cfg(target_os = "android")]
	sdl3::log::log(&format!("AxTable: {line}"));
	#[cfg(not(target_os = "android"))]
	eprintln!("{line}");
	#[cfg(not(target_arch = "wasm32"))]
	logfile::append(line);
}

/// A path relative to the current directory, else next to the program (or in its macOS app's
/// Resources).
pub fn locate(name: &str) -> PathBuf {
	let here = PathBuf::from(name);
	if here.exists() {
		return here;
	}
	// Next to the program, or in a macOS app's Resources (the program is in Contents/MacOS).
	let beside = std::env::current_exe()
		.ok()
		.and_then(|exe| exe.parent().map(Path::to_path_buf));
	beside
		.into_iter()
		.flat_map(|dir| [dir.join(name), dir.join("../Resources").join(name)])
		.find(|path| path.exists())
		.unwrap_or(here)
}

use arbiter_x_kit::place::{Canvas, Placement};

/// Places a screen's `canvas` in a window of `width` by `height` pixels whose own bars and
/// cutout cover `insets` (left, top, right, bottom, in pixels), where a density-independent
/// pixel is `density` pixels (`arbiter_x_kit::place::place`). Upright (a phone), the app fills the
/// whole window and is told what the bars cover as padding (`safe`): the game layout and the
/// menu pages keep their content out of it, their backgrounds run under it.
pub fn place(
	width: f32,
	height: f32,
	insets: (f32, f32, f32, f32),
	density: f32,
	canvas: &Canvas,
) -> Placement {
	let (left, top, right, bottom) = insets;
	arbiter_x_kit::place::place(
		width,
		height,
		arbiter_x_kit::place::Insets {
			left,
			top,
			right,
			bottom,
		},
		density,
		canvas,
	)
}

/// Tells a client where it stands: its canvas's size, the whole window and its padding.
pub fn settle(client: &mut dyn client::Client, placed: &Placement) {
	client.set_size(placed.design, placed.height);
	client.set_zoom(placed.zoom);
	client.set_frame(placed.frame, placed.safe);
}

/// Draws a client offscreen, on a screen of `width` by `height` pixels whose own bars cover
/// `insets` (top, bottom) pixels, and returns PNG bytes (the canvas is the one the client asks
/// for, on a screen where a density-independent pixel is a pixel).
pub fn shot_png(
	client: &mut dyn client::Client,
	width: i32,
	height: i32,
	insets: (f32, f32),
) -> Vec<u8> {
	let mut surface =
		skia_safe::surfaces::raster_n32_premul((width, height)).expect("raster surface");
	shot_draw(client, &mut surface, insets);
	surface
		.image_snapshot()
		.encode(None, skia_safe::EncodedImageFormat::PNG, 100)
		.expect("PNG encoding")
		.as_bytes()
		.to_vec()
}

/// Draws a client's frame on `surface`, a screen whose own bars cover `insets` pixels.
pub fn shot_draw(
	client: &mut dyn client::Client,
	surface: &mut skia_safe::Surface,
	insets: (f32, f32),
) {
	let (width, height) = (surface.width(), surface.height());
	let placed = place(
		width as f32,
		height as f32,
		(0.0, insets.0, 0.0, insets.1),
		1.0,
		&client.canvas(),
	);
	settle(client, &placed);
	let canvas = surface.canvas();
	canvas.clear(theme::table());
	canvas.save();
	canvas.translate((placed.x, placed.y));
	canvas.scale((placed.scale, placed.scale));
	client.draw(canvas);
	canvas.restore();
}

/// Runs on a phone or tablet. `files` holds the player's settings, decks and games;
/// `shipped` runs once the window shows the loading screen (an app may copy its files there
/// first) and returns the folder the program's own files are in (each game's packs and art
/// pack).
#[cfg(not(target_arch = "wasm32"))]
pub fn run_phone(
	files: PathBuf,
	shipped: impl FnOnce() -> Result<PathBuf, String> + 'static,
) -> Result<(), String> {
	logfile::open(&files.join("decks"));
	logfile::catch_panics();
	// It draws on the GPU unless the saved settings say otherwise (read before the window is
	// made).
	let gpu = games::phone_gpu(&files);
	let result = desktop::run_window(gpu, move || games::phone(files, shipped));
	if let Err(error) = &result {
		logfile::fatal(error);
	}
	result
}

/// The desktop program (`desktop/`), from its command line (without the program's name):
///
/// ```text
/// AxTable [--game ID|choose] [the game's own options]
/// ```
///
/// `--game` names the game to open; without it, a program that holds several games asks on
/// its first screen (and a screenshot, `--shot`, is its first game's). The rest of the line
/// is the game's: each client crate describes its own (Lantern Duel's:
/// `games/lantern/client/src/lib.rs`).
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
pub fn run_desktop(args: Vec<String>) -> Result<(), String> {
	let shot = args.iter().any(|arg| arg == "--shot");
	if !shot {
		logfile::catch_panics();
	}
	let result = games::desktop(args);
	if let Err(error) = &result {
		// Before the player's folder was known: the log goes to the usual one.
		if !shot
			&& !logfile::is_open()
			&& let Ok(dir) = sdl3::filesystem::get_pref_path("bitsycore", "AxTable")
		{
			logfile::open(&dir);
		}
		if shot {
			note(&format!("error: {error}"));
		} else {
			logfile::fatal(error);
		}
	}
	result
}

// The shell's own tests link no program: they hold two games that draw nothing.
#[cfg(test)]
games!(games::tests::Fine, games::tests::Broken);

/// This library's name and version, for a page or a report that lists what a program is
/// built from.
pub const fn version_info() -> (&'static str, &'static str) {
	(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
}
