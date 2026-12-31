//! Card pictures kept decoded: a table draws one by its key, and a game says where its file is.
//!
//! A picture is decoded at the size it is drawn, in eighths of its file's: a card on a table
//! needs about half its pixels across, a quarter of the memory (a JPEG decodes at that size
//! directly). A larger one serves a smaller need, and takes the smaller one's place. Each is
//! kept with mipmaps, so a small card stays smooth, and on the GPU alone once it was drawn
//! there. Past a budget of bytes, the ones used longest ago go first.
//!
//! No frame waits for a picture: threads read its file and decode it, what is drawn now before
//! what was drawn earlier, and a list scrolled fast leaves no line of cards it has passed. In a
//! browser the page decodes ([`page_decodes`]), or the drawing thread where it cannot. Until a
//! picture is there a smaller one is drawn, or none. [`Pictures::poll`] says when some came;
//! what is kept of a drawing (a card's face as an image) asks [`Pictures::waited`] whether it
//! is whole, and [`Pictures::arrived`] when it is worth drawing again.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use arbiter_x_kit::time::Instant;
use skia_safe::{Canvas, FilterMode, Image, MipmapMode, Paint, Rect, SamplingOptions};

mod decode;
#[cfg(not(target_arch = "wasm32"))]
mod line;
#[cfg(any(target_arch = "wasm32", test))]
mod page;
#[cfg(test)]
mod tests;
#[cfg(feature = "webp")]
mod webp;

pub use decode::{SMALLEST, eighths, from_rgba, whole};
use decode::{decoded, needed};
#[cfg(any(target_arch = "wasm32", test))]
pub use page::page_decodes;
#[cfg(feature = "webp")]
pub use webp::decode_webp;

/// Reads a picture's file, on the thread that decodes it.
pub type Load = Box<dyn FnOnce() -> Option<Vec<u8>> + Send>;

/// Reads a format Skia is built without here: none for the file of any other.
pub type Other = fn(&[u8]) -> Option<Image>;

/// Where a picture's file is.
pub enum Found {
	/// In memory: it was fetched.
	Bytes(Arc<Vec<u8>>),
	/// Somewhere to be read from (a pack).
	Load(Load),
	/// On its way: [`Pictures::came`] says when to look again.
	Awaited,
	/// Nowhere: it is not looked for again.
	None,
}

/// How a game's pictures are kept.
#[derive(Clone, Copy)]
pub struct Options {
	/// How many bytes of them are kept decoded.
	pub budget: usize,
	/// The long side of a picture's file, in pixels, as taken before one is read.
	pub long: f32,
	pub other: Option<Other>,
}

/// A file to decode.
enum File {
	Bytes(Arc<Vec<u8>>),
	Load(Load),
}

impl File {
	fn read(self) -> Option<Arc<Vec<u8>>> {
		match self {
			File::Bytes(bytes) => Some(bytes),
			File::Load(load) => load().map(Arc::new),
		}
	}
}

/// How long files in memory may be decoded where they are drawn, in one stretch of
/// `DECODE_WINDOW`: many of them coming at once must not hold the table still.
const DECODE_SPENT: Duration = Duration::from_millis(6);
const DECODE_WINDOW: Duration = Duration::from_millis(16);

/// The time spent decoding in the current stretch.
struct Paced {
	since: Instant,
	spent: Duration,
}

struct Kept {
	/// None: it could not be had.
	image: Option<Image>,
	/// The size it was decoded at.
	eighths: u8,
	/// The largest size asked for that could not be had: this one serves it.
	refused: u8,
	/// When it was last used (the store's own counter).
	used: u64,
}

/// The pictures decoded, one of a key, the least recently used out first past the budget.
struct Store {
	kept: HashMap<String, Kept>,
	bytes: usize,
	budget: usize,
	clock: u64,
}

impl Store {
	fn new(budget: usize) -> Store {
		Store {
			kept: HashMap::new(),
			bytes: 0,
			budget,
			clock: 0,
		}
	}

	/// What is kept for `key` that serves a need of `eighths`: one as large, or that there is
	/// none to have.
	fn serving(&self, key: &str, eighths: u8) -> Option<&Kept> {
		let kept = self.kept.get(key)?;
		let most = kept.eighths.max(kept.refused);
		(kept.image.is_none() || most >= eighths).then_some(kept)
	}

	/// The picture serving `eighths`, marked as just used.
	fn get(&mut self, key: &str, eighths: u8) -> Option<Option<Image>> {
		self.serving(key, eighths)?;
		Some(self.any(key))
	}

	/// The picture of `key` at whatever size, marked as just used.
	fn any(&mut self, key: &str) -> Option<Image> {
		let kept = self.kept.get_mut(key)?;
		self.clock += 1;
		kept.used = self.clock;
		kept.image.clone()
	}

	/// Puts `image` in place of the one kept (its copy on the GPU).
	fn replace(&mut self, key: &str, image: Image) {
		if let Some(kept) = self.kept.get_mut(key) {
			kept.image = Some(image);
		}
	}

	/// Keeps `image` unless one that serves its size is there, in place of a smaller one, then
	/// drops the least recently used past the budget. None leaves a smaller one where it is.
	fn insert(&mut self, key: &str, eighths: u8, image: Option<Image>) {
		if self.serving(key, eighths).is_some() {
			return;
		}
		if image.is_none()
			&& let Some(smaller) = self.kept.get_mut(key)
		{
			smaller.refused = eighths;
			return;
		}
		self.clock += 1;
		let used = self.clock;
		self.bytes += bytes_of(image.as_ref());
		let new = Kept {
			image,
			eighths,
			refused: 0,
			used,
		};
		if let Some(old) = self.kept.insert(key.to_string(), new) {
			self.bytes -= bytes_of(old.image.as_ref());
		}
		while self.bytes > self.budget && self.kept.len() > 1 {
			let oldest = self.kept.iter().min_by_key(|(_, kept)| kept.used);
			let Some(oldest) = oldest.map(|(key, _)| key.clone()) else {
				break;
			};
			if let Some(old) = self.kept.remove(&oldest) {
				self.bytes -= bytes_of(old.image.as_ref());
			}
		}
	}
}

/// What a picture takes in memory: four bytes a pixel, a third more for its mipmaps.
fn bytes_of(image: Option<&Image>) -> usize {
	image.map_or(0, |image| {
		image.width() as usize * image.height() as usize * 16 / 3
	})
}

/// A game's card pictures. Each call that may need a picture's file is given `find`, which says
/// where it is: it is called only when the picture is neither kept nor on its way.
pub struct Pictures {
	long: f32,
	other: Option<Other>,
	store: RefCell<Store>,
	/// Decodes where it is drawn: a screenshot has every picture in its one frame.
	at_once: Cell<bool>,
	/// Handed to a thread or to the page, not back yet.
	pending: RefCell<HashSet<String>>,
	/// Printed landscape: their files may hold them turned on their side.
	sideways: HashSet<String>,
	/// Bumped when everything is let go: older answers are dropped.
	generation: Cell<u64>,
	/// Device pixels per design unit, as last drawn (sizes what `prefetch` decodes).
	scale: Cell<f32>,
	waited: Cell<u64>,
	arrived: Cell<u64>,
	/// One waits for its turn to be decoded: draw again soon.
	deferred: Cell<bool>,
	paced: RefCell<Paced>,
	/// The threads that decode, started for the first picture.
	#[cfg(not(target_arch = "wasm32"))]
	workers: RefCell<Option<line::Workers>>,
	#[cfg(any(target_arch = "wasm32", test))]
	page: page::Page,
}

impl Pictures {
	pub fn new(options: Options) -> Pictures {
		Pictures {
			long: options.long,
			other: options.other,
			store: RefCell::new(Store::new(options.budget)),
			at_once: Cell::new(false),
			pending: RefCell::default(),
			sideways: HashSet::new(),
			generation: Cell::new(0),
			scale: Cell::new(0.0),
			waited: Cell::new(0),
			arrived: Cell::new(0),
			deferred: Cell::new(false),
			paced: RefCell::new(Paced {
				since: Instant::now(),
				spent: Duration::ZERO,
			}),
			#[cfg(not(target_arch = "wasm32"))]
			workers: RefCell::new(None),
			#[cfg(any(target_arch = "wasm32", test))]
			page: page::Page::default(),
		}
	}

	/// Decodes in the frame that draws from now on (a picture of one drawing, which must be
	/// whole), or not.
	pub fn set_at_once(&self, on: bool) {
		self.at_once.set(on);
	}

	/// Keeps up to `bytes` of them decoded: what is held past it goes as the next ones come.
	pub fn set_budget(&self, bytes: usize) {
		self.store.borrow_mut().budget = bytes;
	}

	pub fn budget(&self) -> usize {
		self.store.borrow().budget
	}

	/// The keys of the cards printed landscape: a picture of one stored on its side (its words
	/// reading upward) is turned upright. Lets go of every picture.
	pub fn set_sideways(&mut self, keys: HashSet<String>) {
		self.sideways = keys;
		self.forget();
	}

	// ==================
	// MARK: What is there
	// ==================

	/// Whether pictures asked for are still being decoded.
	pub fn waiting(&self) -> bool {
		!self.pending.borrow().is_empty()
	}

	/// Whether `key` is known to have no picture.
	pub fn missing(&self, key: &str) -> bool {
		let store = self.store.borrow();
		store.kept.get(key).is_some_and(|kept| kept.image.is_none())
	}

	/// Whether `key` was looked for and answered: a picture of any size, or that it has none.
	pub fn known(&self, key: &str) -> bool {
		self.store.borrow().kept.contains_key(key)
	}

	/// How many times a picture was asked for and not there yet: what was drawn while this
	/// changed is not whole.
	pub fn waited(&self) -> u64 {
		self.waited.get()
	}

	/// Changes whenever a picture that was waited for may be there: what was drawn without it
	/// is worth drawing again.
	pub fn arrived(&self) -> u64 {
		self.arrived.get()
	}

	/// The file of `key` came, or could not be had ([`Found::Awaited`] before): it is looked for
	/// again when it is drawn.
	pub fn came(&self, key: &str) {
		if self.missing(key) {
			self.store.borrow_mut().kept.remove(key);
		} else if let Some(smaller) = self.store.borrow_mut().kept.get_mut(key) {
			smaller.refused = 0;
		}
		self.arrive();
	}

	/// The picture `key`, which could not be had, may be now: it is looked for again, and the
	/// table is drawn again ([`Pictures::poll`]).
	pub fn again(&self, key: &str) {
		self.came(key);
		self.deferred.set(true);
	}

	/// Takes what was decoded. True when something came, or one that waited has its turn: the
	/// table is drawn again.
	pub fn poll(&self) -> bool {
		let came = self.deferred.replace(false) | self.take_decoded();
		if came {
			self.arrive();
		}
		came
	}

	/// Keeps what the threads decoded. True when something came.
	#[cfg(not(target_arch = "wasm32"))]
	fn take_decoded(&self) -> bool {
		let workers = self.workers.borrow();
		let answers = workers.iter().flat_map(|workers| workers.done.try_iter());
		let mut came = false;
		for done in answers.filter(|done| done.generation == self.generation.get()) {
			self.pending.borrow_mut().remove(&done.key);
			(self.store.borrow_mut()).insert(&done.key, done.eighths, done.image);
			came = true;
		}
		came
	}

	/// The page gives what it decoded by itself ([`Pictures::decoded`]).
	#[cfg(target_arch = "wasm32")]
	fn take_decoded(&self) -> bool {
		false
	}

	/// Lets go of every picture, and of those on their way (low memory, the app in the
	/// background, other files for the same keys): they are decoded again when they are drawn.
	pub fn forget(&self) {
		let mut store = self.store.borrow_mut();
		store.kept.clear();
		store.bytes = 0;
		self.pending.borrow_mut().clear();
		self.generation.set(self.generation.get() + 1);
		#[cfg(not(target_arch = "wasm32"))]
		if let Some(workers) = self.workers.borrow().as_ref() {
			workers.clear();
		}
		#[cfg(any(target_arch = "wasm32", test))]
		self.page.clear();
		self.arrive();
	}

	fn arrive(&self) {
		self.arrived.set(self.arrived.get() + 1);
	}

	// ==================
	// MARK: Drawing
	// ==================

	/// Draws the picture `key` over `rect`. False, and nothing drawn, while it is not there.
	pub fn draw(
		&self,
		canvas: &Canvas,
		rect: Rect,
		key: &str,
		find: impl FnOnce() -> Found,
	) -> bool {
		self.draw_part(canvas, rect, key, Rect::from_wh(1.0, 1.0), find)
	}

	/// Draws `part` of the picture `key` (fractions of its width and height) over `rect`.
	pub fn draw_part(
		&self,
		canvas: &Canvas,
		rect: Rect,
		key: &str,
		part: Rect,
		find: impl FnOnce() -> Found,
	) -> bool {
		let Some(image) = self.image(canvas, key, rect, part, find) else {
			return false;
		};
		let (width, height) = (image.width() as f32, image.height() as f32);
		let from = Rect::from_ltrb(
			part.left * width,
			part.top * height,
			part.right * width,
			part.bottom * height,
		);
		// Smooth edges on a card that leans.
		let mut paint = Paint::default();
		paint.set_anti_alias(true);
		canvas.draw_image_rect_with_sampling_options(
			&image,
			Some((&from, skia_safe::canvas::SrcRectConstraint::Fast)),
			rect,
			SamplingOptions::new(FilterMode::Linear, MipmapMode::Linear),
			&paint,
		);
		true
	}

	/// The whole picture `key`, upright, large enough for its part `part` (fractions of it) to
	/// cover `dest` on `canvas`; a smaller one, or none, until it is there.
	pub fn image(
		&self,
		canvas: &Canvas,
		key: &str,
		dest: Rect,
		part: Rect,
		find: impl FnOnce() -> Found,
	) -> Option<Image> {
		let scale = canvas.local_to_device_as_3x3().max_scale();
		let scale = if scale > 0.0 { scale } else { 1.0 };
		self.scale.set(scale);
		let size = (dest.width() * scale, dest.height() * scale);
		let long = needed(size, part, self.sideways.contains(key));
		let off = !self.at_once.get();
		let image = self.get(key, eighths(long, self.long), off, Some(0), find)?;
		Some(self.on_gpu(canvas, key, image))
	}

	/// The picture `key` at `eighths` of its file's size, for a drawing that shows little of it
	/// (a blurred wall of art): never decoded in the frame, even for a screenshot, and kept in
	/// line however long it takes.
	pub fn small(
		&self,
		canvas: &Canvas,
		key: &str,
		eighths: u8,
		find: impl FnOnce() -> Found,
	) -> Option<Image> {
		let image = self.get(key, eighths, true, None, find)?;
		Some(self.on_gpu(canvas, key, image))
	}

	/// Whether [`Pictures::small`] has it: it is asked for ahead of its first drawing.
	pub fn ready(&self, key: &str, eighths: u8, find: impl FnOnce() -> Found) -> bool {
		self.get(key, eighths, true, None, find).is_some()
	}

	/// Has the pictures of `keys` decoded ahead, those not kept or on their way, for cards of
	/// `size` (design units, upright) that show `part` of them. `stay`: they stay wanted (a
	/// game's decks), however long it takes; else they are what a list shows now and is about to
	/// show, asked again at each drawing: decoded before what was asked earlier, and dropped
	/// once passed. A browser decodes what it draws: there, `find` is only asked where each is,
	/// so that what must be fetched is.
	pub fn prefetch<'a>(
		&self,
		keys: impl IntoIterator<Item = &'a str>,
		size: (f32, f32),
		part: Rect,
		stay: bool,
		find: impl Fn(&str) -> Found,
	) {
		if cfg!(target_arch = "wasm32") {
			for key in keys {
				find(key);
			}
			return;
		}
		// Before anything is drawn: a high density screen.
		let scale = match self.scale.get() {
			0.0 => 2.0,
			scale => scale,
		};
		let (width, height) = (size.0 * scale, size.1 * scale);
		let mut place = 0;
		for key in keys {
			let sideways = self.sideways.contains(key);
			let size = if sideways {
				(height, width)
			} else {
				(width, height)
			};
			let eighths = eighths(needed(size, part, sideways), self.long);
			let kept = self.store.borrow().serving(key, eighths).is_some();
			if kept || self.pending.borrow().contains(key) {
				continue;
			}
			let file = match find(key) {
				Found::Bytes(bytes) => File::Bytes(bytes),
				Found::Load(load) => File::Load(load),
				Found::Awaited | Found::None => continue,
			};
			let place_now = (!stay).then_some(place);
			if self.start(key, file, eighths, place_now).is_err() {
				return;
			}
			place += 1;
		}
	}

	/// The picture for a need of `eighths`. `off`: decoded off this thread where it can be, at
	/// `place` in the line.
	fn get(
		&self,
		key: &str,
		eighths: u8,
		off: bool,
		place: Option<usize>,
		find: impl FnOnce() -> Found,
	) -> Option<Image> {
		if let Some(found) = self.store.borrow_mut().get(key, eighths) {
			return found;
		}
		if off && self.pending.borrow().contains(key) {
			return self.later(key);
		}
		let mut file = match find() {
			Found::Bytes(bytes) => File::Bytes(bytes),
			Found::Load(load) => File::Load(load),
			Found::Awaited => return self.later(key),
			Found::None => {
				let mut store = self.store.borrow_mut();
				store.insert(key, eighths, None);
				return store.any(key);
			}
		};
		if off {
			match self.start(key, file, eighths, place) {
				Ok(()) => return self.later(key),
				Err(back) => file = back,
			}
		}
		let fetched = matches!(file, File::Bytes(_));
		if fetched && !self.may_decode() {
			self.deferred.set(true);
			return self.later(key);
		}
		let start = Instant::now();
		let sideways = self.sideways.contains(key);
		let bytes = file.read();
		let image = bytes.and_then(|bytes| decoded(&bytes, sideways, eighths, self.other));
		if fetched {
			self.paced.borrow_mut().spent += start.elapsed();
		}
		let mut store = self.store.borrow_mut();
		store.insert(key, eighths, image);
		store.any(key)
	}

	/// What is drawn while the picture wanted is on its way: a smaller one (a window that grew),
	/// or none.
	fn later(&self, key: &str) -> Option<Image> {
		self.waited.set(self.waited.get() + 1);
		self.store.borrow_mut().any(key)
	}

	/// Whether a file in memory may be decoded here now (`DECODE_SPENT` in each
	/// `DECODE_WINDOW`).
	fn may_decode(&self) -> bool {
		let mut paced = self.paced.borrow_mut();
		if paced.since.elapsed() >= DECODE_WINDOW {
			paced.since = Instant::now();
			paced.spent = Duration::ZERO;
		}
		paced.spent < DECODE_SPENT
	}

	/// Has `file` decoded off this thread: by the page, or by the threads at `place` from the
	/// front of their line (none: at its end, and never dropped). Gives it back when there is
	/// nobody to do it.
	fn start(&self, key: &str, file: File, eighths: u8, place: Option<usize>) -> Result<(), File> {
		#[cfg(any(target_arch = "wasm32", test))]
		if page::decodes() {
			return self.hand_over(key, file, eighths);
		}
		#[cfg(target_arch = "wasm32")]
		{
			let _ = place;
			Err(file)
		}
		#[cfg(not(target_arch = "wasm32"))]
		{
			let mut workers = self.workers.borrow_mut();
			if workers.is_none() {
				*workers = line::Workers::start(self.other);
			}
			let Some(workers) = workers.as_ref() else {
				return Err(file);
			};
			let job = line::Job {
				generation: self.generation.get(),
				key: key.to_string(),
				file,
				sideways: self.sideways.contains(key),
				eighths,
				stays: place.is_none(),
			};
			let dropped = workers.send(job, place)?;
			let mut pending = self.pending.borrow_mut();
			pending.insert(key.to_string());
			for gone in dropped {
				pending.remove(&gone);
			}
			Ok(())
		}
	}

	/// The picture as a GPU texture when `canvas` draws on one, kept in place of the copy in
	/// memory (which the GPU would otherwise copy again into its own cache). Not counted in the
	/// GPU's budget: this store's bounds it.
	fn on_gpu(&self, canvas: &Canvas, key: &str, image: Image) -> Image {
		if image.is_texture_backed() {
			return image;
		}
		#[cfg(not(target_arch = "wasm32"))]
		let texture = canvas.direct_context().and_then(|mut context| {
			image.new_texture_image_budgeted(
				&mut context,
				skia_safe::gpu::Mipmapped::Yes,
				skia_safe::gpu::Budgeted::No,
			)
		});
		// Graphite, a browser's GPU.
		#[cfg(target_arch = "wasm32")]
		let texture = canvas.recorder().and_then(|recorder| {
			let mipmapped = skia_safe::image::RequiredProperties { mipmapped: true };
			recorder.texture_from_image(&image, mipmapped)
		});
		let Some(texture) = texture else {
			return image;
		};
		self.store.borrow_mut().replace(key, texture.clone());
		texture
	}
}
