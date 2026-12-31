//! Packs: a game's data as files, separate from its rules. The container every game shares.
//!
//! A pack is a folder with a `manifest.yaml` (format, kind, id, name, version, the game it is
//! for) and its files: cards, deck lists, card art, what bots know. A `*.axpak` file is the
//! same zipped: one pack at its root, or several in a folder each. Packs add up, like folders
//! filling one resource folder: loading a folder loads every pack in it (pack folders and
//! zips).
//!
//! Two forms. A pack folder is the source: YAML, written and read by people and by the tools
//! (the `yaml` feature). A zipped pack is built: `zip_packs` writes each YAML file as JSON
//! (`manifest.json`, `cards/base.json`), the same content in the form a program reads fastest
//! with what it already has. A program built without the `yaml` feature (the client that is
//! given away) reads built packs only, and holds no YAML reader.
//!
//! The pictures of a game's cards are a pack of their own ([`art`]), read one at a time.
//!
//! Where a game's packs are, those that come with a program and those a player installs and
//! removes: [`installed`].
//!
//! This crate reads and writes the container: where the packs of a place are, their text
//! files, their manifests, zipping. What the files of a kind mean (a card, a deck list) is
//! each game's to read.

pub mod art;
pub mod installed;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// Pack format this engine reads.
pub const PACK_FORMAT: u32 = 3;

/// File extension of zipped packs.
pub const PACK_EXTENSION: &str = "axpak";

/// The file that makes a folder a pack, as written by hand or by the tools.
pub const MANIFEST_FILE: &str = "manifest.yaml";

/// The same file in a built pack.
pub const MANIFEST_BUILT: &str = "manifest.json";

/// What a program that reads built packs only says of a YAML file.
#[cfg(not(feature = "yaml"))]
const NOT_BUILT: &str = "this pack is not built: zip it with its game's tool";

/// Reads one of a pack's files, by its name: built (`.json`), or YAML where this program
/// reads it.
pub fn read<T: DeserializeOwned>(name: &str, text: &str) -> Result<T, String> {
	if name.ends_with(".json") {
		return serde_json::from_str(text).map_err(|error| error.to_string());
	}
	#[cfg(feature = "yaml")]
	return serde_norway::from_str(text).map_err(|error| error.to_string());
	#[cfg(not(feature = "yaml"))]
	Err(NOT_BUILT.to_string())
}

/// The name of a pack's file without its form (`cards/base` for `cards/base.yaml` and
/// `cards/base.json`), if it is one a program reads as data.
pub fn data_stem(name: &str) -> Option<&str> {
	name.strip_suffix(".yaml")
		.or_else(|| name.strip_suffix(".json"))
}

/// A YAML file's name and text as a built pack holds them.
#[cfg(feature = "yaml")]
pub fn built(name: &str, text: &str) -> Result<(String, String), String> {
	let at = |error: &dyn std::fmt::Display| format!("{name}: {error}");
	let stem = name
		.strip_suffix(".yaml")
		.ok_or_else(|| at(&"not a YAML file"))?;
	let value: serde_norway::Value = serde_norway::from_str(text).map_err(|error| at(&error))?;
	let text = serde_json::to_string(&value).map_err(|error| at(&error))?;
	Ok((format!("{stem}.json"), text))
}

/// What a pack file holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackKind {
	/// Cards: characteristics, printed text, behavior and status.
	Cards,
	/// Deck lists for cards of other packs (`uses`).
	Decks,
	/// Card images for the graphical client (`index.yaml` and image files); the engine only
	/// lists it.
	Arts,
	/// What bots know beyond the rules (`usage/<kind>.yaml`, say: how often the decks of a kind
	/// play each card), about cards of other packs (`uses`).
	Knowledges,
}

/// A manifest's `requires` when nobody reads it (listing packs, zipping them): anything there
/// is accepted and dropped.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Unread;

impl Serialize for Unread {
	fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
		serializer.serialize_unit()
	}
}

impl<'de> Deserialize<'de> for Unread {
	fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Unread, D::Error> {
		serde::de::IgnoredAny::deserialize(deserializer).map(|_| Unread)
	}
}

fn is_default<B: Default + PartialEq>(value: &B) -> bool {
	*value == B::default()
}

/// The head of a pack file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(
	deserialize = "B: Default + Deserialize<'de>",
	serialize = "B: Default + PartialEq + Serialize"
))]
pub struct Manifest<B = Unread> {
	/// Pack format (see [`PACK_FORMAT`]).
	pub format: u32,
	pub kind: PackKind,
	pub id: String,
	pub name: String,
	pub version: String,
	/// The game the pack is for (its id).
	pub ruleset: String,
	/// What the pack needs of the game's engine (a card pack's building blocks); each game
	/// gives its own type.
	#[serde(default, skip_serializing_if = "is_default")]
	pub requires: B,
	/// Card packs a deck pack's lists are made of (their ids); they must be loaded with it.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub uses: Vec<String>,
	/// Free text: where the cards or lists come from, license, review state.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub notes: Option<String>,
}

/// A pack's files by path inside the pack, with `/` (`manifest.yaml`, `cards/base.yaml`,
/// `decks/scouts/main.txt`).
pub type Files = BTreeMap<String, String>;

/// One pack read from a folder or a zip: where it came from and its text files.
#[derive(Clone)]
pub struct PackSource {
	pub label: String,
	pub files: Files,
	pub origin: Origin,
}

/// Where a pack's files are, to copy the ones that are not text (an art pack's images).
#[derive(Debug, Clone)]
pub enum Origin {
	/// A folder (the pack folder itself).
	Folder(PathBuf),
	/// A zip file and the pack's folder in it (empty for a pack at its root).
	Zip(PathBuf, String),
	/// Bytes in memory (nothing to copy from).
	Memory,
}

/// A file a pack reads as text; any other (an image) is only copied.
pub fn is_text(name: &str) -> bool {
	name.ends_with(".yaml") || name.ends_with(".json") || name.ends_with(".txt")
}

impl PackSource {
	/// The pack's manifest, read as the game reads it (`B`: what `requires` holds); a pack of
	/// another format is refused.
	pub fn manifest<B: Default + DeserializeOwned>(&self) -> Result<Manifest<B>, String> {
		let (name, text) = [MANIFEST_BUILT, MANIFEST_FILE]
			.iter()
			.find_map(|name| Some((*name, self.files.get(*name)?)))
			.ok_or_else(|| format!("{}: no {MANIFEST_FILE}", self.label))?;
		let at = |error: &dyn std::fmt::Display| format!("{}/{name}: {error}", self.label);
		let manifest: Manifest<B> = read(name, text).map_err(|error| at(&error))?;
		if manifest.format != PACK_FORMAT {
			let newer = if manifest.format > PACK_FORMAT {
				" (made for a newer version)"
			} else {
				""
			};
			return Err(at(&format!(
				"format {}, this engine reads format {PACK_FORMAT}{newer}",
				manifest.format
			)));
		}
		Ok(manifest)
	}
}

/// The most a pack's text files hold, one and all together: a pack may be a stranger's file.
const MOST_TEXT: u64 = 64 << 20;
const MOST_TEXTS: u64 = 512 << 20;

/// A text of at most `most` bytes.
fn read_text(source: &mut dyn std::io::Read, most: u64) -> Result<String, String> {
	use std::io::Read;
	let mut text = String::new();
	let read = source.take(most + 1).read_to_string(&mut text);
	match read {
		Ok(read) if read as u64 > most => Err("too long for a pack's text".into()),
		Ok(_) => Ok(text),
		Err(error) => Err(error.to_string()),
	}
}

/// Every text file (`.yaml`, `.json`, `.txt`) under `dir`, by path relative to it.
pub fn read_folder(dir: &Path) -> Result<Files, String> {
	fn walk(dir: &Path, prefix: &str, files: &mut Files) -> Result<(), String> {
		let entries =
			std::fs::read_dir(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
		for entry in entries.flatten() {
			let path = entry.path();
			let name = entry.file_name().to_string_lossy().into_owned();
			if path.is_dir() {
				walk(&path, &format!("{prefix}{name}/"), files)?;
			} else if is_text(&name) {
				let text = std::fs::read_to_string(&path)
					.map_err(|error| format!("{}: {error}", path.display()))?;
				files.insert(format!("{prefix}{name}"), text);
			}
		}
		Ok(())
	}
	let mut files = Files::new();
	walk(dir, "", &mut files)?;
	Ok(files)
}

/// Every file of a zipped pack (`*.axpak`).
pub fn read_zip(path: &Path) -> Result<Files, String> {
	let file = std::fs::File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
	read_zip_from(&path.display().to_string(), file)
}

/// Every file of a zipped pack read from any seekable source (a file, or bytes in memory).
pub fn read_zip_from(
	label: &str,
	source: impl std::io::Read + std::io::Seek,
) -> Result<Files, String> {
	let at = |error: &dyn std::fmt::Display| format!("{label}: {error}");
	let mut left = MOST_TEXTS;
	let mut archive = zip::ZipArchive::new(source).map_err(|error| at(&error))?;
	let mut files = Files::new();
	for index in 0..archive.len() {
		let mut entry = archive.by_index(index).map_err(|error| at(&error))?;
		if entry.is_dir() {
			continue;
		}
		let name = entry.name().map_err(|error| at(&error))?.replace('\\', "/");
		if !is_text(&name) {
			continue;
		}
		let text = read_text(&mut entry, left.min(MOST_TEXT))
			.map_err(|error| at(&format!("{name}: {error}")))?;
		left -= text.len() as u64;
		files.insert(name, text);
	}
	Ok(files)
}

/// The packs of the game `ruleset` in a zip in memory (a browser has no files); `label` says what
/// it is.
pub fn read_bytes(label: &str, bytes: Vec<u8>, ruleset: &str) -> Result<Vec<PackSource>, String> {
	let files = read_zip_from(label, std::io::Cursor::new(bytes))?;
	let mut packs = split_packs(label, files, |_| Origin::Memory);
	packs.retain(|pack| {
		pack.manifest::<Unread>()
			.is_ok_and(|manifest| manifest.ruleset == ruleset)
	});
	Ok(packs)
}

/// The packs in a file set: one per folder holding a manifest (the root included).
/// `origin` gives where a pack in a folder (by its prefix) is.
pub fn split_packs(label: &str, files: Files, origin: impl Fn(&str) -> Origin) -> Vec<PackSource> {
	let mut prefixes: Vec<String> = files
		.keys()
		.filter_map(|file| {
			file.strip_suffix(MANIFEST_FILE)
				.or_else(|| file.strip_suffix(MANIFEST_BUILT))
		})
		.filter(|prefix| prefix.is_empty() || prefix.ends_with('/'))
		.map(str::to_string)
		.collect();
	prefixes.dedup();
	prefixes
		.iter()
		.map(|prefix| PackSource {
			origin: origin(prefix),
			label: format!("{label}/{prefix}")
				.trim_end_matches('/')
				.to_string(),
			files: files
				.iter()
				.filter_map(|(file, text)| {
					let inner = file.strip_prefix(prefix.as_str())?;
					// A file of a pack nested deeper belongs to that pack.
					let nested = prefixes.iter().any(|other| {
						other.len() > prefix.len() && file.starts_with(other.as_str())
					});
					(!nested).then(|| (inner.to_string(), text.clone()))
				})
				.collect(),
		})
		.collect()
}

/// The packs at `path`: a zip (`*.axpak`, one pack or a folder per pack), a pack folder (with a
/// `manifest.yaml`), or a folder of pack folders and zips.
pub fn read_packs(path: &Path) -> Result<Vec<PackSource>, String> {
	let label = path.display().to_string();
	let in_zip = |zip: &Path| {
		let zip = zip.to_path_buf();
		move |prefix: &str| Origin::Zip(zip.clone(), prefix.to_string())
	};
	if path.is_file() {
		return Ok(split_packs(&label, read_zip(path)?, in_zip(path)));
	}
	let mut packs = split_packs(&label, read_folder(path)?, |prefix| {
		Origin::Folder(path.join(prefix.trim_end_matches('/')))
	});
	let mut zips: Vec<PathBuf> = std::fs::read_dir(path)
		.map_err(|error| format!("{label}: {error}"))?
		.flatten()
		.map(|entry| entry.path())
		.filter(|file| file.is_file() && file.extension().is_some_and(|ext| ext == PACK_EXTENSION))
		.collect();
	zips.sort();
	for zip in zips {
		packs.extend(split_packs(
			&zip.display().to_string(),
			read_zip(&zip)?,
			in_zip(&zip),
		));
	}
	Ok(packs)
}

/// Writes a pack folder: its manifest, then `cards/`, `decks/` and `usage/` (replaced; other
/// files there, like notes, are kept, and so are the deck lists of a card pack written without
/// any).
pub fn write_folder(dir: &Path, files: &Files) -> Result<(), String> {
	let holds = |part: &str| files.keys().any(|file| file.starts_with(part));
	for part in ["cards", "decks", "usage"] {
		if part == "decks" && holds("cards/") && !holds("decks/") {
			continue;
		}
		let old = dir.join(part);
		if old.is_dir() {
			std::fs::remove_dir_all(&old).map_err(|error| format!("{}: {error}", old.display()))?;
		}
	}
	for (file, text) in files {
		let path = dir.join(file);
		if let Some(parent) = path.parent() {
			std::fs::create_dir_all(parent)
				.map_err(|error| format!("{}: {error}", parent.display()))?;
		}
		std::fs::write(&path, text).map_err(|error| format!("{}: {error}", path.display()))?;
	}
	Ok(())
}

/// A manifest as the text of its file.
#[cfg(feature = "yaml")]
pub fn manifest_text<B: Default + PartialEq + Serialize>(
	manifest: &Manifest<B>,
) -> Result<String, String> {
	serde_norway::to_string(manifest).map_err(|error| error.to_string())
}

/// Zips every pack at each of `from` (a pack folder, a folder of them, or zips) into one `*.axpak`: a
/// single pack at the root, several in a folder each, its manifest and every text file of its
/// folders, YAML built (`built`). Returns how many packs it holds.
#[cfg(feature = "yaml")]
pub fn zip_packs(from: &[&Path], out: &Path) -> Result<usize, String> {
	use std::io::Write;
	let mut packs = Vec::new();
	for place in from {
		let found = read_packs(place)?;
		if found.is_empty() {
			return Err(format!("{}: no pack", place.display()));
		}
		packs.extend(found);
	}
	let at = |error: &dyn std::fmt::Display| format!("{}: {error}", out.display());
	if let Some(dir) = out.parent().filter(|dir| !dir.as_os_str().is_empty()) {
		std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
	}
	let file = std::fs::File::create(out).map_err(|error| at(&error))?;
	let mut zip = zip::ZipWriter::new(file);
	let options = zip::write::SimpleFileOptions::default()
		.compression_method(zip::CompressionMethod::Deflated);
	let single = packs.len() == 1;
	for pack in &packs {
		let manifest: Manifest = pack.manifest()?;
		let folder = if single {
			String::new()
		} else {
			format!("{}.{}/", manifest.id, manifest_kind(manifest.kind))
		};
		if manifest.kind == PackKind::Arts {
			// Every file, byte for byte; images are stored as they are (already compressed).
			let stored = zip::write::SimpleFileOptions::default()
				.compression_method(zip::CompressionMethod::Stored);
			for (name, bytes) in raw_files(&pack.origin)? {
				let (name, bytes) = if name.ends_with(".yaml") {
					let text = String::from_utf8(bytes).map_err(|error| at(&error))?;
					let (name, text) = built(&name, &text)?;
					(name, text.into_bytes())
				} else {
					(name, bytes)
				};
				let options = if is_text(&name) { options } else { stored };
				zip.start_file(format!("{folder}{name}"), options)
					.map_err(|error| at(&error))?;
				zip.write_all(&bytes).map_err(|error| at(&error))?;
			}
			continue;
		}
		for (name, text) in &pack.files {
			// Beside its manifest, what is in a folder: other files there are notes.
			let wanted = name == MANIFEST_FILE || name == MANIFEST_BUILT || name.contains('/');
			if !wanted {
				continue;
			}
			let (name, text) = if name.ends_with(".yaml") {
				built(name, text)?
			} else {
				(name.clone(), text.clone())
			};
			zip.start_file(format!("{folder}{name}"), options)
				.map_err(|error| at(&error))?;
			zip.write_all(text.as_bytes()).map_err(|error| at(&error))?;
		}
	}
	zip.finish().map_err(|error| at(&error))?;
	Ok(packs.len())
}

/// Every file of a pack, text or not, by path inside the pack.
pub fn raw_files(origin: &Origin) -> Result<Vec<(String, Vec<u8>)>, String> {
	use std::io::Read;
	let mut files = Vec::new();
	match origin {
		Origin::Folder(dir) => {
			fn walk(
				dir: &Path,
				prefix: &str,
				files: &mut Vec<(String, Vec<u8>)>,
			) -> Result<(), String> {
				let mut entries: Vec<_> = std::fs::read_dir(dir)
					.map_err(|error| format!("{}: {error}", dir.display()))?
					.flatten()
					.map(|entry| entry.path())
					.collect();
				entries.sort();
				for path in entries {
					let name = path
						.file_name()
						.map(|name| name.to_string_lossy().into_owned())
						.unwrap_or_default();
					if name.starts_with('.') {
						continue;
					}
					if path.is_dir() {
						walk(&path, &format!("{prefix}{name}/"), files)?;
					} else {
						let bytes = std::fs::read(&path)
							.map_err(|error| format!("{}: {error}", path.display()))?;
						files.push((format!("{prefix}{name}"), bytes));
					}
				}
				Ok(())
			}
			walk(dir, "", &mut files)?;
		}
		Origin::Zip(path, prefix) => {
			let at = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
			let file = std::fs::File::open(path).map_err(|error| at(&error))?;
			let mut archive = zip::ZipArchive::new(file).map_err(|error| at(&error))?;
			for index in 0..archive.len() {
				let mut entry = archive.by_index(index).map_err(|error| at(&error))?;
				if entry.is_dir() {
					continue;
				}
				let name = entry.name().map_err(|error| at(&error))?.replace('\\', "/");
				let Some(inner) = name.strip_prefix(prefix.as_str()) else {
					continue;
				};
				let mut bytes = Vec::new();
				entry
					.read_to_end(&mut bytes)
					.map_err(|error| at(&format!("{name}: {error}")))?;
				files.push((inner.to_string(), bytes));
			}
		}
		Origin::Memory => return Err("a pack read from memory can't be zipped again".into()),
	}
	Ok(files)
}

pub fn manifest_kind(kind: PackKind) -> &'static str {
	match kind {
		PackKind::Cards => "cards",
		PackKind::Decks => "decks",
		PackKind::Arts => "arts",
		PackKind::Knowledges => "knowledges",
	}
}

/// A pack's folder name in a pack set: `id.kind`.
pub fn pack_name<B>(manifest: &Manifest<B>) -> String {
	format!("{}.{}", manifest.id, manifest_kind(manifest.kind))
}

#[cfg(all(test, feature = "yaml"))]
mod tests {
	use super::*;

	/// A tool that writes a card pack's cards again leaves the deck lists it holds.
	#[test]
	fn a_card_packs_decks_stay_when_its_cards_are_written() {
		let dir = std::env::temp_dir().join(format!("ax-pack-{}", std::process::id()));
		let files = |names: &[&str]| -> Files {
			let named = names.iter().map(|name| (name.to_string(), "x".to_string()));
			named.collect()
		};
		write_folder(&dir, &files(&["cards/a.yaml", "decks/one.txt"])).unwrap();
		write_folder(&dir, &files(&["cards/b.yaml"])).unwrap();
		let kept: Vec<String> = read_folder(&dir).unwrap().into_keys().collect();
		assert_eq!(kept, ["cards/b.yaml", "decks/one.txt"]);
		write_folder(&dir, &files(&["cards/b.yaml", "decks/two.txt"])).unwrap();
		let kept: Vec<String> = read_folder(&dir).unwrap().into_keys().collect();
		assert_eq!(kept, ["cards/b.yaml", "decks/two.txt"]);
		std::fs::remove_dir_all(&dir).unwrap();
	}

	/// A YAML file built reads as the same data, under its built name.
	#[test]
	fn a_built_file_reads_the_same() {
		let yaml = "format: 3\nkind: cards\nid: test\nname: \"A: b\"\nversion: 1.0.0\nruleset: test\nuses: [one, two]\n";
		let (name, text) = built(MANIFEST_FILE, yaml).unwrap();
		assert_eq!(name, MANIFEST_BUILT);
		let source: Manifest = read(MANIFEST_FILE, yaml).unwrap();
		let again: Manifest = read(&name, &text).unwrap();
		assert_eq!(again.id, source.id);
		assert_eq!(again.name, "A: b");
		assert_eq!(again.uses, source.uses);
		assert!(built("BANLIST.md", "- a").is_err());
		assert_eq!(data_stem("cards/base.json"), data_stem("cards/base.yaml"));
	}

	/// A zipped pack holds what is in its folders, whatever a game names them, and no note.
	#[test]
	fn a_zipped_pack_keeps_every_folder() {
		let place = std::env::temp_dir().join(format!("pack-folders-{}", std::process::id()));
		let from = place.join("source");
		let files: Files = [
			(
				MANIFEST_FILE,
				"format: 3\nkind: cards\nid: test\nname: Test\nversion: 1.0.0\nruleset: test\n",
			),
			("cards/base.yaml", "[]"),
			("effects/base.yaml", "[]"),
			("decks/scouts/main.txt", "1 a"),
			("effects/notes.md", "a note"),
			("todo.txt", "a note"),
		]
		.map(|(name, text)| (name.to_string(), text.to_string()))
		.into();
		write_folder(&from, &files).unwrap();
		let out = place.join("test.axpak");
		assert_eq!(zip_packs(&[&from], &out), Ok(1));
		let built = read_zip(&out).unwrap();
		std::fs::remove_dir_all(&place).unwrap();
		let names: Vec<&str> = built.keys().map(String::as_str).collect();
		assert_eq!(
			names,
			[
				"cards/base.json",
				"decks/scouts/main.txt",
				"effects/base.json",
				MANIFEST_BUILT
			]
		);
	}
}

/// This library's name and version, for a page or a report that lists what a program is
/// built from.
pub const fn version_info() -> (&'static str, &'static str) {
	(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
}
