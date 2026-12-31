//! The packs of a game, wherever they are. Two places are looked into in the same way: the
//! program's folder and the player's (beside their decks and settings, kept by updates). Each
//! has `packs/`, with a folder for each game (`packs/mygame/`); every pack there is found, whatever
//! its file is called, and so is one left directly in `packs/` or beside the program. A pack's
//! manifest says whose it is: a game asks for those of its ruleset, and never reads another's.
//!
//! A pack to install is a stranger's file: what it holds is checked and limited before anything
//! is written, and nothing is ever written or removed outside `packs/`.

use std::path::{Path, PathBuf};

use crate::{
	MANIFEST_BUILT, MANIFEST_FILE, Manifest, Origin, PACK_EXTENSION, PackKind, PackSource,
	pack_name, read_packs, split_packs,
};

/// The folder of packs, beside the program and in the player's folder.
pub const PACKS: &str = "packs";

/// What a pack to install may hold: its files, their bytes in all, and how many packs one file
/// or folder brings.
pub const MOST_FILES: usize = 50_000;
pub const MOST_BYTES: u64 = 4 << 30;
pub const MOST_PACKS: usize = 64;
/// How deep its folders go.
const MOST_DEPTH: usize = 8;
/// A manifest's bytes, and the letters of what it names.
const MANIFEST_BYTES: u64 = 1 << 20;
const MOST_LETTERS: usize = 120;

/// Where the packs of every game are for the player whose files are in `user_dir`.
pub fn user_packs(user_dir: &Path) -> PathBuf {
	user_dir.join(PACKS)
}

/// Where the packs of `game` (its ruleset) are installed.
pub fn game_packs(user_dir: &Path, game: &str) -> PathBuf {
	user_packs(user_dir).join(game)
}

/// Where packs are in a program's folder: each `*.axpak` in it, then its `packs/`.
pub fn beside(folder: &Path) -> Vec<PathBuf> {
	let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
	let mut places: Vec<PathBuf> = entries.map(|entry| entry.path()).collect();
	places.retain(|path| is_zip(path) && !hidden(path));
	places.sort();
	places.extend([folder.join(PACKS)].into_iter().filter(|dir| dir.is_dir()));
	places
}

// ==================
// MARK: What is there
// ==================

/// A pack known by its manifest: its files are not read.
#[derive(Debug, Clone)]
pub struct Known {
	/// Where it is, as [`PackSource::label`] says it.
	pub label: String,
	pub manifest: Manifest,
}

/// A file or a folder that holds packs.
#[derive(Debug, Clone)]
pub struct Item {
	pub path: PathBuf,
	pub packs: Vec<Known>,
	/// Why it, or a pack in it, cannot be used.
	pub trouble: Option<String>,
}

impl Item {
	/// What it holds, for a message: each pack's name and version.
	pub fn names(&self) -> String {
		let names = self.packs.iter().map(|pack| {
			let Manifest { name, version, .. } = &pack.manifest;
			format!("{name} {version}")
		});
		names.collect::<Vec<_>>().join(", ")
	}

	/// Whether every pack of it is in `other` too.
	fn within(&self, other: &[String]) -> bool {
		!self.packs.is_empty()
			&& (self.packs.iter()).all(|pack| other.contains(&pack_name(&pack.manifest)))
	}
}

/// The files and folders of packs at `place`: itself when it is a zip or a pack's folder, else
/// what is directly in it, folders first, and in the folders there that are no pack (a game's).
/// Only the manifests are read; a place that is not there holds nothing.
pub fn items(place: &Path) -> Vec<Item> {
	if place.is_file() || has_manifest(place) {
		return vec![item(place)];
	}
	let mut found = Vec::new();
	for path in inside(place) {
		if path.is_file() || has_manifest(&path) {
			found.push(item(&path));
		} else {
			found.extend(inside(&path).iter().map(|path| item(path)));
		}
	}
	found.retain(|item| !item.packs.is_empty() || item.trouble.is_some());
	found
}

/// The zips and the folders directly in `dir`, sorted.
fn inside(dir: &Path) -> Vec<PathBuf> {
	let Ok(entries) = std::fs::read_dir(dir) else {
		return Vec::new();
	};
	let mut inside: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
	inside.retain(|path| !hidden(path) && (path.is_dir() || is_zip(path)));
	// As the names of the files in them are sorted.
	inside.sort_by_cached_key(|path| {
		let zipped = path.is_file();
		(zipped, format!("{}/", path.display()))
	});
	inside
}

fn is_zip(path: &Path) -> bool {
	path.is_file() && path.extension().is_some_and(|ext| ext == PACK_EXTENSION)
}

/// What an install leaves for a moment, and what a system keeps for itself.
fn hidden(path: &Path) -> bool {
	(path.file_name()).is_none_or(|name| name.to_string_lossy().starts_with('.'))
}

fn has_manifest(dir: &Path) -> bool {
	[MANIFEST_BUILT, MANIFEST_FILE]
		.iter()
		.any(|name| dir.join(name).is_file())
}

fn item(path: &Path) -> Item {
	let mut item = Item {
		path: path.to_path_buf(),
		packs: Vec::new(),
		trouble: None,
	};
	let heads = if path.is_file() {
		zipped_heads(path)
	} else {
		folder_heads(path)
	};
	match heads {
		Ok(heads) => {
			for head in heads {
				match head.manifest() {
					Ok(manifest) => item.packs.push(Known {
						label: head.label,
						manifest,
					}),
					Err(error) => item.trouble = item.trouble.or(Some(error)),
				}
			}
		}
		Err(error) => item.trouble = Some(error),
	}
	item
}

/// The packs of a zip, with nothing but their manifests.
fn zipped_heads(path: &Path) -> Result<Vec<PackSource>, String> {
	let label = path.display().to_string();
	let file = std::fs::File::open(path).map_err(|error| format!("{label}: {error}"))?;
	heads_from(&label, std::io::BufReader::new(file))
}

/// The same from any seekable source (a browser's page has bytes).
pub fn heads_from(
	label: &str,
	source: impl std::io::Read + std::io::Seek,
) -> Result<Vec<PackSource>, String> {
	let at = |error: &dyn std::fmt::Display| format!("{label}: {error}");
	let mut archive = zip::ZipArchive::new(source).map_err(|error| at(&error))?;
	let mut files = crate::Files::new();
	for index in 0..archive.len() {
		let mut entry = archive.by_index(index).map_err(|error| at(&error))?;
		let name = entry.name().map_err(|error| at(&error))?.replace('\\', "/");
		if is_manifest(&name) {
			let text = crate::read_text(&mut entry, MANIFEST_BYTES)
				.map_err(|error| at(&format!("{name}: {error}")))?;
			files.insert(name, text);
		}
	}
	Ok(split_packs(label, files, |_| Origin::Memory))
}

fn is_manifest(name: &str) -> bool {
	let file = name.rsplit('/').next();
	file == Some(MANIFEST_BUILT) || file == Some(MANIFEST_FILE)
}

/// The packs of a folder, with nothing but their manifests: in it at any depth, and in the
/// zips directly in it.
fn folder_heads(dir: &Path) -> Result<Vec<PackSource>, String> {
	let (mut files, mut zips) = (crate::Files::new(), Vec::new());
	walk(dir, &mut |name, path| {
		if is_manifest(name) {
			let at = |error: std::io::Error| format!("{}: {error}", path.display());
			let mut file = std::fs::File::open(path).map_err(at)?;
			let text = crate::read_text(&mut file, MANIFEST_BYTES)
				.map_err(|error| format!("{}: {error}", path.display()))?;
			files.insert(name.to_string(), text);
		} else if !name.contains('/') && is_zip(path) {
			zips.push(path.to_path_buf());
		}
		Ok(())
	})?;
	let mut heads = split_packs(&dir.display().to_string(), files, |_| Origin::Memory);
	for zip in zips {
		heads.extend(zipped_heads(&zip)?);
	}
	Ok(heads)
}

/// Every file under `dir`, by its path in it. A link is refused: what it leads to is not the
/// pack's.
fn walk(dir: &Path, each: &mut dyn FnMut(&str, &Path) -> Result<(), String>) -> Result<(), String> {
	fn deeper(
		dir: &Path,
		(prefix, depth): (&str, usize),
		each: &mut dyn FnMut(&str, &Path) -> Result<(), String>,
	) -> Result<(), String> {
		let at = |error: &dyn std::fmt::Display| format!("{}: {error}", dir.display());
		if depth > MOST_DEPTH {
			return Err(at(&"folders in folders, too deep for a pack"));
		}
		for entry in std::fs::read_dir(dir).map_err(|error| at(&error))? {
			let entry = entry.map_err(|error| at(&error))?;
			let kind = entry.file_type().map_err(|error| at(&error))?;
			let (path, file) = (entry.path(), entry.file_name());
			let name = format!("{prefix}{}", file.to_string_lossy());
			if kind.is_symlink() {
				return Err(at(&format!("{name} is a link")));
			}
			if kind.is_dir() {
				deeper(&path, (&format!("{name}/"), depth + 1), each)?;
			} else {
				each(&name, &path)?;
			}
		}
		Ok(())
	}
	deeper(dir, ("", 0), each)
}

/// Whether a pack of `kind` for the game `ruleset` is at one of `places` (they come with the
/// program) or installed.
pub fn has(places: &[PathBuf], user_dir: Option<&Path>, ruleset: &str, kind: PackKind) -> bool {
	find(places, user_dir, ruleset, kind).is_some()
}

/// The file or folder of a game's pack of this kind: the installed one, else the one that comes
/// with the program.
pub fn find(
	places: &[PathBuf],
	user_dir: Option<&Path>,
	ruleset: &str,
	kind: PackKind,
) -> Option<PathBuf> {
	let installed = user_dir.map(user_packs);
	let mut places = installed.iter().chain(places);
	places.find_map(|place| {
		let holds = |item: &Item| {
			let mut packs = item.packs.iter().map(|pack| &pack.manifest);
			packs.any(|pack| pack.ruleset == ruleset && pack.kind == kind)
		};
		items(place).into_iter().find(holds).map(|item| item.path)
	})
}

// ==================
// MARK: A game's packs
// ==================

/// The packs of one game, read.
#[derive(Default)]
pub struct Shelf {
	/// Those that come with the program.
	pub shipped: Vec<PackSource>,
	/// The player's: one with the name (`id.kind`) of a shipped one takes its place.
	pub installed: Vec<PackSource>,
	/// Installed files that could not be read: the game opens without them.
	pub troubles: Vec<String>,
}

impl Shelf {
	/// The packs for the game `ruleset`: at `places`, which come with the program, then those
	/// installed in `user_dir`. Another game's are passed over by their manifests alone. A
	/// place that is not there holds none. Of two that come with the program under one name, the
	/// later is kept; when none of them reads, why not is an error.
	pub fn read(
		places: &[PathBuf],
		user_dir: Option<&Path>,
		ruleset: &str,
	) -> Result<Shelf, String> {
		let mut shelf = Shelf::default();
		for item in places.iter().flat_map(|place| items(place)) {
			shelf.troubles.extend(item.trouble.clone());
			match read_item(&item, ruleset) {
				Ok(packs) => shelf.shipped.extend(packs),
				Err(error) => shelf.troubles.push(error),
			}
		}
		if shelf.shipped.is_empty()
			&& let Some(error) = shelf.troubles.first()
		{
			return Err(error.clone());
		}
		shelf.shipped = each_once(std::mem::take(&mut shelf.shipped));
		for item in user_dir.iter().flat_map(|dir| items(&user_packs(dir))) {
			shelf.troubles.extend(item.trouble.clone());
			match read_item(&item, ruleset) {
				Ok(packs) => shelf.installed.extend(packs),
				Err(error) => shelf.troubles.push(error),
			}
		}
		Ok(shelf)
	}

	/// All of them, each name once: a later one takes the place of the one before.
	pub fn packs(self) -> Vec<PackSource> {
		each_once(self.shipped.into_iter().chain(self.installed))
	}
}

/// Packs, each name (`id.kind`) once: a later one takes the place of the one before.
fn each_once(packs: impl IntoIterator<Item = PackSource>) -> Vec<PackSource> {
	let mut all: Vec<(String, PackSource)> = Vec::new();
	for pack in packs {
		let Ok(manifest) = pack.manifest::<crate::Unread>() else {
			continue;
		};
		let name = pack_name(&manifest);
		match all.iter_mut().find(|(known, _)| *known == name) {
			Some((_, place)) => *place = pack,
			None => all.push((name, pack)),
		}
	}
	all.into_iter().map(|(_, pack)| pack).collect()
}

/// The packs of `item` for the game `ruleset`; its files are only read when it has some.
fn read_item(item: &Item, ruleset: &str) -> Result<Vec<PackSource>, String> {
	let ours = |manifest: &Manifest| manifest.ruleset == ruleset;
	if !item.packs.iter().any(|pack| ours(&pack.manifest)) {
		return Ok(Vec::new());
	}
	let mut packs = read_packs(&item.path)?;
	packs.retain(|pack| pack.manifest().is_ok_and(|manifest| ours(&manifest)));
	Ok(packs)
}

// ==================
// MARK: Install and remove
// ==================

/// Copies a pack file (`*.axpak`) or a pack folder into the player's `packs/`, in the folder of
/// its game (of the first, for a file with packs of several), once all of it is fit to be: whole, within the limits, and taken by its game (`takes`, asked with a ruleset and
/// its packs in the file: why not, else nothing). One of the same file name is replaced, and
/// so is an installed one whose packs are all in the new one. Returns what it holds, for a
/// message.
pub fn install(
	user_dir: &Path,
	source: &Path,
	takes: impl Fn(&str, &[PackSource]) -> Result<(), String>,
) -> Result<String, String> {
	let packs = check(source)?;
	let mut games: Vec<(String, Vec<PackSource>)> = Vec::new();
	let (mut names, mut said) = (Vec::new(), Vec::new());
	for pack in packs {
		let manifest: Manifest = pack.manifest()?;
		names.push(pack_name(&manifest));
		said.push(format!("{} {}", manifest.name, manifest.version));
		match games.iter_mut().find(|(game, _)| *game == manifest.ruleset) {
			Some((_, packs)) => packs.push(pack),
			None => games.push((manifest.ruleset, vec![pack])),
		}
	}
	for (game, packs) in &games {
		takes(game, packs).map_err(|error| unplaced(source, &error))?;
	}

	let known = items(&user_packs(user_dir));
	let Some((game, _)) = games.first() else {
		return Err(unplaced(source, "no pack in it"));
	};
	let placed = place(source, &game_packs(user_dir, game))?;
	for item in known {
		if item.path != placed && item.within(&names) {
			remove_any(&item.path)?;
		}
	}
	Ok(said.join(", "))
}

/// Copies a pack into the folder `root`, in the place of the one of its file name. Returns where
/// it is.
fn place(source: &Path, root: &Path) -> Result<PathBuf, String> {
	let at = |path: &Path, error: std::io::Error| format!("{}: {error}", path.display());
	std::fs::create_dir_all(root).map_err(|error| at(root, error))?;
	let target = root.join(file_name(source)?);
	if (target.canonicalize().ok()).is_some_and(|same| source.canonicalize().ok() == Some(same)) {
		return Err("already installed".into());
	}
	let beside = |end: &str| {
		let name = target.file_name().unwrap_or_default().to_string_lossy();
		root.join(format!(".{name}.{end}"))
	};
	let (new, old) = (beside("new"), beside("old"));
	remove_any(&new)?;
	remove_any(&old)?;
	if let Err(error) = copy_any(source, &new) {
		let _ = remove_any(&new);
		return Err(error);
	}
	// The one there stays until the new one is in its place.
	let replaced = target.exists();
	if replaced {
		std::fs::rename(&target, &old).map_err(|error| at(&target, error))?;
	}
	if let Err(error) = std::fs::rename(&new, &target) {
		if replaced {
			let _ = std::fs::rename(&old, &target);
		}
		let _ = remove_any(&new);
		return Err(at(&target, error));
	}
	remove_any(&old)?;
	Ok(target)
}

/// The packs in `source`, read whole, or why it is not to be installed.
fn check(source: &Path) -> Result<Vec<PackSource>, String> {
	let shown = file_name(source)?;
	let not = |error: &dyn std::fmt::Display| format!("{shown}: {error}");
	let too_large = || not(&"too large for a pack");
	let (mut count, mut bytes) = (0, 0_u64);
	let mut counts = |size: u64| {
		count += 1;
		bytes = bytes.saturating_add(size);
		if count > MOST_FILES || bytes > MOST_BYTES {
			return Err(too_large());
		}
		Ok(())
	};
	if source.is_dir() {
		walk(source, &mut |_, path| {
			let size = std::fs::metadata(path).map_err(|error| not(&error))?.len();
			counts(size)
		})?;
	} else {
		let file = std::fs::File::open(source).map_err(|error| not(&error))?;
		if file.metadata().map_err(|error| not(&error))?.len() > MOST_BYTES {
			return Err(too_large());
		}
		let mut archive = zip::ZipArchive::new(std::io::BufReader::new(file))
			.map_err(|error| not(&format!("not a pack ({error})")))?;
		if archive.len() > MOST_FILES {
			return Err(too_large());
		}
		for index in 0..archive.len() {
			let entry = archive.by_index_raw(index).map_err(|error| not(&error))?;
			let name = entry.name().map_err(|error| not(&error))?;
			if !stays_inside(&name) || entry.is_symlink() {
				return Err(not(&format!("{name:?} is not a file of a pack")));
			}
			counts(entry.size())?;
		}
	}
	let packs = read_packs(source).map_err(|error| unplaced(source, &error))?;
	if packs.is_empty() {
		return Err(not(&"no pack in it"));
	}
	if packs.len() > MOST_PACKS {
		return Err(not(&format!("{} packs in one file", packs.len())));
	}
	for pack in &packs {
		let manifest = pack.manifest::<crate::Unread>();
		let manifest = manifest.map_err(|error| unplaced(source, &error))?;
		let plain = |letter: char| letter.is_ascii_alphanumeric() || "-_.".contains(letter);
		for id in [&manifest.id, &manifest.ruleset] {
			// Its game's id names a folder: `..` would be the one above.
			let named = !id.is_empty() && !id.starts_with('.') && id.len() <= MOST_LETTERS;
			if !named || !id.chars().all(plain) {
				return Err(not(&format!("{id:?} is not the id of a pack")));
			}
		}
		for words in [&manifest.name, &manifest.version] {
			if words.chars().count() > MOST_LETTERS || words.chars().any(char::is_control) {
				return Err(not(&"its name is not one"));
			}
		}
	}
	Ok(packs)
}

/// What went wrong with `source`, without where the player keeps it.
fn unplaced(source: &Path, error: &str) -> String {
	let shown = source.file_name().unwrap_or_default().to_string_lossy();
	error.replace(&source.display().to_string(), &shown)
}

/// Whether a pack's file (a zip's entry, one a pack lists) is a place inside its folder: no
/// root, no drive, no way up.
pub(crate) fn stays_inside(name: &str) -> bool {
	let name = name.replace('\\', "/");
	let path = name.strip_suffix('/').unwrap_or(&name);
	!path.contains(':')
		&& !path.chars().any(char::is_control)
		&& (path.split('/')).all(|part| !matches!(part, "" | "." | ".."))
}

/// The name a pack is installed under: its own, a file's always with the extension the packs
/// are found by.
fn file_name(source: &Path) -> Result<String, String> {
	let name = source.file_name().and_then(std::ffi::OsStr::to_str);
	let name = name.map(|name| name.trim_start_matches('.'));
	let name = name.filter(|name| !name.is_empty());
	let name = name.ok_or_else(|| format!("{}: not a pack's file", source.display()))?;
	if source.is_dir() || is_zip(source) {
		return Ok(name.to_string());
	}
	let stem = Path::new(name).file_stem().unwrap_or_default();
	Ok(format!("{}.{PACK_EXTENSION}", stem.to_string_lossy()))
}

/// Deletes an installed file or folder; anything outside the player's `packs/` is refused.
pub fn remove(user_dir: &Path, item: &Path) -> Result<(), String> {
	let real = |path: &Path| path.canonicalize().ok();
	let is_it = |known: &Item| known.path == item || real(&known.path) == real(item);
	let named = item.file_name().is_some() && real(item).is_some();
	if !named || !items(&user_packs(user_dir)).iter().any(is_it) {
		return Err("only installed packs can be removed".into());
	}
	remove_any(item)
}

fn remove_any(path: &Path) -> Result<(), String> {
	let Ok(about) = std::fs::symlink_metadata(path) else {
		return Ok(());
	};
	// A link goes, never what it leads to.
	let result = if about.is_symlink() {
		std::fs::remove_file(path).or_else(|_| std::fs::remove_dir(path))
	} else if about.is_dir() {
		std::fs::remove_dir_all(path)
	} else {
		std::fs::remove_file(path)
	};
	result.map_err(|error| format!("{}: {error}", path.display()))
}

fn copy_any(from: &Path, to: &Path) -> Result<(), String> {
	let fail = |error: std::io::Error| format!("{}: {error}", from.display());
	if !from.is_dir() {
		return std::fs::copy(from, to).map(|_| ()).map_err(fail);
	}
	std::fs::create_dir_all(to).map_err(fail)?;
	walk(from, &mut |name, path| {
		let copy = to.join(name);
		if let Some(parent) = copy.parent() {
			std::fs::create_dir_all(parent).map_err(fail)?;
		}
		std::fs::copy(path, &copy).map(|_| ()).map_err(fail)
	})
}

// ==================
// MARK: Where a pack is
// ==================

/// The installed item (a `*.axpak` or a pack folder in `packs/`) a pack was read from,
/// given the label it was read with (`…/packs/mygame/name.axpak/inner`); none for a pack that came
/// with the program.
pub fn installed_item(user_dir: &Path, label: &str) -> Option<PathBuf> {
	let root = user_packs(user_dir);
	let label = Path::new(label);
	let rest = label.strip_prefix(&root).ok().or_else(|| {
		let canonical = root.canonicalize().ok()?;
		label.strip_prefix(canonical).ok()
	})?;
	let mut found = root;
	for part in rest.components() {
		found.push(part);
		if found.is_file() || has_manifest(&found) {
			return Some(found);
		}
	}
	None
}

/// The file a pack label names (`…/all.axpak/one.cards` -> `…/all.axpak`; a pack folder is its
/// own file), for showing it in the file manager.
pub fn file_of(label: &str) -> PathBuf {
	let mut path = tidy(Path::new(label));
	while !path.exists() {
		if !path.pop() {
			return tidy(Path::new(label));
		}
	}
	path
}

/// A path as people read it: `a/b/../c` -> `a/c`, without Windows' `\\?\` prefix.
pub fn tidy(path: &Path) -> PathBuf {
	use std::path::Component;
	let text = path.to_string_lossy();
	let path = match text.strip_prefix(r"\\?\") {
		Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
		_ => path.to_path_buf(),
	};
	let mut out = PathBuf::new();
	for component in path.components() {
		match component {
			Component::CurDir => {}
			Component::ParentDir
				if matches!(out.components().next_back(), Some(Component::Normal(_))) =>
			{
				out.pop();
			}
			other => out.push(other),
		}
	}
	out
}

#[cfg(all(test, feature = "yaml"))]
mod tests {
	use super::*;
	use std::io::Write;

	/// A folder of a test's own, gone at its end.
	struct Folder(PathBuf);

	impl Folder {
		fn new(name: &str) -> Folder {
			let name = format!("ax-installed-{name}-{}", std::process::id());
			let dir = std::env::temp_dir().join(name);
			let _ = std::fs::remove_dir_all(&dir);
			std::fs::create_dir_all(&dir).expect("a folder");
			Folder(dir)
		}

		fn at(&self, name: &str) -> PathBuf {
			self.0.join(name)
		}

		/// A pack folder `name`: its manifest and one file.
		fn pack(&self, name: &str, (id, kind, game): (&str, &str, &str), version: &str) -> PathBuf {
			let dir = self.at(name);
			std::fs::create_dir_all(dir.join("cards")).expect("a folder");
			let head = manifest(id, kind, game, version);
			std::fs::write(dir.join(MANIFEST_FILE), head).expect("written");
			std::fs::write(dir.join("cards/base.yaml"), "[]").expect("written");
			dir
		}

		/// A zip of these entries.
		fn zip(&self, name: &str, entries: &[(&str, &str)]) -> PathBuf {
			let path = self.at(name);
			let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).expect("a file"));
			for (name, text) in entries {
				let options = zip::write::SimpleFileOptions::default();
				zip.start_file(*name, options).expect("an entry");
				zip.write_all(text.as_bytes()).expect("written");
			}
			zip.finish().expect("a zip");
			path
		}
	}

	impl std::ops::Drop for Folder {
		fn drop(&mut self) {
			let _ = std::fs::remove_dir_all(&self.0);
		}
	}

	fn manifest(id: &str, kind: &str, game: &str, version: &str) -> String {
		format!(
			"format: 3\nkind: {kind}\nid: {id}\nname: Pack {id}\nversion: {version}\nruleset: {game}\n"
		)
	}

	fn json(id: &str, game: &str, format: u32) -> String {
		format!(
			r#"{{"format": {format}, "kind": "cards", "id": "{id}", "name": "Pack", "version": "1", "ruleset": "{game}"}}"#
		)
	}

	fn anyone(_: &str, _: &[PackSource]) -> Result<(), String> {
		Ok(())
	}

	fn ids(packs: &[PackSource]) -> Vec<String> {
		let heads = packs.iter().map(|pack| pack.manifest().expect("a head"));
		heads.map(|head: Manifest| head.id).collect()
	}

	/// Nothing is there for the player: no file in any folder of `packs/`, and none beside it.
	fn untouched(user: &Path) -> bool {
		let mut files = 0;
		let _ = walk(user, &mut |_, _| {
			files += 1;
			Ok(())
		});
		files == 0
	}

	#[test]
	fn a_game_reads_its_packs_and_never_anothers() {
		let folder = Folder::new("two-games");
		let user = folder.at("user");
		let one = folder.pack("one", ("one", "cards", "first"), "1");
		install(&user, &one, anyone).expect("installed");
		install(
			&user,
			&folder.pack("two", ("two", "cards", "second"), "1"),
			anyone,
		)
		.expect("installed");
		// What the second game cannot read in its own pack is no trouble of the first, and
		// neither is a file that is no pack at all.
		let theirs = game_packs(&user, "second").join("two/cards/broken.yaml");
		std::fs::write(theirs, [0xff, 0xfe]).expect("written");
		std::fs::write(user_packs(&user).join("junk.axpak"), "junk").expect("written");
		let shelf = Shelf::read(&[], Some(&user), "first").expect("read");
		assert_eq!(ids(&shelf.installed), ["one"]);
		assert_eq!(shelf.troubles.len(), 1, "the junk: {:?}", shelf.troubles);
		let shelf = Shelf::read(&[], Some(&user), "second").expect("read");
		assert!(shelf.installed.is_empty() && shelf.troubles.len() == 2);

		assert!(has(&[], Some(&user), "first", PackKind::Cards));
		assert!(!has(&[], Some(&user), "first", PackKind::Decks));
		assert!(!has(&[], Some(&user), "third", PackKind::Cards));
		assert!(has(&[one], None, "first", PackKind::Cards));
	}

	#[test]
	fn an_installed_pack_takes_the_place_of_the_one_of_its_name() {
		let folder = Folder::new("replaces");
		let user = folder.at("user");
		let shipped = folder.at("shipped");
		folder.pack("shipped/base", ("base", "cards", "game"), "1");
		folder.pack("shipped/more", ("more", "decks", "game"), "1");
		install(
			&user,
			&folder.pack("new", ("base", "cards", "game"), "2"),
			anyone,
		)
		.expect("installed");
		let shelf = Shelf::read(&[shipped], Some(&user), "game").expect("read");
		assert_eq!((shelf.shipped.len(), shelf.installed.len()), (2, 1));
		let packs = shelf.packs();
		assert_eq!(ids(&packs), ["base", "more"]);
		let head: Manifest = packs[0].manifest().expect("a head");
		assert_eq!(head.version, "2");

		// The same pack under another file name: the older file goes, the others stay.
		folder.pack("other", ("other", "cards", "game"), "1");
		install(&user, &folder.at("other"), anyone).expect("installed");
		install(
			&user,
			&folder.pack("newer", ("base", "cards", "game"), "3"),
			anyone,
		)
		.expect("installed");
		let names: Vec<_> = (items(&user_packs(&user)).iter())
			.map(|item| item.path.file_name().expect("a name").to_owned())
			.collect();
		assert_eq!(names, ["newer", "other"]);
	}

	#[test]
	fn what_is_not_fit_to_install_is_refused_and_nothing_is_written() {
		let folder = Folder::new("refused");
		let user = folder.at("user");
		let good = json("good", "game", 3);
		let head = ("manifest.json", good.as_str());
		let newer = json("good", "game", 99);
		let named = json("../good", "game", 3);
		let above = json("good", "..", 3);
		let twice: Vec<(String, String)> = (0..=MOST_PACKS)
			.map(|count| (format!("{count}/manifest.json"), json("good", "game", 3)))
			.collect();
		let twice: Vec<(&str, &str)> = (twice.iter())
			.map(|(name, text)| (name.as_str(), text.as_str()))
			.collect();
		let junk = folder.at("junk.axpak");
		std::fs::write(&junk, "not a zip").expect("written");
		for (source, why) in [
			(junk, "not a pack"),
			(folder.at("missing.axpak"), "missing.axpak"),
			(folder.zip("empty.axpak", &[("a.txt", "")]), "no pack"),
			(
				folder.zip("newer.axpak", &[("manifest.json", &newer)]),
				"newer",
			),
			(
				folder.zip("up.axpak", &[head, ("../out.txt", "x")]),
				"../out.txt",
			),
			(folder.zip("root.axpak", &[head, ("/out.txt", "x")]), "/out"),
			(
				folder.zip("drive.axpak", &[head, ("C:/out.txt", "x")]),
				"C:/",
			),
			(
				folder.zip("back.axpak", &[head, ("a\\..\\..\\out.txt", "x")]),
				"out.txt",
			),
			(
				folder.zip("id.axpak", &[("manifest.json", &named)]),
				"../good",
			),
			(
				folder.zip("above.axpak", &[("manifest.json", &above)]),
				"\"..\"",
			),
			(
				folder.zip("broken.axpak", &[("manifest.json", "{")]),
				"manifest.json",
			),
			(folder.zip("many.axpak", &twice), "packs in one file"),
		] {
			let error = install(&user, &source, anyone).expect_err(why);
			assert!(error.contains(why), "{error}");
			let place = folder.0.display().to_string();
			assert!(!error.contains(&place), "{error}");
			assert!(untouched(&user), "{why}");
		}
		// Its game has the last word.
		let fit = folder.zip("fit.axpak", &[head]);
		let unknown = |game: &str, _: &[PackSource]| Err(format!("nobody plays {game}"));
		let error = install(&user, &fit, unknown).expect_err("refused");
		assert_eq!(error, "nobody plays game");
		assert!(untouched(&user));
		assert_eq!(install(&user, &fit, anyone).as_deref(), Ok("Pack 1"));
	}

	#[test]
	fn packs_are_found_beside_the_program_and_in_the_folder_of_their_game() {
		let folder = Folder::new("places");
		std::fs::create_dir_all(folder.at("packs/game")).expect("a folder");
		let head = |id: &str| json(id, "game", 3);
		folder.zip("beside.axpak", &[("manifest.json", &head("beside"))]);
		folder.zip("packs/loose.axpak", &[("manifest.json", &head("loose"))]);
		folder.zip("packs/game/own.axpak", &[("manifest.json", &head("own"))]);
		// What is not zipped is a pack as well, and so is a file of several, unzipped.
		folder.pack("packs/plain.cards", ("plain", "cards", "game"), "1");
		folder.pack("packs/game/more.cards", ("more", "cards", "game"), "1");
		folder.pack("packs/game/some.decks", ("some", "decks", "game"), "1");
		folder.pack("packs/game/art.arts", ("art", "arts", "game"), "1");
		folder.pack(
			"packs/game/all/bots.knowledges",
			("bots", "knowledges", "game"),
			"1",
		);
		// A folder beside the program is none of these places.
		folder.pack("elsewhere", ("elsewhere", "cards", "game"), "1");

		let mut found = ids(&Shelf::read(&beside(&folder.0), None, "game")
			.expect("read")
			.shipped);
		found.sort();
		let all = [
			"art", "beside", "bots", "loose", "more", "own", "plain", "some",
		];
		assert_eq!(found, all);
		assert!(beside(&folder.at("nowhere")).is_empty());
		assert!(has(&beside(&folder.0), None, "game", PackKind::Knowledges));
	}

	#[test]
	fn a_broken_file_beside_the_program_leaves_the_others() {
		let folder = Folder::new("half");
		std::fs::write(folder.at("broken.axpak"), "junk").expect("written");
		let read = || Shelf::read(&beside(&folder.0), None, "game");
		assert!(read().is_err(), "nothing else to play with");
		folder.zip("good.axpak", &[("manifest.json", &json("good", "game", 3))]);
		let shelf = read().expect("the good one");
		assert_eq!(ids(&shelf.shipped), ["good"]);
		assert_eq!(shelf.troubles.len(), 1, "{:?}", shelf.troubles);
	}

	#[test]
	fn a_file_for_several_games_is_installed_once() {
		let folder = Folder::new("several");
		let user = folder.at("user");
		let (one, two) = (json("one", "first", 3), json("two", "second", 3));
		let both = [("one/manifest.json", &*one), ("two/manifest.json", &*two)];
		install(&user, &folder.zip("both.axpak", &both), anyone).expect("installed");
		assert!(has(&[], Some(&user), "first", PackKind::Cards));
		assert!(has(&[], Some(&user), "second", PackKind::Cards));
		let there = items(&user_packs(&user));
		assert_eq!(there.len(), 1);
		remove(&user, &there[0].path).expect("removed");
		assert!(untouched(&user));
	}

	#[test]
	fn a_text_past_the_limit_is_refused() {
		let mut long = std::io::repeat(b'a');
		assert!(crate::read_text(&mut long, 1000).is_err());
		let mut short = &b"abc"[..];
		assert_eq!(crate::read_text(&mut short, 3).as_deref(), Ok("abc"));
	}

	#[test]
	fn a_file_with_another_extension_is_found_once_installed() {
		let folder = Folder::new("renamed");
		let user = folder.at("user");
		let head = json("good", "game", 3);
		let zip = folder.zip("pack.zip", &[("manifest.json", &head)]);
		install(&user, &zip, anyone).expect("installed");
		assert!(has(&[], Some(&user), "game", PackKind::Cards));
		assert!(game_packs(&user, "game").join("pack.axpak").exists());
	}

	#[test]
	fn only_what_is_installed_is_removed() {
		let folder = Folder::new("removed");
		let user = folder.at("user");
		let shipped = folder.pack("base", ("base", "cards", "game"), "1");
		install(&user, &shipped, anyone).expect("installed");
		let installed = game_packs(&user, "game").join("base");
		let again = install(&user, &installed, anyone);
		assert_eq!(again.expect_err("itself"), "already installed");
		for other in [
			shipped.clone(),
			user.clone(),
			user_packs(&user),
			game_packs(&user, "game"),
			user_packs(&user).join(".."),
			installed.join("cards"),
		] {
			assert!(remove(&user, &other).is_err(), "{}", other.display());
		}
		assert!(shipped.join(MANIFEST_FILE).exists());
		let label = installed.join("cards").display().to_string();
		assert_eq!(installed_item(&user, &label), Some(installed.clone()));
		assert_eq!(installed_item(&user, &shipped.display().to_string()), None);
		remove(&user, &installed).expect("removed");
		assert!(untouched(&user));
	}

	#[test]
	fn the_file_of_a_label_is_the_one_on_disk() {
		let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
		let label = format!("{}/inner/pack", here.display());
		assert_eq!(file_of(&label), here);
		let roundabout = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/../Cargo.toml");
		assert_eq!(file_of(&roundabout.display().to_string()), here);
		#[cfg(windows)]
		assert_eq!(
			tidy(Path::new(r"\\?\C:\a\b\..\c")),
			PathBuf::from(r"C:\a\c")
		);
	}
}
