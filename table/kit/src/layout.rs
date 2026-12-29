//! Boxes inside a box: centering one, and cutting a rect into equal parts side by side or one
//! under another. Screens use these instead of working out halves and gaps by hand.

use skia_safe::Rect;

/// A `width` by `height` box centered in `outer` (it may stick out of a smaller `outer`).
pub fn centered(outer: Rect, width: f32, height: f32) -> Rect {
	Rect::from_xywh(
		outer.center_x() - width / 2.0,
		outer.center_y() - height / 2.0,
		width,
		height,
	)
}

/// A `width` by `height` box centered in `outer`, made smaller where it would come nearer
/// than `margin` to an edge: it never sticks out.
pub fn centered_within(outer: Rect, width: f32, height: f32, margin: f32) -> Rect {
	let room = |side: f32| (side - margin * 2.0).max(0.0);
	centered(
		outer,
		width.min(room(outer.width())),
		height.min(room(outer.height())),
	)
}

/// `count` boxes of `width` by `height`, side by side with `gap` between them, the row centered
/// on `center_x`, their tops at `top`.
pub fn centered_row(
	center_x: f32,
	top: f32,
	count: usize,
	(width, height): (f32, f32),
	gap: f32,
) -> impl ExactSizeIterator<Item = Rect> {
	let total = count as f32 * width + count.saturating_sub(1) as f32 * gap;
	let left = center_x - total / 2.0;
	(0..count)
		.map(move |index| Rect::from_xywh(left + index as f32 * (width + gap), top, width, height))
}

/// `area` cut into `count` equal parts side by side, `gap` between them.
pub fn split_row(area: Rect, count: usize, gap: f32) -> impl ExactSizeIterator<Item = Rect> {
	let parts = count.max(1) as f32;
	let width = (area.width() - gap * (parts - 1.0)) / parts;
	(0..count).map(move |index| {
		let left = area.left + index as f32 * (width + gap);
		Rect::from_ltrb(left, area.top, left + width, area.bottom)
	})
}

/// `area` cut into `count` equal parts one under another, `gap` between them.
pub fn split_column(area: Rect, count: usize, gap: f32) -> impl ExactSizeIterator<Item = Rect> {
	let parts = count.max(1) as f32;
	let height = (area.height() - gap * (parts - 1.0)) / parts;
	(0..count).map(move |index| {
		let top = area.top + index as f32 * (height + gap);
		Rect::from_ltrb(area.left, top, area.right, top + height)
	})
}

// ==================
// MARK: Parts of a box
// ==================

/// Where a smaller box sits along one side of a larger one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
	Start,
	Middle,
	End,
}

/// Parts of a box by name: a screen says "a strip at the top, padded" instead of working
/// out edges.
pub trait Area: Sized {
	/// The box with `by` taken off every side.
	fn pad(self, by: f32) -> Self;
	/// The box with `x` taken off the left and right, `y` off the top and bottom.
	fn pad_xy(self, x: f32, y: f32) -> Self;
	fn top_strip(self, height: f32) -> Self;
	fn bottom_strip(self, height: f32) -> Self;
	fn left_strip(self, width: f32) -> Self;
	fn right_strip(self, width: f32) -> Self;
	/// A strip `width` wide down its middle (a page's column in a wide window).
	fn middle_strip(self, width: f32) -> Self;
	/// The box with so much taken off each side: left, top, right, bottom.
	fn trim(self, left: f32, top: f32, right: f32, bottom: f32) -> Self;
	/// A `width` by `height` box inside, anchored across and down.
	fn place(self, size: (f32, f32), across: Anchor, down: Anchor) -> Self;
}

impl Area for Rect {
	fn pad(self, by: f32) -> Rect {
		self.pad_xy(by, by)
	}

	fn pad_xy(self, x: f32, y: f32) -> Rect {
		// A box too small for its padding ends as a line in its middle, never inside out.
		let x = x.min(self.width() / 2.0);
		let y = y.min(self.height() / 2.0);
		Rect::from_ltrb(self.left + x, self.top + y, self.right - x, self.bottom - y)
	}

	fn top_strip(self, height: f32) -> Rect {
		Rect::from_ltrb(self.left, self.top, self.right, self.top + height)
	}

	fn bottom_strip(self, height: f32) -> Rect {
		Rect::from_ltrb(self.left, self.bottom - height, self.right, self.bottom)
	}

	fn left_strip(self, width: f32) -> Rect {
		Rect::from_ltrb(self.left, self.top, self.left + width, self.bottom)
	}

	fn right_strip(self, width: f32) -> Rect {
		Rect::from_ltrb(self.right - width, self.top, self.right, self.bottom)
	}

	fn middle_strip(self, width: f32) -> Rect {
		let left = (self.left + self.right - width) / 2.0;
		Rect::from_ltrb(left, self.top, left + width, self.bottom)
	}

	fn trim(self, left: f32, top: f32, right: f32, bottom: f32) -> Rect {
		Rect::from_ltrb(
			self.left + left,
			self.top + top,
			self.right - right,
			self.bottom - bottom,
		)
	}

	fn place(self, (width, height): (f32, f32), across: Anchor, down: Anchor) -> Rect {
		let at = |anchor: Anchor, from: f32, to: f32, size: f32| match anchor {
			Anchor::Start => from,
			Anchor::Middle => (from + to - size) / 2.0,
			Anchor::End => to - size,
		};
		Rect::from_xywh(
			at(across, self.left, self.right, width),
			at(down, self.top, self.bottom, height),
			width,
			height,
		)
	}
}

// ==================
// MARK: Cut
// ==================

/// A box cut piece by piece, down (a column) or across (a row), `gap` between the pieces:
/// each `take` hands the next piece and what is left shrinks. A screen is written top to
/// bottom with no y to carry.
#[derive(Debug, Clone, Copy)]
pub struct Cut {
	rest: Rect,
	gap: f32,
	down: bool,
}

impl Cut {
	/// Cuts `area` from its top down.
	pub fn column(area: Rect, gap: f32) -> Cut {
		Cut {
			rest: area,
			gap,
			down: true,
		}
	}

	/// Cuts `area` from its left across.
	pub fn row(area: Rect, gap: f32) -> Cut {
		Cut {
			rest: area,
			gap,
			down: false,
		}
	}

	/// The gap put after the pieces taken from now.
	pub fn gap(&mut self, gap: f32) -> &mut Cut {
		self.gap = gap;
		self
	}

	/// The next piece, `size` deep, from the start (the top, or the left).
	pub fn take(&mut self, size: f32) -> Rect {
		let rest = self.rest;
		if self.down {
			self.rest.top = (rest.top + size + self.gap).min(rest.bottom);
			rest.top_strip(size)
		} else {
			self.rest.left = (rest.left + size + self.gap).min(rest.right);
			rest.left_strip(size)
		}
	}

	/// A piece `size` deep from the end (the bottom, or the right).
	pub fn take_end(&mut self, size: f32) -> Rect {
		let rest = self.rest;
		if self.down {
			self.rest.bottom = (rest.bottom - size - self.gap).max(rest.top);
			rest.bottom_strip(size)
		} else {
			self.rest.right = (rest.right - size - self.gap).max(rest.left);
			rest.right_strip(size)
		}
	}

	/// Leaves `size` empty (no gap added).
	pub fn skip(&mut self, size: f32) -> &mut Cut {
		if self.down {
			self.rest.top = (self.rest.top + size).min(self.rest.bottom);
		} else {
			self.rest.left = (self.rest.left + size).min(self.rest.right);
		}
		self
	}

	/// What is left.
	pub fn rest(&self) -> Rect {
		self.rest
	}

	/// How deep what is left is (its height in a column, its width in a row).
	pub fn left(&self) -> f32 {
		if self.down {
			self.rest.height()
		} else {
			self.rest.width()
		}
	}
}

// ==================
// MARK: Split
// ==================

/// How deep a piece of a split is: so many units, or a share of what the fixed pieces leave.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Size {
	Fixed(f32),
	/// A share of the room left, by weight (two pieces of weight 1 halve it).
	Fill(f32),
}

/// One share of the room left.
pub const FILL: Size = Size::Fill(1.0);

/// A share of the room left with a weight of its own.
pub const fn fill(weight: f32) -> Size {
	Size::Fill(weight)
}

impl From<f32> for Size {
	fn from(size: f32) -> Size {
		Size::Fixed(size)
	}
}

fn split<const N: usize>(from: f32, to: f32, gap: f32, sizes: [Size; N]) -> [(f32, f32); N] {
	let gaps = gap * N.saturating_sub(1) as f32;
	let (mut fixed, mut weights) = (0.0, 0.0);
	for size in sizes {
		match size {
			Size::Fixed(size) => fixed += size,
			Size::Fill(weight) => weights += weight,
		}
	}
	let share = if weights > 0.0 {
		((to - from - gaps - fixed) / weights).max(0.0)
	} else {
		0.0
	};
	let mut at = from;
	sizes.map(|size| {
		let deep = match size {
			Size::Fixed(size) => size,
			Size::Fill(weight) => share * weight,
		};
		let piece = (at, at + deep);
		at += deep + gap;
		piece
	})
}

/// `area` cut at once into pieces side by side, `gap` between them: each a fixed width or a
/// share of the room left (`FILL`). The pieces come back as an array, so their count is
/// checked where they are named and nothing is allocated: `let [icon, name, button] =
/// split_cols(row, 8.0, [Size::Fixed(40.0), FILL, Size::Fixed(84.0)])`, or `cols!`.
pub fn split_cols<const N: usize>(area: Rect, gap: f32, sizes: [Size; N]) -> [Rect; N] {
	split(area.left, area.right, gap, sizes)
		.map(|(left, right)| Rect::from_ltrb(left, area.top, right, area.bottom))
}

/// `area` cut at once into pieces one under another (see `split_cols`), or `rows!`.
pub fn split_rows<const N: usize>(area: Rect, gap: f32, sizes: [Size; N]) -> [Rect; N] {
	split(area.top, area.bottom, gap, sizes)
		.map(|(top, bottom)| Rect::from_ltrb(area.left, top, area.right, bottom))
}

/// `area` cut into pieces side by side: `let [icon, name, button] = cols!(row, 8.0; 40.0,
/// FILL, 84.0);`. A number is a width, `FILL` (or `fill(2.0)`) a share of what is left.
#[macro_export]
macro_rules! cols {
	($area:expr, $gap:expr; $($size:expr),+ $(,)?) => {
		$crate::layout::split_cols($area, $gap, [$($crate::layout::Size::from($size)),+])
	};
}

/// `area` cut into pieces one under another: `let [title, list, buttons] = rows!(panel, 12.0;
/// 36.0, FILL, 40.0);`.
#[macro_export]
macro_rules! rows {
	($area:expr, $gap:expr; $($size:expr),+ $(,)?) => {
		$crate::layout::split_rows($area, $gap, [$($crate::layout::Size::from($size)),+])
	};
}

// ==================
// MARK: Tool strip
// ==================

/// Where a strip of tools and its pieces are (`tool_strip`).
#[derive(Debug, Clone)]
pub struct ToolStrip {
	/// The whole strip, as tall as its rows.
	pub rect: Rect,
	/// One for each width asked, in order.
	pub slots: Vec<Rect>,
	/// The piece kept at the right of the first row (a size slider).
	pub first_end: Rect,
	/// The piece kept at the right of the last row (a count).
	pub last_end: Rect,
}

/// The height of a tool, the gap between two of a row and between two rows, the strip's pad.
pub const TOOL_H: f32 = 36.0;
pub const TOOL_GAP: f32 = 10.0;
const TOOL_ROW_GAP: f32 = 8.0;
const TOOL_PAD: f32 = 12.0;

/// A strip of tools from `left` to `right` under `top`: tools of these widths from the left,
/// wrapped onto as many rows as they need, a piece `ends.0` wide at the right of the first
/// row and one `ends.1` wide at the right of the last (on one row when everything fits).
pub fn tool_strip(left: f32, top: f32, right: f32, widths: &[f32], ends: (f32, f32)) -> ToolStrip {
	let (inner_left, inner_right) = (left + TOOL_PAD, right - TOOL_PAD);
	let total: f32 = widths.iter().sum::<f32>() + TOOL_GAP * widths.len() as f32;
	let one = total + ends.0 + ends.1 + TOOL_GAP <= inner_right - inner_left;
	let limit = |row: usize| {
		inner_right
			- match (one, row) {
				(true, _) => ends.0 + ends.1 + TOOL_GAP * 2.0,
				(false, 0) => ends.0 + TOOL_GAP,
				(false, _) => ends.1 + TOOL_GAP,
			}
	};
	let row_top = |row: usize| top + TOOL_PAD + row as f32 * (TOOL_H + TOOL_ROW_GAP);
	let mut slots = Vec::with_capacity(widths.len());
	let (mut x, mut row) = (inner_left, 0);
	for width in widths {
		if x > inner_left && x + width > limit(row) {
			row += 1;
			x = inner_left;
		}
		slots.push(Rect::from_xywh(x, row_top(row), *width, TOOL_H));
		x += width + TOOL_GAP;
	}
	// The last piece has its own row when the first one has no room for it.
	let last = if one { 0 } else { row.max(1) };
	let first_end = Rect::from_xywh(inner_right - ends.0, row_top(0), ends.0, TOOL_H);
	let last_right = if one {
		first_end.left - TOOL_GAP * 2.0
	} else {
		inner_right
	};
	ToolStrip {
		rect: Rect::from_ltrb(left, top, right, row_top(last) + TOOL_H + TOOL_PAD),
		slots,
		first_end,
		last_end: Rect::from_xywh(last_right - ends.1, row_top(last), ends.1, TOOL_H),
	}
}

// ==================
// MARK: Flow
// ==================

/// Boxes of one height put side by side, a new row when the next would pass the right edge
/// (chips, tags, a row of buttons on a narrow screen).
#[derive(Debug, Clone, Copy)]
pub struct Flow {
	area: Rect,
	x: f32,
	y: f32,
	row: f32,
	gap: (f32, f32),
}

impl Flow {
	/// Rows `row` high from the top of `area`, `gap` between boxes (across, down).
	pub fn new(area: Rect, row: f32, gap: (f32, f32)) -> Flow {
		Flow {
			area,
			x: area.left,
			y: area.top,
			row,
			gap,
		}
	}

	/// The next box, `width` wide (never wider than the area).
	pub fn take(&mut self, width: f32) -> Rect {
		let width = width.min(self.area.width());
		if self.x > self.area.left && self.x + width > self.area.right + 0.01 {
			self.x = self.area.left;
			self.y += self.row + self.gap.1;
		}
		let rect = Rect::from_xywh(self.x, self.y, width, self.row);
		self.x += width + self.gap.0;
		rect
	}

	/// The bottom of the last row.
	pub fn bottom(&self) -> f32 {
		self.y + self.row
	}

	/// The height the rows take so far.
	pub fn height(&self) -> f32 {
		self.bottom() - self.area.top
	}
}

/// Boxes of `widths`, all `height` high, in rows that wrap: each row centered, the block of
/// rows centered in `area`, `gap` between boxes and between rows. A row of cards that may
/// take several lines.
pub fn wrap_centered(area: Rect, widths: &[f32], height: f32, gap: f32) -> Vec<Rect> {
	let mut rows: Vec<Vec<f32>> = Vec::new();
	let mut used = f32::INFINITY;
	for width in widths {
		match rows.last_mut() {
			Some(row) if used + gap + width <= area.width() + 0.5 => row.push(*width),
			_ => {
				rows.push(vec![*width]);
				used = -gap;
			}
		}
		used += gap + width;
	}
	let block = rows.len() as f32 * (height + gap) - gap;
	let mut top = area.center_y() - block / 2.0;
	let mut slots = Vec::new();
	for row_widths in rows {
		let total = row_widths.iter().sum::<f32>() + gap * (row_widths.len() as f32 - 1.0);
		let mut left = area.center_x() - total / 2.0;
		for width in row_widths {
			slots.push(Rect::from_xywh(left, top, width, height));
			left += width + gap;
		}
		top += height + gap;
	}
	slots
}

/// How many rows `wrap_centered` makes of `widths` in `width`.
pub fn wrap_rows(width: f32, widths: &[f32], gap: f32) -> usize {
	let mut rows = 0;
	let mut used = f32::INFINITY;
	for item in widths {
		if used + gap + item > width + 0.5 {
			rows += 1;
			used = -gap;
		}
		used += gap + item;
	}
	rows
}

// ==================
// MARK: Grid
// ==================

/// Cells of one size in rows, as many columns as fit, the rows centered in their area: a
/// collection, a list of boxes. With a scroll area, `shown` gives the cells in view.
#[derive(Debug, Clone, Copy)]
pub struct Grid {
	left: f32,
	top: f32,
	cell: (f32, f32),
	gap: (f32, f32),
	columns: usize,
}

impl Grid {
	/// Cells of `cell` (width, height) in `area`, `gap` between them (across, down).
	pub fn new(area: Rect, cell: (f32, f32), gap: (f32, f32)) -> Grid {
		// A hair over, so cells sized to fill the width are not one column short.
		let columns = (((area.width() + gap.0) / (cell.0 + gap.0) + 0.001).floor() as usize).max(1);
		let used = columns as f32 * cell.0 + (columns - 1) as f32 * gap.0;
		Grid {
			left: area.left + ((area.width() - used) / 2.0).max(0.0),
			top: area.top,
			cell,
			gap,
			columns,
		}
	}

	pub fn columns(&self) -> usize {
		self.columns
	}

	/// Cell `index`, counted across then down.
	pub fn cell(&self, index: usize) -> Rect {
		let (column, row) = (index % self.columns, index / self.columns);
		Rect::from_xywh(
			self.left + column as f32 * (self.cell.0 + self.gap.0),
			self.top + row as f32 * (self.cell.1 + self.gap.1),
			self.cell.0,
			self.cell.1,
		)
	}

	/// The height `count` cells take.
	pub fn height(&self, count: usize) -> f32 {
		let rows = count.div_ceil(self.columns);
		rows as f32 * self.cell.1 + rows.saturating_sub(1) as f32 * self.gap.1
	}

	/// The cells of `count` with a part between `top` and `bottom` (a scroll area's view):
	/// only those are drawn.
	pub fn shown(&self, count: usize, top: f32, bottom: f32) -> std::ops::Range<usize> {
		let step = self.cell.1 + self.gap.1;
		let first = (((top - self.top) / step).floor().max(0.0)) as usize;
		let last = (((bottom - self.top) / step).ceil().max(0.0)) as usize;
		(first * self.columns).min(count)..(last * self.columns).min(count)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn boxes_wrap_in_centered_rows() {
		let area = Rect::from_xywh(0.0, 0.0, 100.0, 100.0);
		let widths = [40.0, 40.0, 40.0];
		assert_eq!(wrap_rows(100.0, &widths, 10.0), 2);
		let slots = wrap_centered(area, &widths, 20.0, 10.0);
		// Two fit a row (40 + 10 + 40), the third goes below; the block is 50 high.
		assert_eq!(slots[0], Rect::from_xywh(5.0, 25.0, 40.0, 20.0));
		assert_eq!(slots[1], Rect::from_xywh(55.0, 25.0, 40.0, 20.0));
		assert_eq!(slots[2], Rect::from_xywh(30.0, 55.0, 40.0, 20.0));
		assert_eq!(wrap_rows(100.0, &[], 10.0), 0);
	}

	#[test]
	fn a_box_is_cut_piece_by_piece() {
		let area = Rect::from_xywh(0.0, 0.0, 200.0, 100.0);
		let mut column = Cut::column(area, 10.0);
		assert_eq!(column.take(20.0), Rect::from_xywh(0.0, 0.0, 200.0, 20.0));
		assert_eq!(
			column.take_end(30.0),
			Rect::from_xywh(0.0, 70.0, 200.0, 30.0)
		);
		assert_eq!(column.rest(), Rect::from_ltrb(0.0, 30.0, 200.0, 60.0));
		assert_eq!(column.left(), 30.0);
		let mut row = Cut::row(column.rest(), 0.0);
		assert_eq!(row.take(50.0).right, 50.0);
		assert_eq!(row.skip(25.0).take_end(40.0).left, 160.0);
		assert_eq!(row.rest(), Rect::from_ltrb(75.0, 30.0, 160.0, 60.0));
		// More than is left: what is left ends empty, never inside out.
		row.take(500.0);
		assert_eq!(row.left(), 0.0);
		assert_eq!(area.pad(10.0), Rect::from_ltrb(10.0, 10.0, 190.0, 90.0));
		assert_eq!(area.pad_xy(150.0, 0.0).width(), 0.0);
		assert_eq!(
			area.place((40.0, 20.0), Anchor::End, Anchor::Middle),
			Rect::from_xywh(160.0, 40.0, 40.0, 20.0)
		);
	}

	#[test]
	fn a_box_is_split_at_once_into_sizes_and_shares() {
		let area = Rect::from_xywh(10.0, 20.0, 300.0, 100.0);
		let [icon, name, button] = crate::cols!(area, 10.0; 40.0, FILL, 80.0);
		assert_eq!(icon, Rect::from_xywh(10.0, 20.0, 40.0, 100.0));
		assert_eq!(name, Rect::from_ltrb(60.0, 20.0, 220.0, 120.0));
		assert_eq!(button, Rect::from_ltrb(230.0, 20.0, 310.0, 120.0));
		// Shares by weight of what the sizes and the gaps leave: 100 - 20 - 2 * 5 = 70.
		let [head, most, least] = crate::rows!(area, 5.0; 20.0, fill(0.6), fill(0.4));
		assert_eq!(head.height(), 20.0);
		assert!((most.height() - 42.0).abs() < 0.001 && (least.height() - 28.0).abs() < 0.001);
		assert!((least.bottom - 120.0).abs() < 0.001);
		// No room left: a share is empty, never inside out.
		let [wide, none] = crate::cols!(area, 0.0; 400.0, FILL);
		assert_eq!((wide.width(), none.width()), (400.0, 0.0));
		assert_eq!(
			area.trim(10.0, 20.0, 30.0, 40.0),
			Rect::from_ltrb(20.0, 40.0, 280.0, 80.0)
		);
		assert_eq!(
			area.middle_strip(100.0),
			Rect::from_xywh(110.0, 20.0, 100.0, 100.0)
		);
	}

	#[test]
	fn tools_wrap_and_keep_a_piece_at_each_end() {
		// Everything on one row: the two end pieces side by side at the right.
		let one = tool_strip(0.0, 0.0, 1000.0, &[200.0, 100.0], (190.0, 110.0));
		assert_eq!(one.slots[1].top, one.slots[0].top);
		assert_eq!(one.first_end.right, 988.0);
		assert!(one.last_end.right < one.first_end.left);
		assert_eq!(one.rect.height(), TOOL_H + 24.0);
		// Too many for a row: the tools wrap, the last piece ends the last row.
		let two = tool_strip(0.0, 0.0, 600.0, &[300.0, 200.0, 200.0], (190.0, 110.0));
		assert!(two.slots[1].top > two.slots[0].top);
		assert_eq!(two.last_end.right, 588.0);
		assert_eq!(two.last_end.top, two.slots[2].top);
	}

	#[test]
	fn boxes_flow_to_a_new_row_and_cells_fill_a_grid() {
		let area = Rect::from_xywh(10.0, 0.0, 100.0, 300.0);
		let mut flow = Flow::new(area, 20.0, (5.0, 4.0));
		assert_eq!(flow.take(60.0), Rect::from_xywh(10.0, 0.0, 60.0, 20.0));
		// 60 + 5 + 40 passes the edge: a new row.
		assert_eq!(flow.take(40.0), Rect::from_xywh(10.0, 24.0, 40.0, 20.0));
		assert_eq!(flow.take(50.0).left, 55.0);
		assert_eq!(flow.take(400.0), Rect::from_xywh(10.0, 48.0, 100.0, 20.0));
		assert_eq!(flow.height(), 68.0);
		let grid = Grid::new(area, (30.0, 40.0), (5.0, 10.0));
		assert_eq!(grid.columns(), 3);
		assert_eq!(grid.cell(0).left, 10.0);
		assert_eq!(grid.cell(4), Rect::from_xywh(45.0, 50.0, 30.0, 40.0));
		assert_eq!(grid.height(7), 140.0);
		assert_eq!(grid.shown(7, 45.0, 95.0), 0..6);
		assert_eq!(grid.shown(7, 100.0, 900.0), 6..7);
	}

	#[test]
	fn a_box_centers_in_another() {
		let inner = centered(Rect::from_xywh(0.0, 0.0, 100.0, 60.0), 40.0, 20.0);
		assert_eq!(inner, Rect::from_xywh(30.0, 20.0, 40.0, 20.0));
	}

	#[test]
	fn a_box_too_large_is_cut_to_its_margins() {
		let outer = Rect::from_xywh(0.0, 0.0, 100.0, 60.0);
		assert_eq!(
			centered_within(outer, 40.0, 20.0, 8.0),
			centered(outer, 40.0, 20.0)
		);
		assert_eq!(
			centered_within(outer, 40.0, 90.0, 8.0),
			Rect::from_xywh(30.0, 8.0, 40.0, 44.0)
		);
	}

	#[test]
	fn rows_and_columns_share_their_area() {
		let area = Rect::from_xywh(10.0, 0.0, 100.0, 40.0);
		let parts: Vec<Rect> = split_row(area, 3, 5.0).collect();
		assert_eq!(parts.len(), 3);
		assert_eq!(parts[0].left, 10.0);
		assert!((parts[2].right - 110.0).abs() < 0.001);
		assert!((parts[1].left - parts[0].right - 5.0).abs() < 0.001);
		let rows: Vec<Rect> = split_column(area, 2, 10.0).collect();
		assert_eq!(rows[0], Rect::from_ltrb(10.0, 0.0, 110.0, 15.0));
		assert_eq!(rows[1], Rect::from_ltrb(10.0, 25.0, 110.0, 40.0));
		assert_eq!(split_row(area, 0, 5.0).count(), 0);
	}

	#[test]
	fn a_centered_row_spreads_around_its_middle() {
		let boxes: Vec<Rect> = centered_row(100.0, 8.0, 2, (30.0, 10.0), 10.0).collect();
		assert_eq!(boxes[0], Rect::from_xywh(65.0, 8.0, 30.0, 10.0));
		assert_eq!(boxes[1], Rect::from_xywh(105.0, 8.0, 30.0, 10.0));
	}
}
