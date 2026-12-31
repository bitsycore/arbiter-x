//! Art packs: the pictures of a game's cards. One is a pack of `kind: arts`, a folder or a zip
//! (`*.axpak`, which may hold several, a folder each), with its `manifest.json`, an
//! `index.json` and the pictures' files, as they are:
//!
//! ```json
//! {"cards": {"<card>": {"file": "art/a.jpg", "url": "https://...", "artist": "..."}}}
//! ```
//!
//! A card has a file in the pack, or only the address of its picture (a pack that may be given
//! away): only the addresses a game allows are kept. The other keys of an index are the game's
//! own ([`Part::extra`]). Packs add up ([`Arts`]): a later one wins for a card both have, a file
//! wins over an address, and each can be turned off.
//!
//! Opening a pack reads its index alone: a picture is read when it is asked for, by the thread
//! that decodes it ([`Picture`]).

use std::collections::HashMap;
use std::io::{BufReader, Cursor, Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{Map, Value};
use zip::ZipArchive;

use crate::installed::stays_inside;
use crate::{MANIFEST_BUILT, PACK_EXTENSION, PackKind, manifest_kind};

const INDEX: &str = "index.json";
/// The largest file read: an index, or a picture.
const LARGEST: u64 = 32 << 20;

/// What a zip is read from: a file, or bytes in memory.
trait Source: Read + Seek + Send {}
impl<T: Read + Seek + Send> Source for T {}

type Zip = ZipArchive<Box<dyn Source>>;

/// Where a pack's files are.
#[derive(Clone)]
enum Store {
	/// A zip, shared by the packs it holds and read by one thread at a time, and the pack's
	/// folder in it (empty at its root).
	Zip(Arc<Mutex<Zip>>, String),
	Folder(PathBuf),
}

impl Store {
	fn read(&self, file: &str) -> Option<Vec<u8>> {
		match self {
			Store::Zip(zip, folder) => {
				let mut zip = zip.lock().ok()?;
				limited(zip.by_name(&format!("{folder}{file}")).ok()?)
			}
			Store::Folder(folder) => limited(std::fs::File::open(folder.join(file)).ok()?),
		}
	}
}

/// The bytes of a file, none past `LARGEST` of them.
fn limited(file: impl Read) -> Option<Vec<u8>> {
	let mut bytes = Vec::new();
	file.take(LARGEST + 1).read_to_end(&mut bytes).ok()?;
	(bytes.len() as u64 <= LARGEST).then_some(bytes)
}

/// What a pack lists for a card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listed {
	/// Its file's path in the pack; empty when the pack has only its address.
	file: String,
	/// Where the picture is online.
	pub url: Option<String>,
	pub artist: Option<String>,
}

impl Listed {
	/// Whether the pack holds the picture itself.
	pub fn packed(&self) -> bool {
		!self.file.is_empty()
	}
}

/// One art pack: what its manifest and its index say, and whether it is used.
pub struct Part {
	pub id: String,
	pub name: String,
	pub version: String,
	pub enabled: bool,
	/// Where it was read from: a path, or the label given with bytes.
	pub from: String,
	/// The keys of its index beside `cards`: the game's own.
	pub extra: Map<String, Value>,
	cards: HashMap<String, Listed>,
	store: Store,
}

impl Part {
	/// How many cards it has a picture or an address for.
	pub fn cards(&self) -> usize {
		self.cards.len()
	}
}

/// A picture's file: it can go to another thread, which reads it there.
pub struct Picture {
	store: Store,
	file: String,
}

impl Picture {
	pub fn read(&self) -> Option<Vec<u8>> {
		self.store.read(&self.file)
	}
}

/// The art packs of a game, added up.
pub struct Arts {
	/// The game they are for: a pack that names another is passed over.
	ruleset: &'static str,
	/// The addresses that may be kept: a pack is a file anyone can make.
	allowed: fn(&str) -> bool,
	parts: Vec<Part>,
	/// The pack each card's picture comes from, by its place in `parts`.
	from: HashMap<String, usize>,
}

impl Arts {
	/// No pack yet, for the game `ruleset`; `allowed` says which addresses may be kept.
	pub fn new(ruleset: &'static str, allowed: fn(&str) -> bool) -> Arts {
		Arts {
			ruleset,
			allowed,
			parts: Vec::new(),
			from: HashMap::new(),
		}
	}

	/// Adds the art packs at `path`: a zip, a pack folder, or a folder of both, those in a folder
	/// there for each game too. Packs of
	/// another kind are passed over. Returns how many were added.
	pub fn add_path(&mut self, path: &Path) -> Result<usize, String> {
		let label = path.display().to_string();
		let wrong = |error: std::io::Error| format!("{label}: {error}");
		if path.is_file() {
			let file = BufReader::new(std::fs::File::open(path).map_err(wrong)?);
			return self.add_zip(&label, Box::new(file));
		}
		if path.join(MANIFEST_BUILT).exists() {
			let store = Store::Folder(path.to_path_buf());
			let found = self.read_part(&label, store)?;
			let added = usize::from(found.is_some());
			self.add(found);
			return Ok(added);
		}
		let entries = std::fs::read_dir(path).map_err(wrong)?;
		let mut inside: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
		inside.sort();
		let is_pack = |inner: &Path| {
			inner.join(MANIFEST_BUILT).exists()
				|| inner.is_file() && inner.extension().is_some_and(|end| end == PACK_EXTENSION)
		};
		let mut added = 0;
		for inner in inside {
			if is_pack(&inner) {
				added += self.add_path(&inner)?;
			} else if let Ok(entries) = std::fs::read_dir(&inner) {
				let mut packs: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
				packs.retain(|path| is_pack(path));
				packs.sort();
				for pack in packs {
					added += self.add_path(&pack)?;
				}
			}
		}
		Ok(added)
	}

	/// Adds the art packs of a zip in memory (a browser has no files); `label` says what it is.
	pub fn add_bytes(&mut self, label: &str, bytes: Vec<u8>) -> Result<usize, String> {
		self.add_zip(label, Box::new(Cursor::new(bytes)))
	}

	/// Every art pack of a zip, at its root or in a folder each: all of them, or none when one
	/// cannot be read.
	fn add_zip(&mut self, label: &str, source: Box<dyn Source>) -> Result<usize, String> {
		let zip = ZipArchive::new(source).map_err(|error| format!("{label}: {error}"))?;
		let folders: Vec<String> = (zip.file_names().flatten())
			.filter_map(|name| Some(name.strip_suffix(MANIFEST_BUILT)?.to_string()))
			.filter(|folder| folder.is_empty() || folder.ends_with('/'))
			.collect();
		let zip = Arc::new(Mutex::new(zip));
		let mut found = Vec::new();
		for folder in folders {
			found.extend(self.read_part(label, Store::Zip(zip.clone(), folder))?);
		}
		let count = found.len();
		self.add(found);
		Ok(count)
	}

	/// The pack whose files are in `store`: none when it is of another kind or another game's.
	fn read_part(&self, label: &str, store: Store) -> Result<Option<Part>, String> {
		let folder = match &store {
			Store::Zip(_, folder) => folder.as_str(),
			Store::Folder(_) => "",
		};
		let wrong = |error: &dyn std::fmt::Display| format!("{label}/{folder}{INDEX}: {error}");
		let manifest = store.read(MANIFEST_BUILT).unwrap_or_default();
		let Ok(manifest) = serde_json::from_slice::<Value>(&manifest) else {
			return Ok(None);
		};
		let field = |name: &str| manifest[name].as_str().unwrap_or_default().to_string();
		let ruleset = field("ruleset");
		if field("kind") != manifest_kind(PackKind::Arts)
			|| !(ruleset.is_empty() || ruleset == self.ruleset)
		{
			return Ok(None);
		}
		let index = store.read(INDEX).ok_or_else(|| wrong(&"not read"))?;
		let mut extra: Map<String, Value> =
			serde_json::from_slice(&index).map_err(|error| wrong(&error))?;
		let Some(Value::Object(cards)) = extra.remove("cards") else {
			return Err(wrong(&"no cards"));
		};
		let text = |entry: &Value, name: &str| entry[name].as_str().map(str::to_string);
		let cards = cards.into_iter().filter_map(|(card, entry)| {
			let listed = Listed {
				// A folder is no walled place, as a zip is: a file outside it is none of its.
				file: text(&entry, "file")
					.filter(|file| stays_inside(file))
					.unwrap_or_default(),
				url: text(&entry, "url").filter(|url| (self.allowed)(url)),
				artist: text(&entry, "artist"),
			};
			(listed.packed() || listed.url.is_some()).then_some((card, listed))
		});
		Ok(Some(Part {
			id: field("id"),
			name: field("name"),
			version: field("version"),
			enabled: true,
			from: label.to_string(),
			cards: cards.collect(),
			extra,
			store,
		}))
	}

	fn add(&mut self, parts: impl IntoIterator<Item = Part>) {
		self.parts.extend(parts);
		self.sort_out();
	}

	/// The packs, in the order they were added.
	pub fn parts(&self) -> &[Part] {
		&self.parts
	}

	/// Uses a pack or not, by its place in `parts`.
	pub fn set_enabled(&mut self, part: usize, enabled: bool) {
		if let Some(part) = self.parts.get_mut(part) {
			part.enabled = enabled;
			self.sort_out();
		}
	}

	/// Finds again which pack gives each card's picture: the last in use that has its file, else
	/// the last that has its address.
	fn sort_out(&mut self) {
		self.from.clear();
		for (place, part) in self.parts.iter().enumerate() {
			for (card, listed) in part.cards.iter().filter(|_| part.enabled) {
				let held = self
					.from
					.get(card)
					.map(|held| &self.parts[*held].cards[card]);
				if listed.packed() || !held.is_some_and(Listed::packed) {
					self.from.insert(card.clone(), place);
				}
			}
		}
	}

	/// What the pack that gives a card's picture lists for it.
	pub fn get(&self, card: &str) -> Option<&Listed> {
		self.parts[*self.from.get(card)?].cards.get(card)
	}

	/// The file of a card's picture: none when no pack in use holds it.
	pub fn picture(&self, card: &str) -> Option<Picture> {
		let part = &self.parts[*self.from.get(card)?];
		let listed = part.cards.get(card).filter(|listed| listed.packed())?;
		Some(Picture {
			store: part.store.clone(),
			file: listed.file.clone(),
		})
	}

	/// Whether any card has only an address: fetching is then worth offering.
	pub fn has_links(&self) -> bool {
		self.from
			.keys()
			.any(|card| self.get(card).is_some_and(|listed| !listed.packed()))
	}

	/// How many cards have a picture or an address.
	pub fn len(&self) -> usize {
		self.from.len()
	}

	pub fn is_empty(&self) -> bool {
		self.from.is_empty()
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::io::Write;

	const HOST: &str = "https://images.example.org/";

	fn arts() -> Arts {
		Arts::new("test", |url| url.starts_with(HOST))
	}

	fn manifest(id: &str, kind: &str, ruleset: &str) -> String {
		format!(
			r#"{{"format": 3, "kind": "{kind}", "id": "{id}", "name": "{id}", "version": "1", "ruleset": "{ruleset}"}}"#
		)
	}

	fn zipped(files: &[(&str, &[u8])]) -> Vec<u8> {
		let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
		for (name, bytes) in files {
			let options = zip::write::SimpleFileOptions::default();
			zip.start_file(*name, options).unwrap();
			zip.write_all(bytes).unwrap();
		}
		zip.finish().unwrap().into_inner()
	}

	/// A zip of one pack in a folder, `index` its index and `a.jpg` its picture.
	fn pack(id: &str, index: &str) -> Vec<u8> {
		zipped(&[
			(
				&format!("{id}.arts/manifest.json"),
				manifest(id, "arts", "test").as_bytes(),
			),
			(&format!("{id}.arts/index.json"), index.as_bytes()),
			(&format!("{id}.arts/art/a.jpg"), id.as_bytes()),
		])
	}

	fn read(arts: &Arts, card: &str) -> Option<Vec<u8>> {
		arts.picture(card)?.read()
	}

	fn folder(name: &str) -> PathBuf {
		let name = format!("pack-art-{name}-{}", std::process::id());
		let folder = std::env::temp_dir().join(name);
		let _ = std::fs::remove_dir_all(&folder);
		std::fs::create_dir_all(&folder).unwrap();
		folder
	}

	#[test]
	fn a_picture_is_read_by_its_card() {
		let index = r#"{"cards": {"a": {"file": "art/a.jpg", "artist": "Ann", "width": 5},
			"gone": {"file": "art/gone.jpg"}, "nothing": {"artist": "Bob"}, "other": "art/a.jpg"},
			"tokens": {"x": "a"}}"#;
		let mut arts = arts();
		assert_eq!(arts.add_bytes("here", pack("one", index)), Ok(1));
		assert_eq!(arts.len(), 2);
		assert_eq!(read(&arts, "a").as_deref(), Some(&b"one"[..]));
		assert_eq!(arts.get("a").unwrap().artist.as_deref(), Some("Ann"));
		assert_eq!(read(&arts, "gone"), None);
		assert!(arts.get("nothing").is_none() && arts.get("other").is_none());
		let part = &arts.parts()[0];
		assert_eq!(
			(part.id.as_str(), part.from.as_str(), part.cards()),
			("one", "here", 2)
		);
		assert_eq!(part.extra["tokens"]["x"], "a");
		assert!(!part.extra.contains_key("cards"));
		// Read by the thread that decodes it.
		let picture = arts.picture("a").unwrap();
		let read = std::thread::spawn(move || picture.read()).join().unwrap();
		assert_eq!(read.as_deref(), Some(&b"one"[..]));
	}

	/// A later pack wins, a file wins over an address, and a pack turned off gives way.
	#[test]
	fn packs_add_up() {
		let mut arts = arts();
		let file = r#"{"file": "art/a.jpg"}"#;
		let link = format!(r#"{{"url": "{HOST}a.jpg"}}"#);
		let both = format!(r#"{{"cards": {{"a": {file}, "b": {file}}}}}"#);
		let links = format!(r#"{{"cards": {{"b": {link}, "c": {link}}}}}"#);
		for (id, index) in [("one", &both), ("two", &both), ("links", &links)] {
			assert_eq!(arts.add_bytes(id, pack(id, index)), Ok(1));
		}
		assert_eq!(arts.len(), 3);
		assert_eq!(read(&arts, "a").as_deref(), Some(&b"two"[..]));
		assert_eq!(read(&arts, "b").as_deref(), Some(&b"two"[..]));
		assert!(arts.has_links() && arts.picture("c").is_none());
		arts.set_enabled(1, false);
		assert_eq!(read(&arts, "a").as_deref(), Some(&b"one"[..]));
		arts.set_enabled(0, false);
		assert!(arts.get("a").is_none());
		assert!(!arts.get("b").unwrap().packed());
		arts.set_enabled(2, false);
		assert!(arts.is_empty() && !arts.has_links());
	}

	/// A pack cannot send a player's program anywhere its game does not allow.
	#[test]
	fn only_allowed_addresses_are_kept() {
		let index = format!(
			r#"{{"cards": {{"a": {{"url": "{HOST}a.jpg"}}, "b": {{"url": "https://other.org/b.jpg"}},
				"c": {{"file": "art/a.jpg", "url": "https://other.org/c.jpg"}}}}}}"#
		);
		let mut arts = arts();
		arts.add_bytes("here", pack("one", &index)).unwrap();
		assert_eq!(arts.get("a").unwrap().url, Some(format!("{HOST}a.jpg")));
		assert!(arts.get("b").is_none());
		assert_eq!(arts.get("c").unwrap().url, None);
	}

	/// A folder's packs, zipped or not; those of another kind or another game are passed over.
	#[test]
	fn a_folder_gives_every_art_pack_in_it() {
		let place = folder("folder");
		let index = r#"{"cards": {"a": {"file": "art/a.jpg"}}}"#;
		let put = |name: &str, bytes: &[u8]| {
			let path = place.join(name);
			std::fs::create_dir_all(path.parent().unwrap()).unwrap();
			std::fs::write(path, bytes).unwrap();
		};
		put(
			"one.arts/manifest.json",
			manifest("one", "arts", "test").as_bytes(),
		);
		put("one.arts/index.json", index.as_bytes());
		put("one.arts/art/a.jpg", b"folder");
		put(
			"cards/manifest.json",
			manifest("cards", "cards", "test").as_bytes(),
		);
		put(
			"other/manifest.json",
			manifest("other", "arts", "another").as_bytes(),
		);
		put("notes/read.txt", b"nothing");
		put("two.axpak", &pack("two", r#"{"cards": {}}"#));
		put("two.zip", b"not one of ours");
		let mut arts = arts();
		assert_eq!(arts.add_path(&place), Ok(2));
		let ids: Vec<&str> = arts.parts().iter().map(|part| part.id.as_str()).collect();
		assert_eq!(ids, ["one", "two"]);
		assert_eq!(read(&arts, "a").as_deref(), Some(&b"folder"[..]));
		assert_eq!(arts.add_path(&place.join("two.axpak")), Ok(1));
		drop(arts);
		std::fs::remove_dir_all(place).unwrap();
	}

	#[test]
	fn what_is_not_an_art_pack_says_so() {
		let place = folder("wrong");
		let mut arts = arts();
		assert!(arts.add_path(&place.join("none")).is_err());
		assert!(arts.add_bytes("zip", b"not a zip".to_vec()).is_err());
		let head = manifest("one", "arts", "test");
		let no_index = zipped(&[("one.arts/manifest.json", head.as_bytes())]);
		assert!(arts.add_bytes("zip", no_index).unwrap_err().contains(INDEX));
		assert!(arts.add_bytes("zip", pack("one", "[]")).is_err());
		assert!(
			arts.add_bytes("zip", pack("one", r#"{"tokens": {}}"#))
				.is_err()
		);
		assert_eq!(arts.add_bytes("zip", zipped(&[("a.txt", b"a")])), Ok(0));
		assert!(arts.parts().is_empty());
		std::fs::remove_dir_all(place).unwrap();
	}

	/// A pack is a file anyone can make: what it lists outside itself is no picture of it.
	#[test]
	fn a_folder_reads_nothing_outside_itself() {
		let outer = folder("outside");
		let pack = outer.join("one.arts");
		std::fs::create_dir_all(pack.join("art")).unwrap();
		std::fs::write(outer.join("secret.jpg"), "secret").unwrap();
		std::fs::write(pack.join("art/a.jpg"), "a").unwrap();
		std::fs::write(pack.join("manifest.json"), manifest("one", "arts", "test")).unwrap();
		let whole = outer.join("secret.jpg").display().to_string();
		let index = serde_json::json!({"cards": {
			"a": {"file": "art/a.jpg"},
			"up": {"file": "../secret.jpg"},
			"back": {"file": "art\\..\\..\\secret.jpg"},
			"whole": {"file": whole},
			"far": {"file": "\\\\host.invalid\\share\\x.jpg"},
			"linked": {"file": "../secret.jpg", "url": format!("{HOST}a.jpg")},
		}});
		std::fs::write(pack.join("index.json"), index.to_string()).unwrap();
		let mut arts = arts();
		assert_eq!(arts.add_path(&pack), Ok(1));
		assert_eq!(read(&arts, "a").as_deref(), Some(&b"a"[..]));
		for card in ["up", "back", "whole", "far", "linked"] {
			assert!(arts.picture(card).is_none(), "{card}");
		}
		assert!(arts.get("linked").unwrap().url.is_some());
		let _ = std::fs::remove_dir_all(&outer);
	}
}
