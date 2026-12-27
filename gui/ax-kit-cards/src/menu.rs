//! A small menu on the table: the answers of one place when a drop or a press there may mean
//! several things ("Play here", "Hide here"). The game gives the items and says what each
//! is called; the menu places itself by the pointer, inside the table.

use ax_kit::text::Text;
use ax_kit::ui::{self, State, Style};
use skia_safe::{Canvas, Contains, Point, Rect};

/// The widest a menu is, and each row's height (its button is 4 less).
const WIDTH: f32 = 380.0;
const ROW: f32 = 32.0;

/// A menu opened at a point of the table.
#[derive(Debug, Clone)]
pub struct Menu<I> {
	pub at: Point,
	pub items: Vec<I>,
}

impl<I> Menu<I> {
	/// Each item's row, on a table `width` by `height`: beside the point, kept on the table.
	pub fn rows(&self, width: f32, height: f32) -> impl ExactSizeIterator<Item = Rect> + use<I> {
		let count = self.items.len();
		let wide = WIDTH.min(width - 20.0);
		let total = ROW * count as f32;
		let left = (self.at.x + 10.0).min(width - wide - 10.0);
		// The top wins where the menu is taller than the table.
		let top = (self.at.y - total / 2.0)
			.min(height - total - 10.0)
			.max(10.0);
		(0..count).map(move |row| Rect::from_xywh(left, top + row as f32 * ROW, wide, ROW - 4.0))
	}

	/// The item whose row holds the point.
	pub fn pick(&self, point: Point, width: f32, height: f32) -> Option<&I> {
		let at = self
			.rows(width, height)
			.position(|rect| rect.contains(point))?;
		self.items.get(at)
	}

	/// The menu: its frame and a button a row, lit under `pointer`.
	pub fn draw(
		&self,
		text: &Text,
		canvas: &Canvas,
		(width, height): (f32, f32),
		pointer: Option<Point>,
		label: impl Fn(&I) -> &str,
	) {
		let mut rows = self.rows(width, height);
		if let Some(first) = rows.next() {
			let last = rows.last().unwrap_or(first);
			ui::panel(
				canvas,
				Rect::from_ltrb(first.left, first.top, last.right, last.bottom)
					.with_outset((8.0, 8.0)),
				true,
			);
		}
		for (rect, item) in self.rows(width, height).zip(&self.items) {
			let hover = pointer.is_some_and(|point| rect.contains(point));
			ui::button(
				text,
				canvas,
				rect,
				label(item),
				Style::Normal,
				State::hover(hover),
			);
			ui::answer_mark(canvas, rect, hover);
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_menu_stays_on_the_table_and_picks_its_rows() {
		let menu = Menu {
			at: Point::new(1590.0, 895.0),
			items: vec!["play", "hide", "move"],
		};
		let rows: Vec<Rect> = menu.rows(1600.0, 900.0).collect();
		assert_eq!(rows.len(), 3);
		assert!(
			rows.iter()
				.all(|row| row.right <= 1590.0 && row.bottom <= 890.0)
		);
		let second = rows[1].center();
		assert_eq!(menu.pick(second, 1600.0, 900.0), Some(&"hide"));
		assert_eq!(menu.pick(Point::new(5.0, 5.0), 1600.0, 900.0), None);
	}
}
