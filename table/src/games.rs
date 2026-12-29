//! The games a program holds and how each host opens them: the one asked for (`--game
//! ID`), the only one there is, or the one chosen on the first screen (`chooser`).
//!
//! The shell names no game. A game's client crate gives one [`Entry`], and the program that
//! links the shell with its games lists them once with [`games!`](crate::games!): the
//! shell reads that list through a function the program defines.

use std::path::{Path, PathBuf};

use crate::chooser::Chooser;
use crate::client::Client;

/// A game a program plays.
pub struct Game {
	/// Its name for `--game` and the page's `?game=`; for a game with packs, their
	/// `ruleset`.
	pub id: &'static str,
	pub name: &'static str,
	/// One line on what it is, for the screen that chooses.
	pub line: &'static str,
}

/// What a game's client gives the hosts: how to open it on each of them. A method left out
/// is one the game has nothing for.
pub trait Entry: Sync {
	fn game(&self) -> &'static Game;

	/// Its look: the theme every screen reads while this game is open (the colors and the
	/// decoration, a constant of its crate). Left out: Midnight gold.
	fn theme(&self) -> &'static arbiter_x_kit::theme::Theme {
		&arbiter_x_kit::theme::MIDNIGHT_GOLD
	}

	/// The file its packs are shipped in beside the program (an Android app copies it out
	/// of its APK), and its art pack's.
	fn pack_file(&self) -> Option<&'static str> {
		None
	}
	fn art_file(&self) -> Option<&'static str> {
		None
	}

	/// The libraries this game is built from (its rules, its bots, its table: each one's
	/// `version_info()`), for an About page.
	fn libraries(&self) -> Vec<crate::about::Library> {
		Vec::new()
	}

	/// The desktop program for this game, from the rest of the command line: a window, or
	/// what the line asks for instead (a screenshot).
	#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
	fn desktop_main(&self, args: Vec<String>) -> Result<(), String>;

	/// Its client for a window already open (the screen that chooses), from the same
	/// command line.
	#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
	fn desktop_open(&self, args: Vec<String>) -> Result<Box<dyn Client>, String>;

	/// Whether the desktop window draws on the GPU, when the game's settings say (asked
	/// before the window is made).
	#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
	fn desktop_gpu(&self, _args: &[String]) -> Option<bool> {
		None
	}

	/// The same on a phone, whose player's files are in `files`.
	#[cfg(not(target_arch = "wasm32"))]
	fn phone_gpu(&self, _files: &Path) -> Option<bool> {
		None
	}

	/// Its client on a phone: `files` holds the player's files, `shipped` gives the folder
	/// the program's own files are in (asked once, by the first game that needs them).
	#[cfg(not(target_arch = "wasm32"))]
	fn phone_open(
		&self,
		files: &Path,
		shipped: &mut dyn FnMut() -> Result<PathBuf, String>,
	) -> Result<Box<dyn Client>, String>;

	/// Its client in a browser, from the packs the page hands over.
	#[cfg(target_arch = "wasm32")]
	fn web_open(&self, pack: Vec<u8>, seed: u32) -> Result<Box<dyn Client>, String>;

	/// True when its bots think in the page's worker (`web_worker`).
	#[cfg(target_arch = "wasm32")]
	fn thinks_apart(&self) -> bool {
		false
	}

	/// Its bots for the page's worker: what answers a question's text with an answer's.
	#[cfg(target_arch = "wasm32")]
	fn web_worker(&self, _pack: Vec<u8>) -> Result<Thinker, String> {
		Err("no bots to run apart".into())
	}
}

/// A worker's bots: a question's text in, an answer's out.
pub type Thinker = Box<dyn FnMut(&str) -> String>;

/// The games of a program, in the order the screen that chooses shows them.
pub type Entries = &'static [&'static dyn Entry];

unsafe extern "Rust" {
	/// Defined once by the program ([`games!`](crate::games!)).
	safe fn axtable_games() -> Entries;
}

/// The games this program holds.
pub fn entries() -> Entries {
	axtable_games()
}

/// True when this program plays the game `id` (a pack's `ruleset`).
pub fn holds(id: &str) -> bool {
	entries().iter().any(|entry| entry.game().id == id)
}

/// Lists a program's games, once, in the crate that links them (a platform's wrapper, or a
/// client crate's tests): `arbiter_x_table::games!(arbiter_x_table_lantern::ENTRY, arbiter_x_table_mygame::ENTRY);`.
#[macro_export]
macro_rules! games {
	($($entry:expr),* $(,)?) => {
		#[unsafe(no_mangle)]
		pub fn axtable_games() -> $crate::games::Entries {
			static ENTRIES: $crate::games::Entries = &[$(&$entry),*];
			ENTRIES
		}
	};
}

/// What `--game` takes to show the choice even where one game would open.
const CHOOSE: &str = "choose";

/// Opens a game's client; it may be asked again after an error.
pub type Open = Box<dyn FnMut() -> Result<Box<dyn Client>, String>>;

fn entry(id: &str) -> Result<&'static dyn Entry, String> {
	entries()
		.iter()
		.copied()
		.find(|entry| entry.game().id == id)
		.ok_or_else(|| {
			let ids: Vec<&str> = entries().iter().map(|entry| entry.game().id).collect();
			format!("no game `{id}` in this build: --game {}", ids.join("|"))
		})
}

/// The client of the one game in `games`, or the screen that chooses among them.
fn one_or_choose(mut games: Vec<(&'static Game, Open)>) -> Result<Box<dyn Client>, String> {
	match games.len() {
		0 => Err("this program holds no game".into()),
		1 => (games[0].1)(),
		_ => Ok(Box::new(Chooser::new(games))),
	}
}

// ==================
// MARK: Desktop
// ==================

/// The desktop program from its command line: `--game ID` opens that game (`choose`: the
/// choice), one game in the build opens it, and a screenshot (`--shot`) is the first game's
/// unless a game is named. The rest of the line is the game's.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
pub fn desktop(mut args: Vec<String>) -> Result<(), String> {
	let asked = match args.iter().position(|arg| arg == "--game") {
		Some(at) => {
			args.remove(at);
			if at >= args.len() {
				return Err("--game ID".into());
			}
			Some(args.remove(at))
		}
		None => None,
	};
	let shot = args.iter().any(|arg| arg == "--shot");
	let chosen = match asked.as_deref() {
		Some(CHOOSE) => None,
		Some(id) => Some(entry(id)?),
		None if entries().len() == 1 || shot => entries().first().copied(),
		None => None,
	};
	match chosen {
		Some(entry) => {
			arbiter_x_kit::theme::set(entry.theme());
			entry.desktop_main(args)
		}
		None => choose_on_desktop(args),
	}
}

/// The choice in a window; the game chosen reads the command line as if it had been named.
/// `--shot FILE.png [--size WxH]` writes a picture of the choice instead.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
fn choose_on_desktop(args: Vec<String>) -> Result<(), String> {
	let after = |name: &str| {
		let at = args.iter().position(|arg| arg == name)?;
		args.get(at + 1).cloned()
	};
	let gpu = entries()
		.iter()
		.find_map(|entry| entry.desktop_gpu(&args))
		.unwrap_or(true);
	let games: Vec<(&'static Game, Open)> = entries()
		.iter()
		.map(|entry| {
			let args = args.clone();
			let open: Open = Box::new(move || {
				arbiter_x_kit::theme::set(entry.theme());
				entry.desktop_open(args.clone())
			});
			(entry.game(), open)
		})
		.collect();
	if games.is_empty() {
		return Err("this program holds no game".into());
	}
	let mut chooser = Chooser::new(games);
	if let Some(path) = after("--shot") {
		let size = after("--size");
		let (width, height) = match size.as_deref().map(|size| size.split_once('x')) {
			Some(Some((width, height))) => (
				width.parse().map_err(|_| "--size WxH")?,
				height.parse().map_err(|_| "--size WxH")?,
			),
			Some(None) => return Err("--size WxH".into()),
			None => (1600, 900),
		};
		std::fs::write(
			&path,
			crate::shot_png(&mut chooser, width, height, (0.0, 0.0)),
		)
		.map_err(|error| error.to_string())?;
		println!("wrote {path}");
		return Ok(());
	}
	crate::desktop::run_window(gpu, move || Ok(Box::new(chooser) as Box<dyn Client>))
}

// ==================
// MARK: Phone
// ==================

/// Whether a phone's window draws on the GPU (asked before the window is made).
#[cfg(not(target_arch = "wasm32"))]
pub fn phone_gpu(files: &Path) -> bool {
	entries()
		.iter()
		.find_map(|entry| entry.phone_gpu(files))
		.unwrap_or(true)
}

/// A phone's first client: `files` holds the player's files, `shipped` says where the
/// program's own files are (asked once, when a game that needs them opens).
#[cfg(not(target_arch = "wasm32"))]
pub fn phone(
	files: PathBuf,
	shipped: impl FnOnce() -> Result<PathBuf, String> + 'static,
) -> Result<Box<dyn Client>, String> {
	use std::cell::RefCell;
	use std::rc::Rc;
	let shipped = Rc::new(RefCell::new(Some(shipped)));
	one_or_choose(
		entries()
			.iter()
			.map(|entry| {
				let (files, shipped) = (files.clone(), shipped.clone());
				let open: Open = Box::new(move || {
					arbiter_x_kit::theme::set(entry.theme());
					entry.phone_open(&files, &mut || {
						let asked = shipped.borrow_mut().take();
						asked.ok_or("close the app and open it again")?()
					})
				});
				(entry.game(), open)
			})
			.collect(),
	)
}

// ==================
// MARK: Browser
// ==================

/// The bots of a browser's worker for the game `asked` for (empty: the first game whose
/// bots think apart).
#[cfg(target_arch = "wasm32")]
pub fn web_worker(pack: Vec<u8>, asked: &str) -> Result<Thinker, String> {
	entries()
		.iter()
		.find(|entry| entry.thinks_apart() && (asked.is_empty() || asked == entry.game().id))
		.ok_or_else(|| format!("no bots to run apart for {asked:?}"))?
		.web_worker(pack)
}

/// The browser's first client, from the packs the page hands over: the game `asked` for by
/// the link (`?game=ID`), else as on a phone.
#[cfg(target_arch = "wasm32")]
pub fn web(pack: Vec<u8>, seed: u32, asked: &str) -> Result<Box<dyn Client>, String> {
	let only = if asked.is_empty() || asked == CHOOSE {
		None
	} else {
		Some(entry(asked)?.game().id)
	};
	one_or_choose(
		entries()
			.iter()
			.filter(|entry| only.is_none_or(|id| entry.game().id == id))
			.map(|entry| {
				let pack = pack.clone();
				let open: Open = Box::new(move || {
					arbiter_x_kit::theme::set(entry.theme());
					entry.web_open(pack.clone(), seed)
				});
				(entry.game(), open)
			})
			.collect(),
	)
}
