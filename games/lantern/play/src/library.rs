//! The cards of the game's packs, read at runtime, with the rules that play them.

use std::path::{Path, PathBuf};

use arbiter_x_kernel_lantern::LanternDuel;
use arbiter_x_kernel_lantern::cards::{Card, CardList, Kind, RULESET};
use arbiter_x_pack::installed::Shelf;
use arbiter_x_pack::{PackKind, PackSource, Unread};

#[derive(Clone)]
pub struct Library {
	pub rules: LanternDuel,
	/// The names and the versions of the packs of cards.
	pub version: String,
	/// What could not be used of the packs: the game opens without it.
	pub troubles: Vec<String>,
}

impl Library {
	/// Reads the packs at `path`: a folder or a `*.axpak`.
	pub fn read(path: &Path) -> Result<Library, String> {
		let shelf = Shelf::read(&[path.to_path_buf()], None, RULESET)?;
		Library::from_packs(&shelf.packs()).map_err(|error| format!("{}: {error}", path.display()))
	}

	/// Reads the packs of a zip in memory: a browser's page, which has no files.
	pub fn read_bytes(label: &str, bytes: Vec<u8>) -> Result<Library, String> {
		let packs = arbiter_x_pack::read_bytes(label, bytes, RULESET)?;
		Library::from_packs(&packs).map_err(|error| format!("{label}: {error}"))
	}

	/// Reads the packs that come with the program (`places`), then those the player installed
	/// in `user_dir`. Installed packs that keep the game from opening are left out.
	pub fn open(places: &[PathBuf], user_dir: Option<&Path>) -> Result<Library, String> {
		let mut shelf = Shelf::read(places, user_dir, RULESET)?;
		let mut troubles = std::mem::take(&mut shelf.troubles);
		let shipped = shelf.shipped.clone();
		let mut library = match Library::from_packs(&shelf.packs()) {
			Err(error) => {
				let library = Library::from_packs(&shipped)?;
				troubles.push(format!("the installed packs were left out: {error}"));
				library
			}
			Ok(library) => library,
		};
		library.troubles.splice(..0, troubles);
		Ok(library)
	}

	/// Whether these packs of the game read, before they are installed.
	pub fn check(packs: &[PackSource]) -> Result<(), String> {
		let library = Library::from_packs(packs)?;
		library.troubles.into_iter().next().map_or(Ok(()), Err)
	}

	fn from_packs(packs: &[PackSource]) -> Result<Library, String> {
		let (list, troubles) = CardList::read(packs)?;
		let heads = packs
			.iter()
			.filter_map(|pack| pack.manifest::<Unread>().ok());
		let cards = heads.filter(|head| head.kind == PackKind::Cards);
		let named = cards.map(|head| format!("{} {}", head.id, head.version));
		Ok(Library {
			rules: LanternDuel::new(list),
			version: named.collect::<Vec<_>>().join(" + "),
			troubles,
		})
	}

	pub fn card(&self, kind: Kind) -> &Card {
		self.rules.card(kind)
	}

	/// The card of that id.
	pub fn named(&self, id: &str) -> Option<Kind> {
		self.rules.list().named(id)
	}
}

#[cfg(test)]
pub(crate) mod tests {
	use super::*;

	/// The game's own packs.
	pub(crate) fn data() -> Library {
		Library::read(&LanternDuel::packs_here()).expect("the packs of games/lantern")
	}

	#[test]
	fn the_games_own_packs_read_as_what_they_are() {
		let library = data();
		assert!(
			library.version.starts_with("lantern"),
			"{}",
			library.version
		);
		assert!(library.troubles.is_empty());
		assert!(library.named("dragon").is_some() && library.named("nobody").is_none());
		assert!(Library::check(&[]).is_err());
	}
}
