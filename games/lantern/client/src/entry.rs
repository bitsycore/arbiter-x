//! How each host opens the game.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arbiter_x_kernel_lantern::LanternDuel;
use arbiter_x_kernel_lantern::cards::RULESET;
use arbiter_x_kit::theme::Theme;
use arbiter_x_pack::PackKind;
use arbiter_x_play_lantern::{Library, Start};
use arbiter_x_table::client::Client;
use arbiter_x_table::games::{Entry, Game};
use arbiter_x_table::packs::{self, Needs, PackSource};

use crate::table::Table;
use crate::theme::FIRESIDE;

#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
pub(crate) mod line;

/// Lantern Duel for a program's list of games (`arbiter_x_table::games!`).
pub const ENTRY: Duel = Duel;

pub struct Duel;

/// The pack shipped beside the program.
const PACK: &str = "lantern.axpak";
/// The level a new player finds chosen.
pub(crate) const LEVEL: usize = 0;

static GAME: Game = Game {
	id: RULESET,
	name: "Lantern Duel",
	line: "A small card game by lamplight, against a bot or someone else.",
};

/// The packs that come with the program, and this crate's own data in a program run where it
/// was built.
fn shipped() -> Vec<PathBuf> {
	let mut places = packs::beside_program();
	if !packs::has(&places, None, RULESET, PackKind::Cards) {
		places.extend(packs::in_checkout(&LanternDuel::packs_here()));
	}
	places
}

/// The library, its troubles noted.
fn noted(library: Library) -> Arc<Library> {
	for trouble in &library.troubles {
		arbiter_x_table::note(trouble);
	}
	Arc::new(library)
}

impl Entry for Duel {
	fn game(&self) -> &'static Game {
		&GAME
	}

	fn theme(&self) -> &'static Theme {
		&FIRESIDE
	}

	fn pack_file(&self) -> Option<&'static str> {
		Some(PACK)
	}

	fn needs(&self) -> Option<Needs> {
		Some(Needs {
			ruleset: RULESET,
			kind: PackKind::Cards,
		})
	}

	fn shipped(&self) -> Vec<PathBuf> {
		shipped()
	}

	fn reads(&self, packs: &[PackSource]) -> Result<(), String> {
		Library::check(packs)
	}

	fn kernel(&self) -> arbiter_x_table::about::Library {
		arbiter_x_kernel_lantern::version_info()
	}

	fn libraries(&self) -> Vec<arbiter_x_table::about::Library> {
		vec![
			crate::version_info(),
			arbiter_x_kernel_lantern::version_info(),
			arbiter_x_play_lantern::version_info(),
			arbiter_x_kit_card::version_info(),
		]
	}

	#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
	fn desktop_main(&self, mut args: Vec<String>) -> Result<(), String> {
		let shot = arbiter_x_table::shot::take(&mut args)?;
		let line::Line { mut table, after } = line::read(args, shot.as_ref())?;
		let Some(shot) = shot else {
			return arbiter_x_table::desktop::run_window(true, move || {
				Ok(Box::new(table) as Box<dyn Client>)
			});
		};
		table.still = true;
		if let Some(answers) = after {
			table.play_alone(answers);
		}
		shot.write(&mut table)
	}

	#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
	fn desktop_open(&self, args: Vec<String>) -> Result<Box<dyn Client>, String> {
		Ok(Box::new(line::read(args, None)?.table))
	}

	#[cfg(not(target_arch = "wasm32"))]
	fn phone_open(
		&self,
		files: &Path,
		_shipped: &mut dyn FnMut() -> Result<PathBuf, String>,
	) -> Result<Box<dyn Client>, String> {
		let start = Start {
			level: LEVEL,
			seed: arbiter_x_table::platform::entropy(),
		};
		let library = Library::open(&shipped(), Some(files))?;
		let mut table = Table::new(noted(library), start);
		table.keeps(files);
		Ok(Box::new(table))
	}

	#[cfg(target_arch = "wasm32")]
	fn web_open(&self, pack: Vec<u8>, seed: u32) -> Result<Box<dyn Client>, String> {
		let start = Start {
			level: LEVEL,
			seed: u64::from(seed),
		};
		let mut table = Table::new(noted(Library::read_bytes(PACK, pack)?), start);
		// The player's files are the page's own, by their paths (`arbiter_x_play::files`).
		table.keeps(Path::new(""));
		Ok(Box::new(table))
	}

	#[cfg(target_arch = "wasm32")]
	fn thinks_apart(&self) -> bool {
		true
	}

	#[cfg(target_arch = "wasm32")]
	fn web_worker(&self, pack: Vec<u8>) -> Result<arbiter_x_table::games::Thinker, String> {
		let library = Library::read_bytes(PACK, pack)?;
		Ok(Box::new(arbiter_x_play_lantern::session::brain(&library)))
	}
}
