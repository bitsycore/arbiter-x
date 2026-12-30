//! `Ui`: what a screen draws through. It holds the canvas, the text and the screen's input
//! (`input::Host`), so that a widget is one call: `ui.button(rect, "Save", Style::Primary,
//! Hit::Save)` draws the button as it is touched, with its ripple and its keyboard ring, and
//! says where it is; the click comes back from `Input::release` as `Hit::Save`.
//!
//! Also here: the widgets `ui` (the drawing functions) has no state for (a switch, a
//! checkbox, a slider that is held, a dropdown, a menu, a list's rows, text that is selected,
//! a scroll area) and a dialog from its parts. Their drawings are `ui`'s (`ui/controls.rs`).

use std::cell::{Cell, RefCell};

use skia_safe::{Canvas, Color, Point, RRect, Rect};

use crate::anim;
use crate::cache::key_of;
use crate::draw as paint;
use crate::edit::{CaretAsk, Edit};
use crate::input::{Host, Kind};
use crate::layout::{Anchor, Area, Cut};
use crate::para::{Run, Set};
use crate::scroll::Scroll;
use crate::text::{Look, Text};
use crate::theme::{self, look};
use crate::ui::{self, State, Style};

/// A scroll area being drawn: how far its content is moved up (with the areas around it),
/// where it shows on screen, and its viewport's top in its own content.
#[derive(Clone, Copy)]
struct Shift {
	by: f32,
	view: Rect,
	top: f32,
}

/// One choice of a row of them, drawn in its cell: a segment, a tab.
type Choice = fn(&Text, &Canvas, Rect, &str, bool, bool);

/// A list of choices to draw over everything, once the rest is drawn.
struct Popup<H> {
	anchor: Rect,
	/// Under a point (a menu), not under a control (a dropdown).
	free: bool,
	items: Vec<(String, H, bool)>,
}

/// The most buttons a dialog holds (kept in the dialog itself: building one allocates nothing).
pub const DIALOG_BUTTONS: usize = 4;

/// A dialog being built that nothing closes yet: `Ui::dialog` refuses it.
pub struct NoWay;
/// A dialog with a way out: a button that is always there, or a click outside.
pub struct Closes;

/// A dialog's parts: a title, a text, room for the screen's own contents, and its buttons
/// from the right. Its last type says whether something closes it: `Dialog::new` starts
/// without (`NoWay`), `button`, `outside` and `anywhere` give it one (`Closes`),
/// and only that one is shown, so a dialog nobody can leave does not build.
///
/// ```no_run
/// use arbiter_x_kit::ui::Style;
/// use arbiter_x_kit::widgets::{Dialog, Ui};
/// fn show(ui: &Ui<u8>) {
///     ui.dialog(Dialog::new("Saved").text("Kept beside your decks.").button("OK", Style::Primary, 1));
/// }
/// ```
///
/// Without a button or a click outside, it is refused:
///
/// ```compile_fail
/// use arbiter_x_kit::widgets::{Dialog, Ui};
/// fn show(ui: &Ui<u8>) {
///     ui.dialog(Dialog::new("Saved").text("Kept beside your decks."));
/// }
/// ```
pub struct Dialog<'d, H, W = Closes> {
	pub title: &'d str,
	pub text: &'d str,
	pub width: f32,
	/// The height kept between the text and the buttons for what the screen draws there.
	pub body: f32,
	/// Its buttons, the main one first (drawn at the right).
	buttons: [Option<DialogButton<'d, H>>; DIALOG_BUTTONS],
	/// What a click outside the dialog means (none: nothing).
	pub outside: Option<H>,
	/// What a click on the dialog itself means, away from its buttons (none: nothing).
	pub inside: Option<H>,
	way: std::marker::PhantomData<W>,
}

/// A button of a dialog.
pub struct DialogButton<'d, H> {
	pub label: &'d str,
	pub style: Style,
	pub hit: H,
	pub enabled: bool,
	/// At the left of the row, apart from the others (Paste beside Cancel and OK).
	pub left: bool,
}

impl<'d, H> Dialog<'d, H, NoWay> {
	pub fn new(title: &'d str) -> Dialog<'d, H, NoWay> {
		Dialog {
			title,
			text: "",
			width: 480.0,
			body: 0.0,
			buttons: [None, None, None, None],
			outside: None,
			inside: None,
			way: std::marker::PhantomData,
		}
	}
}

impl<'d, H, W> Dialog<'d, H, W> {
	pub fn text(mut self, text: &'d str) -> Self {
		self.text = text;
		self
	}

	pub fn width(mut self, width: f32) -> Self {
		self.width = width;
		self
	}

	pub fn body(mut self, height: f32) -> Self {
		self.body = height;
		self
	}

	/// A button that is always there: a way out.
	pub fn button(self, label: &'d str, style: Style, hit: H) -> Dialog<'d, H, Closes> {
		self.push(label, style, hit, (true, false)).way()
	}

	/// A button that is disabled unless `enabled` (a form not filled yet).
	pub fn button_if(self, label: &'d str, style: Style, hit: H, enabled: bool) -> Self {
		self.push(label, style, hit, (enabled, false))
	}

	/// A button at the left of the row, apart from the others.
	pub fn button_left(self, label: &'d str, style: Style, hit: H) -> Self {
		self.push(label, style, hit, (true, true))
	}

	pub fn outside(mut self, hit: H) -> Dialog<'d, H, Closes> {
		self.outside = Some(hit);
		self.way()
	}

	/// A click anywhere, on the dialog or away from it, means `hit` (something to read and
	/// close).
	pub fn anywhere(mut self, hit: H) -> Dialog<'d, H, Closes>
	where
		H: Clone,
	{
		self.outside = Some(hit.clone());
		self.inside = Some(hit);
		self.way()
	}

	/// Its buttons, in the order given.
	pub fn buttons(&self) -> impl Iterator<Item = &DialogButton<'d, H>> {
		self.buttons.iter().flatten()
	}

	fn push(mut self, label: &'d str, style: Style, hit: H, (enabled, left): (bool, bool)) -> Self {
		let free = self.buttons.iter_mut().find(|button| button.is_none());
		debug_assert!(free.is_some(), "a dialog holds {DIALOG_BUTTONS} buttons");
		if let Some(free) = free {
			*free = Some(DialogButton {
				label,
				style,
				hit,
				enabled,
				left,
			});
		}
		self
	}

	fn way<To>(self) -> Dialog<'d, H, To> {
		Dialog {
			title: self.title,
			text: self.text,
			width: self.width,
			body: self.body,
			buttons: self.buttons,
			outside: self.outside,
			inside: self.inside,
			way: std::marker::PhantomData,
		}
	}
}

/// A row of a list of things kept (a game, a file): a word and a line under it at the left,
/// then a title and a detail; a colored bar down its left edge.
#[derive(Clone, Copy)]
pub struct Entry<'e> {
	title: &'e str,
	detail: &'e str,
	mark: (&'e str, &'e str),
	bar: Color,
	lit: bool,
	until: Option<f32>,
}

impl<'e> Entry<'e> {
	pub fn new(title: &'e str, detail: &'e str) -> Entry<'e> {
		Entry {
			title,
			detail,
			mark: ("", ""),
			bar: theme::line_soft(),
			lit: false,
			until: None,
		}
	}

	/// The word at its left and the line under it ("Won", "12 turns").
	pub const fn mark(mut self, word: &'e str, under: &'e str) -> Entry<'e> {
		self.mark = (word, under);
		self
	}

	pub const fn bar(mut self, color: Color) -> Entry<'e> {
		self.bar = color;
		self
	}

	/// Under the pointer.
	pub const fn lit(mut self, lit: bool) -> Entry<'e> {
		self.lit = lit;
		self
	}

	/// Where its text stops (the left of the row's own buttons).
	pub const fn until(mut self, right: f32) -> Entry<'e> {
		self.until = Some(right);
		self
	}
}

/// What a widget call hands back: a tooltip may be added to what was just drawn.
pub struct Made<'u, 'a, H: Clone + PartialEq> {
	ui: &'u Ui<'a, H>,
}

impl<H: Clone + PartialEq> Made<'_, '_, H> {
	/// What it does, shown when the pointer rests on it.
	pub fn tip(self, text: &str) {
		self.ui.host.tip_last(text);
	}
}

/// A frame's drawing context. See the module.
pub struct Ui<'a, H: Clone + PartialEq> {
	pub canvas: &'a Canvas,
	pub text: &'a Text,
	host: &'a dyn Host<H>,
	/// The whole screen: dialogs dim it, tooltips and menus stay inside it.
	pub bounds: Rect,
	off: Cell<bool>,
	shift: Cell<Option<Shift>>,
	late: RefCell<Option<Popup<H>>>,
}

impl<H: Clone + PartialEq> Drop for Ui<'_, H> {
	/// A list of choices is drawn by `finish`, over everything: a screen that opens one and
	/// never finishes would show nothing, so a debug build says so.
	fn drop(&mut self) {
		debug_assert!(
			self.late.borrow().is_none() || std::thread::panicking(),
			"a list of choices was opened and `Ui::finish` never drew it"
		);
	}
}

impl<'a, H: Clone + PartialEq> Ui<'a, H> {
	pub fn new(canvas: &'a Canvas, text: &'a Text, host: &'a dyn Host<H>, bounds: Rect) -> Self {
		Ui {
			canvas,
			text,
			host,
			bounds,
			off: Cell::new(false),
			shift: Cell::new(None),
			late: RefCell::new(None),
		}
	}

	/// What is drawn from now is disabled (`true`): dimmed, and it takes no click.
	pub fn disable(&self, off: bool) {
		self.off.set(off);
	}

	fn add(&self, rect: Rect, hit: Option<H>, kind: Kind) {
		let Some(rect) = self.on_screen(rect) else {
			// Out of view in a scroll area: Tab still comes to it, and the area shows it.
			if let (Some(hit), Some(shift)) = (hit, self.shift.get()) {
				let (top, bottom) = (rect.top - shift.top, rect.bottom - shift.top);
				self.host
					.add_hidden(hit, kind, !self.off.get(), top, bottom);
			}
			return;
		};
		self.host.add(rect, hit, kind, !self.off.get());
	}

	/// Where a rect of the content being drawn shows on screen (none: out of view).
	pub fn on_screen(&self, rect: Rect) -> Option<Rect> {
		match self.shift.get() {
			Some(shift) => {
				let mut seen = rect.with_offset((0.0, -shift.by));
				seen.intersect(shift.view).then_some(seen)
			}
			None => Some(rect),
		}
	}

	/// Whether a rect of the content being drawn is in view (a row out of view is skipped).
	pub fn visible(&self, rect: Rect) -> bool {
		self.on_screen(rect).is_some()
	}

	/// A point of the screen in the content being drawn.
	fn local(&self, point: Point) -> Point {
		match self.shift.get() {
			Some(shift) => Point::new(point.x, point.y + shift.by),
			None => point,
		}
	}

	fn state(&self, hit: &H) -> State {
		if self.off.get() {
			return State {
				disabled: true,
				..State::default()
			};
		}
		self.host.state(hit)
	}

	/// The press ripple and the keyboard's ring on what was just drawn as `shape`.
	fn touch(&self, shape: RRect, hit: &H) {
		if self.off.get() {
			return;
		}
		if let Some((at, seconds)) = self.host.ripple(hit) {
			anim::ripple(self.canvas, shape, self.local(at), seconds, theme::ripple());
		}
		if self.host.focused(hit) {
			crate::draw::shape(
				self.canvas,
				shape.with_outset((3.0, 3.0)),
				&paint::stroke(theme::ink(), 1.5),
			);
		}
	}

	/// A value on its way to `target`: asked every frame under the same name, it eases there
	/// when the target changes.
	fn animate(&self, name: impl std::hash::Hash, target: f32) -> f32 {
		self.host.animate(key_of(name), target)
	}

	// ==================
	// MARK: Buttons
	// ==================

	pub fn button(&self, rect: Rect, label: &str, style: Style, hit: H) -> Made<'_, 'a, H> {
		ui::button(self.text, self.canvas, rect, label, style, self.state(&hit));
		self.touch(paint::rounded(rect, ui::button_radius(rect)), &hit);
		self.add(rect, Some(hit), Kind::Button);
		Made { ui: self }
	}

	/// A toggle chip; with a `color`, its outline is that color.
	pub fn chip(
		&self,
		rect: Rect,
		label: &str,
		selected: bool,
		color: Option<Color>,
		hit: H,
	) -> Made<'_, 'a, H> {
		let hover = self.state(&hit).hover;
		ui::chip(self.text, self.canvas, rect, label, selected, hover, color);
		self.dim(rect);
		self.touch(paint::rounded(rect, rect.height() / 2.0), &hit);
		self.add(rect, Some(hit), Kind::Button);
		Made { ui: self }
	}

	/// A close button: an X on a dark disc in the middle of `rect`, all of which is clicked.
	pub fn close(&self, rect: Rect, hit: H) -> Made<'_, 'a, H> {
		let state = self.state(&hit);
		let center = Point::new(rect.center_x(), rect.center_y());
		let radius = rect.width().min(rect.height()) / 2.0 - 3.0;
		self.canvas
			.draw_circle(center, radius, &paint::fill(theme::glass()));
		if state.pressed {
			self.canvas
				.draw_circle(center, radius, &paint::fill(theme::press_fill()));
		} else if state.hover {
			self.canvas
				.draw_circle(center, radius, &paint::fill(theme::hover_fill()));
		}
		self.canvas
			.draw_circle(center, radius, &paint::stroke(theme::line_soft(), 1.0));
		let ink = if state.disabled {
			theme::ink_disabled()
		} else {
			theme::ink()
		};
		ui::cross_icon(self.canvas, center, radius * 0.84, ink);
		let disc = Rect::from_xywh(
			center.x - radius,
			center.y - radius,
			radius * 2.0,
			radius * 2.0,
		);
		self.touch(paint::rounded(disc, radius), &hit);
		self.add(rect, Some(hit), Kind::Button);
		Made { ui: self }
	}

	/// One choice of a row of them in its cell, drawn by `draw` and touched on `shape`.
	fn choice(
		&self,
		cell: Rect,
		label: &str,
		selected: bool,
		hit: H,
		(draw, shape): (Choice, RRect),
	) {
		let hover = self.state(&hit).hover;
		draw(self.text, self.canvas, cell, label, selected, hover);
		self.touch(shape, &hit);
		self.add(cell, Some(hit), Kind::Button);
	}

	/// One choice among a few, as segments of one width sharing a sunk track in `area`.
	pub fn segments<L: AsRef<str>>(
		&self,
		area: Rect,
		choices: impl IntoIterator<Item = (L, bool, H), IntoIter: ExactSizeIterator>,
	) {
		// Counted, not gathered: no list is made of them.
		let choices = choices.into_iter();
		// No choice, no track: a row that draws its own control in their place.
		if choices.len() == 0 {
			return;
		}
		ui::segment_track(self.canvas, area);
		let cells = crate::layout::split_row(area, choices.len(), 0.0);
		for ((label, selected, hit), cell) in choices.zip(cells) {
			let shape = paint::rounded(cell.with_inset((3.0, 3.0)), cell.height() / 2.0);
			self.choice(cell, label.as_ref(), selected, hit, (ui::segment, shape));
		}
		self.dim(area);
	}

	/// A page's tabs on their rail, each `width` wide from the left of `area`.
	pub fn tabs<L: AsRef<str>>(
		&self,
		area: Rect,
		width: f32,
		choices: impl IntoIterator<Item = (L, bool, H), IntoIter: ExactSizeIterator>,
	) {
		let choices = choices.into_iter();
		let width = width.min(area.width() / choices.len().max(1) as f32);
		let strip = area.left_strip(width * choices.len() as f32);
		let mut row = Cut::row(strip, 0.0);
		ui::tab_rail(self.canvas, row.rest());
		for (label, selected, hit) in choices {
			let rect = row.take(width);
			let shape = paint::rounded(rect.pad(4.0), theme::RADIUS_BUTTON_SMALL);
			self.choice(rect, label.as_ref(), selected, hit, (ui::tab, shape));
		}
		self.dim(strip);
	}

	/// A box that is checked or not, with its label beside it; the whole row is clicked.
	pub fn checkbox(&self, rect: Rect, label: &str, on: bool, hit: H) -> Made<'_, 'a, H> {
		let state = self.state(&hit);
		let mark = rect.place((20.0, 20.0), Anchor::Start, Anchor::Middle);
		ui::checkbox(self.canvas, mark, on, state);
		self.text.draw(
			self.canvas,
			label,
			Rect::from_ltrb(mark.right + 10.0, rect.top, rect.right, rect.bottom),
			Look::new(
				theme::TEXT_BODY,
				if state.disabled {
					theme::ink_disabled()
				} else {
					theme::ink()
				},
			),
		);
		self.touch(paint::rounded(mark, 5.0), &hit);
		self.add(rect, Some(hit), Kind::Button);
		Made { ui: self }
	}

	/// A switch, on or off: its knob slides.
	pub fn switch(&self, rect: Rect, on: bool, hit: H) -> Made<'_, 'a, H> {
		let state = self.state(&hit);
		let track = rect.place(ui::SWITCH, Anchor::Start, Anchor::Middle);
		let name = (track.left.to_bits(), track.top.to_bits(), "switch");
		let t = self.animate(name, if on { 1.0 } else { 0.0 });
		ui::switch(self.canvas, track, t, state);
		self.touch(paint::rounded(track, track.height() / 2.0), &hit);
		self.add(track, Some(hit), Kind::Button);
		Made { ui: self }
	}

	/// A slider at `t` (0 to 1): held and dragged (`Input::sliding`), or stepped with the
	/// arrows when it has the keyboard.
	pub fn slider(&self, rect: Rect, t: f32, hit: H) -> Made<'_, 'a, H> {
		let state = self.state(&hit);
		let active = !state.disabled && (state.hover || self.host.held(&hit));
		let track = ui::slider(self.canvas, rect, t, active, state.disabled);
		if let Some(seen) = self.on_screen(track.with_outset((0.0, 12.0))) {
			self.host.track(
				&hit,
				Rect::from_ltrb(track.left, seen.top, track.right, seen.bottom),
			);
		}
		if !state.disabled && self.host.focused(&hit) {
			let x = track.left + t.clamp(0.0, 1.0) * track.width();
			self.canvas.draw_circle(
				Point::new(x, rect.center_y()),
				13.0,
				&paint::stroke(theme::ink(), 1.5),
			);
		}
		self.add(rect.with_outset((4.0, 6.0)), Some(hit), Kind::Slider);
		Made { ui: self }
	}

	/// A row of a list: its ground when picked or under the pointer. Its contents are drawn
	/// over it by the screen; returns how it is touched.
	pub fn row(&self, rect: Rect, selected: bool, hit: H) -> State {
		let state = self.state(&hit);
		let shape = paint::rounded(rect, theme::RADIUS_BUTTON_SMALL);
		if selected {
			crate::draw::shape(self.canvas, shape, &paint::fill(theme::control_fill()));
			crate::draw::shape(
				self.canvas,
				paint::rounded(rect.left_strip(3.0).pad_xy(0.0, 6.0), 1.5),
				&paint::fill(if state.disabled {
					theme::ink_disabled()
				} else {
					theme::ink()
				}),
			);
		} else if state.hover {
			crate::draw::shape(self.canvas, shape, &paint::fill(theme::hover_fill()));
		}
		self.touch(shape, &hit);
		self.add(rect, Some(hit), Kind::Row);
		state
	}

	/// A place the screen draws itself (a card, a tile, a row of its own look): it takes the
	/// click as `hit`. Asked before the drawing, it says how the place is touched.
	pub fn spot(&self, rect: Rect, hit: H) -> State {
		let state = self.state(&hit);
		self.add(rect, Some(hit), Kind::Button);
		state
	}

	/// A place the screen draws itself that is only pointed at (a line that shows something
	/// while the pointer is on it): found under the pointer as `hit`, it takes no click and
	/// no key.
	pub fn pointed(&self, rect: Rect, hit: H) -> State {
		let state = self.state(&hit);
		self.add(rect, Some(hit), Kind::Block);
		state
	}

	/// A track the screen draws itself, held and dragged along (`Input::sliding`): a press
	/// in `reach` holds it, and the pointer's place along `track` is its value.
	pub fn track(&self, reach: Rect, track: Rect, hit: H) -> State {
		let state = self.state(&hit);
		self.host.track(&hit, track);
		self.add(reach, Some(hit), Kind::Slider);
		state
	}

	/// A place the screen draws itself that is typed in (a code's boxes): a press gives it
	/// the keyboard.
	pub fn spot_text(&self, rect: Rect, hit: H) -> State {
		let state = self.state(&hit);
		self.add(rect, Some(hit), Kind::Field);
		state
	}

	/// A panel the screen lays out itself, over everything drawn so far: the screen is
	/// dimmed, what is behind takes no pointer and no key, and a click away from `panel`
	/// means `outside` (none: nothing).
	pub fn sheet(&self, panel: Rect, outside: Option<H>) {
		self.cover(panel, outside, None);
	}

	/// The dimmed screen and a floating `panel` over everything drawn so far: a click away
	/// from the panel means `outside`, one on it `inside` (none: nothing).
	fn cover(&self, panel: Rect, outside: Option<H>, inside: Option<H>) {
		self.host.add(self.bounds, outside, Kind::Button, true);
		self.host.modal();
		ui::sheet(self.canvas, self.bounds, panel);
		let kind = if inside.is_some() {
			Kind::Button
		} else {
			Kind::Block
		};
		self.host.add(panel, inside, kind, true);
	}

	/// What Return and Escape press while nothing has the keyboard (a panel's main button
	/// and its way out). `dialog` says its own.
	pub fn on_keys(&self, confirm: Option<H>, cancel: Option<H>) {
		self.host.keys(confirm, cancel);
	}

	/// A place that takes the click and gives it to nobody (a panel over the page).
	pub fn block(&self, rect: Rect) {
		self.add(rect, None, Kind::Block);
	}

	/// The press ripple on a place the screen drew itself as `shape`.
	pub fn pressed(&self, shape: RRect, hit: &H) {
		self.touch(shape, hit);
	}

	/// Whether the pointer is on what takes the click as `hit`.
	pub fn over(&self, hit: &H) -> bool {
		self.state(hit).hover
	}

	/// A dimming wash over what was just drawn, when disabled.
	fn dim(&self, rect: Rect) {
		if self.off.get() {
			ui::wash(
				self.canvas,
				paint::rounded(rect, rect.height().min(2.0 * theme::RADIUS_BUTTON) / 2.0),
			);
		}
	}

	// ==================
	// MARK: Text
	// ==================

	/// A small upper-case label at the left of `rect`, on its middle.
	pub fn caption(&self, rect: Rect, text: &str) {
		let size = theme::TYPE_LABEL + 2.0;
		self.text.label(
			self.canvas,
			text,
			rect.left,
			rect.center_y() + size * 0.36,
			size,
			theme::ink_label(),
		);
	}

	/// One line in `rect` in a look (`theme::look`): shrunk or cut to fit.
	pub fn text(&self, rect: Rect, text: &str, look: Look) {
		self.text.draw(self.canvas, text, rect, look);
	}

	// ==================
	// MARK: Parts of a page
	// ==================

	/// A page's top bar at the top of `area`: Back, then the page's title. Returns what is
	/// left of the bar at the right of Back, for the page's own things (tabs, a button).
	pub fn top_bar(&self, area: Rect, title: &str, back: H) -> Rect {
		let bar = Rect::from_xywh(area.left + 24.0, area.top + 22.0, area.width() - 48.0, 40.0);
		let [button, rest] = crate::cols!(bar, 22.0; 110.0, crate::layout::FILL);
		// The chevron and the word sink with the button's face.
		let state = self.state(&back);
		let sink = ui::button_sink(button, Style::Normal, state);
		let ink = ui::button_ink(Style::Normal, state);
		self.button(button, "", Style::Normal, back);
		let label_w = self.text.look_width("Back", look::strong());
		let left = button.center_x() - (label_w + 18.0) / 2.0;
		ui::chevron_left(
			self.canvas,
			Point::new(left + 4.0, button.center_y() + sink),
			12.0,
			ink,
		);
		self.text(
			Rect::from_xywh(
				left + 18.0,
				button.top + sink,
				label_w + 4.0,
				button.height(),
			),
			"Back",
			look::strong().color(ink),
		);
		ui::title(
			self.text,
			self.canvas,
			title,
			rest.left,
			area.top + 54.0,
			30.0,
		);
		rest
	}

	/// A setting in a wide list, in `row`: its title, a line of help under it, and its
	/// choices as segments of one width at the right; a hairline closes the row.
	pub fn setting<L: AsRef<str>>(
		&self,
		row: Rect,
		title: &str,
		help: &str,
		choices: Vec<(L, bool, H)>,
	) {
		self.text.draw_at(
			self.canvas,
			title,
			row.left,
			row.top + 20.0,
			Look::new(theme::TEXT_HEADING, theme::ink()).bold(),
		);
		// At least one size, so short choices ("On", "Off") line up down the page.
		let cell = choices
			.iter()
			.map(|(label, _, _)| self.text.look_width(label.as_ref(), look::strong()) + 30.0)
			.fold(92.0, f32::max);
		let segments = Rect::from_xywh(row.left, row.top + 5.0, row.width(), 38.0)
			.right_strip(cell * choices.len() as f32);
		self.segments(segments, choices);
		// The help stops before the choices (an address can be long).
		self.text(
			Rect::from_ltrb(
				row.left,
				row.top + 26.0,
				segments.left - 8.0,
				row.top + 48.0,
			),
			help,
			look::body().color(theme::ink_muted()),
		);
		ui::rule(
			self.canvas,
			row.left - 8.0,
			row.bottom - 7.0,
			row.width() + 16.0,
		);
	}

	/// A setting in a narrow list, from the top of `row`: its title, its help on one line or
	/// two, its choices under them, a hairline. Returns the top of the next one.
	pub fn setting_stacked<L: AsRef<str>>(
		&self,
		row: Rect,
		title: &str,
		help: &str,
		choices: Vec<(L, bool, H)>,
	) -> f32 {
		let lines = if self.text.look_width(help, look::help()) > row.width() {
			2.0
		} else {
			1.0
		};
		self.text.draw_at(
			self.canvas,
			title,
			row.left,
			row.top + 18.0,
			Look::new(theme::TEXT_SUBHEAD, theme::ink()).bold(),
		);
		self.wrap(
			Rect::from_xywh(row.left, row.top + 23.0, row.width(), 15.0 * lines + 2.0),
			help,
			&Set::new(theme::TEXT_HELP, theme::ink_muted()),
		);
		let chips = Rect::from_xywh(row.left, row.top + 30.0 + 15.0 * lines, row.width(), 32.0);
		let chip = (row.width() / choices.len().max(1) as f32).min(112.0);
		self.segments(chips.left_strip(chip * choices.len() as f32), choices);
		let next = chips.bottom + 10.0;
		ui::rule(self.canvas, row.left - 6.0, next - 5.0, row.width() + 12.0);
		next
	}

	/// A row of a list of things kept (`Entry`): its ground and bar, its words. The row's
	/// own buttons are drawn over it by the screen.
	pub fn entry(&self, rect: Rect, entry: Entry) {
		let shape = paint::rounded(rect, theme::RADIUS_BUTTON_SMALL);
		let ground = if entry.lit {
			theme::hover_fill()
		} else {
			theme::rail()
		};
		crate::draw::shape(self.canvas, shape, &paint::fill(ground));
		crate::draw::shape(
			self.canvas,
			shape,
			&paint::stroke(theme::line_hair(), theme::LINE_HAIR_W),
		);
		self.canvas.save();
		crate::draw::clip(self.canvas, shape);
		self.canvas
			.draw_rect(rect.left_strip(4.0), &paint::fill(entry.bar));
		self.canvas.restore();
		let [_, mark, words] =
			crate::cols!(rect.pad_xy(0.0, 8.0), 12.0; 6.0, 120.0, crate::layout::FILL);
		let [word, under] = crate::rows!(mark.top_strip(46.0), 2.0; 26.0, 18.0);
		self.text(word, entry.mark.0, look::heading().size(theme::TYPE_TITLE));
		self.text(
			under,
			entry.mark.1,
			look::strong()
				.size(theme::TYPE_BODY)
				.color(theme::ink_muted()),
		);
		let right = entry.until.unwrap_or(rect.right - 12.0);
		let words = Rect::from_ltrb(words.left, rect.top + 10.0, right, rect.bottom);
		let [title, detail] = crate::rows!(words.top_strip(44.0), 4.0; 22.0, 18.0);
		self.text(
			title,
			entry.title,
			look::strong().size(theme::TYPE_BODY + 2.0),
		);
		self.text(detail, entry.detail, look::small());
	}

	/// What a list with nothing in it says, in the middle of `area`: a title, a line, and
	/// the way to a first thing as a button.
	pub fn empty(&self, area: Rect, title: &str, text: &str, button: Option<(&str, H)>) {
		let middle = area
			.place((area.width(), 130.0), Anchor::Middle, Anchor::Middle)
			.with_offset((0.0, 5.0));
		let [head, line, _, act] = crate::rows!(middle, 4.0; 36.0, 24.0, 14.0, 44.0);
		self.text(head, title, look::title().center());
		self.text(line, text, look::note().center());
		if let Some((label, hit)) = button {
			self.button(
				act.place((200.0, 44.0), Anchor::Middle, Anchor::Start),
				label,
				Style::Normal,
				hit,
			);
		}
	}

	/// A small label at the top of `area`, over a group of settings: returns the room under
	/// it, `depth` down.
	pub fn titled(&self, area: Rect, label: &str, depth: f32) -> Rect {
		self.text.draw_at(
			self.canvas,
			label,
			area.left,
			area.top + 14.0,
			Look::new(theme::TYPE_LABEL, theme::ink_muted()).bold(),
		);
		area.trim(0.0, depth, 0.0, 0.0)
	}

	/// A code typed letter by letter: `letters` boxes in a row centered at the top of `area`
	/// (smaller where it is narrow), `code`'s letters in them, the next one marked when
	/// `focused`. Returns the row, for the screen to make it a field (`spot_text`).
	pub fn code(&self, area: Rect, letters: usize, code: &str, focused: bool) -> Rect {
		const GAP: f32 = 8.0;
		let count = letters.max(1) as f32;
		let size = ((area.width() - GAP * (count - 1.0)) / count).min(50.0);
		let row = area
			.top_strip(60.0)
			.middle_strip(size * count + GAP * (count - 1.0));
		let mut typed = code.chars();
		for (index, cell) in crate::layout::split_row(row, letters, GAP).enumerate() {
			ui::well(self.canvas, cell);
			if focused && index == code.chars().count() {
				crate::draw::shape(
					self.canvas,
					paint::rounded(cell, theme::RADIUS_BUTTON_SMALL),
					&paint::stroke(paint::with_alpha(theme::ink(), 0.6), 1.0),
				);
			}
			if let Some(letter) = typed.next() {
				let mut buffer = [0; 4];
				self.text(
					cell,
					letter.encode_utf8(&mut buffer),
					look::display().center(),
				);
			}
		}
		row
	}

	/// Keys and what each does, in `columns` columns from the top of `area`: a key in a cap,
	/// its effect beside it. Returns the height the rows took.
	pub fn keys(&self, area: Rect, columns: usize, keys: &[(&str, &str)]) -> f32 {
		const STEP: f32 = 26.0;
		let columns = columns.max(1);
		let deep = keys.len().div_ceil(columns);
		let wide = area.width() / columns as f32;
		for (index, (key, what)) in keys.iter().enumerate() {
			let row = Rect::from_xywh(
				area.left + wide * (index / deep.max(1)) as f32,
				area.top + STEP * (index % deep.max(1)) as f32,
				wide - 4.0,
				20.0,
			);
			let cap = self.text.look_width(key, look::help().bold()) + 14.0;
			let [cap, what_at] = crate::cols!(row, 8.0; cap, crate::layout::FILL);
			crate::draw::shape(
				self.canvas,
				paint::rounded(cap, 4.0),
				&paint::fill(theme::hover_fill()),
			);
			self.text(cap, key, look::help().bold().color(theme::ink()).center());
			self.text(what_at, what, look::note());
		}
		STEP * deep as f32
	}

	/// Plain text wrapped from the top of `rect`; returns the height it took.
	pub fn wrap(&self, rect: Rect, text: &str, set: &Set) -> f32 {
		self.text.wrap(self.canvas, text, rect, set)
	}

	/// Runs of text wrapped from the top of `rect`; returns the height it took.
	pub fn rich(&self, rect: Rect, runs: &[Run], set: &Set) -> f32 {
		let para = self.text.paragraph(runs, rect.width(), set);
		para.draw(self.canvas, Point::new(rect.left, rect.top));
		para.height()
	}

	/// Wrapped text that is read and selected: a press puts a caret in it, a drag or a
	/// double click selects, Ctrl+C copies (`Input::copy`). Returns the height it took.
	pub fn read(&self, rect: Rect, text: &str, set: &Set, hit: H) -> f32 {
		let off = self.off.get();
		let dimmed = Set {
			color: theme::ink_disabled(),
			..*set
		};
		let para = self
			.text
			.wrapped(text, rect.width(), if off { &dimmed } else { set });
		let origin = Point::new(rect.left, rect.top);
		let place = |point: Point| {
			let point = self.local(point);
			para.index_at(Point::new(point.x - origin.x, point.y - origin.y))
		};
		if !off && let Some((mut edit, ask)) = self.host.edit(&hit, text) {
			match ask {
				Some(CaretAsk::Place { point, extend }) => edit.set(text, place(point), extend),
				Some(CaretAsk::Word(point)) => edit.select_word(text, place(point)),
				Some(CaretAsk::Step { down, extend }) => {
					let line = set.size * set.leading;
					let next = crate::edit::boundary(text, (edit.caret() + 1).min(text.len()));
					if let Some(at) = para.boxes(edit.caret()..next.max(edit.caret() + 1)).first() {
						let y = at.center_y() + if down { line } else { -line };
						let to = para.index_at(Point::new(at.left, y));
						edit.set(text, to, extend);
					}
				}
				None => {}
			}
			self.host.set_edit(edit);
			for part in para.boxes(edit.range()) {
				self.canvas.draw_rect(
					part.with_offset(origin),
					&paint::fill(theme::accent().with_a(90)),
				);
			}
		}
		para.draw(self.canvas, origin);
		let took = Rect::from_xywh(rect.left, rect.top, rect.width(), para.height());
		self.add(took, Some(hit), Kind::Read);
		para.height()
	}

	// ==================
	// MARK: Fields
	// ==================

	/// A text field of one line.
	pub fn field(&self, rect: Rect, text: &str, placeholder: &str, hit: H) {
		self.typed(rect, text, placeholder, hit, Typed::Line);
	}

	/// A field whose text shows as dots.
	pub fn secret(&self, rect: Rect, text: &str, placeholder: &str, hit: H) {
		self.typed(rect, text, placeholder, hit, Typed::Secret);
	}

	/// A text of several lines.
	pub fn area(&self, rect: Rect, text: &str, placeholder: &str, hit: H) {
		self.typed(rect, text, placeholder, hit, Typed::Area);
	}

	fn typed(&self, rect: Rect, text: &str, placeholder: &str, hit: H, typed: Typed) {
		let painter = self.text;
		let at = |edit: &Edit, point: Point| {
			let point = self.local(point);
			match typed {
				Typed::Line => ui::text_field_at(painter, rect, text, edit, point.x),
				Typed::Secret => ui::secret_field_at(painter, rect, text, edit, point.x),
				Typed::Area => ui::text_area_at(painter, rect, text, edit, point),
			}
		};
		let asked = if self.off.get() {
			None
		} else {
			self.host.edit(&hit, text)
		};
		let edit = asked.map(|(mut edit, ask)| {
			match ask {
				Some(CaretAsk::Place { point, extend }) => {
					let to = at(&edit, point);
					edit.set(text, to, extend);
				}
				Some(CaretAsk::Word(point)) => {
					let to = at(&edit, point);
					edit.select_word(text, to);
				}
				Some(CaretAsk::Step { down, extend }) if typed == Typed::Area => {
					let to = ui::text_area_step(painter, rect, text, &edit, down);
					edit.set(text, to, extend);
				}
				_ => {}
			}
			self.host.set_edit(edit);
			edit
		});
		let draw = match typed {
			Typed::Line => ui::text_field,
			Typed::Secret => ui::secret_field,
			Typed::Area => ui::text_area,
		};
		draw(painter, self.canvas, rect, text, placeholder, edit.as_ref());
		self.dim(rect);
		let kind = if typed == Typed::Area {
			Kind::Area
		} else {
			Kind::Field
		};
		self.add(rect, Some(hit), kind);
	}

	// ==================
	// MARK: Areas
	// ==================

	/// A panel, with a title when one is given. Returns where its contents go.
	pub fn panel(&self, rect: Rect, title: &str) -> Rect {
		ui::panel(self.canvas, rect, false);
		let top = if title.is_empty() {
			rect.top + theme::PAD_PANEL
		} else {
			ui::panel_title(self.text, self.canvas, rect, title)
		};
		Rect::from_ltrb(
			rect.left + theme::PAD_PANEL,
			top,
			rect.right - theme::PAD_PANEL,
			rect.bottom - theme::PAD_PANEL,
		)
	}

	/// A section's title with its rule, at the top of `rect`. Returns the rest of `rect`.
	pub fn section(&self, rect: Rect, title: &str) -> Rect {
		let top = ui::section(
			self.text,
			self.canvas,
			rect.left,
			rect.top,
			rect.width(),
			title,
		);
		Rect::from_ltrb(rect.left, top.min(rect.bottom), rect.right, rect.bottom)
	}

	/// A scroll area named `hit`: `draw` draws `content` units of height from the top of
	/// `viewport` and is clipped to it; the wheel, a drag and the bar move it
	/// (`Input::wheel`, `press`, `moved`). What is drawn inside is clicked where it shows.
	pub fn scroll(&self, hit: H, viewport: Rect, content: f32, draw: impl FnOnce(Rect)) {
		self.scrolled(hit, viewport, content, false, draw);
	}

	/// [`Ui::scroll`] kept at the end of its content, as a log is: it shows the last lines
	/// as they come, unless scrolled back.
	pub fn scroll_log(&self, hit: H, viewport: Rect, content: f32, draw: impl FnOnce(Rect)) {
		self.scrolled(hit, viewport, content, true, draw);
	}

	fn scrolled(
		&self,
		hit: H,
		viewport: Rect,
		content: f32,
		from_end: bool,
		draw: impl FnOnce(Rect),
	) {
		let mut draw = Some(draw);
		self.host.scroll(&hit, &mut |scroll: &Scroll| {
			let Some(draw) = draw.take() else {
				return;
			};
			scroll.keep_end(from_end);
			scroll.set_extent(viewport, content);
			scroll.begin(self.canvas);
			let around = self.shift.get();
			// In another area, `viewport` is a part of that one's content: it moves with it
			// and shows through its view.
			let (by, view) = match around {
				Some(outer) => {
					let mut view = viewport.with_offset((0.0, -outer.by));
					if !view.intersect(outer.view) {
						view = Rect::new_empty();
					}
					(outer.by + scroll.offset(), view)
				}
				None => (scroll.offset(), viewport),
			};
			self.shift.set(Some(Shift {
				by,
				view,
				top: viewport.top,
			}));
			draw(Rect::from_xywh(
				viewport.left,
				viewport.top,
				viewport.width(),
				content.max(viewport.height()),
			));
			self.shift.set(around);
			scroll.end(self.canvas, viewport.right - 7.0, &theme::scroll());
			// The wheel and a drag find it where it is on screen.
			if let Some(outer) = around {
				scroll.set_extent(viewport.with_offset((0.0, -outer.by)), content);
			}
		});
	}

	// ==================
	// MARK: Over the page
	// ==================

	/// A control that shows the choice made and opens the list of `labels` under it; a
	/// click on one comes back as `choice(index)`.
	pub fn dropdown(
		&self,
		rect: Rect,
		labels: &[&str],
		selected: usize,
		hit: H,
		choice: impl Fn(usize) -> H,
	) {
		let state = self.state(&hit);
		// With nothing to choose, it does not open.
		let open = !state.disabled && !labels.is_empty() && self.host.open(&hit).is_some();
		ui::field_frame(self.canvas, rect, open || state.hover);
		let ink = if state.disabled {
			theme::ink_disabled()
		} else {
			theme::ink()
		};
		self.text.draw(
			self.canvas,
			labels.get(selected).copied().unwrap_or_default(),
			Rect::from_ltrb(rect.left + 12.0, rect.top, rect.right - 34.0, rect.bottom),
			Look::new(theme::TEXT_BODY, ink),
		);
		ui::chevron_down(
			self.canvas,
			Point::new(rect.right - 18.0, rect.center_y()),
			open,
			ink,
		);
		self.touch(paint::rounded(rect, theme::RADIUS_BUTTON_SMALL), &hit);
		if open && let Some(anchor) = self.on_screen(rect) {
			*self.late.borrow_mut() = Some(Popup {
				anchor,
				free: false,
				items: labels
					.iter()
					.enumerate()
					.map(|(index, label)| (label.to_string(), choice(index), index == selected))
					.collect(),
			});
		}
		self.add(rect, Some(hit), Kind::Opener);
	}

	/// The menu named `hit`, where it was opened (`Input::open_menu`); nothing while it is
	/// closed or has no item. A click on an item comes back as its hit.
	pub fn menu(&self, hit: &H, items: &[(&str, H)]) {
		if !items.is_empty()
			&& let Some(at) = self.host.open(hit)
		{
			*self.late.borrow_mut() = Some(Popup {
				anchor: Rect::from_xywh(at.x, at.y, 0.0, 0.0),
				free: true,
				items: items
					.iter()
					.map(|(label, hit)| (label.to_string(), hit.clone(), false))
					.collect(),
			});
		}
	}

	/// A dialog over the page, which it dims and covers: its title, its text, room for the
	/// screen's own contents (returned) and its buttons. What was drawn before it takes no
	/// click, no key and no wheel.
	pub fn dialog(&self, dialog: Dialog<H, Closes>) -> Rect {
		let pad = theme::PAD_SHEET;
		let width = dialog.width.min(self.bounds.width() - 32.0);
		let inner = width - pad * 2.0;
		let set = Set::new(theme::TEXT_STRONG, theme::ink());
		let text = (!dialog.text.is_empty()).then(|| self.text.wrapped(dialog.text, inner, &set));
		let text_h = text
			.as_ref()
			.map_or(0.0, |text| text.height() + theme::GAP_M);
		let body_h = if dialog.body > 0.0 {
			dialog.body + theme::GAP_M
		} else {
			0.0
		};
		let count = dialog.buttons().count();
		let buttons_h = if count == 0 {
			0.0
		} else {
			theme::BUTTON_H + theme::GAP_S
		};
		let height = pad + 36.0 + theme::GAP_M + text_h + body_h + buttons_h + pad;
		// Taller than the screen, it is cut to it: its buttons stay in reach.
		let panel = crate::layout::centered_within(self.bounds, width, height, 16.0);
		// Return presses its main button, Escape takes its way out: what a click outside
		// means.
		let confirm = dialog
			.buttons()
			.find(|button| button.enabled && button.style == Style::Primary)
			.map(|button| button.hit.clone());
		let cancel = dialog.outside.clone();
		self.cover(panel, dialog.outside, dialog.inside);
		self.host.keys(confirm, cancel);
		let mut column = Cut::column(panel.pad(pad), theme::GAP_M);
		self.text(
			column.take(36.0),
			dialog.title,
			Look::new(theme::TEXT_HEADING_PLUS, theme::ink()).display(),
		);
		if let Some(text) = text {
			let rect = column.take(text.height());
			text.draw(self.canvas, Point::new(rect.left, rect.top));
		}
		if count > 0 {
			let off = self.off.get();
			let mut row = Cut::row(column.take_end(theme::BUTTON_H), theme::GAP_S);
			// Each as wide as its label asks, all narrower together where the row is short.
			let asked = dialog.buttons.each_ref().map(|button| {
				button.as_ref().map_or(0.0, |button| {
					(self
						.text
						.width(button.label, theme::TYPE_BUTTON, crate::text::Face::Bold)
						+ 44.0)
						.max(104.0)
				})
			});
			let gaps = theme::GAP_S * (count - 1) as f32;
			let fit = ((inner - gaps) / asked.iter().sum::<f32>()).min(1.0);
			for (button, wide) in dialog.buttons.into_iter().zip(asked) {
				let Some(button) = button else { continue };
				let rect = if button.left {
					row.take(wide * fit)
				} else {
					row.take_end(wide * fit)
				};
				self.disable(off || !button.enabled);
				self.button(rect, button.label, button.style, button.hit);
				self.disable(off);
			}
		}
		column.rest()
	}

	fn draw_popup(&self, popup: Popup<H>) {
		let row = theme::LIST_ROW_H;
		let widest = popup
			.items
			.iter()
			.map(|(label, _, _)| {
				self.text
					.width(label, theme::TEXT_BODY, crate::text::Face::Regular)
			})
			.fold(0.0f32, f32::max);
		let bounds = self.bounds.pad(6.0);
		let width = (widest + 52.0)
			.max(popup.anchor.width())
			.min(bounds.width());
		let below = popup.anchor.bottom + if popup.free { 0.0 } else { 4.0 };
		let above = popup.anchor.top - 4.0;
		// As tall as its rows, or as the rows that fit in the larger room under or over
		// what opened it: it never covers it.
		let full = popup.items.len() as f32 * row + 8.0;
		let height = popup_height(full, row, (bounds.bottom - below).max(above - bounds.top));
		let top = if below + height <= bounds.bottom {
			below
		} else {
			(above - height).max(bounds.top)
		};
		let left = popup.anchor.left.min(bounds.right - width).max(bounds.left);
		let panel = Rect::from_xywh(left, top, width, height);
		// A click away from the list closes it and does nothing else.
		self.host.add(self.bounds, None, Kind::Block, true);
		let shape = paint::rounded(panel, theme::RADIUS_BUTTON);
		paint::shadow(self.canvas, shape, 14.0, 6.0, 0.5);
		crate::draw::shape(self.canvas, shape, &paint::fill(theme::panel()));
		crate::draw::shape(
			self.canvas,
			shape,
			&paint::stroke(theme::line_button(), 1.0),
		);
		self.canvas.save();
		crate::draw::clip(self.canvas, shape);
		let mut column = Cut::column(panel.pad_xy(4.0, 4.0), 0.0);
		// A list longer than the screen shows the rows that fit: the wheel and the keys bring
		// the others, and a bar says where it is.
		let rows = popup.items.len();
		let shown = (((height - 8.0) / row).floor() as usize).clamp(1, rows.max(1));
		let first = self.host.choices(rows, shown);
		if shown < rows {
			let track = panel.pad_xy(0.0, 6.0);
			let thumb = track.height() * shown as f32 / rows as f32;
			let top = track.top + (track.height() - thumb) * first as f32 / (rows - shown) as f32;
			crate::draw::shape(
				self.canvas,
				paint::rounded(Rect::from_xywh(panel.right - 5.0, top, 3.0, thumb), 1.5),
				&paint::fill(theme::line_button()),
			);
		}
		let listed = popup.items.into_iter().enumerate().skip(first).take(shown);
		for (index, (label, hit, selected)) in listed {
			let rect = column.take(row);
			let state = self.host.state(&hit);
			if state.hover || self.host.chosen(index) {
				crate::draw::shape(
					self.canvas,
					paint::rounded(rect, theme::RADIUS_BUTTON_SMALL),
					&paint::fill(theme::control_fill()),
				);
			}
			if selected {
				self.canvas.draw_circle(
					Point::new(rect.left + 12.0, rect.center_y()),
					3.0,
					&paint::fill(theme::ink()),
				);
			}
			let inset = if popup.free { 12.0 } else { 24.0 };
			self.text.draw(
				self.canvas,
				&label,
				Rect::from_ltrb(rect.left + inset, rect.top, rect.right - 10.0, rect.bottom),
				Look::new(theme::TEXT_BODY, theme::ink()).weight(selected),
			);
			self.host.add(rect, Some(hit), Kind::Button, true);
		}
		self.canvas.restore();
	}

	/// The frame's drawing ends: the open list of choices, then tooltips and toasts, over
	/// everything.
	pub fn finish(&self) {
		self.off.set(false);
		self.shift.set(None);
		if let Some(popup) = self.late.take() {
			self.draw_popup(popup);
		}
		self.host.overlay(self.canvas, self.text, self.bounds);
	}

	/// A wheel that turns while something is awaited.
	pub fn spinner(&self, center: Point, radius: f32) {
		ui::spinner(self.canvas, center, radius, self.host.seconds());
	}

	/// A bar filled to `t` (0 to 1); none: it is not known how far, a part of it travels.
	pub fn progress(&self, rect: Rect, t: Option<f32>) {
		ui::progress(self.canvas, rect, t, self.host.seconds());
	}
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Typed {
	Line,
	Secret,
	Area,
}

/// A list's height: `full` for all its rows where there is `room`, else the whole rows
/// that fit there (one at least; the others scroll).
fn popup_height(full: f32, row: f32, room: f32) -> f32 {
	if full <= room {
		return full;
	}
	(((room - 8.0) / row).floor().max(1.0) * row + 8.0).min(full)
}
