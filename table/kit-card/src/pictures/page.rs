//! A browser's page as the decoder: it has one thread to draw on, and decodes images off it.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;

use super::decode::{decoded, from_rgba, sized};
use super::{File, Pictures};

/// How many pictures the page decodes at once: the first drawn go first, and the rest wait for
/// a later drawing.
pub(super) const AHEAD: usize = 8;

/// The longest side of a picture taken from the page.
const LONGEST: u32 = 4096;

thread_local! {
	static DECODES: Cell<bool> = const { Cell::new(false) };
}

/// The page can decode images (`createImageBitmap`): it is handed the pictures to decode
/// ([`Pictures::jobs`]), and the frame no longer stops for them.
pub fn page_decodes() {
	DECODES.set(true);
}

pub(super) fn decodes() -> bool {
	DECODES.get()
}

/// A picture the page is decoding.
struct Sent {
	generation: u64,
	key: String,
	eighths: u8,
	sideways: bool,
	/// Its file, decoded here if the page cannot.
	bytes: Arc<Vec<u8>>,
}

#[derive(Default)]
pub(super) struct Page {
	/// Not taken by the page yet.
	jobs: RefCell<Vec<(u32, Arc<Vec<u8>>)>>,
	/// What the page was given or will be, by ticket.
	sent: RefCell<HashMap<u32, Sent>>,
	ticket: Cell<u32>,
}

impl Page {
	/// Drops the jobs the page has not taken.
	pub(super) fn clear(&self) {
		for (ticket, _) in self.jobs.borrow_mut().drain(..) {
			self.sent.borrow_mut().remove(&ticket);
		}
	}
}

impl Pictures {
	/// Has the page decode `file`. When it has enough, this one is handed over at a later
	/// drawing, if it is still drawn then (a card scrolled past is never decoded).
	pub(super) fn hand_over(&self, key: &str, file: File, eighths: u8) -> Result<(), File> {
		if self.page.sent.borrow().len() >= AHEAD {
			self.deferred.set(true);
			return Ok(());
		}
		let Some(bytes) = file.read() else {
			return Err(File::Bytes(Arc::default()));
		};
		self.pending.borrow_mut().insert(key.to_string());
		let ticket = self.page.ticket.get().wrapping_add(1);
		self.page.ticket.set(ticket);
		(self.page.jobs.borrow_mut()).push((ticket, bytes.clone()));
		let sent = Sent {
			generation: self.generation.get(),
			key: key.to_string(),
			eighths,
			sideways: self.sideways.contains(key),
			bytes,
		};
		self.page.sent.borrow_mut().insert(ticket, sent);
		Ok(())
	}

	/// Pictures for the page to decode, each once: a ticket and the file's bytes.
	pub fn jobs(&self) -> Vec<(u32, Arc<Vec<u8>>)> {
		self.page.jobs.take()
	}

	/// The page's answer for a ticket: the picture's size and its pixels (RGBA, not
	/// premultiplied), or none when it could not decode it (it is then decoded here). True when
	/// it changes what is drawn.
	pub fn decoded(&self, ticket: u32, size: (u32, u32), pixels: Option<Vec<u8>>) -> bool {
		let Some(sent) = self.page.sent.borrow_mut().remove(&ticket) else {
			return false;
		};
		if sent.generation != self.generation.get() {
			return false;
		}
		self.pending.borrow_mut().remove(&sent.key);
		let (width, height) = size;
		let pixels = pixels.filter(|_| width <= LONGEST && height <= LONGEST);
		let whole = pixels.and_then(|pixels| from_rgba((width as usize, height as usize), pixels));
		let image = match whole {
			Some(image) => {
				let full = image.width().max(image.height());
				sized(image, full, sent.sideways, sent.eighths)
			}
			None => decoded(&sent.bytes, sent.sideways, sent.eighths, self.other),
		};
		(self.store.borrow_mut()).insert(&sent.key, sent.eighths, image);
		self.arrive();
		true
	}
}
