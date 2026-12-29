//! Clickable rects registered while drawing, looked up on a press: the immediate-mode way to
//! know what is under the pointer without a retained widget tree.

use std::cell::RefCell;

use skia_safe::{Contains, Point, Rect};

/// What the pointer looks like over what it is on: the host shows it (a mouse's arrow, a
/// page's cursor).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Cursor {
	#[default]
	Arrow,
	/// Over a text field: a click puts the caret there.
	Text,
	/// Over what a click acts on.
	Hand,
}

/// Clickable rects with what each one means, in drawing order (the last drawn is on top).
/// Cleared at the start of each frame's drawing (`clear`), filled while drawing (`add`).
pub struct Hits<T: Clone> {
	list: RefCell<Vec<(Rect, T)>>,
}

impl<T: Clone> Default for Hits<T> {
	fn default() -> Self {
		Hits {
			list: RefCell::new(Vec::new()),
		}
	}
}

impl<T: Clone> Hits<T> {
	pub fn clear(&self) {
		self.list.borrow_mut().clear();
	}

	pub fn add(&self, rect: Rect, hit: T) {
		self.list.borrow_mut().push((rect, hit));
	}

	/// Where a hit was drawn last.
	pub fn rect_of(&self, hit: &T) -> Option<Rect>
	where
		T: PartialEq,
	{
		self.list
			.borrow()
			.iter()
			.rev()
			.find(|(_, other)| other == hit)
			.map(|(rect, _)| *rect)
	}

	/// Where the last hit `is` accepts was drawn (no copy of a hit is made to ask).
	pub fn rect_where(&self, is: impl Fn(&T) -> bool) -> Option<Rect> {
		self.list
			.borrow()
			.iter()
			.rev()
			.find(|(_, hit)| is(hit))
			.map(|(rect, _)| *rect)
	}

	/// Looks at hit `at` of the drawing order.
	pub fn with<R>(&self, at: usize, look: impl FnOnce(&T) -> R) -> Option<R> {
		self.list.borrow().get(at).map(|(_, hit)| look(hit))
	}

	/// The topmost hit under a point.
	pub fn at(&self, point: Point) -> Option<T> {
		self.list
			.borrow()
			.iter()
			.rev()
			.find(|(rect, _)| rect.contains(point))
			.map(|(_, hit)| hit.clone())
	}

	/// Every hit drawn, in drawing order.
	pub fn each(&self, mut see: impl FnMut(Rect, &T)) {
		for (rect, hit) in self.list.borrow().iter() {
			see(*rect, hit);
		}
	}

	pub fn len(&self) -> usize {
		self.list.borrow().len()
	}

	pub fn is_empty(&self) -> bool {
		self.list.borrow().is_empty()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_last_drawn_is_on_top() {
		let hits = Hits::default();
		hits.add(Rect::from_xywh(0.0, 0.0, 100.0, 100.0), "under");
		hits.add(Rect::from_xywh(50.0, 50.0, 100.0, 100.0), "over");
		assert_eq!(hits.at(Point::new(75.0, 75.0)), Some("over"));
		assert_eq!(hits.at(Point::new(10.0, 10.0)), Some("under"));
		assert_eq!(hits.at(Point::new(500.0, 500.0)), None);
		assert_eq!(hits.rect_of(&"over").map(|rect| rect.left), Some(50.0));
	}
}
