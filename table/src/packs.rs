//! The packs of the program's games: which game can be played, what is installed for each, and
//! a pack file installed for whichever game it is for. Where they are kept and what makes one
//! fit is `arbiter_x_pack::installed`; what its files mean is the game's to say (`Entry::reads`).

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use arbiter_x_pack::installed::{self, Item};
use arbiter_x_pack::{Manifest, PackKind, pack_name};

pub use arbiter_x_pack::PackSource;
pub use arbiter_x_pack::installed::{
	file_of, find, game_packs, has, installed_item, remove, tidy, user_packs,
};

use crate::games::{Entry, entries};

/// The base pack of a game: the one it cannot be played without. Any other pack for the same
/// `ruleset` (decks, pictures, what bots know) is an extra that needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Needs {
	pub ruleset: &'static str,
	pub kind: PackKind,
}

/// Whether this system gives a file to install: a dialog, or a file dropped on the window.
pub const INSTALLS: bool = cfg!(not(any(
	target_arch = "wasm32",
	target_os = "android",
	target_os = "ios"
)));

thread_local! {
	/// Where a phone put the program's own files.
	static SHIPPED: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
	/// The player's folder of a test.
	#[cfg(test)]
	pub(crate) static FOLDER: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// The player's folder, where the installed packs are.
pub(crate) fn folder() -> Option<PathBuf> {
	#[cfg(test)]
	return FOLDER.with_borrow(Clone::clone);
	#[cfg(not(test))]
	crate::user_dir()
}

/// A phone's files are in `folder`, from now on.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) fn set_shipped(folder: PathBuf) {
	SHIPPED.set(Some(folder));
}

/// Where packs are that come with the program, of every game: each `*.axpak` beside it, then its
/// `packs/` (in a macOS app, those of its Resources too; on a phone, where the app put its files).
pub fn beside_program() -> Vec<PathBuf> {
	let folders = match SHIPPED.with_borrow(Clone::clone) {
		Some(folder) => vec![folder],
		None => crate::program_folders(),
	};
	(folders.iter())
		.flat_map(|folder| installed::beside(folder))
		.collect()
}

/// `folder` of the checkout this program was built from, when it runs from there: a game's own
/// data, for a program cargo runs. Anywhere else none, so that a game without its packs is not
/// offered.
pub fn in_checkout(folder: &Path) -> Option<PathBuf> {
	let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent()?;
	let root = root.canonicalize().ok()?;
	let program = std::env::current_exe().ok()?.canonicalize().ok()?;
	(program.starts_with(root) && folder.is_dir()).then(|| folder.to_path_buf())
}

/// Where the packs that come with the program are for this game.
fn places(entry: &dyn Entry) -> Vec<PathBuf> {
	entry.shipped()
}

/// Whether the game can be played: it needs no pack, or its base pack is here.
pub(crate) fn offered(entry: &dyn Entry) -> bool {
	let has = |needs: Needs| {
		installed::has(
			&places(entry),
			folder().as_deref(),
			needs.ruleset,
			needs.kind,
		)
	};
	entry.needs().is_none_or(has)
}

/// Why a game that needs a pack it has not does not open.
pub(crate) fn missing(entry: &dyn Entry) -> String {
	let name = entry.game().name;
	format!(
		"{name} needs its base pack, which is neither beside the program nor installed; \
		 `--game choose` opens the screen that installs one"
	)
}

/// The game a pack for `ruleset` is for.
fn player_of(ruleset: &str) -> Option<&'static dyn Entry> {
	let plays = |entry: &&dyn Entry| {
		entry.needs().map_or(entry.game().id, |needs| needs.ruleset) == ruleset
	};
	entries().iter().copied().find(plays)
}

/// Installs a pack file (`*.axpak`) or a pack folder in the player's folder, for the game it
/// says it is for. A file that is no pack, or for no game here, or that its game cannot read, is
/// refused and nothing is written. Returns what it holds, for a message.
pub fn install(user_dir: &Path, source: &Path) -> Result<String, String> {
	installed::install(user_dir, source, |ruleset, packs| {
		let entry = player_of(ruleset)
			.ok_or_else(|| format!("made for `{ruleset}`, a game this program does not have"))?;
		entry.reads(packs)
	})
}

// ==================
// MARK: What is installed
// ==================

/// The packs of a game, for a list.
pub(crate) struct Group {
	pub title: &'static str,
	pub rows: Vec<Row>,
}

/// A pack of the list.
pub(crate) struct Row {
	pub name: String,
	pub about: String,
	/// The base pack is not here: the pack is of no use yet, or cannot be read.
	pub trouble: bool,
	/// The installed file or folder it came in, and what removing it says.
	pub remove: Option<(PathBuf, String)>,
}

/// Every pack of every game, those beside the program and the installed ones, then the
/// installed files no game here can use.
pub(crate) fn listed() -> Vec<Group> {
	let user = folder().map(|dir| user_packs(&dir));
	let mine: Vec<Item> = user.iter().flat_map(|dir| installed::items(dir)).collect();
	let mut groups: Vec<Group> = (entries().iter())
		.filter(|entry| entry.needs().is_some())
		.map(|entry| group(*entry, &mine))
		.collect();
	let mut others = Vec::new();
	for item in &mine {
		let remove = (item.path.clone(), format!("Removes {}.", file_shown(item)));
		if let Some(trouble) = &item.trouble {
			others.push(Row {
				name: file_shown(item),
				about: format!("Not read: {trouble}"),
				trouble: true,
				remove: Some(remove.clone()),
			});
		}
		for pack in &item.packs {
			let manifest = &pack.manifest;
			if player_of(&manifest.ruleset).is_none() {
				others.push(Row {
					name: titled(manifest),
					about: format!("For `{}`, a game not in this program", manifest.ruleset),
					trouble: true,
					remove: Some(remove.clone()),
				});
			}
		}
	}
	if !others.is_empty() {
		let title = "Not used";
		groups.push(Group {
			title,
			rows: others,
		});
	}
	groups
}

fn group(entry: &dyn Entry, mine: &[Item]) -> Group {
	let game = entry.game();
	let needs = entry.needs();
	let ours = |manifest: &Manifest| {
		player_of(&manifest.ruleset).is_some_and(|player| player.game().id == game.id)
	};
	let is_base = |manifest: &Manifest| {
		needs.is_some_and(|needs| needs.kind == manifest.kind && needs.ruleset == manifest.ruleset)
	};
	let art = entry.art_file().map(crate::locate);
	let shipped: Vec<Item> = (places(entry).iter().chain(&art))
		.flat_map(|place| installed::items(place))
		.collect();
	let of = |items: &[Item]| -> Vec<(PathBuf, String, Manifest)> {
		let packs = items.iter().flat_map(|item| {
			(item.packs.iter()).map(|pack| (item.path.clone(), item.names(), pack.manifest.clone()))
		});
		packs.filter(|(_, _, manifest)| ours(manifest)).collect()
	};
	let (shipped, mine) = (of(&shipped), of(mine));
	let bases = |packs: &[(PathBuf, String, Manifest)], but: Option<&Path>| {
		(packs.iter())
			.filter(|(path, _, manifest)| is_base(manifest) && Some(path.as_path()) != but)
			.count()
	};
	// With several card lists, any one of them is enough.
	let all_bases = bases(&shipped, None) + bases(&mine, None);
	let has_base = all_bases > 0;

	let mut rows: Vec<(bool, Row)> = Vec::new();
	let about = |manifest: &Manifest, whence: &str| {
		let mut parts = vec![kind_shown(manifest.kind).to_string()];
		if is_base(manifest) && all_bases == 1 {
			parts.push("Required".into());
		}
		parts.push(whence.into());
		if !has_base {
			parts.push(format!("needs the base pack of {}", game.name));
		}
		parts.join(" · ")
	};
	for (_, _, manifest) in &shipped {
		// One of its name was installed: that one is used.
		let name = pack_name(manifest);
		if (mine.iter()).any(|(_, _, other)| pack_name(other) == name) {
			continue;
		}
		let row = Row {
			name: titled(manifest),
			about: about(manifest, "Comes with AxTable"),
			trouble: !has_base,
			remove: None,
		};
		rows.push((is_base(manifest), row));
	}
	for (path, names, manifest) in &mine {
		let mut warning = format!("Removes {names}.");
		if is_base(manifest) {
			if bases(&shipped, None) + bases(&mine, Some(path)) == 0 {
				warning = format!(
					"{warning} {} is not offered any more until its base pack is installed again.",
					game.name
				);
			} else {
				warning.push_str(" The one that comes with AxTable is used again.");
			}
		}
		let row = Row {
			name: titled(manifest),
			about: about(manifest, "Installed"),
			trouble: !has_base,
			remove: Some((path.clone(), warning)),
		};
		rows.push((is_base(manifest), row));
	}
	rows.sort_by_key(|(base, _)| !base);
	Group {
		title: game.name,
		rows: rows.into_iter().map(|(_, row)| row).collect(),
	}
}

fn titled(manifest: &Manifest) -> String {
	format!("{}  {}", manifest.name, manifest.version)
}

fn file_shown(item: &Item) -> String {
	let name = item.path.file_name().unwrap_or_default();
	name.to_string_lossy().into_owned()
}

fn kind_shown(kind: PackKind) -> &'static str {
	match kind {
		PackKind::Cards => "Cards",
		PackKind::Decks => "Decks",
		PackKind::Arts => "Pictures",
		PackKind::Knowledges => "What bots know",
	}
}

// ==================
// MARK: The system's windows
// ==================

/// Shows a file in the system's file manager, selected where the system can.
pub fn show(path: &Path) -> Result<(), String> {
	#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
	{
		let mut command = if cfg!(target_os = "macos") {
			let mut command = std::process::Command::new("open");
			command.arg("-R").arg(path);
			command
		} else if cfg!(windows) {
			let mut command = std::process::Command::new("explorer");
			command.arg(format!("/select,{}", path.display()));
			command
		} else {
			let mut command = std::process::Command::new("xdg-open");
			command.arg(path.parent().unwrap_or(path));
			command
		};
		command
			.spawn()
			.map(|_| ())
			.map_err(|error| error.to_string())
	}
	#[cfg(any(target_arch = "wasm32", target_os = "android", target_os = "ios"))]
	{
		let _ = path;
		Err("no file manager here".into())
	}
}

/// Files picked in the system's file dialog, handed over from its thread.
#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
pub mod picked {
	use std::path::{Path, PathBuf};
	use std::sync::Mutex;

	use sdl3::dialog::{DialogFileFilter, show_open_file_dialog};

	static PICKED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

	/// Opens the system's file dialog for pack files; what is chosen comes later (`take`).
	pub fn ask() -> Result<(), String> {
		let filters = [
			DialogFileFilter {
				name: "AxTable packs",
				pattern: "axpak",
			},
			DialogFileFilter {
				name: "All files",
				pattern: "*",
			},
		];
		show_open_file_dialog(
			&filters,
			None::<&Path>,
			true,
			None,
			Box::new(|result, _| {
				if let Ok(paths) = result
					&& let Ok(mut picked) = PICKED.lock()
				{
					picked.extend(paths);
				}
			}),
		)
		.map_err(|error| error.to_string())
	}

	/// The files chosen since the last call.
	pub fn take() -> Vec<PathBuf> {
		PICKED
			.lock()
			.map(|mut picked| std::mem::take(&mut *picked))
			.unwrap_or_default()
	}
}
