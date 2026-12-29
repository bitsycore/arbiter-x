//! The Surfaces and Marks tabs: the parts of a page (its top bar, a titled group of stacked
//! settings, a caption), what is laid over it (a sheet, dialogs a click anywhere closes or
//! with a button apart), the places a screen draws itself, and the kit's rings, glows,
//! lines and frames.

use arbiter_x_kit::draw::{fill, rounded};
use arbiter_x_kit::input::Host;
use arbiter_x_kit::layout::{Anchor, Area, Cut, FILL, Flow, centered_within, split_row};
use arbiter_x_kit::para::Set;
use arbiter_x_kit::text::Look;
use arbiter_x_kit::theme::{self, look};
use arbiter_x_kit::ui::{self, Style};
use arbiter_x_kit::widgets::{Dialog, Ui};
use arbiter_x_kit::{cols, rows};
use skia_safe::{Point, Rect};

use super::{Gallery, Layer, Pick, SPEEDS};

/// The stacked settings: a title, a help of one line or two, the choices.
const STACKED: [(&str, &str, &[&str]); 2] = [
	("Sound", "A help of one line.", &["Off", "On"]),
	(
		"Speed",
		"A help long enough to take two lines in a narrow list, with its choices under them.",
		&SPEEDS,
	),
];
const RINGS: [&str; 4] = ["act_ring", "act_ring, strong", "pick_ring", "hover_glow"];

fn note() -> Set {
	Set::new(theme::TEXT_NOTE, theme::ink_muted())
}

impl Gallery {
	// ==================
	// MARK: Surfaces
	// ==================

	/// A page's top bar with the page's own things in what it leaves, then a titled group of
	/// settings as a narrow list has them, and a caption.
	pub(super) fn top(&self, ui: &Ui<Pick>, area: Rect) {
		let [bar, group] = rows!(area, theme::GAP_M; 68.0, FILL);
		ui::well(ui.canvas, bar);
		// The bar keeps a page's top margin over itself: here the well's own is enough.
		let rest = ui.top_bar(bar.trim(0.0, -8.0, 0.0, 0.0), "A page", Pick::Back);
		let [_, rename, shut] = cols!(rest, theme::GAP_S; FILL, 96.0, 40.0);
		// A narrow bar keeps its room for the title.
		if rest.width() >= 300.0 {
			ui.button(rename, "Rename", Style::Ghost, Pick::Rename)
				.tip("In the room top_bar leaves at the right of Back");
		}
		ui.close(shut, Pick::Dismiss)
			.tip("close: an X on a dark disc");
		let group = ui.titled(
			group.left_strip(group.width().min(360.0)),
			"TITLED: A GROUP OF STACKED SETTINGS",
			26.0,
		);
		let mut top = group.top;
		for (setting, (title, help, choices)) in STACKED.iter().enumerate() {
			top = ui.setting_stacked(
				Rect::from_ltrb(group.left, top, group.right, group.bottom),
				title,
				help,
				choices
					.iter()
					.enumerate()
					.map(|(choice, name)| {
						(
							*name,
							choice == self.stacked[setting],
							Pick::Stacked(setting, choice),
						)
					})
					.collect(),
			);
		}
		let caption = Rect::from_xywh(area.left, top + theme::GAP_M, area.width(), 24.0);
		let [label, words] = cols!(caption, theme::GAP_M; 120.0, FILL);
		ui.caption(label, "A caption");
		ui.text(
			words,
			"A small upper-case label over what it names",
			look::note(),
		);
	}

	/// The buttons that lay something over the page, a plate that takes a button's click,
	/// and a tile drawn here that is pressed as a widget is.
	pub(super) fn layers(&self, ui: &Ui<Pick>, area: Rect) {
		let mut column = Cut::column(area, theme::GAP_M);
		let mut flow = Flow::new(
			column.rest(),
			theme::BUTTON_SECONDARY_H,
			(theme::GAP_S, theme::GAP_S),
		);
		ui.button(
			flow.take(110.0),
			"A sheet",
			Style::Primary,
			Pick::Lay(Layer::Sheet),
		)
		.tip("A panel the screen lays out itself");
		ui.button(
			flow.take(110.0),
			"A note",
			Style::Normal,
			Pick::Lay(Layer::Note),
		)
		.tip("A dialog a click anywhere closes");
		ui.button(
			flow.take(110.0),
			"A form",
			Style::Normal,
			Pick::Lay(Layer::Form),
		)
		.tip("A dialog with a button apart, and one that waits");
		column.skip(flow.height() + theme::GAP_L);

		// ============
		//  A plate over a button
		let row = column.take(theme::BUTTON_H + 12.0);
		let button = row
			.left_strip(row.width().min(250.0))
			.pad_xy(0.0, 6.0)
			.trim(0.0, 0.0, 50.0, 0.0);
		ui.button(button, "Under a plate", Style::Normal, Pick::Under);
		let plate = Rect::from_ltrb(
			button.right - 40.0,
			row.top,
			button.right + 50.0,
			row.bottom,
		);
		ui::banner(ui.text, ui.canvas, plate, "A plate", theme::TEXT_BODY);
		ui.block(plate);
		let said = column.take(36.0);
		ui.wrap(
			said,
			&format!(
				"block: the plate takes the click and gives it to nobody; the button's left \
				 part still answers. Pressed {} times.",
				self.presses
			),
			&note(),
		);
		column.skip(theme::GAP_S);

		// ============
		//  A tile of the screen's own
		let row = column.take(72.0);
		let [tile, words] = cols!(row, theme::GAP_L; 150.0, FILL);
		let tile = tile.pad(4.0);
		let state = ui.spot(tile, Pick::Tile);
		let shape = rounded(tile, theme::RADIUS_PANEL);
		ui::raised(ui.canvas, tile, theme::RADIUS_PANEL, theme::card_body());
		if state.hover {
			ui.canvas.draw_rrect(shape, &fill(theme::hover_fill()));
		}
		if self.tile {
			ui::pick_ring(ui.canvas, shape);
		}
		ui.text(
			tile,
			if self.tile { "Picked" } else { "A tile" },
			look::strong().center(),
		);
		ui.pressed(shape, &Pick::Tile);
		ui.wrap(
			words,
			"spot and pressed: a place the screen draws itself takes the click, the press \
			 ripple and the keyboard's ring.",
			&note(),
		);
	}

	/// What is laid over the page, over everything drawn so far.
	pub(super) fn laid(&self, ui: &Ui<Pick>, safe: Rect) {
		match self.layer {
			Some(Layer::Sheet) => self.sheet(ui, safe),
			Some(Layer::Note) => {
				ui.dialog(
					Dialog::new("A note")
						.text(
							"Something to read and close: a click anywhere, on the note or \
							 away from it, closes it. So does Escape.",
						)
						.anywhere(Pick::Lift),
				);
			}
			Some(Layer::Form) => {
				let body = ui.dialog(
					Dialog::new("A form")
						.text(
							"Keep waits for a name (button_if), and Clear stands apart at the \
							 left of the row (button_left).",
						)
						.body(theme::ROW_H)
						.button_if(
							"Keep",
							Style::Primary,
							Pick::FormKeep,
							!self.form_name.is_empty(),
						)
						.button("Cancel", Style::Normal, Pick::Lift)
						.button_left("Clear", Style::Ghost, Pick::FormClear)
						.outside(Pick::Lift),
				);
				ui.field(body, &self.form_name, "A name", Pick::FormName);
			}
			None => {}
		}
	}

	/// A sheet: the page dimmed and covered, the panel's contents laid out here, and what
	/// Return and Escape press said by the screen.
	fn sheet(&self, ui: &Ui<Pick>, safe: Rect) {
		let panel = centered_within(safe, 440.0, 260.0, 16.0);
		ui.sheet(panel, Some(Pick::Lift));
		ui.on_keys(Some(Pick::Done), Some(Pick::Lift));
		let [head, label, words, buttons] = rows!(
			panel.pad(theme::PAD_SHEET), theme::GAP_M;
			36.0, 18.0, FILL, theme::BUTTON_H
		);
		let [title, shut] = cols!(head, theme::GAP_M; FILL, 36.0);
		ui.text(
			title,
			"A sheet",
			Look::new(theme::TEXT_HEADING_PLUS, theme::ink()).display(),
		);
		ui.close(shut, Pick::Lift);
		ui.caption(label, "Laid out by the screen");
		ui.wrap(
			words,
			"The page under it takes nothing. Return presses Done and Escape closes it \
			 (on_keys); a click away closes it too.",
			&Set::body(),
		);
		ui.button(
			buttons.place((104.0, theme::BUTTON_H), Anchor::End, Anchor::Middle),
			"Done",
			Style::Primary,
			Pick::Done,
		);
	}

	// ==================
	// MARK: Marks
	// ==================

	/// The marks of what can be acted on, is picked or is under the pointer, on tiles; the
	/// rule with a diamond; a banner.
	pub(super) fn rings(&self, ui: &Ui<Pick>, area: Rect) {
		let [tiles, names, line, line_name, banner, banner_name] = rows!(
			area, theme::GAP_S;
			96.0, 20.0, 28.0, 20.0, 60.0, 20.0
		);
		let name = look::note().center();
		let cells = split_row(tiles, RINGS.len(), theme::GAP_L);
		for (index, (cell, label)) in cells
			.zip(split_row(names, RINGS.len(), theme::GAP_L))
			.enumerate()
		{
			let tile = cell.pad(theme::ACT_GLOW + 4.0);
			let shape = rounded(tile, theme::RADIUS_PANEL);
			ui::raised(ui.canvas, tile, theme::RADIUS_PANEL, theme::card_body());
			match index {
				0 => ui::act_ring(ui.canvas, shape, false),
				1 => ui::act_ring(ui.canvas, shape, true),
				2 => ui::pick_ring(ui.canvas, shape),
				_ => ui::hover_glow(ui.canvas, shape),
			}
			ui.text(label, RINGS[index], name);
		}
		ui::ornament(
			ui.canvas,
			line.center_x(),
			line.center_y(),
			line.width().min(360.0),
		);
		ui.text(line_name, "ornament", name);
		ui::banner(
			ui.text,
			ui.canvas,
			banner.place((300.0, 48.0), Anchor::Middle, Anchor::Middle),
			"A banner",
			theme::TEXT_HEAD,
		);
		ui.text(banner_name, "banner", name);
	}

	/// A tile of art in its frame, embers over the picture, and what is written on one: two
	/// chips of dark glass and a count.
	pub(super) fn picture(&self, ui: &Ui<Pick>, area: Rect) {
		let [tile, words] = rows!(
			area, theme::GAP_M;
			(area.height() - 40.0 - theme::GAP_M).min(280.0), 40.0
		);
		let tile = tile.pad(4.0);
		let canvas = ui.canvas;
		canvas.save();
		canvas.clip_path(&ui::art_outline(tile), None, true);
		canvas.draw_rect(
			tile,
			&ui::vertical(
				tile,
				ui::lighter(theme::table_light(), 0.3),
				theme::table_mid(),
			),
		);
		ui::embers(canvas, tile, self.input.seconds(), theme::embers());
		canvas.restore();
		ui::art_frame(canvas, tile);
		let inset = theme::ART_FRAME_CUT + theme::ART_FRAME_BAND;
		ui::glass_chip(
			ui.text,
			canvas,
			"A label",
			Point::new(tile.left + inset, tile.top + inset),
			false,
			theme::ink(),
			1.0,
		);
		ui::glass_chip(
			ui.text,
			canvas,
			"From the right",
			Point::new(tile.right - inset, tile.top + inset),
			true,
			theme::accent(),
			1.0,
		);
		ui::count_pill(
			ui.text,
			canvas,
			Rect::from_xywh(
				tile.right - inset - 34.0,
				tile.bottom - inset - 26.0,
				34.0,
				26.0,
			),
			"3",
		);
		ui.wrap(
			words,
			"art_frame around a picture cut to art_outline, embers over it; two glass_chip, \
			 one from its right corner, and a count_pill.",
			&note(),
		);
	}
}
