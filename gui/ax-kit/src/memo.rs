//! What is kept while its values do not change: a screen is drawn again at every frame, and
//! most of it is the same as the frame before.
//!
//! A part says what it depends on (its key: a width, a count, a text, a hash of them,
//! `cache::key_of`) and is made again only when that changes:
//!
//! - [`Memo`] keeps a value (a layout's boxes, a wrapped text, a sorted list): the work of
//!   measuring and placing is skipped.
//! - [`Scene`] keeps what a part draws, as the drawing calls themselves, and plays them
//!   again: the part's code does not run at all, and nothing is kept as pixels, so it costs
//!   no texture and stays sharp at any scale. A part that is costly to *paint* (a blur, a
//!   large gradient) wants pixels instead: `ImageCache`, `Text::layer_keyed`.
//!
//! Both are held by the screen that draws (a field beside its `Input`) and work from
//! `&self`, as drawing does.

use std::cell::{Cell, RefCell};

use skia_safe::{Canvas, Picture, PictureRecorder, Rect};

/// A value made again only when its key changes.
pub struct Memo<K, V> {
	kept: RefCell<Option<(K, V)>>,
	made: Cell<u32>,
}

impl<K, V> Default for Memo<K, V> {
	fn default() -> Self {
		Memo {
			kept: RefCell::new(None),
			made: Cell::new(0),
		}
	}
}

impl<K: PartialEq, V: Clone> Memo<K, V> {
	pub fn new() -> Memo<K, V> {
		Memo::default()
	}

	/// The value for `key`: the one kept, or `make`'s when the key is new. A value that is
	/// costly to copy goes in an `Rc`.
	pub fn get(&self, key: K, make: impl FnOnce() -> V) -> V {
		if let Some((kept, value)) = &*self.kept.borrow()
			&& *kept == key
		{
			return value.clone();
		}
		// Made with nothing borrowed: `make` may ask this memo's owner for anything.
		let value = make();
		self.made.set(self.made.get() + 1);
		*self.kept.borrow_mut() = Some((key, value.clone()));
		value
	}

	/// Lets go of the value: the next `get` makes it again.
	pub fn forget(&self) {
		*self.kept.borrow_mut() = None;
	}

	/// How many times the value was made: what a test of "this does not run again" reads.
	pub fn made(&self) -> u32 {
		self.made.get()
	}
}

/// What a part draws, recorded once and played again while its key does not change.
///
/// The part must draw the same thing for the same key (no clock, no pointer: what moves or
/// lights up stays outside, or goes in the key), and must not register hits while it draws:
/// a played scene runs none of its code. Hits are added beside it, from boxes a `Memo` keeps.
pub struct Scene<K> {
	kept: RefCell<Option<(K, Picture)>>,
	drawn: Cell<u32>,
}

impl<K> Default for Scene<K> {
	fn default() -> Self {
		Scene {
			kept: RefCell::new(None),
			drawn: Cell::new(0),
		}
	}
}

impl<K: PartialEq> Scene<K> {
	pub fn new() -> Scene<K> {
		Scene::default()
	}

	/// Draws the part inside `bounds`: plays what was recorded for `key`, or records `draw`
	/// when the key is new.
	pub fn draw(&self, canvas: &Canvas, bounds: Rect, key: K, draw: impl FnOnce(&Canvas)) {
		if let Some((kept, picture)) = &*self.kept.borrow()
			&& *kept == key
		{
			canvas.draw_picture(picture, None, None);
			return;
		}
		let mut recorder = PictureRecorder::new();
		draw(recorder.begin_recording(bounds, false));
		self.drawn.set(self.drawn.get() + 1);
		let Some(picture) = recorder.finish_recording_as_picture(None) else {
			return;
		};
		canvas.draw_picture(&picture, None, None);
		*self.kept.borrow_mut() = Some((key, picture));
	}

	/// Lets go of the recording (the fonts or the theme changed under it).
	pub fn forget(&self) {
		*self.kept.borrow_mut() = None;
	}

	/// How many times the part's code ran.
	pub fn drawn(&self) -> u32 {
		self.drawn.get()
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::draw::fill;
	use skia_safe::{Color, surfaces};

	#[test]
	fn a_memo_makes_its_value_again_only_for_a_new_key() {
		let memo = Memo::new();
		assert_eq!(memo.get((400, 3), || vec![1, 2, 3]), vec![1, 2, 3]);
		assert_eq!(memo.get((400, 3), || unreachable!()), vec![1, 2, 3]);
		assert_eq!(memo.get((500, 3), || vec![4]), vec![4]);
		assert_eq!(memo.made(), 2);
		memo.forget();
		memo.get((500, 3), || vec![4]);
		assert_eq!(memo.made(), 3);
	}

	#[test]
	fn a_scene_plays_what_it_drew_until_its_key_changes() {
		let mut surface = surfaces::raster_n32_premul((40, 40)).unwrap();
		let scene = Scene::new();
		let bounds = Rect::from_wh(40.0, 40.0);
		let red = |canvas: &Canvas| {
			canvas.draw_rect(Rect::from_xywh(10.0, 10.0, 20.0, 20.0), &fill(Color::RED));
		};
		let pixel = |surface: &mut skia_safe::Surface| {
			let image = surface.image_snapshot();
			let pixels = image.peek_pixels().unwrap();
			pixels.get_color((20, 20))
		};
		scene.draw(surface.canvas(), bounds, 1, red);
		assert_eq!(pixel(&mut surface), Color::RED);
		// The same key: the part's code does not run, and the same thing is on screen.
		surface.canvas().clear(Color::BLACK);
		scene.draw(surface.canvas(), bounds, 1, |_| unreachable!());
		assert_eq!(pixel(&mut surface), Color::RED);
		assert_eq!(scene.drawn(), 1);
		// A new key: drawn again.
		scene.draw(surface.canvas(), bounds, 2, |canvas| {
			canvas.draw_rect(bounds, &fill(Color::BLUE));
		});
		assert_eq!(pixel(&mut surface), Color::BLUE);
		assert_eq!(scene.drawn(), 2);
	}
}
