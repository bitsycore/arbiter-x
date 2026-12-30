//! A panel over the dimmed table: a game's end, with its result, a few lines and its buttons
//! side by side, and the pause menu, its buttons one under another. Laid out first (a screen or
//! a test asks where a button is before any frame), then drawn through a `Ui`; which buttons
//! there are, what they say and do is the game's.

use arbiter_x_kit::layout::{centered_row, split_column};
use arbiter_x_kit::text::Look;
use arbiter_x_kit::widgets::Ui;
use arbiter_x_kit::{theme, ui};
use skia_safe::{Color, Rect};

/// The end panel: its widest, the room over its lines, and under them for its buttons.
const END_W: f32 = 600.0;
const END_HEAD: f32 = 100.0;
const END_FOOT: f32 = 70.0;
/// How far down it stands: in the upper middle of a table, in the middle of a low one.
const END_TOP: f32 = 270.0;
const END_BUTTON: (f32, f32) = (170.0, 46.0);
const END_GAP: f32 = 14.0;
/// The buttons that always fit side by side: fewer are no wider.
const END_FIT: usize = 3;

const PAUSE_W: f32 = 340.0;
const PAUSE_HEAD: f32 = 74.0;
const PAUSE_FOOT: f32 = 34.0;
const PAUSE_INSET: f32 = 28.0;
const PAUSE_ROW: f32 = 44.0;
const PAUSE_GAP: f32 = 10.0;

/// From one line to the next, and the room a line leaves at its sides.
const LINE: f32 = 30.0;
const LINE_PAD: f32 = 20.0;
const NOTE_H: f32 = 18.0;

/// Where a panel's parts are.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
	pub panel: Rect,
	pub title: Rect,
	/// The room between the head and the buttons: its lines ([`Sheet::line`]), and what the
	/// game adds under them.
	pub body: Rect,
	pub buttons: Vec<Rect>,
	/// A word on how to leave it.
	pub note: Rect,
	title_size: f32,
	/// The ornament under the title: how far down, how wide.
	ornament: (f32, f32),
}

/// The panel of a game's end in the middle of `area`, with `body` of room for its lines and
/// `buttons` side by side.
pub fn end(area: Rect, body: f32, buttons: usize) -> Sheet {
	let width = END_W.min(area.width() - 16.0);
	let height = END_HEAD + body + END_FOOT;
	let top = area.top + END_TOP.min((area.height() - height) / 2.0);
	let panel = Rect::from_xywh(area.center_x() - width / 2.0, top, width, height);
	let most = buttons.max(END_FIT) as f32;
	let fits = (width - 24.0 - END_GAP * (most - 1.0)) / most;
	let button = (END_BUTTON.0.min(fits), END_BUTTON.1);
	let foot = panel.bottom - END_FOOT;
	Sheet {
		panel,
		title: Rect::from_xywh(panel.left, panel.top + 26.0, width, 56.0),
		body: Rect::from_ltrb(
			panel.left + LINE_PAD,
			panel.top + END_HEAD,
			panel.right - LINE_PAD,
			foot,
		),
		buttons: centered_row(panel.center_x(), foot, buttons, button, END_GAP).collect(),
		note: Rect::from_xywh(panel.left, panel.bottom + 10.0, width, NOTE_H),
		title_size: theme::TEXT_RESULT,
		ornament: (panel.top + 90.0, 260.0),
	}
}

/// The pause menu in the middle of `area`: `buttons` one under another, lower in a short window
/// so that the panel stays in it.
pub fn pause(area: Rect, buttons: usize) -> Sheet {
	let count = buttons.max(1) as f32;
	let room = area.height() - 16.0 - PAUSE_HEAD - PAUSE_FOOT;
	let row = (room / count - PAUSE_GAP).min(PAUSE_ROW);
	let width = PAUSE_W.min(area.width() - 16.0);
	let height = PAUSE_HEAD + count * (row + PAUSE_GAP) + PAUSE_FOOT;
	let panel = Rect::from_xywh(
		area.center_x() - width / 2.0,
		area.center_y() - height / 2.0,
		width,
		height,
	);
	let column = Rect::from_xywh(
		panel.left + PAUSE_INSET,
		panel.top + PAUSE_HEAD,
		width - 2.0 * PAUSE_INSET,
		count * (row + PAUSE_GAP) - PAUSE_GAP,
	);
	Sheet {
		panel,
		title: Rect::from_xywh(panel.left, panel.top + 18.0, width, 40.0),
		body: column,
		buttons: split_column(column, buttons, PAUSE_GAP).collect(),
		note: Rect::from_xywh(panel.left, panel.bottom - 32.0, width, NOTE_H),
		title_size: theme::TEXT_DISPLAY,
		ornament: (panel.top + 64.0, 180.0),
	}
}

impl Sheet {
	/// Dims the screen and draws the panel, its title in `ink` and the ornament under it. A
	/// click away from it means `away` (none: nothing).
	pub fn draw<H: Clone + PartialEq>(&self, ui: &Ui<H>, title: &str, ink: Color, away: Option<H>) {
		ui.sheet(self.panel, away);
		let look = Look::new(self.title_size, ink).display().center();
		ui.text(self.title, title, look);
		let (down, wide) = self.ornament;
		ui::ornament(ui.canvas, self.panel.center_x(), down, wide);
	}

	/// The line `place` of the body (from 0), centered.
	pub fn line<H: Clone + PartialEq>(&self, ui: &Ui<H>, place: usize, words: &str, look: Look) {
		let top = self.body.top + place as f32 * LINE;
		let rect = Rect::from_xywh(self.body.left, top, self.body.width(), look.size + 7.0);
		ui.text(rect, words, look.center());
	}

	/// How to leave it, in small.
	pub fn note<H: Clone + PartialEq>(&self, ui: &Ui<H>, words: &str) {
		let look = Look::new(theme::TEXT_NOTE, theme::ink_muted()).center();
		ui.text(self.note, words, look);
	}
}

#[cfg(test)]
mod tests {
	use arbiter_x_kit::input::Input;
	use arbiter_x_kit::text::Text;
	use skia_safe::Contains;

	use super::*;

	#[test]
	fn a_sheet_stays_in_its_window_with_its_buttons() {
		// A table, a window on its side, a phone.
		for (width, height) in [(1100.0, 900.0), (900.0, 560.0), (390.0, 844.0)] {
			let area = Rect::from_xywh(10.0, 0.0, width, height);
			for sheet in [
				end(area, 100.0, 3),
				end(area, 214.0, 1),
				pause(area, 4),
				pause(area, 10),
			] {
				assert!(area.contains(sheet.panel), "{:?} in {area:?}", sheet.panel);
				let mut last = Rect::new_empty();
				for button in &sheet.buttons {
					assert!(sheet.panel.contains(*button) && !button.intersects(last));
					assert!(button.height() >= 30.0, "{button:?}");
					last = *button;
				}
				assert!(sheet.title.bottom < sheet.body.top + 1.0);
			}
		}
	}

	#[test]
	fn what_is_behind_a_sheet_takes_no_click() {
		let area = Rect::from_wh(1100.0, 900.0);
		let sheet = pause(area, 2);
		let mut surface = skia_safe::surfaces::raster_n32_premul((1100, 900)).unwrap();
		let (text, mut input) = (Text::new(), Input::default());
		input.begin();
		let ui = Ui::new(surface.canvas(), &text, &input, area);
		ui.button(area, "Behind", ui::Style::Normal, 0);
		sheet.draw(&ui, "Paused", theme::ink(), Some(1));
		sheet.line(&ui, 0, "A line", Look::new(theme::TEXT_LEAD, theme::ink()));
		sheet.note(&ui, "A note");
		ui.button(sheet.buttons[1], "Second", ui::Style::Normal, 2);
		ui.finish();
		drop(ui);
		let mut click = |x: f32, y: f32| {
			input.press((x, y).into());
			input.release((x, y).into())
		};
		let second = sheet.buttons[1].center();
		assert_eq!(click(second.x, second.y), Some(2));
		assert_eq!(click(sheet.panel.center_x(), sheet.panel.top + 4.0), None);
		assert_eq!(click(20.0, 20.0), Some(1));
	}
}
