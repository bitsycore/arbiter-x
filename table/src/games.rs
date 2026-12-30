//! The games a program holds and how each host opens them: the one asked for (`--game
//! ID`), the only one there is, or the one chosen on the first screen (`chooser`). A game
//! goes back to that screen with [`choice`], when there are [`several`].
//!
//! The shell names no game. A game's client crate gives one [`Entry`], and the program that
//! links the shell with its games lists them once with [`games!`](crate::games!): the
//! shell reads that list through a function the program defines.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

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

// ==================
// MARK: The choice
// ==================

/// The games to choose from, each with how it opens.
pub type Choices = Vec<(&'static Game, Open)>;

/// What a browser's page said of itself and gave, for each game opened from the choice: it
/// says it once.
#[derive(Default)]
pub(crate) struct Told {
	pub art: Vec<Vec<u8>>,
	pub worker: bool,
	pub decodes: bool,
	pub hosted: bool,
	pub installable: bool,
}

thread_local! {
	/// How the host lists its games again, when there are several.
	static OFFERED: RefCell<Option<Rc<dyn Fn() -> Choices>>> = const { RefCell::new(None) };
	static TOLD: RefCell<Told> = RefCell::default();
}

/// The host's games from now on: `list` gives them each time the choice is shown (a game's
/// test may offer its own).
pub fn offer(list: impl Fn() -> Choices + 'static) {
	let several = list().len() > 1;
	OFFERED.set(several.then(|| Rc::new(list) as Rc<dyn Fn() -> Choices>));
}

/// Whether there is another game to choose: a game then shows its way back to the choice.
pub fn several() -> bool {
	OFFERED.with_borrow(Option::is_some)
}

/// The screen that chooses, for a game to hand the window to (`Client::next`); none where
/// this is the only game. The shell's look and sound are put back, and the window stays full
/// screen or not (`fullscreen`: as it is now).
pub fn choice(fullscreen: bool) -> Option<Box<dyn Client>> {
	let list = OFFERED.with_borrow(Clone::clone)?;
	as_shell();
	Some(Box::new(Chooser::new(list()).filling(fullscreen)))
}

/// The shell's own look and sound: what a game set for the whole program is undone.
fn as_shell() {
	arbiter_x_kit::theme::set(&arbiter_x_kit::theme::MIDNIGHT_GOLD);
	arbiter_x_kit::sound::set_level(100);
	crate::sound::set_away_only(false);
}

/// Opens a game in its own look; the shell's is put back when it does not open.
fn open_as(
	entry: &dyn Entry,
	open: impl FnOnce() -> Result<Box<dyn Client>, String>,
) -> Result<Box<dyn Client>, String> {
	arbiter_x_kit::theme::set(entry.theme());
	open().inspect_err(|_| as_shell())
}

/// Keeps what the page says, for the games opened after this one.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn told(note: impl FnOnce(&mut Told)) {
	if several() {
		TOLD.with_borrow_mut(note);
	}
}

/// Says to a game just opened what the page said before it.
pub(crate) fn hand_over(client: &mut dyn Client) {
	TOLD.with_borrow(|told| {
		if told.decodes {
			client.page_decodes();
		}
		if told.hosted {
			client.set_hosted();
		}
		if told.installable {
			client.set_installable(true);
		}
		if told.worker {
			client.worker_ready(true);
		}
		for bytes in &told.art {
			// A game without art says so; nothing to tell the player.
			let _ = client.add_art(bytes.clone());
		}
	});
}

/// The client of the one game listed, or the screen that chooses among them.
fn one_or_choose(list: impl Fn() -> Choices + 'static) -> Result<Box<dyn Client>, String> {
	let mut games = list();
	offer(list);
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
			offer(on_desktop(args.clone(), Some(entry.game().id)));
			arbiter_x_kit::theme::set(entry.theme());
			entry.desktop_main(args)
		}
		None => choose_on_desktop(args),
	}
}

/// How the desktop lists its games: `line` is the command line of the game `named`, or of
/// whichever is chosen.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
fn on_desktop(line: Vec<String>, named: Option<&'static str>) -> impl Fn() -> Choices + 'static {
	move || {
		let open = |entry: &'static dyn Entry| {
			let id = entry.game().id;
			let line = match named {
				Some(named) if named != id => Vec::new(),
				_ => line.clone(),
			};
			let open: Open = Box::new(move || open_as(entry, || entry.desktop_open(line.clone())));
			(entry.game(), open)
		};
		entries().iter().copied().map(open).collect()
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
	let list = on_desktop(args.clone(), None);
	let games = list();
	if games.is_empty() {
		return Err("this program holds no game".into());
	}
	offer(list);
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
/// program's own files are (asked once, when a game that needs them opens, then kept).
#[cfg(not(target_arch = "wasm32"))]
pub fn phone(
	files: PathBuf,
	shipped: impl FnOnce() -> Result<PathBuf, String> + 'static,
) -> Result<Box<dyn Client>, String> {
	let (ask, folder) = (RefCell::new(Some(shipped)), RefCell::new(None::<PathBuf>));
	let shipped = Rc::new(move || {
		if let Some(folder) = &*folder.borrow() {
			return Ok(folder.clone());
		}
		let asked = ask.borrow_mut().take();
		let found: PathBuf = asked.ok_or("close the app and open it again")?()?;
		folder.replace(Some(found.clone()));
		Ok(found)
	});
	one_or_choose(move || {
		let open = |entry: &'static dyn Entry| {
			let (files, shipped) = (files.clone(), shipped.clone());
			let open: Open =
				Box::new(move || open_as(entry, || entry.phone_open(&files, &mut || shipped())));
			(entry.game(), open)
		};
		entries().iter().copied().map(open).collect()
	})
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
	let pack = Rc::new(pack);
	one_or_choose(move || {
		let open = |entry: &'static dyn Entry| {
			let pack = pack.clone();
			let open: Open =
				Box::new(move || open_as(entry, || entry.web_open(pack.to_vec(), seed)));
			(entry.game(), open)
		};
		let listed = entries().iter().copied();
		(listed.filter(|entry| only.is_none_or(|id| entry.game().id == id)))
			.map(open)
			.collect()
	})
}

#[cfg(test)]
pub(crate) mod tests {
	use super::*;
	use crate::client::Key;
	use arbiter_x_kit::theme::{self, MIDNIGHT_GOLD, Theme};
	use skia_safe::{Canvas, Rect};

	/// A game that only says what it was told; `Broken` never opens.
	pub struct Fine;
	pub struct Broken;

	static FINE_LOOK: Theme = Theme {
		name: "Fine",
		..MIDNIGHT_GOLD
	};
	static BROKEN_LOOK: Theme = Theme {
		name: "Broken",
		..MIDNIGHT_GOLD
	};

	thread_local! {
		/// What the last `Fine` opened was told, and the line it was opened with.
		static HEARD: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
	}

	fn hears(what: impl Into<String>) {
		HEARD.with_borrow_mut(|heard| heard.push(what.into()));
	}

	struct Screen {
		fullscreen: bool,
		leaves: bool,
	}

	impl Client for Screen {
		fn quit(&self) -> bool {
			false
		}
		fn close(&mut self) {}
		fn fullscreen(&self) -> bool {
			self.fullscreen
		}
		fn toggle_fullscreen(&mut self) {
			self.fullscreen = !self.fullscreen;
		}
		fn set_size(&mut self, _width: f32, _height: f32) {}
		fn set_frame(&mut self, _frame: Rect, _safe: (f32, f32)) {}
		fn next(&mut self) -> Option<Box<dyn Client>> {
			let leaves = std::mem::take(&mut self.leaves);
			leaves.then(|| choice(self.fullscreen)).flatten()
		}
		fn tick(&mut self) -> bool {
			false
		}
		fn draw(&self, _canvas: &Canvas) {}
		fn animating(&self) -> bool {
			false
		}
		fn ambient_only(&self) -> bool {
			false
		}
		fn release_memory(&mut self) {}
		fn mouse_moved(&mut self) {}
		fn pointer_moved(&mut self, _x: f32, _y: f32) -> bool {
			false
		}
		fn pointer_gone(&mut self) {}
		fn touched(&mut self, _x: f32, _y: f32) {}
		fn pressed(&mut self, _x: f32, _y: f32) {}
		fn released(&mut self, _x: f32, _y: f32) {}
		fn escape(&mut self) {
			self.leaves = true;
		}
		fn key(&mut self, _key: Key) -> bool {
			false
		}
		fn add_art(&mut self, bytes: Vec<u8>) -> Result<usize, String> {
			hears(format!("art {}", bytes.len()));
			Ok(1)
		}
		fn worker_ready(&mut self, on: bool) {
			hears(format!("worker {on}"));
		}
		fn set_hosted(&mut self) {
			hears("hosted");
		}
	}

	impl Entry for Fine {
		fn game(&self) -> &'static Game {
			static GAME: Game = Game {
				id: "fine",
				name: "Fine",
				line: "A game that opens.",
			};
			&GAME
		}
		fn theme(&self) -> &'static Theme {
			&FINE_LOOK
		}
		fn desktop_main(&self, _args: Vec<String>) -> Result<(), String> {
			Ok(())
		}
		fn desktop_open(&self, args: Vec<String>) -> Result<Box<dyn Client>, String> {
			HEARD.set(vec![format!("line {}", args.join(" "))]);
			Ok(Box::new(Screen {
				fullscreen: args.iter().any(|arg| arg == "--full"),
				leaves: false,
			}))
		}
		fn phone_open(
			&self,
			_files: &Path,
			shipped: &mut dyn FnMut() -> Result<PathBuf, String>,
		) -> Result<Box<dyn Client>, String> {
			hears(shipped()?.display().to_string());
			self.desktop_open(Vec::new())
		}
	}

	impl Entry for Broken {
		fn game(&self) -> &'static Game {
			static GAME: Game = Game {
				id: "broken",
				name: "Broken",
				line: "A game that never opens.",
			};
			&GAME
		}
		fn theme(&self) -> &'static Theme {
			&BROKEN_LOOK
		}
		fn desktop_main(&self, _args: Vec<String>) -> Result<(), String> {
			Err("no pack".into())
		}
		fn desktop_open(&self, _args: Vec<String>) -> Result<Box<dyn Client>, String> {
			// As a game that fails once its settings are applied.
			crate::sound::set_away_only(true);
			Err("no pack".into())
		}
		fn phone_open(
			&self,
			_files: &Path,
			shipped: &mut dyn FnMut() -> Result<PathBuf, String>,
		) -> Result<Box<dyn Client>, String> {
			shipped()?;
			Err("no pack".into())
		}
	}

	/// Picks the game at `place` as the arrows do, and gives what the host gets.
	fn pick(chooser: &mut dyn Client, place: usize) -> Option<Box<dyn Client>> {
		for _ in 0..=place {
			chooser.key(Key::Right);
		}
		chooser.key(Key::Confirm);
		// A frame says it opens, then it does.
		assert!(chooser.next().is_none());
		crate::shot_png(chooser, 1280, 900, (0.0, 0.0));
		chooser.next()
	}

	fn line(words: &str) -> Vec<String> {
		words.split_whitespace().map(str::to_string).collect()
	}

	#[test]
	fn a_game_goes_back_to_the_choice_and_leaves_nothing_of_its_own() {
		let _alone = crate::sound::tests::alone();
		offer(on_desktop(line("--deck a"), Some("fine")));
		assert!(several());
		let mut chooser = choice(false).expect("a choice");
		let mut game = pick(chooser.as_mut(), 0).expect("it opens");
		assert_eq!(theme::current().name, "Fine");
		assert_eq!(HEARD.with_borrow(Clone::clone), ["line --deck a"]);
		arbiter_x_kit::sound::set_level(30);
		game.escape();
		let mut chooser = game.next().expect("the choice again");
		assert_eq!(theme::current().name, MIDNIGHT_GOLD.name);
		assert_eq!(arbiter_x_kit::sound::level(), 100);
		// The one that fails: the choice stays, in its own look, and another still opens.
		assert!(pick(chooser.as_mut(), 1).is_none());
		assert_eq!(theme::current().name, MIDNIGHT_GOLD.name);
		assert!(crate::sound::heard(crate::sound::ASKED, true));
		assert!(pick(chooser.as_mut(), 1).is_none(), "asked again");
		chooser.key(Key::Left);
		chooser.key(Key::Confirm);
		crate::shot_png(chooser.as_mut(), 1280, 900, (0.0, 0.0));
		assert!(chooser.next().is_some());
	}

	#[test]
	fn the_line_of_a_named_game_is_its_own() {
		let mut others = on_desktop(line("--deck a"), Some("broken"))();
		assert!((others[0].1)().is_ok());
		assert_eq!(HEARD.with_borrow(Clone::clone), ["line "]);
		let mut anyone = on_desktop(line("7"), None)();
		assert!((anyone[0].1)().is_ok());
		assert_eq!(HEARD.with_borrow(Clone::clone), ["line 7"]);
	}

	#[test]
	fn the_window_stays_full_screen_from_the_choice_to_a_game_and_back() {
		let _alone = crate::sound::tests::alone();
		offer(on_desktop(Vec::new(), None));
		let mut chooser = choice(false).expect("a choice");
		chooser.toggle_fullscreen();
		let mut game = pick(chooser.as_mut(), 0).expect("it opens");
		assert!(game.fullscreen());
		game.escape();
		assert!(game.next().expect("the choice").fullscreen());
		// A game's own setting is its to say, unless the player just said otherwise.
		offer(on_desktop(line("--full"), None));
		let mut chooser = choice(false).expect("a choice");
		assert!(pick(chooser.as_mut(), 0).expect("it opens").fullscreen());
		let mut chooser = choice(true).expect("a choice");
		chooser.toggle_fullscreen();
		assert!(!pick(chooser.as_mut(), 0).expect("it opens").fullscreen());
	}

	#[test]
	fn one_game_has_no_choice_to_go_back_to() {
		let _alone = crate::sound::tests::alone();
		offer(|| on_desktop(Vec::new(), None)().drain(..1).collect());
		assert!(!several() && choice(false).is_none());
	}

	#[test]
	fn a_page_says_things_once_and_every_game_hears_them() {
		let _alone = crate::sound::tests::alone();
		offer(on_desktop(Vec::new(), None));
		told(|told| {
			told.worker = true;
			told.hosted = true;
			told.art.push(vec![0; 3]);
		});
		for _ in 0..2 {
			let mut chooser = choice(false).expect("a choice");
			pick(chooser.as_mut(), 0).expect("it opens");
			let heard = HEARD.with_borrow(Clone::clone);
			assert_eq!(heard, ["line ", "hosted", "worker true", "art 3"]);
		}
	}

	#[test]
	fn a_phones_files_are_asked_once_and_found_by_every_game() {
		let _alone = crate::sound::tests::alone();
		let asked = Rc::new(std::cell::Cell::new(0));
		let count = asked.clone();
		let mut chooser = phone(PathBuf::from("files"), move || {
			count.set(count.get() + 1);
			Ok(PathBuf::from("shipped"))
		})
		.expect("the choice");
		assert!(pick(chooser.as_mut(), 1).is_none());
		assert!(pick(chooser.as_mut(), 1).is_none());
		assert!(pick(chooser.as_mut(), 0).is_some());
		assert_eq!(asked.get(), 1);
	}
}
