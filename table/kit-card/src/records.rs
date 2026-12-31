//! The page of the games kept: those to take up, then those to watch, a row each with its
//! buttons. What a game says of itself and what a button does are the game's.

use arbiter_x_kit::layout::{Anchor, Area, Cut};
use arbiter_x_kit::ui::{self, Style};
use arbiter_x_kit::widgets::{Entry, Ui};
use skia_safe::{Color, Rect};

const ROW_H: f32 = 64.0;
const GAP: f32 = 8.0;
/// Room right of the rows, for the list's bar.
const BAR: f32 = 11.0;
const BUTTON_H: f32 = 36.0;
/// A button that is a sign, where there is no room for its word.
const SIGN_W: f32 = 40.0;

/// A button of a row.
pub struct Act<H> {
	pub label: &'static str,
	/// What stands for it on a narrow screen; nothing leaves it out there.
	pub sign: Option<&'static str>,
	pub width: f32,
	pub hit: H,
}

impl<H> Act<H> {
	pub const fn new(label: &'static str, sign: Option<&'static str>, hit: H) -> Act<H> {
		Act {
			label,
			sign,
			width: 90.0,
			hit,
		}
	}

	/// For a longer word.
	pub const fn wide(mut self, width: f32) -> Act<H> {
		self.width = width;
		self
	}
}

/// A game of the list.
pub struct Row<H> {
	/// Its decks.
	pub title: String,
	pub detail: String,
	/// How it ended, and the score under it.
	pub mark: (String, String),
	pub color: Color,
	/// What a press on the row does, and on its main button, which has this word.
	pub hit: H,
	pub main: &'static str,
	/// The other buttons, from the left; the last is at the row's end.
	pub acts: Vec<Act<H>>,
}

/// The rows in `panel`, as a list that scrolls. `narrow`: signs for buttons, and no main one.
pub fn draw<H: Clone + PartialEq>(
	kit: &Ui<H>,
	list: H,
	panel: Rect,
	narrow: bool,
	rows: &[Row<H>],
) {
	let mut view = panel.pad_xy(18.0, 16.0);
	// The list's bar is past the rows.
	view.right += BAR;
	let step = ROW_H + GAP;
	kit.scroll(list, view, rows.len() as f32 * step - GAP, |inner| {
		for (place, row) in rows.iter().enumerate() {
			let top = inner.top + place as f32 * step;
			let rect = Rect::from_xywh(inner.left, top, inner.width() - BAR, ROW_H);
			if kit.visible(rect) {
				draw_row(kit, rect, row, narrow);
			}
		}
	});
}

fn draw_row<H: Clone + PartialEq>(kit: &Ui<H>, rect: Rect, row: &Row<H>, narrow: bool) {
	let state = kit.spot(rect, row.hit.clone());
	let size = (rect.width() - 24.0, BUTTON_H);
	let mut places = Cut::row(rect.place(size, Anchor::Middle, Anchor::Middle), GAP);
	let mut acts = Vec::new();
	for act in row.acts.iter().rev() {
		if !narrow {
			acts.push((places.take_end(act.width), act.label, &act.hit));
		} else if let Some(sign) = act.sign {
			acts.push((places.take_end(SIGN_W), sign, &act.hit));
		}
	}
	// The main button stands before the others.
	let main = (!narrow).then(|| places.take_end(110.0));
	let ends = main.or(acts.last().map(|(rect, ..)| *rect));
	let mut entry = Entry::new(&row.title, &row.detail)
		.mark(&row.mark.0, &row.mark.1)
		.bar(row.color)
		.lit(state.hover || row.acts.iter().any(|act| kit.over(&act.hit)));
	if let Some(ends) = ends {
		entry = entry.until(ends.left - 12.0);
	}
	kit.entry(rect, entry);
	for (rect, label, hit) in acts {
		kit.button(rect, label, Style::Ghost, hit.clone());
	}
	// It lights with the row.
	if let Some(main) = main {
		let style = if state.hover {
			Style::Primary
		} else {
			Style::Normal
		};
		ui::button(kit.text, kit.canvas, main, row.main, style, state);
	}
}
