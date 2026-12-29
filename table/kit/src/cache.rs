//! An image cache for immediate-mode drawing on the CPU: a costly thing (a card face with its
//! text laid out, a shadow, a gradient that fills the screen, a fan of turned cards) is drawn
//! once into an image at the size it has on screen, then copied every frame. Copies land on
//! whole device pixels, one to one, so they are plain blits and stay sharp; on a canvas that
//! turns, the image is drawn through the turn.
//!
//! The cache holds up to a byte budget; past it, the least recently used images go first (a
//! page full of new cards does not throw away the screen's backgrounds).
//!
//! A browser keeps images too: laying text out again and blurring again each frame costs more
//! there than a copy. A key is kept as its hash, so naming what is drawn allocates nothing.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hash, Hasher};

use skia_safe::{
	Canvas, Color, FilterMode, Image, MipmapMode, Paint, Point, Rect, SamplingOptions,
};

use crate::draw::similarity_scale;

struct Entry {
	image: Image,
	bytes: usize,
	/// When it was last drawn (the cache's own counter).
	used: u64,
}

/// The hasher of a map whose keys are hashes already (`key_of`): the key is the hash.
#[derive(Debug, Clone, Copy, Default)]
pub struct Passed(u64);

impl Hasher for Passed {
	fn finish(&self) -> u64 {
		self.0
	}

	fn write(&mut self, bytes: &[u8]) {
		for byte in bytes {
			self.0 = self.0.rotate_left(8) ^ u64::from(*byte);
		}
	}

	fn write_u64(&mut self, key: u64) {
		self.0 = key;
	}
}

/// A map keyed by a hash (`key_of`), which is not hashed a second time.
pub type Hashed<V> = HashMap<u64, V, BuildHasherDefault<Passed>>;

#[derive(Default)]
struct Store {
	images: Hashed<Entry>,
	bytes: usize,
	clock: u64,
}

/// The hash of what names a drawing: a text, or a tuple of every state that changes it.
pub fn key_of(named: impl Hash) -> u64 {
	let mut hasher = std::collections::hash_map::DefaultHasher::new();
	named.hash(&mut hasher);
	hasher.finish()
}

/// The hash of a formatted key (`format_args!`), written straight into the hasher: no text
/// is built.
pub fn key_of_args(named: std::fmt::Arguments) -> u64 {
	struct Sink(std::collections::hash_map::DefaultHasher);
	impl std::fmt::Write for Sink {
		fn write_str(&mut self, part: &str) -> std::fmt::Result {
			self.0.write(part.as_bytes());
			Ok(())
		}
	}
	let mut sink = Sink(std::collections::hash_map::DefaultHasher::new());
	// Writing into a hasher cannot fail.
	let _ = std::fmt::write(&mut sink, named);
	sink.0.finish()
}

/// Lets go of everything the kit keeps for this thread (halos, gradients, paragraphs): low
/// memory, a new window size, and a window about to close, since what was drawn on the GPU
/// must go before the GPU does. A cache the kit keeps per thread is emptied here.
pub fn forget_thread() {
	crate::ui::forget_glows();
	crate::draw::forget_gradients();
	crate::para::forget();
}

/// How a surface a cache drew into becomes the image it keeps (`set_snapshot`).
static SNAPSHOT: std::sync::OnceLock<fn(&mut skia_safe::Surface) -> Image> =
	std::sync::OnceLock::new();

/// Sets how a finished surface becomes an image, once, for a host whose GPU backend has a
/// cheaper way than `Surface::image_snapshot` (Graphite's copies the whole texture; the
/// surface is not drawn into again, so its own texture can be the image).
pub fn set_snapshot(take: fn(&mut skia_safe::Surface) -> Image) {
	let _ = SNAPSHOT.set(take);
}

fn snapshot(surface: &mut skia_safe::Surface) -> Image {
	match SNAPSHOT.get() {
		Some(take) => take(surface),
		None => surface.image_snapshot(),
	}
}

/// Drawn images by key, up to a byte budget (least recently used out first).
pub struct ImageCache {
	store: RefCell<Store>,
	budget: usize,
	/// The bytes kept now: the budget, or twice the largest image kept since the last
	/// `clear` when that is more (a layer the size of the screen), so that one image never
	/// takes the room of all the others.
	room: std::cell::Cell<usize>,
	/// No new image is made: what is not kept yet is drawn directly (`set_passing`).
	passing: std::cell::Cell<bool>,
}

impl ImageCache {
	/// A cache that keeps up to `budget` bytes of images.
	pub fn new(budget: usize) -> ImageCache {
		ImageCache {
			store: RefCell::new(Store::default()),
			budget,
			room: std::cell::Cell::new(budget),
			passing: std::cell::Cell::new(false),
		}
	}

	/// While on, what is not kept yet is drawn directly and not kept: for sizes that last one
	/// frame (a window being resized), where every image would be made for nothing and push
	/// out the ones worth keeping.
	pub fn set_passing(&self, on: bool) {
		self.passing.set(on);
	}

	/// Forgets every image (what they show changed: a theme, an art pack).
	pub fn clear(&self) {
		let mut store = self.store.borrow_mut();
		store.images.clear();
		store.bytes = 0;
		self.room.set(self.budget);
	}

	/// How many bytes of images are kept.
	pub fn bytes(&self) -> usize {
		self.store.borrow().bytes
	}

	/// How many images are kept.
	pub fn len(&self) -> usize {
		self.store.borrow().images.len()
	}

	pub fn is_empty(&self) -> bool {
		self.store.borrow().images.is_empty()
	}

	/// Draws what `draw` draws into `rect` (and `margin` around it, for a shadow) from an
	/// image made the first time at the size it has on screen. `key` names what is drawn and
	/// every state that changes it; the size in pixels is added. A canvas that skews or has a
	/// perspective draws directly.
	pub fn cached(
		&self,
		canvas: &Canvas,
		rect: Rect,
		margin: f32,
		key: &str,
		draw: impl FnOnce(&Canvas, Rect),
	) {
		self.cached_when(canvas, rect, margin, key, |canvas, rect| {
			draw(canvas, rect);
			true
		});
	}

	/// As `cached`, but the image is kept only when `draw` says it is whole (true): what was
	/// drawn while a part of it was still on its way is drawn again the next time.
	pub fn cached_when(
		&self,
		canvas: &Canvas,
		rect: Rect,
		margin: f32,
		key: &str,
		draw: impl FnOnce(&Canvas, Rect) -> bool,
	) {
		self.keyed_when(canvas, rect, margin, key_of(key), draw);
	}

	/// As `cached_when`, named by a hash (`key_of`, `key_of_args`): what is drawn every frame
	/// needs no text for its name.
	pub fn keyed_when(
		&self,
		canvas: &Canvas,
		rect: Rect,
		margin: f32,
		key: u64,
		draw: impl FnOnce(&Canvas, Rect) -> bool,
	) {
		self.keyed_until(canvas, rect, margin, key, None, draw);
	}

	/// As `keyed_when`, but an image that is not whole is kept too, under `partial`, when
	/// one is given: a name that changes when a missing part may have come (a count of
	/// arrivals). Until then the partial image is copied as a whole one is, and not drawn
	/// again at every frame.
	pub fn keyed_until(
		&self,
		canvas: &Canvas,
		rect: Rect,
		margin: f32,
		key: u64,
		partial: Option<u64>,
		draw: impl FnOnce(&Canvas, Rect) -> bool,
	) {
		self.keep(canvas, rect, margin, (key, partial), 1.0, draw);
	}

	/// As `keyed_until` with no margin, the image made at `detail` of the screen's
	/// resolution (0.5: a quarter of the bytes) and stretched when drawn: for what is soft
	/// anyway, a blurred picture the size of the screen or larger.
	pub fn keyed_soft(
		&self,
		canvas: &Canvas,
		rect: Rect,
		key: u64,
		partial: Option<u64>,
		detail: f32,
		draw: impl FnOnce(&Canvas, Rect) -> bool,
	) {
		self.keep(canvas, rect, 0.0, (key, partial), detail, draw);
	}

	fn keep(
		&self,
		canvas: &Canvas,
		rect: Rect,
		margin: f32,
		(key, partial): (u64, Option<u64>),
		detail: f32,
		draw: impl FnOnce(&Canvas, Rect) -> bool,
	) {
		let sharp = detail >= 1.0;
		let Some(scale) = similarity_scale(canvas) else {
			draw(canvas, rect);
			return;
		};
		let scale = if sharp { scale } else { scale * detail };
		let outer = rect.with_outset((margin, margin));
		let (w, h) = (
			(outer.width() * scale).ceil().max(1.0) as i32,
			(outer.height() * scale).ceil().max(1.0) as i32,
		);
		let bytes = w as usize * h as usize * 4;
		let full = key_of((key, w, h));
		let partial = partial.map(|partial| key_of((key, w, h, partial)));
		let found = {
			let mut store = self.store.borrow_mut();
			store.clock += 1;
			let now = store.clock;
			let mut kept = |key: u64| {
				store.images.get_mut(&key).map(|entry| {
					entry.used = now;
					entry.image.clone()
				})
			};
			kept(full).or_else(|| partial.and_then(&mut kept))
		};
		let image = match found {
			Some(image) => image,
			// Not kept: sizes that last a frame, and an image past twice the budget.
			None if self.passing.get() || bytes > self.budget.saturating_mul(2) => {
				draw(canvas, rect);
				return;
			}
			None => {
				// Made like the canvas's own surface: on the GPU when it draws there (the image
				// then stays in the GPU's memory), else in memory.
				let info = skia_safe::ImageInfo::new_n32_premul((w, h), None);
				let made = canvas
					.new_surface(&info, None)
					.or_else(|| skia_safe::surfaces::raster_n32_premul((w, h)));
				let Some(mut surface) = made else {
					draw(canvas, rect);
					return;
				};
				let target = surface.canvas();
				target.clear(Color::TRANSPARENT);
				target.scale((scale, scale));
				target.translate((-outer.left, -outer.top));
				let whole = draw(target, rect);
				let image = snapshot(&mut surface);
				if let Some(key) = if whole { Some(full) } else { partial } {
					self.insert(key, image.clone(), bytes);
				}
				image
			}
		};
		// Not turned: copied at whole device pixels, one to one (a blit, and sharp); a picture
		// placed between pixels would be filtered at every pixel, every frame.
		let m = canvas.local_to_device_as_3x3();
		// A mirrored canvas draws the image through its matrix, as a turned one does.
		if sharp && m.skew_x() == 0.0 && m.skew_y() == 0.0 && m.scale_x() > 0.0 && m.scale_y() > 0.0
		{
			let at = m.map_point(Point::new(outer.left, outer.top));
			canvas.save();
			canvas.reset_matrix();
			canvas.draw_image(&image, (at.x.round(), at.y.round()), None);
			canvas.restore();
			return;
		}
		let dest = Rect::from_xywh(outer.left, outer.top, w as f32 / scale, h as f32 / scale);
		// A quarter turn: moved to whole device pixels, so each of the image's pixels is one
		// of the screen's and its text stays sharp (an exhausted card is most of a table).
		let quarter = sharp && m.scale_x().abs() < 1e-4 && m.scale_y().abs() < 1e-4;
		canvas.save();
		if quarter {
			let (mapped, _) = m.map_rect(dest);
			let nudge = (
				mapped.left.round() - mapped.left,
				mapped.top.round() - mapped.top,
			);
			let mut moved = skia_safe::Matrix::translate(nudge);
			moved.pre_concat(&m);
			canvas.set_matrix(&skia_safe::M44::from(moved));
		}
		canvas.draw_image_rect_with_sampling_options(
			&image,
			None,
			dest,
			SamplingOptions::new(FilterMode::Linear, MipmapMode::None),
			&Paint::default(),
		);
		canvas.restore();
	}

	/// Keeps an image, making room first by dropping the least recently used ones.
	fn insert(&self, key: u64, image: Image, bytes: usize) {
		let mut store = self.store.borrow_mut();
		if bytes > self.room.get() / 2 {
			self.room.set(bytes * 2);
		}
		let room = self.room.get();
		if store.bytes + bytes > room {
			// Room for the new image and an eighth of the budget more, oldest first, so the
			// next few images need no trim (one sort per trim).
			let mut order: Vec<(u64, u64)> = store
				.images
				.iter()
				.map(|(key, entry)| (entry.used, *key))
				.collect();
			order.sort_unstable();
			let goal = room.saturating_sub(bytes.max(room / 8));
			for (_, old) in order {
				if store.bytes <= goal {
					break;
				}
				if let Some(entry) = store.images.remove(&old) {
					store.bytes -= entry.bytes;
				}
			}
		}
		store.clock += 1;
		let used = store.clock;
		store.bytes += bytes;
		if let Some(old) = store.images.insert(key, Entry { image, bytes, used }) {
			store.bytes -= old.bytes;
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn draw_into(cache: &ImageCache, key: &str, size: f32) {
		let mut surface = skia_safe::surfaces::raster_n32_premul((64, 64)).unwrap();
		cache.cached(
			surface.canvas(),
			Rect::from_xywh(0.0, 0.0, size, size),
			0.0,
			key,
			|canvas, rect| {
				canvas.draw_rect(rect, &crate::draw::fill(Color::WHITE));
			},
		);
	}

	#[test]
	fn the_least_recently_used_go_first() {
		// Room for two 32 by 32 images (4 KB each), not three.
		let cache = ImageCache::new(10_000);
		draw_into(&cache, "a", 32.0);
		draw_into(&cache, "b", 32.0);
		draw_into(&cache, "a", 32.0);
		draw_into(&cache, "c", 32.0);
		let store = cache.store.borrow();
		let named = |key: &str| key_of((key_of(key), 32, 32));
		assert!(store.images.contains_key(&named("a")), "used last: kept");
		assert!(
			!store.images.contains_key(&named("b")),
			"least recently used: dropped"
		);
		assert!(store.images.contains_key(&named("c")));
		assert!(store.bytes <= 10_000);
	}

	/// One image near the budget's size stays, with room for the small ones beside it.
	#[test]
	fn an_image_near_the_budget_is_not_drawn_at_every_frame() {
		let cache = ImageCache::new(10_000);
		let mut surface = skia_safe::surfaces::raster_n32_premul((64, 64)).unwrap();
		let drawn = std::cell::Cell::new(0);
		for frame in 0..40 {
			// 48 by 48: 9 KB of the 10 kept.
			cache.keyed_when(
				surface.canvas(),
				Rect::from_xywh(0.0, 0.0, 48.0, 48.0),
				0.0,
				7,
				|_, _| {
					drawn.set(drawn.get() + 1);
					true
				},
			);
			draw_into(&cache, &format!("small {frame}"), 16.0);
		}
		assert_eq!(drawn.get(), 1, "kept, whatever came after it");
		assert!(cache.bytes() <= 2 * 48 * 48 * 4);
		// Far past the budget, an image is drawn and not kept.
		cache.clear();
		draw_into(&cache, "huge", 64.0);
		draw_into(&cache, "huge", 80.0);
		assert_eq!(cache.len(), 1, "80 by 80 is 25 KB: over twice the budget");
	}

	/// What is not whole is kept under its partial name, and drawn again when that changes.
	#[test]
	fn a_partial_image_is_kept_until_its_name_changes() {
		let cache = ImageCache::new(100_000);
		let mut surface = skia_safe::surfaces::raster_n32_premul((64, 64)).unwrap();
		let drawn = std::cell::Cell::new(0);
		let mut draw = |arrivals: u64, whole: bool| {
			cache.keyed_until(
				surface.canvas(),
				Rect::from_xywh(0.0, 0.0, 16.0, 16.0),
				0.0,
				7,
				Some(arrivals),
				|_, _| {
					drawn.set(drawn.get() + 1);
					whole
				},
			);
		};
		draw(0, false);
		draw(0, false);
		assert_eq!(drawn.get(), 1, "kept while nothing came");
		draw(1, false);
		assert_eq!(drawn.get(), 2, "something came: drawn again");
		draw(2, true);
		draw(3, true);
		draw(4, false);
		assert_eq!(drawn.get(), 3, "whole: kept whatever comes");
	}
}
