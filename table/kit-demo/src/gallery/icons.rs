//! The Icons tab: every icon the kit draws under its name, then icons on buttons (they sink
//! with the button's face and take its ink), at several sizes and in several inks.

use arbiter_x_kit::input::Host;
use arbiter_x_kit::layout::{Area, FILL, Grid, split_row};
use arbiter_x_kit::rows;
use arbiter_x_kit::theme::{self, look};
use arbiter_x_kit::ui::{self, Style};
use arbiter_x_kit::widgets::Ui;
use skia_safe::{Canvas, Color, Point, Rect};

use super::{Gallery, Pick, named};

/// An icon: drawn `size` across around a point, in an ink.
type Icon = fn(&Canvas, Point, f32, Color);

const ICONS: [(&str, Icon); 12] = [
	("chevron_left", ui::chevron_left),
	("cross_icon", ui::cross_icon),
	("chevron_down", |canvas, at, _, ink| {
		ui::chevron_down(canvas, at, false, ink)
	}),
	("chevron_down, open", |canvas, at, _, ink| {
		ui::chevron_down(canvas, at, true, ink)
	}),
	("speech_bubble", ui::speech_bubble),
	("eye_icon", |canvas, at, size, ink| {
		ui::eye_icon(canvas, at, size, ink, false)
	}),
	("eye_icon, slashed", |canvas, at, size, ink| {
		ui::eye_icon(canvas, at, size, ink, true)
	}),
	("clock_icon", ui::clock_icon),
	("list_icon", ui::list_icon),
	("history_arrow", |canvas, at, size, ink| {
		ui::history_arrow(canvas, at, size, ink, false)
	}),
	("history_arrow, forward", |canvas, at, size, ink| {
		ui::history_arrow(canvas, at, size, ink, true)
	}),
	("minimize_icon", ui::minimize_icon),
];

/// The buttons that wear an icon: what each says when clicked, and its icon in `ICONS`.
pub(super) const BUTTONS: [(&str, usize); 5] = [
	("Undo", 9),
	("Redo", 10),
	("Hide", 6),
	("Log", 8),
	("Chat", 4),
];
const SIZES: [f32; 4] = [14.0, 20.0, 28.0, 40.0];
fn ink_list() -> [Color; 4] {
	[
		theme::ink_muted(),
		theme::ink(),
		theme::accent(),
		theme::danger_ink(),
	]
}

impl Gallery {
	pub(super) fn icons(&self, ui: &Ui<Pick>, area: Rect) {
		let grid = Grid::new(area, (148.0, 74.0), (theme::GAP_S, theme::GAP_S));
		for (index, (name, icon)) in ICONS.iter().enumerate() {
			let cell = grid.cell(index);
			let [drawn, label] = rows!(cell, 0.0; FILL, 22.0);
			icon(ui.canvas, drawn.center(), 24.0, theme::ink());
			ui.text(label, name, look::small().center());
		}
	}

	pub(super) fn on_buttons(&self, ui: &Ui<Pick>, area: Rect) {
		let [buttons, sizes, inks] = rows!(area, theme::GAP_L; theme::BUTTON_H, 48.0, 48.0);
		let cells = split_row(named(ui, buttons, "On a button"), 6, theme::GAP_S);
		for (index, (cell, (name, icon))) in cells.zip(BUTTONS).enumerate() {
			let rect = cell.left_strip(cell.width().min(52.0));
			let hit = Pick::Icon(index);
			// The icon sinks with the button's face and takes its ink.
			let state = self.input.state(&hit);
			let sink = ui::button_sink(rect, Style::Normal, state);
			let ink = ui::button_ink(Style::Normal, state);
			ui.button(rect, "", Style::Normal, hit).tip(name);
			let center = rect.center();
			ICONS[icon].1(ui.canvas, Point::new(center.x, center.y + sink), 20.0, ink);
		}
		let clock = ICONS[7].1;
		let cells = split_row(named(ui, sizes, "By size"), 6, theme::GAP_S);
		for (cell, size) in cells.zip(SIZES) {
			clock(ui.canvas, cell.center(), size, theme::ink());
		}
		let eye = ICONS[5].1;
		let cells = split_row(named(ui, inks, "In any ink"), 6, theme::GAP_S);
		for (cell, ink) in cells.zip(ink_list()) {
			eye(ui.canvas, cell.center(), 24.0, ink);
		}
	}
}
