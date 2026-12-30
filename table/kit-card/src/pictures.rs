//! Card pictures kept decoded: a game says how the bytes of one are read, a table draws it by
//! its key. A picture is decoded on a thread of its own (on the caller's in a browser), at half
//! its size when it is drawn small, with mipmaps so it stays sharp at every size; the ones used
//! longest ago go first past a byte budget.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use arbiter_x_kit::draw::similarity_scale;
use skia_safe::{
	Canvas, Codec, Data, FilterMode, Image, MipmapMode, Paint, Rect, SamplingOptions,
	image::CachingHint,
};

/// How a game reads the file of a picture: none when it has none of this key.
pub type Read = Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;

/// How much larger than half its size a picture may be drawn from its half.
const STRETCH: f32 = 1.1;

struct Kept {
	/// None: it could not be read.
	image: Option<Image>,
	/// Decoded at half its size.
	half: bool,
	/// The file's long side, in pixels.
	long: f32,
	/// When it was last drawn (the store's own counter).
	used: u64,
}

impl Kept {
	/// Whether it is sharp enough for a long side of that many device pixels.
	fn serves(&self, long: f32) -> bool {
		self.image.is_none() || !self.half || long <= self.long / 2.0 * STRETCH
	}

	/// What it takes in memory: four bytes a pixel, a third more for its mipmaps.
	fn bytes(&self) -> usize {
		self.image.as_ref().map_or(0, |image| {
			image.width() as usize * image.height() as usize * 16 / 3
		})
	}
}

#[derive(Default)]
struct Store {
	kept: HashMap<String, Kept>,
	bytes: usize,
	clock: u64,
	/// Asked of the thread, not there yet: the key, and whether whole.
	asked: HashSet<(String, bool)>,
}

/// A picture asked, and one decoded: its key, whether whole, the image, the file's long side.
type Done = (String, bool, Option<(Image, f32)>);

#[cfg(not(target_arch = "wasm32"))]
struct Worker {
	jobs: std::sync::mpsc::Sender<(String, bool)>,
	done: std::sync::mpsc::Receiver<Done>,
}

pub struct Pictures {
	read: Read,
	budget: usize,
	/// Decodes where it is drawn: a screenshot has every picture in its one frame.
	at_once: bool,
	store: RefCell<Store>,
	#[cfg(not(target_arch = "wasm32"))]
	worker: Option<Worker>,
}

impl Pictures {
	/// Pictures read by `read`, up to `budget` bytes of them kept decoded.
	pub fn new(read: Read, budget: usize) -> Pictures {
		Pictures {
			#[cfg(not(target_arch = "wasm32"))]
			worker: Worker::start(read.clone()),
			read,
			budget,
			at_once: false,
			store: RefCell::default(),
		}
	}

	/// Decodes on the caller's thread from now on, or not.
	pub fn set_at_once(&mut self, on: bool) {
		self.at_once = on;
	}

	/// Takes what the thread decoded. True when something came: the table is drawn again.
	#[cfg(not(target_arch = "wasm32"))]
	pub fn poll(&self) -> bool {
		let mut came = false;
		if let Some(worker) = &self.worker {
			while let Ok(done) = worker.done.try_recv() {
				self.keep(done);
				came = true;
			}
		}
		came
	}

	/// In a browser a picture is there as soon as it is asked for.
	#[cfg(target_arch = "wasm32")]
	pub fn poll(&self) -> bool {
		false
	}

	/// Whether pictures drawn are still on their way.
	pub fn waiting(&self) -> bool {
		!self.store.borrow().asked.is_empty()
	}

	/// Whether `key` is known to have no picture.
	pub fn missing(&self, key: &str) -> bool {
		let store = self.store.borrow();
		store.kept.get(key).is_some_and(|kept| kept.image.is_none())
	}

	/// Draws the picture `key` over `rect`. False, and nothing drawn, while it is not there:
	/// it is asked for, and [`Pictures::poll`] says when it came.
	pub fn draw(&self, canvas: &Canvas, rect: Rect, key: &str) -> bool {
		self.draw_part(canvas, rect, key, Rect::from_wh(1.0, 1.0))
	}

	/// Draws `part` of the picture `key` (fractions of its width and height) over `rect`.
	pub fn draw_part(&self, canvas: &Canvas, rect: Rect, key: &str, part: Rect) -> bool {
		let scale = similarity_scale(canvas).unwrap_or(1.0);
		let long = (rect.width() / part.width()).max(rect.height() / part.height()) * scale;
		let Some(image) = self.get(key, long) else {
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

	/// The picture for a long side of `long` device pixels, or a smaller one until it comes.
	fn get(&self, key: &str, long: f32) -> Option<Image> {
		let mut whole = false;
		{
			let mut store = self.store.borrow_mut();
			store.clock += 1;
			let clock = store.clock;
			if let Some(kept) = store.kept.get_mut(key) {
				kept.used = clock;
				if kept.serves(long) {
					return kept.image.clone();
				}
				whole = true;
			}
		}
		self.ask(key, whole);
		let store = self.store.borrow();
		store.kept.get(key)?.image.clone()
	}

	fn ask(&self, key: &str, whole: bool) {
		#[cfg(not(target_arch = "wasm32"))]
		if !self.at_once
			&& let Some(worker) = &self.worker
		{
			let job = (key.to_string(), whole);
			let mut store = self.store.borrow_mut();
			if store.asked.contains(&job) {
				return;
			}
			if worker.jobs.send(job.clone()).is_ok() {
				store.asked.insert(job);
				return;
			}
		}
		let image = (self.read)(key).and_then(|bytes| decode(&bytes, whole));
		self.keep((key.to_string(), whole, image));
	}

	fn keep(&self, (key, whole, image): Done) {
		let mut store = self.store.borrow_mut();
		let job = (key, whole);
		store.asked.remove(&job);
		let key = job.0;
		// A half that comes after the whole one is of no use.
		if store.kept.get(&key).is_some_and(|kept| !kept.half) {
			return;
		}
		store.clock += 1;
		let (image, long) = image.map_or((None, 0.0), |(image, long)| (Some(image), long));
		let new = Kept {
			image,
			half: !whole,
			long,
			used: store.clock,
		};
		store.bytes += new.bytes();
		if let Some(old) = store.kept.insert(key, new) {
			store.bytes -= old.bytes();
		}
		while store.bytes > self.budget && store.kept.len() > 1 {
			let oldest = store.kept.iter().filter(|(_, kept)| kept.image.is_some());
			let oldest = oldest.min_by_key(|(_, kept)| kept.used);
			let Some(oldest) = oldest.map(|(key, _)| key.clone()) else {
				break;
			};
			if let Some(old) = store.kept.remove(&oldest) {
				store.bytes -= old.bytes();
			}
		}
	}

	/// Lets go of every picture: a client asked to free its memory.
	pub fn forget(&self) {
		let mut store = self.store.borrow_mut();
		store.kept.clear();
		store.bytes = 0;
	}
}

#[cfg(not(target_arch = "wasm32"))]
impl Worker {
	/// The thread that decodes: it ends with the `Pictures` it works for.
	fn start(read: Read) -> Option<Worker> {
		let (jobs, inbox) = std::sync::mpsc::channel::<(String, bool)>();
		let (outbox, done) = std::sync::mpsc::channel();
		let work = move || {
			for (key, whole) in inbox {
				let image = read(&key).and_then(|bytes| decode(&bytes, whole));
				if outbox.send((key, whole, image)).is_err() {
					break;
				}
			}
		};
		let thread = std::thread::Builder::new().name("card-pictures".into());
		thread.spawn(work).ok()?;
		Some(Worker { jobs, done })
	}
}

/// The image of a file, whole or at half its size, with its mipmaps, and the file's long side.
fn decode(bytes: &[u8], whole: bool) -> Option<(Image, f32)> {
	let mut codec = Codec::from_data(Data::new_copy(bytes))?;
	let full = codec.dimensions();
	// A JPEG is read at half its size directly; what cannot be is read whole.
	let size = codec.get_scaled_dimensions(if whole { 1.0 } else { 0.5 });
	let info = codec.info().with_dimensions(size);
	let image = codec.get_image(info, None).ok()?;
	let image = image
		.make_raster_image(None, CachingHint::Allow)
		.unwrap_or(image);
	let image = image.with_default_mipmaps().unwrap_or(image);
	Some((image, full.width.max(full.height) as f32))
}

#[cfg(test)]
mod tests {
	use super::*;
	use skia_safe::{Color, EncodedImageFormat, surfaces};

	/// A picture 400 by 560 of one color, as a file.
	fn file(color: Color) -> Vec<u8> {
		let mut surface = surfaces::raster_n32_premul((400, 560)).unwrap();
		surface.canvas().clear(color);
		let image = surface.image_snapshot();
		let data = image.encode(None, EncodedImageFormat::PNG, None).unwrap();
		data.as_bytes().to_vec()
	}

	fn pictures(budget: usize) -> Pictures {
		let read = |key: &str| match key {
			"none" => None,
			"broken" => Some(vec![1, 2, 3]),
			_ => Some(file(Color::RED)),
		};
		Pictures::new(Arc::new(read), budget)
	}

	fn drawn(pictures: &Pictures, key: &str) -> (bool, Color) {
		let mut surface = surfaces::raster_n32_premul((100, 140)).unwrap();
		let came = pictures.draw(surface.canvas(), Rect::from_wh(100.0, 140.0), key);
		let image = surface.image_snapshot();
		(came, image.peek_pixels().unwrap().get_color((50, 70)))
	}

	#[test]
	fn a_picture_is_drawn_once_its_thread_has_it() {
		let pictures = pictures(64 << 20);
		assert!(!drawn(&pictures, "a").0, "only asked for");
		assert!(pictures.waiting());
		while !pictures.poll() {
			std::thread::sleep(std::time::Duration::from_millis(1));
		}
		assert!(!pictures.waiting());
		assert_eq!(drawn(&pictures, "a"), (true, Color::RED));
	}

	#[test]
	fn what_cannot_be_read_is_missing_and_asked_once() {
		let mut pictures = pictures(64 << 20);
		pictures.set_at_once(true);
		for key in ["none", "broken"] {
			assert!(!pictures.missing(key));
			assert!(!drawn(&pictures, key).0);
			assert!(pictures.missing(key));
		}
		assert!(drawn(&pictures, "a").0);
		assert!(!pictures.missing("a"));
	}

	#[test]
	fn the_budget_lets_go_of_what_was_used_longest_ago() {
		// A picture of 400 by 560 takes 1.2 MB: two fit.
		let mut pictures = pictures(2_500_000);
		pictures.set_at_once(true);
		for key in ["a", "b", "a", "c"] {
			assert!(drawn(&pictures, key).0);
		}
		let store = pictures.store.borrow();
		let mut kept: Vec<&str> = store.kept.keys().map(String::as_str).collect();
		kept.sort_unstable();
		assert!(store.bytes <= pictures.budget && kept.contains(&"c"));
		if kept.len() == 2 {
			assert_eq!(kept, ["a", "c"]);
		}
	}
}
