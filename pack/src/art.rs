//! An art pack: the pictures of a game's cards, in a zip beside the game's own pack. It holds
//! one folder with an `index.json` (`{"cards": {"<card id>": "<file in the folder>"}}`) and the
//! files, as they are. A picture is read when it is asked for: opening a pack reads its index
//! alone.

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::sync::Mutex;

use serde::Deserialize;
use zip::ZipArchive;

const INDEX: &str = "index.json";
/// The largest index and the largest picture read.
const LARGEST: u64 = 32 << 20;

#[derive(Deserialize)]
struct Index {
	cards: HashMap<String, String>,
}

/// The pictures of a pack, by card id.
pub struct Art {
	/// One reader at a time: a picture is read by the thread that decodes it.
	zip: Mutex<ZipArchive<std::io::BufReader<std::fs::File>>>,
	/// A card's id and its file's name in the zip.
	files: HashMap<String, String>,
}

impl Art {
	/// Opens the art pack at `path`.
	pub fn open(path: &Path) -> Result<Art, String> {
		let wrong = |error: String| format!("{}: {error}", path.display());
		let file = std::fs::File::open(path).map_err(|error| wrong(error.to_string()))?;
		let mut zip = ZipArchive::new(std::io::BufReader::new(file))
			.map_err(|error| wrong(error.to_string()))?;
		let name = (zip.file_names())
			.flatten()
			.map(std::borrow::Cow::into_owned)
			.find(|name| name.split_once('/').is_some_and(|(_, file)| file == INDEX))
			.ok_or_else(|| wrong(format!("no {INDEX}")))?;
		let index = entry(&mut zip, &name).ok_or_else(|| wrong(format!("{name}: not read")))?;
		let index: Index =
			serde_json::from_slice(&index).map_err(|error| wrong(format!("{name}: {error}")))?;
		let folder = name.trim_end_matches(INDEX);
		let files = index.cards.into_iter();
		Ok(Art {
			files: files
				.map(|(card, file)| (card, format!("{folder}{file}")))
				.collect(),
			zip: Mutex::new(zip),
		})
	}

	/// The file of a card's picture: none when the pack has none.
	pub fn read(&self, card: &str) -> Option<Vec<u8>> {
		let name = self.files.get(card)?;
		entry(&mut *self.zip.lock().ok()?, name)
	}

	/// How many cards have a picture.
	pub fn len(&self) -> usize {
		self.files.len()
	}

	pub fn is_empty(&self) -> bool {
		self.files.is_empty()
	}
}

/// The bytes of a file of the zip, none past `LARGEST` of them.
fn entry<R: Read + std::io::Seek>(zip: &mut ZipArchive<R>, name: &str) -> Option<Vec<u8>> {
	let file = zip.by_name(name).ok()?;
	let mut bytes = Vec::new();
	file.take(LARGEST + 1).read_to_end(&mut bytes).ok()?;
	(bytes.len() as u64 <= LARGEST).then_some(bytes)
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::io::Write;

	fn pack(name: &str, files: &[(&str, &[u8])]) -> std::path::PathBuf {
		let name = format!("pack-art-{name}-{}.axpak", std::process::id());
		let path = std::env::temp_dir().join(name);
		let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
		for (name, bytes) in files {
			let options = zip::write::SimpleFileOptions::default();
			zip.start_file(*name, options).unwrap();
			zip.write_all(bytes).unwrap();
		}
		zip.finish().unwrap();
		path
	}

	#[test]
	fn a_picture_is_read_by_its_card() {
		let index = br#"{"cards": {"a": "art/a.jpg", "gone": "art/gone.jpg"}}"#;
		let files: [(&str, &[u8]); 2] = [("x.arts/index.json", index), ("x.arts/art/a.jpg", b"A")];
		let path = pack("read", &files);
		let art = Art::open(&path).unwrap();
		assert_eq!(art.len(), 2);
		assert_eq!(art.read("a").as_deref(), Some(&b"A"[..]));
		assert_eq!(art.read("gone"), None);
		assert_eq!(art.read("other"), None);
		drop(art);
		std::fs::remove_file(path).unwrap();
	}

	#[test]
	fn what_is_not_an_art_pack_says_so() {
		let path = pack("wrong", &[("x.arts/other.json", b"{}")]);
		assert!(Art::open(&path).err().unwrap().contains(INDEX));
		std::fs::write(&path, b"not a zip").unwrap();
		assert!(Art::open(&path).is_err());
		std::fs::remove_file(&path).unwrap();
		assert!(Art::open(&path).is_err());
	}
}
