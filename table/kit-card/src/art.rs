//! The pictures of a game's cards: its art packs, what is fetched for the cards that have only an
//! address, and all of them kept decoded.
//!
//! A card with a file in a pack is read there. One with only an address
//! ([`arbiter_x_pack::art`]) is asked of the host, once fetching is allowed
//! ([`CardArt::set_fetching`]): each picture alone, when a drawing first needs it. The program
//! fetches it (a thread, `arbiter_x_play::fetch`, or a browser's page) and hands it over
//! ([`CardArt::deliver`]); until then the card is drawn without it.

use std::cell::{Ref, RefCell};

use arbiter_x_pack::art::{Arts, Listed};
use arbiter_x_play::remote::{Held, Limits, Remote};
use arbiter_x_play::time::Instant;

use skia_safe::Rect;

use crate::pictures::{Found, Options, Pictures};

/// What follows a card's key for its small picture, fetched and kept beside the full one.
pub const SMALL: &str = ".small";

/// Pictures a browser's page fetches at once.
const PAGE_FETCHES: usize = 6;

/// What a game says of its cards' pictures.
#[derive(Clone, Copy)]
pub struct Source {
	/// The game they are for, as its packs name it.
	pub ruleset: &'static str,
	/// The addresses that may be fetched: a pack is a file anyone can make.
	pub allowed: fn(&str) -> bool,
	/// The address of a smaller picture than the one at this address, if its host gives one.
	pub small: fn(&str) -> Option<String>,
	/// How they are kept decoded.
	pub decoded: Options,
	/// The budget of the decoded ones on a device with little memory.
	pub decoded_tight: usize,
	/// How much is kept of what was fetched.
	pub fetched: Limits,
}

/// The pictures of a game's cards.
pub struct CardArt {
	source: Source,
	/// The packs and what they list, added up. After a change: `Pictures::forget`.
	pub arts: Arts,
	/// Those decoded, by the card's key.
	pub pictures: Pictures,
	remote: RefCell<Remote>,
}

impl CardArt {
	/// No pack, and nothing fetched.
	pub fn new(source: Source) -> CardArt {
		CardArt {
			arts: Arts::new(source.ruleset, source.allowed),
			pictures: Pictures::new(source.decoded),
			remote: RefCell::new(Remote::new(source.fetched)),
			source,
		}
	}

	/// The card of a key: a small picture's is its card's.
	fn listed(&self, key: &str) -> Option<&Listed> {
		self.arts.get(key.strip_suffix(SMALL).unwrap_or(key))
	}

	/// Where the picture `key` is: in its pack, or fetched. One with only an address that has not
	/// come is asked of the host, while fetching is on.
	pub fn find(&self, key: &str) -> Found {
		let card = key.strip_suffix(SMALL).unwrap_or(key);
		if let Some(picture) = self.arts.picture(card) {
			return Found::Load(Box::new(move || picture.read()));
		}
		let linked = self.listed(key).is_some_and(|listed| listed.url.is_some());
		match self.remote.borrow_mut().find(key, linked) {
			Held::Bytes(bytes) => Found::Bytes(bytes),
			Held::Awaited => Found::Awaited,
			Held::None => Found::None,
		}
	}

	/// The key under which a small picture of `card` is best had: its own when it is here or in a
	/// pack, else the small one its host gives ([`SMALL`]). True with it when it is the card's own.
	pub fn small_key(&self, card: &str) -> (String, bool) {
		let elsewhere = self.arts.get(card).is_some_and(|listed| {
			!listed.packed() && listed.url.as_deref().and_then(self.source.small).is_some()
		});
		if elsewhere && !self.pictures.known(card) && !self.remote.borrow().has(card) {
			(format!("{card}{SMALL}"), false)
		} else {
			(card.to_string(), true)
		}
	}

	/// What was fetched and what is asked.
	pub fn remote(&self) -> Ref<'_, Remote> {
		self.remote.borrow()
	}

	pub fn fetching(&self) -> bool {
		self.remote.borrow().is_on()
	}

	/// Turns the fetching of pictures on or off. Off: nothing more is asked, and what was waiting
	/// is dropped.
	pub fn set_fetching(&self, on: bool) {
		if self.remote.borrow_mut().set_on(on) {
			// What was drawn without its picture is looked for again.
			self.pictures.forget();
		}
	}

	/// Runs `asks` with every picture it looks for taken as asked ahead of its first drawing.
	pub fn ahead<R>(&self, asks: impl FnOnce() -> R) -> R {
		self.remote.borrow_mut().set_ahead(true);
		let done = asks();
		self.remote.borrow_mut().set_ahead(false);
		done
	}

	/// Fetches and decodes the pictures `keys` ahead of their drawing, for a card of `size` that
	/// shows `part` of them. `stay`: they are wanted however long it takes (a game's decks), after
	/// what is drawn; else as a list shows them, those it passes dropped.
	pub fn prefetch<'a>(
		&self,
		keys: impl IntoIterator<Item = &'a str>,
		size: (f32, f32),
		part: Rect,
		stay: bool,
	) {
		let asks = || (self.pictures).prefetch(keys, size, part, stay, |key| self.find(key));
		if stay {
			self.ahead(asks);
		} else {
			asks();
		}
	}

	/// Keeps as little as a device with little memory does from now on. What is held past it goes
	/// as the next pictures come.
	pub fn tighten(&self) {
		self.pictures.set_budget(self.source.decoded_tight);
		self.remote.borrow_mut().tighten();
	}

	/// Up to `most` pictures for the host to fetch, each key with its address: those drawn last
	/// first ([`Remote::wanted`]).
	pub fn wanted(&self, most: usize) -> Vec<(String, String)> {
		self.retry(Instant::now());
		let address = |key: &str| {
			let url = self.listed(key)?.url.as_deref()?;
			if key.ends_with(SMALL) {
				(self.source.small)(url)
			} else {
				Some(url.to_string())
			}
		};
		self.remote.borrow_mut().wanted(most, address)
	}

	/// Has the pictures that could not be had looked for again, those whose time has come at
	/// `now` ([`Remote::due`]).
	fn retry(&self, now: Instant) {
		for key in self.remote.borrow_mut().due(now) {
			self.pictures.again(&key);
		}
	}

	/// The host's answer for `key`: the picture's file, or none when it could not be had (it is
	/// then drawn without, and asked again later). True when it changes what is drawn.
	pub fn deliver(&self, key: &str, bytes: Option<Vec<u8>>) -> bool {
		let came = self.remote.borrow_mut().deliver(key, bytes);
		if came.is_some() {
			// Looked for again where it was drawn without it.
			self.pictures.came(key);
		}
		came == Some(true)
	}

	// ==================
	// MARK: A browser's page
	// ==================

	/// What a page is to fetch now, a key then its address, a few at a time (`Client::art_wanted`).
	pub fn page_wanted(&self) -> Vec<String> {
		let free = PAGE_FETCHES.saturating_sub(self.remote.borrow().in_air());
		let asked = self.wanted(free).into_iter();
		asked.flat_map(|(key, url)| [key, url]).collect()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const HOST: &str = "https://images.example.org/";

	const SOURCE: Source = Source {
		ruleset: "test",
		allowed: |url| url.starts_with(HOST),
		small: |url| Some(url.strip_suffix(".jpg")?.to_string() + "-small.jpg"),
		decoded: Options {
			budget: 1 << 20,
			long: 100.0,
			other: None,
		},
		decoded_tight: 1 << 19,
		fetched: Limits {
			held: 1 << 20,
			tight: 1 << 19,
			largest: 1 << 10,
		},
	};

	/// Two cards with an address, one with its file, one with an address that is not allowed.
	fn art(name: &str) -> CardArt {
		let name = format!("kit-card-art-{name}-{}", std::process::id());
		let folder = std::env::temp_dir().join(name);
		let _ = std::fs::remove_dir_all(&folder);
		std::fs::create_dir_all(folder.join("art")).unwrap();
		let put = |name: &str, text: &str| std::fs::write(folder.join(name), text).unwrap();
		put(
			"manifest.json",
			r#"{"format": 3, "kind": "arts", "id": "a", "name": "a", "version": "1", "ruleset": "test"}"#,
		);
		put(
			"index.json",
			&format!(
				r#"{{"cards": {{"one": {{"url": "{HOST}1.jpg"}}, "two": {{"url": "{HOST}2.jpg"}},
				"here": {{"file": "art/a.jpg", "url": "{HOST}3.jpg"}},
				"wrong": {{"url": "https://other.org/4.jpg"}}}}}}"#
			),
		);
		put("art/a.jpg", "picture");
		let mut art = CardArt::new(SOURCE);
		assert_eq!(art.arts.add_path(&folder), Ok(1));
		let Found::Load(read) = art.find("here") else {
			panic!("a file of the pack");
		};
		assert_eq!(read().as_deref(), Some(&b"picture"[..]));
		std::fs::remove_dir_all(&folder).unwrap();
		art
	}

	#[test]
	fn a_card_with_only_an_address_is_fetched_when_it_is_drawn() {
		let art = art("fetched");
		assert!(!art.fetching() && matches!(art.find("one"), Found::None));
		art.set_fetching(true);
		assert!(art.page_wanted().is_empty(), "nothing before a drawing");
		assert!(matches!(art.find("one"), Found::Awaited));
		assert!(matches!(art.find("wrong"), Found::None));
		assert_eq!(art.page_wanted(), ["one".into(), format!("{HOST}1.jpg")]);
		assert!(art.page_wanted().is_empty(), "asked once");
		assert!(art.deliver("one", Some(vec![1])));
		assert!(matches!(art.find("one"), Found::Bytes(bytes) if *bytes == [1]));
		assert!(matches!(art.find("two"), Found::Awaited));
		assert!(!art.deliver("two", None) && !art.deliver("here", Some(vec![1])));
		assert!(matches!(art.find("two"), Found::None));
	}

	/// Cards drawn without their picture while the network was cut have it once it is back,
	/// with nothing but time passing.
	#[test]
	fn a_picture_a_cut_network_lost_is_looked_for_again() {
		let art = art("retried");
		art.set_fetching(true);
		let mut surface = skia_safe::surfaces::raster_n32_premul((100, 140)).unwrap();
		let mut draw = || {
			let rect = Rect::from_wh(100.0, 140.0);
			(art.pictures).draw(surface.canvas(), rect, "one", || art.find("one"));
		};
		draw();
		assert_eq!(art.page_wanted().len(), 2);
		assert!(!art.deliver("one", None));
		draw();
		assert!(art.pictures.missing("one") && art.page_wanted().is_empty());
		art.pictures.poll();
		art.retry(Instant::now() + std::time::Duration::from_secs(31));
		assert!(art.pictures.poll(), "worth drawing again");
		draw();
		assert_eq!(art.page_wanted(), ["one".into(), format!("{HOST}1.jpg")]);
	}

	#[test]
	fn a_small_picture_has_its_own_address() {
		let art = art("small");
		art.set_fetching(true);
		assert_eq!(art.small_key("here"), ("here".into(), true));
		let (key, own) = art.small_key("one");
		assert!(!own && matches!(art.find(&key), Found::Awaited));
		assert_eq!(art.wanted(4), [(key, format!("{HOST}1-small.jpg"))]);
		art.find("one");
		art.wanted(4);
		art.deliver("one", Some(vec![1]));
		assert_eq!(art.small_key("one"), ("one".into(), true));
	}

	/// A page fetches few at a time, however many are drawn.
	#[test]
	fn a_page_fetches_a_few_at_a_time() {
		let art = art("few");
		art.set_fetching(true);
		art.ahead(|| art.find("two"));
		art.find("one");
		assert_eq!(art.page_wanted()[0], "one", "what is drawn goes first");
		assert_eq!(art.remote().in_air(), 2);
	}
}
