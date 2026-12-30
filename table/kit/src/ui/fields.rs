//! Where text is typed: one line, a secret, several lines; where a point falls in each.

use std::cell::Cell;

use super::*;

/// A text field's letters: their size (the player's text size, as far as the field's
/// height allows) and the area they are drawn in.
pub(super) fn field_metrics(painter: &Text, rect: Rect) -> (f32, Rect) {
	let size = ((rect.height() * 0.4).min(15.0) * painter.scale()).min(rect.height() * 0.6);
	(size, rect.with_inset((12.0, 0.0)))
}

thread_local! {
	/// The field that has the keyboard, by its place, and how far its text was moved when it
	/// was last drawn (one field has the keyboard at a time).
	static MOVED: Cell<Option<(u64, f32)>> = const { Cell::new(None) };
}

fn place_key(rect: Rect) -> u64 {
	crate::cache::key_of((
		rect.left.to_bits(),
		rect.top.to_bits(),
		rect.right.to_bits(),
		rect.bottom.to_bits(),
	))
}

/// How far the text of the field in `rect` was moved when it was last drawn: nothing when
/// it had no keyboard. A point is mapped with this, as the field was seen.
fn moved(rect: Rect) -> f32 {
	MOVED
		.get()
		.filter(|(place, _)| *place == place_key(rect))
		.map_or(0.0, |(_, by)| by)
}

/// Keeps how far the field in `rect` is drawn moved (none: it has no keyboard).
fn keep_moved(rect: Rect, by: Option<f32>) {
	let place = place_key(rect);
	match by {
		Some(by) => MOVED.set(Some((place, by))),
		None if MOVED.get().is_some_and(|(kept, _)| kept == place) => MOVED.set(None),
		None => {}
	}
}

/// How far a text is moved so that its caret, `from` to `to` along it, shows in `room`:
/// `kept` unless the caret would leave the view, and never past the text's `end`.
fn follow(kept: f32, (from, to): (f32, f32), room: f32, end: f32) -> f32 {
	if end <= room {
		return 0.0;
	}
	kept.max(to - room).min(from).clamp(0.0, end - room)
}

/// How far a one-line text is moved left so that its caret shows: nothing while it fits,
/// else as it was (`kept`) unless the caret would leave the field, the text's end at most
/// at the edge.
fn field_scroll(
	painter: &Text,
	text: &str,
	caret: usize,
	(size, width): (f32, f32),
	kept: f32,
) -> f32 {
	let total = painter.width(text, size, crate::text::Face::Regular);
	if total <= width {
		return 0.0;
	}
	let at = painter.width(&text[..caret], size, crate::text::Face::Regular);
	follow(kept, (at, at + 2.0), width, total + 2.0)
}

/// The place in `text` nearest to `x`, `text` drawn from `left` at `size`.
pub(super) fn index_at(painter: &Text, text: &str, size: f32, left: f32, x: f32) -> usize {
	let mut best = (f32::MAX, 0);
	for at in text
		.char_indices()
		.map(|(at, _)| at)
		.chain(std::iter::once(text.len()))
	{
		let far = (left + painter.width(&text[..at], size, crate::text::Face::Regular) - x).abs();
		if far < best.0 {
			best = (far, at);
		}
	}
	best.1
}

/// A sunk box with its line, lit when `focused` (a field with the keyboard, a control under
/// the pointer).
pub(crate) fn field_frame(canvas: &Canvas, rect: Rect, focused: bool) {
	well(canvas, rect);
	crate::draw::shape(
		canvas,
		paint::rounded(rect, theme::RADIUS_BUTTON_SMALL),
		&paint::stroke(
			if focused {
				theme::frame().with_a(255)
			} else {
				theme::line_soft()
			},
			1.0,
		),
	);
}

/// A one-line text field. With the keyboard (`edit`), its caret and selection show, and a
/// text longer than the field moves so that the caret stays in view; without, it shows
/// its start. Nothing is drawn outside the field.
pub fn text_field(
	painter: &Text,
	canvas: &Canvas,
	rect: Rect,
	text: &str,
	placeholder: &str,
	edit: Option<&Edit>,
) {
	field_frame(canvas, rect, edit.is_some());
	let (size, inner) = field_metrics(painter, rect);
	let baseline = rect.center_y() + size * 0.36;
	canvas.save();
	canvas.clip_rect(inner.with_outset((2.0, 0.0)), None, true);
	if text.is_empty() {
		painter.draw_at(
			canvas,
			placeholder,
			inner.left,
			baseline,
			Look::new(size, theme::ink_muted()),
		);
	}
	let mut edit = edit.copied();
	if let Some(edit) = &mut edit {
		edit.fit(text);
	}
	let scroll = edit.map(|edit| {
		field_scroll(
			painter,
			text,
			edit.caret(),
			(size, inner.width()),
			moved(rect),
		)
	});
	keep_moved(rect, scroll);
	let left = inner.left - scroll.unwrap_or(0.0);
	let (top, bottom) = (rect.center_y() - size * 0.75, rect.center_y() + size * 0.75);
	if let Some(edit) = edit {
		let range = edit.range();
		if !range.is_empty() {
			let from = left + painter.width(&text[..range.start], size, crate::text::Face::Regular);
			let to = left + painter.width(&text[..range.end], size, crate::text::Face::Regular);
			canvas.draw_rect(
				Rect::new(from, top, to, bottom),
				&paint::fill(theme::accent().with_a(90)),
			);
		}
	}
	painter.draw_at(canvas, text, left, baseline, Look::new(size, theme::ink()));
	if let Some(edit) = edit
		&& crate::edit::caret_shown()
	{
		let x = left + painter.width(&text[..edit.caret()], size, crate::text::Face::Regular) + 0.5;
		canvas.draw_line((x, top), (x, bottom), &paint::stroke(theme::ink(), 1.2));
	}
	canvas.restore();
}

/// The place in a `text_field`'s text under the pointer at `x` (a click puts the caret
/// there, a drag selects to there), in the field as it was last drawn.
pub fn text_field_at(painter: &Text, rect: Rect, text: &str, _edit: &Edit, x: f32) -> usize {
	let (size, inner) = field_metrics(painter, rect);
	index_at(painter, text, size, inner.left - moved(rect), x)
}

/// A `text_field` whose text shows as dots (a password).
pub fn secret_field(
	painter: &Text,
	canvas: &Canvas,
	rect: Rect,
	text: &str,
	placeholder: &str,
	edit: Option<&Edit>,
) {
	let masked = edit.map(|edit| edit.masked(text, SECRET_MARK));
	let shown: String = text.chars().map(|_| SECRET_MARK).collect();
	text_field(
		painter,
		canvas,
		rect,
		&shown,
		placeholder,
		masked.as_ref().map(|(_, edit)| edit),
	);
}

/// `text_field_at` for a `secret_field`.
pub fn secret_field_at(painter: &Text, rect: Rect, text: &str, edit: &Edit, x: f32) -> usize {
	let (shown, masked) = edit.masked(text, SECRET_MARK);
	let at = text_field_at(painter, rect, &shown, &masked, x);
	Edit::unmasked(text, SECRET_MARK, at)
}

/// What a secret field shows for each character.
pub(super) const SECRET_MARK: char = '\u{2022}';

/// The lines a text takes in `width` at `size`, as ranges of it: cut at each new line, and
/// a line too long is cut after its last space that fits (in a word when it has none).
pub(super) fn area_lines(
	painter: &Text,
	text: &str,
	size: f32,
	width: f32,
) -> Vec<std::ops::Range<usize>> {
	let mut lines = Vec::new();
	let mut start = 0;
	for hard in text.split('\n') {
		let end = start + hard.len();
		let mut from = start;
		loop {
			let rest = &text[from..end];
			if rest.is_empty() || painter.width(rest, size, crate::text::Face::Regular) <= width {
				lines.push(from..end);
				break;
			}
			// The longest start that fits, by halves.
			let ends: Vec<usize> = rest
				.char_indices()
				.map(|(at, letter)| at + letter.len_utf8())
				.collect();
			let (mut fits, mut over) = (0, ends.len());
			while over - fits > 1 {
				let middle = (fits + over) / 2;
				if painter.width(&rest[..ends[middle - 1]], size, crate::text::Face::Regular)
					> width
				{
					over = middle;
				} else {
					fits = middle;
				}
			}
			let cut = ends[fits.max(1) - 1];
			// After the last space, if the line has one past its first letters.
			let cut = rest[..cut]
				.rfind(' ')
				.filter(|space| *space > 0)
				.map_or(cut, |space| space + 1);
			lines.push(from..from + cut);
			from += cut;
		}
		start = end + 1;
	}
	lines
}

/// A text area's letters, its inner area and its lines.
fn area_layout(painter: &Text, rect: Rect, text: &str) -> (f32, Rect, Vec<std::ops::Range<usize>>) {
	let size = theme::TEXT_BODY * painter.scale();
	let inner = rect.with_inset((12.0, 10.0));
	let lines = area_lines(painter, text, size, inner.width());
	(size, inner, lines)
}

/// A line's height in a text area, in letter sizes.
pub(super) const AREA_LINE: f32 = 1.45;

/// The line the caret is on: the last one that starts at or before it.
pub(super) fn caret_line(lines: &[std::ops::Range<usize>], caret: usize) -> usize {
	lines
		.iter()
		.rposition(|line| line.start <= caret)
		.unwrap_or(0)
}

/// A text area of several lines: long lines wrap, and with the keyboard (`edit`) its caret
/// and selection show and the caret's line stays in view. Nothing is drawn outside it.
pub fn text_area(
	painter: &Text,
	canvas: &Canvas,
	rect: Rect,
	text: &str,
	placeholder: &str,
	edit: Option<&Edit>,
) {
	field_frame(canvas, rect, edit.is_some());
	let mut edit = edit.copied();
	if let Some(edit) = &mut edit {
		edit.fit(text);
	}
	let shown = if text.is_empty() { placeholder } else { text };
	let (size, inner, lines) = area_layout(painter, rect, shown);
	let step = size * AREA_LINE;
	// The lines move up only when the caret's line would leave the view.
	let scroll = edit.map(|edit| {
		if text.is_empty() {
			return 0.0;
		}
		let line = caret_line(&lines, edit.caret()) as f32;
		follow(
			moved(rect),
			(line * step, (line + 1.0) * step),
			inner.height(),
			lines.len() as f32 * step,
		)
	});
	keep_moved(rect, scroll);
	let scroll = scroll.unwrap_or(0.0);
	let color = if text.is_empty() {
		theme::ink_muted()
	} else {
		theme::ink()
	};
	canvas.save();
	canvas.clip_rect(inner.with_outset((2.0, 2.0)), None, true);
	let range = edit.filter(|_| !text.is_empty()).map(|edit| edit.range());
	for (index, line) in lines.iter().enumerate() {
		let top = inner.top + index as f32 * step - scroll;
		if top + step < inner.top || top > inner.bottom {
			continue;
		}
		let words = &shown[line.clone()];
		if let Some(range) = &range {
			let (from, to) = (range.start.max(line.start), range.end.min(line.end));
			if from < to || (range.start <= line.end && range.end > line.end) {
				let x = |at: usize| {
					inner.left
						+ painter.width(
							&shown[line.start..at.max(line.start)],
							size,
							crate::text::Face::Regular,
						)
				};
				// A selection that goes on to the next line takes this one's end too.
				let tail = if range.end > line.end {
					size * 0.4
				} else {
					0.0
				};
				canvas.draw_rect(
					Rect::new(
						x(from.min(line.end)),
						top,
						x(to.max(from)) + tail,
						top + step,
					),
					&paint::fill(theme::accent().with_a(90)),
				);
			}
		}
		painter.draw_at(
			canvas,
			words,
			inner.left,
			top + step * 0.5 + size * 0.36,
			Look::new(size, color),
		);
	}
	if let Some(edit) = edit
		&& crate::edit::caret_shown()
	{
		let (line, x) = if text.is_empty() {
			(0, inner.left)
		} else {
			let line = caret_line(&lines, edit.caret());
			let start = lines[line].start;
			(
				line,
				inner.left
					+ painter.width(
						&text[start..edit.caret().max(start)],
						size,
						crate::text::Face::Regular,
					),
			)
		};
		let top = inner.top + line as f32 * step - scroll;
		canvas.draw_line(
			(x + 0.5, top + step * 0.12),
			(x + 0.5, top + step * 0.88),
			&paint::stroke(theme::ink(), 1.2),
		);
	}
	canvas.restore();
}

/// The place in a `text_area`'s text under the pointer, in the area as it was last drawn.
pub fn text_area_at(painter: &Text, rect: Rect, text: &str, _edit: &Edit, point: Point) -> usize {
	let (size, inner, lines) = area_layout(painter, rect, text);
	let scroll = moved(rect);
	let step = size * AREA_LINE;
	let line = (((point.y - inner.top + scroll) / step).floor().max(0.0) as usize)
		.min(lines.len().saturating_sub(1));
	let Some(range) = lines.get(line) else {
		return 0;
	};
	// A line cut at a space ends before it: the caret never lands after the cut.
	let words = text[range.clone()].trim_end_matches(' ');
	range.start + index_at(painter, words, size, inner.left, point.x)
}

/// The place one line up or down from the caret in a `text_area`, at the same height in
/// the line (Up and Down); the text's start or end from its first or last line.
pub fn text_area_step(painter: &Text, rect: Rect, text: &str, edit: &Edit, down: bool) -> usize {
	let mut edit = *edit;
	edit.fit(text);
	let (size, inner, lines) = area_layout(painter, rect, text);
	let line = caret_line(&lines, edit.caret());
	let Some(here) = lines.get(line) else {
		return 0;
	};
	let x = inner.left
		+ painter.width(
			&text[here.start..edit.caret().max(here.start)],
			size,
			crate::text::Face::Regular,
		);
	let to = if down { line + 1 } else { line.wrapping_sub(1) };
	match lines.get(to) {
		Some(range) => {
			let words = text[range.clone()].trim_end_matches(' ');
			range.start + index_at(painter, words, size, inner.left, x)
		}
		None if down => text.len(),
		None => 0,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_text_moves_only_when_its_caret_would_leave() {
		// It fits: never moved.
		assert_eq!(follow(30.0, (10.0, 12.0), 100.0, 80.0), 0.0);
		// The caret in view: the text stays where it was.
		assert_eq!(follow(40.0, (90.0, 92.0), 100.0, 300.0), 40.0);
		// Past the right edge, then before the left one: just enough to show it.
		assert_eq!(follow(40.0, (200.0, 202.0), 100.0, 300.0), 102.0);
		assert_eq!(follow(40.0, (10.0, 12.0), 100.0, 300.0), 10.0);
		// A text made shorter keeps its end at the edge.
		assert_eq!(follow(250.0, (120.0, 122.0), 100.0, 122.0), 22.0);
	}

	#[test]
	fn a_field_is_mapped_as_it_was_drawn() {
		let field = Rect::from_xywh(10.0, 10.0, 120.0, 40.0);
		let other = Rect::from_xywh(10.0, 60.0, 120.0, 40.0);
		keep_moved(field, Some(36.0));
		assert_eq!(moved(field), 36.0);
		assert_eq!(moved(other), 0.0);
		// Another field drawn without the keyboard changes nothing; this one forgets.
		keep_moved(other, None);
		assert_eq!(moved(field), 36.0);
		keep_moved(field, None);
		assert_eq!(moved(field), 0.0);
	}
}
