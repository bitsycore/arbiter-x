//! The gallery: one screen that shows every widget of the toolkit, to try them and to see a
//! change to one of them everywhere at once. It is also the example of a screen written with
//! `Input`, `Ui` and the layout's `Cut`: its state, its drawing and its events, with nothing
//! else. Its tests are the toolkit's from end to end (clicks, keys, a dialog over a page).

use arbiter_x_kit::text::Look;
use skia_safe::{Canvas, Point, Rect};

use arbiter_x_kit::edit::EditKey;
use arbiter_x_kit::hits::Cursor;
use arbiter_x_kit::input::{Act, Host, Input, Key, Kind};
use arbiter_x_kit::layout::{Anchor, Area, Cut, FILL, Flow, split_column, split_row};
use arbiter_x_kit::para::{Run, Set};
use arbiter_x_kit::text::Text;
use arbiter_x_kit::theme::{self, look};
use arbiter_x_kit::ui::{self, Style};
use arbiter_x_kit::widgets::{Dialog, Entry, Ui};
use arbiter_x_kit::{cols, rows};

#[cfg(feature = "cards")]
mod cards;
mod icons;
mod surfaces;

/// What a click means on the gallery.
#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
	Tab(usize),
	Button(usize),
	Chip(usize),
	Segment(usize),
	/// The switch that disables the buttons' panel.
	Off,
	Name,
	Secret,
	Notes,
	Best,
	BestOf(usize),
	Check(usize),
	Switch,
	Volume,
	List,
	Row(usize),
	Read,
	OpenDialog,
	DialogName,
	Keep,
	Close,
	Toast,
	OpenMenu,
	Menu,
	MenuItem(usize),
	Debug,
	/// A choice of the Pages tab's setting.
	Speed(usize),
	/// A row of the Pages tab's list of things kept, and its button.
	Entry(usize),
	Open(usize),
	Code,
	Start,
	/// The Surfaces tab's top bar: Back, the page's own button, its close button.
	Back,
	Rename,
	Dismiss,
	/// A choice of one of its stacked settings: the setting, then the choice.
	Stacked(usize, usize),
	/// Opens what it lays over the page, and what closes it.
	Lay(Layer),
	Lift,
	Done,
	FormName,
	FormKeep,
	FormClear,
	/// The button half under a plate, and the tile the gallery draws itself.
	Under,
	Tile,
	/// A button of the Icons tab.
	Icon(usize),
	/// A button of the Cards tab: the effect it plays.
	#[cfg(feature = "cards")]
	Play(usize),
}

/// What the Surfaces tab lays over the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
	/// A panel the gallery lays out itself.
	Sheet,
	/// A dialog a click anywhere closes.
	Note,
	/// A dialog with a button at its left and one that waits for a name.
	Form,
}

const PAGES: &[&str] = &[
	"Controls",
	"Text",
	"Lists",
	"Pages",
	"Surfaces",
	"Marks",
	"Icons",
	#[cfg(feature = "cards")]
	"Cards",
];
const SPEEDS: [&str; 3] = ["Slow", "Normal", "Fast"];
const KEYS: [(&str, &str); 4] = [
	("Space", "pass"),
	("Esc", "close"),
	("U", "undo"),
	("F11", "full screen"),
];
const STYLES: [(&str, Style); 5] = [
	("Primary", Style::Primary),
	("Normal", Style::Normal),
	("Ghost", Style::Ghost),
	("Danger", Style::Danger),
	("Stop", Style::Stop),
];
const CHIPS: [&str; 3] = ["Red", "Green", "Blue"];
const SEGMENTS: [&str; 3] = ["Easy", "Normal", "Hard"];
const BEST: [&str; 3] = ["Best of 1", "Best of 3", "Best of 5"];
const MENU: [&str; 3] = ["Copy", "Rename", "Remove"];
const ROWS: usize = 14;
const READ: &str = "This text is only read. Press in it and drag to select, press twice to take \
	a word, then copy it. Long lines wrap to the panel's width, and a text cut to a few lines \
	ends with an ellipsis.";

/// The gallery's state: the screen's input, and the values its widgets show.
pub struct Gallery {
	pub input: Input<Pick>,
	page: usize,
	off: bool,
	chips: [bool; 3],
	segment: usize,
	name: String,
	secret: String,
	notes: String,
	best: usize,
	checks: [bool; 2],
	switch: bool,
	volume: f32,
	row: usize,
	/// The Pages tab: the setting's choice and the code typed.
	speed: usize,
	code: String,
	dialog: bool,
	dialog_name: String,
	toasts: usize,
	/// The Surfaces tab: its stacked settings' choices, what is over the page, the form's
	/// name, the presses of the button under the plate, the tile picked.
	stacked: [usize; 2],
	layer: Option<Layer>,
	form_name: String,
	presses: usize,
	tile: bool,
	#[cfg(feature = "cards")]
	cards: cards::Cards,
}

impl Default for Gallery {
	fn default() -> Self {
		Gallery {
			input: Input::default(),
			page: 0,
			off: false,
			chips: [true, false, false],
			segment: 1,
			name: "Bitsy".into(),
			secret: "lantern".into(),
			notes: "A text of several lines.\nIt wraps, and it scrolls to its caret.".into(),
			best: 1,
			checks: [true, false],
			switch: true,
			volume: 0.6,
			row: 2,
			dialog: false,
			dialog_name: String::new(),
			toasts: 0,
			speed: 1,
			code: "AX".into(),
			stacked: [1, 1],
			layer: None,
			form_name: String::new(),
			presses: 0,
			tile: false,
			#[cfg(feature = "cards")]
			cards: cards::Cards::default(),
		}
	}
}

impl Gallery {
	/// Opens page `page` (0: controls, 1: text, 2: lists, 3: parts of a page, 4: surfaces,
	/// 5: marks, 6: icons, 7: the card layer's, in a build that holds it), with its dialog
	/// when `dialog`.
	pub fn show(&mut self, page: usize, dialog: bool) {
		self.page = page.min(PAGES.len() - 1);
		self.dialog = dialog;
	}

	/// Lays `layer` over the page, as its button of the Surfaces tab does.
	pub fn lay(&mut self, layer: Layer) {
		self.layer = Some(layer);
		if layer == Layer::Form {
			self.input.set_focus(Pick::FormName, Kind::Field);
		}
	}

	/// Sets the page as a picture wants it, once it has been drawn: the card layer's effects
	/// all playing, part of the way. True when the page changed.
	pub fn pose(&mut self) -> bool {
		#[cfg(feature = "cards")]
		if self.page == cards::PAGE {
			self.cards.pose();
			return true;
		}
		false
	}

	// ==================
	// MARK: Drawing
	// ==================

	pub fn draw(&self, canvas: &Canvas, text: &Text, bounds: Rect, safe: Rect) {
		self.input.begin();
		let ui = Ui::new(canvas, text, &self.input, bounds);
		ui::background(text, canvas, bounds);
		let pad = theme::PAD_PAGE.min(safe.width() * 0.04);
		let mut page = Cut::column(safe.pad(pad), theme::GAP_M);
		ui.text(
			page.take(40.0),
			"The kit",
			Look::new(theme::TEXT_DISPLAY, theme::ink()).display(),
		);
		// Where the tabs would be too narrow for their names, they stand on two rows.
		let rows = if page.rest().width() >= PAGES.len() as f32 * 96.0 {
			1
		} else {
			2
		};
		let each = PAGES.len().div_ceil(rows);
		for (row, names) in PAGES.chunks(each).enumerate() {
			ui.tabs(
				page.take(40.0),
				130.0,
				names.iter().enumerate().map(|(at, name)| {
					let index = row * each + at;
					(*name, index == self.page, Pick::Tab(index))
				}),
			);
		}
		let area = page.rest();
		let panels: Vec<Rect> = if area.width() >= 760.0 {
			split_row(area.top_strip(area.height().min(560.0)), 2, theme::GAP_L).collect()
		} else {
			split_column(area, 2, theme::GAP_M).collect()
		};
		let inner = |rect: Rect, title: &str| ui.section(ui.panel(rect, ""), title);
		// A panel of samples taller than half a low window: they are cut at its edge.
		let cut = |rect: Rect, title: &str, samples: &dyn Fn(Rect)| {
			let area = inner(rect, title);
			canvas.save();
			canvas.clip_rect(rect, None, false);
			samples(area);
			canvas.restore();
		};
		match self.page {
			0 => {
				self.buttons(&ui, inner(panels[0], "Buttons"));
				self.values(&ui, inner(panels[1], "Values"));
			}
			1 => {
				self.fields(&ui, inner(panels[0], "Fields"));
				self.texts(&ui, inner(panels[1], "Text"));
			}
			2 => {
				self.list(&ui, inner(panels[0], "A list"));
				self.over(&ui, inner(panels[1], "Over the page"));
			}
			3 => {
				self.kept(&ui, inner(panels[0], "Parts of a page"));
				self.nothing(&ui, inner(panels[1], "Nothing yet, and a code"));
			}
			4 => {
				cut(
					panels[0],
					"The top of a page, a group of settings",
					&|area| self.top(&ui, area),
				);
				cut(
					panels[1],
					"Over the page, and the screen's own places",
					&|area| self.layers(&ui, area),
				);
			}
			5 => {
				cut(panels[0], "Rings, glows and lines", &|area| {
					self.rings(&ui, area)
				});
				cut(panels[1], "On a picture", &|area| self.picture(&ui, area));
			}
			#[cfg(feature = "cards")]
			cards::PAGE => {
				cut(panels[0], "A table's marks", &|area| self.marks(&ui, area));
				cut(panels[1], "Effects", &|area| self.effects(&ui, area));
			}
			_ => {
				cut(panels[0], "Every icon", &|area| self.icons(&ui, area));
				cut(panels[1], "On a button, by size, in any ink", &|area| {
					self.on_buttons(&ui, area)
				});
			}
		}
		if self.dialog {
			let body = ui.dialog(
				Dialog::new("A dialog")
					.text(
						"Built from its parts: a title, this text, room for the screen's own \
						 contents, and buttons. The page under it takes nothing.",
					)
					.body(theme::ROW_H)
					.button("Keep", Style::Primary, Pick::Keep)
					.button("Cancel", Style::Normal, Pick::Close)
					.outside(Pick::Close),
			);
			ui.field(body, &self.dialog_name, "A name", Pick::DialogName);
		}
		self.laid(&ui, safe);
		let items: Vec<(&str, Pick)> = MENU
			.iter()
			.enumerate()
			.map(|(index, label)| (*label, Pick::MenuItem(index)))
			.collect();
		ui.menu(&Pick::Menu, &items);
		ui.finish();
	}

	fn buttons(&self, ui: &Ui<Pick>, area: Rect) {
		let mut column = Cut::column(area, theme::GAP_M);
		let off = column.take_end(26.0);
		ui.disable(self.off);
		let mut flow = Flow::new(
			column.rest(),
			theme::BUTTON_SECONDARY_H,
			(theme::GAP_S, theme::GAP_S),
		);
		for (index, (label, style)) in STYLES.iter().enumerate() {
			ui.button(flow.take(100.0), label, *style, Pick::Button(index))
				.tip("A button: its click comes back as its hit");
		}
		column.skip(flow.height() + theme::GAP_M);
		let mut chips = Cut::row(column.take(theme::BUTTON_SMALL_H), theme::GAP_S);
		for (index, label) in CHIPS.iter().enumerate() {
			let wide = ui
				.text
				.width(label, theme::TYPE_BUTTON, arbiter_x_kit::text::Face::Bold)
				+ 34.0;
			ui.chip(
				chips.take(wide),
				label,
				self.chips[index],
				None,
				Pick::Chip(index),
			);
		}
		let segments = column.take(theme::BUTTON_SECONDARY_H);
		ui.segments(
			segments.left_strip(segments.width().min(320.0)),
			SEGMENTS
				.iter()
				.enumerate()
				.map(|(index, label)| (*label, index == self.segment, Pick::Segment(index))),
		);
		ui.disable(false);
		ui.switch(off, self.off, Pick::Off)
			.tip("Disabled, a widget is dimmed and takes no click");
		ui.text(
			off.pad_xy(56.0, 0.0),
			"Disable this panel",
			Look::new(theme::TEXT_BODY, theme::ink()),
		);
	}

	fn values(&self, ui: &Ui<Pick>, area: Rect) {
		let mut column = Cut::column(area, theme::GAP_M);
		let checks: Vec<Rect> = split_row(column.take(26.0), 2, theme::GAP_M).collect();
		ui.checkbox(checks[0], "Sound", self.checks[0], Pick::Check(0));
		ui.checkbox(checks[1], "Motion", self.checks[1], Pick::Check(1));
		let row = column.take(26.0);
		ui.switch(row, self.switch, Pick::Switch);
		ui.text(
			row.pad_xy(56.0, 0.0),
			if self.switch { "On" } else { "Off" },
			Look::new(theme::TEXT_BODY, theme::ink()),
		);
		let mut slide = Cut::row(column.take(30.0), theme::GAP_M);
		let percent = slide.take_end(44.0);
		ui.slider(slide.rest(), self.volume, Pick::Volume)
			.tip("Drag it, or Tab to it and use the arrows");
		ui.text(
			percent,
			&format!("{:.0}%", self.volume * 100.0),
			Look::new(theme::TEXT_BODY, theme::ink()).bold().right(),
		);
		ui.progress(column.take(10.0), Some(self.volume));
		ui.progress(column.take(10.0), None);
		let wait = column.take(30.0);
		let wheel = wait.place((26.0, 26.0), Anchor::Start, Anchor::Middle);
		ui.spinner(wheel.center(), 11.0);
		ui.text(
			wait.pad_xy(38.0, 0.0),
			"Waiting for something",
			Look::new(theme::TEXT_BODY, theme::ink_muted()),
		);
	}

	fn fields(&self, ui: &Ui<Pick>, area: Rect) {
		let mut column = Cut::column(area, theme::GAP_S);
		let pair: Vec<Rect> = split_row(column.take(theme::ROW_H), 2, theme::GAP_M).collect();
		ui.field(pair[0], &self.name, "A name", Pick::Name);
		ui.secret(pair[1], &self.secret, "A password", Pick::Secret);
		let best = column.take(theme::ROW_H);
		ui.dropdown(
			best.left_strip(best.width().min(220.0)),
			&BEST,
			self.best,
			Pick::Best,
			Pick::BestOf,
		);
		ui.area(column.rest(), &self.notes, "Notes", Pick::Notes);
	}

	fn texts(&self, ui: &Ui<Pick>, area: Rect) {
		let mut column = Cut::column(area, theme::GAP_M);
		ui.text(
			column.take(26.0),
			"A heading",
			Look::new(theme::TEXT_HEADING, theme::ink()).display(),
		);
		let set = Set::body();
		let rich = ui.rich(
			column.rest(),
			&[
				Run::plain("Runs of one paragraph: "),
				Run::bold("bold"),
				Run::plain(", "),
				Run::plain("muted").colored(theme::ink_muted()),
				Run::plain(" and "),
				Run::bold("a warning").colored(theme::warning()),
				Run::plain(", wrapped together and measured before they are drawn."),
			],
			&set,
		);
		column.skip(rich + theme::GAP_M);
		let read = ui.read(column.rest(), READ, &set, Pick::Read);
		column.skip(read + theme::GAP_M);
		ui.wrap(
			column.rest(),
			READ,
			&Set::new(theme::TEXT_NOTE, theme::ink_muted()).lines(2),
		);
	}

	fn list(&self, ui: &Ui<Pick>, area: Rect) {
		ui::well(ui.canvas, area);
		let view = area.pad(4.0);
		let row = theme::LIST_ROW_H;
		ui.scroll(Pick::List, view, ROWS as f32 * row, |content| {
			let mut rows = Cut::column(content, 0.0);
			for index in 0..ROWS {
				let rect = rows.take(row).pad_xy(2.0, 1.0);
				if !ui.visible(rect) {
					continue;
				}
				ui.row(rect, index == self.row, Pick::Row(index));
				ui.text(
					rect.pad_xy(14.0, 0.0),
					&format!("Row {}", index + 1),
					Look::new(theme::TEXT_BODY, theme::ink()),
				);
			}
		});
	}

	/// Parts of a page, each one call, in boxes split at once: `rows!` and `cols!` hand the
	/// pieces as an array, a number a size and `FILL` a share of what is left.
	fn kept(&self, ui: &Ui<Pick>, area: Rect) {
		let [setting, first, second, keys] = rows!(area, theme::GAP_S; 66.0, 64.0, 64.0, FILL);
		ui.setting(
			setting,
			"Bot speed",
			"A setting: its title, its help, its choices.",
			SPEEDS
				.iter()
				.enumerate()
				.map(|(index, name)| (*name, index == self.speed, Pick::Speed(index)))
				.collect(),
		);
		for (index, (rect, (word, bar))) in [first, second]
			.into_iter()
			.zip([("Won", theme::good()), ("Unfinished", theme::accent())])
			.enumerate()
		{
			let state = ui.spot(rect, Pick::Entry(index));
			let [_, open] = cols!(rect.pad(12.0), 0.0; FILL, 90.0);
			ui.entry(
				rect,
				Entry::new("North against South", "12 turns · kept on 2026-12-24")
					.mark(word, "8 · 5")
					.bar(bar)
					.lit(state.hover)
					.until(open.left - 12.0),
			);
			ui.button(open, "Open", Style::Ghost, Pick::Open(index));
		}
		let [title, caps] = rows!(keys, 0.0; 30.0, FILL);
		ui.text(title, "Keys", look::strong());
		ui.keys(caps, 2, &KEYS);
	}

	/// What a list with nothing in it says, and a code typed in boxes.
	fn nothing(&self, ui: &Ui<Pick>, area: Rect) {
		let [empty, label, code] = rows!(area, theme::GAP_M; FILL, 20.0, 60.0);
		ui.empty(
			empty,
			"No game yet",
			"A text look by name: look::note().center()",
			Some(("Play a game", Pick::Start)),
		);
		ui.text(label, "A code, letter by letter", look::note().center());
		let focused = self.input.focus() == Some(&Pick::Code);
		let row = ui.code(code, 4, &self.code, focused);
		ui.spot_text(row, Pick::Code);
	}

	fn over(&self, ui: &Ui<Pick>, area: Rect) {
		let mut column = Cut::column(area, theme::GAP_M);
		let mut flow = Flow::new(
			column.rest(),
			theme::BUTTON_SECONDARY_H,
			(theme::GAP_S, theme::GAP_S),
		);
		ui.button(
			flow.take(120.0),
			"A dialog",
			Style::Primary,
			Pick::OpenDialog,
		)
		.tip("Dims the page and takes the keyboard");
		ui.button(flow.take(100.0), "A toast", Style::Normal, Pick::Toast)
			.tip("Says something for a moment");
		ui.button(flow.take(100.0), "A menu", Style::Normal, Pick::OpenMenu)
			.tip("Opens where it is asked: a right click anywhere too");
		column.skip(flow.height() + theme::GAP_M);
		ui.checkbox(
			column.take(26.0),
			"Show every hit's box",
			self.input.debug,
			Pick::Debug,
		);
		ui.wrap(
			column.rest(),
			"Rest the pointer on a button for its tooltip. Tab goes from one widget to the \
			 next, Space presses the one that has the keyboard, Escape leaves it.",
			&Set::new(theme::TEXT_NOTE, theme::ink_muted()),
		);
	}

	// ==================
	// MARK: Events
	// ==================

	fn slide(&mut self) {
		if let Some((Pick::Volume, t)) = self.input.sliding() {
			self.volume = (t * 100.0).round() / 100.0;
		}
	}

	pub fn moved(&mut self, point: Point) -> bool {
		let changed = self.input.moved(point);
		self.slide();
		changed
	}

	pub fn press(&mut self, point: Point) {
		self.input.press(point);
		self.slide();
	}

	pub fn release(&mut self, point: Point) {
		if let Some(hit) = self.input.release(point) {
			self.click(hit);
		}
	}

	pub fn right_click(&mut self, point: Point) {
		self.input.moved(point);
		if !self.dialog {
			self.input.open_menu(Pick::Menu, point);
		}
	}

	pub fn wheel(&mut self, point: Point, notches: f32) {
		self.input.wheel(point, notches);
	}

	fn click(&mut self, hit: Pick) {
		match hit {
			Pick::Tab(page) => self.page = page,
			Pick::Button(index) => self.input.toast(format!("{} was clicked", STYLES[index].0)),
			Pick::Chip(index) => self.chips[index] = !self.chips[index],
			Pick::Segment(index) => self.segment = index,
			Pick::Off => self.off = !self.off,
			Pick::BestOf(index) => self.best = index,
			Pick::Check(index) => self.checks[index] = !self.checks[index],
			Pick::Switch => self.switch = !self.switch,
			Pick::Row(index) => self.row = index,
			Pick::OpenDialog => {
				self.dialog = true;
				self.input.set_focus(Pick::DialogName, Kind::Field);
			}
			Pick::Keep => {
				self.dialog = false;
				self.input.toast(if self.dialog_name.is_empty() {
					"Kept".to_string()
				} else {
					format!("Kept {}", self.dialog_name)
				});
			}
			Pick::Close => self.dialog = false,
			Pick::Speed(index) => self.speed = index,
			Pick::Open(index) => self.input.toast(format!("Entry {} opened", index + 1)),
			Pick::Start => self.input.toast("A first game"),
			Pick::Toast => {
				self.toasts += 1;
				self.input.toast(format!("Toast {}", self.toasts));
			}
			Pick::OpenMenu => {
				let at = self.input.pointer();
				self.input.open_menu(Pick::Menu, at);
			}
			Pick::MenuItem(index) => self.input.toast(MENU[index]),
			Pick::Debug => self.input.debug = !self.input.debug,
			Pick::Back => self.input.toast("Back"),
			Pick::Rename => self.input.toast("Rename"),
			Pick::Dismiss => self.input.toast("Closed"),
			Pick::Stacked(setting, choice) => self.stacked[setting] = choice,
			Pick::Lay(layer) => self.lay(layer),
			Pick::Lift => self.layer = None,
			Pick::Done => {
				self.layer = None;
				self.input.toast("Done");
			}
			Pick::FormKeep => {
				self.layer = None;
				self.input.toast(format!("Kept {}", self.form_name));
			}
			Pick::FormClear => self.form_name.clear(),
			Pick::Under => self.presses += 1,
			Pick::Tile => self.tile = !self.tile,
			Pick::Icon(index) => self.input.toast(icons::BUTTONS[index].0),
			#[cfg(feature = "cards")]
			Pick::Play(index) => self.cards.play(index),
			Pick::Name
			| Pick::Secret
			| Pick::Notes
			| Pick::Best
			| Pick::Volume
			| Pick::List
			| Pick::Read
			| Pick::DialogName
			| Pick::FormName
			| Pick::Entry(_)
			| Pick::Code
			| Pick::Menu => {}
		}
	}

	/// A key; true when the gallery used it.
	pub fn key(&mut self, key: Key) -> bool {
		if key == Key::Escape && !self.input.menu_open() && self.dialog {
			self.dialog = false;
			self.input.blur();
			return true;
		}
		match self.input.key(key) {
			Act::None => return false,
			Act::Used => {}
			Act::Click(hit) => self.click(hit),
			Act::Step(Pick::Volume, by) => {
				self.volume = (self.volume + by as f32 * 0.05).clamp(0.0, 1.0);
			}
			Act::Step(Pick::Row(_), by) => {
				self.row = (self.row as i32 + by).clamp(0, ROWS as i32 - 1) as usize;
				self.input.set_focus(Pick::Row(self.row), Kind::Row);
				let top = self.row as f32 * theme::LIST_ROW_H;
				self.input.reveal(&Pick::List, top, top + theme::LIST_ROW_H);
			}
			Act::Step(..) => {}
		}
		true
	}

	/// The text that has the keyboard, with the input that edits it.
	fn focused(&mut self) -> Option<(&mut Input<Pick>, &mut String)> {
		let Gallery {
			input,
			name,
			secret,
			notes,
			dialog_name,
			code,
			form_name,
			..
		} = self;
		let text = match input.focus()? {
			Pick::Name => name,
			Pick::Secret => secret,
			Pick::Notes => notes,
			Pick::DialogName => dialog_name,
			Pick::Code => code,
			Pick::FormName => form_name,
			_ => return None,
		};
		Some((input, text))
	}

	pub fn typed(&mut self, typed: &str) {
		if let Some((input, text)) = self.focused() {
			input.typed(text, typed);
		}
	}

	pub fn edit_key(&mut self, key: EditKey, shift: bool) {
		if self.input.focus() == Some(&Pick::Read) {
			self.input.edit_key(&mut READ.to_string(), key, shift);
		} else if let Some((input, text)) = self.focused() {
			input.edit_key(text, key, shift);
		}
	}

	pub fn step(&mut self, down: bool, shift: bool) {
		self.input.step(down, shift);
	}

	/// What is selected, for the clipboard. A password never leaves its field.
	pub fn copy(&mut self, cut: bool) -> Option<String> {
		match self.input.focus()? {
			Pick::Read => self.input.copy(&mut READ.to_string(), false),
			Pick::Secret => None,
			_ => {
				let (input, text) = self.focused()?;
				input.copy(text, cut)
			}
		}
	}

	pub fn wants_text(&self) -> bool {
		self.input.wants_text()
	}

	pub fn cursor(&self) -> Cursor {
		self.input.cursor()
	}

	pub fn tick(&mut self) -> bool {
		#[cfg(feature = "cards")]
		self.cards.tick();
		self.input.tick()
	}

	/// The spinner and the travelling bar turn on the first page, embers rise on the Marks
	/// tab, and the card layer's effects play.
	pub fn animating(&self) -> bool {
		#[cfg(feature = "cards")]
		if self.cards.playing() {
			return true;
		}
		self.input.animating() || (matches!(self.page, 0 | 5) && self.input.seconds() > 0.0)
	}
}

/// A sample's name at the left of its `row`; returns the room for the sample.
fn named(ui: &Ui<Pick>, row: Rect, name: &str) -> Rect {
	let [label, sample] = cols!(row, theme::GAP_M; 120.0, FILL);
	ui.text(label, name, look::note());
	sample
}

#[cfg(test)]
mod tests {
	use super::*;
	use skia_safe::surfaces;

	const BOUNDS: Rect = Rect {
		left: 0.0,
		top: 0.0,
		right: 1200.0,
		bottom: 900.0,
	};

	pub(super) fn drawn(gallery: &Gallery, text: &Text) {
		let mut surface = surfaces::raster_n32_premul((1200, 900)).expect("a surface");
		gallery.draw(surface.canvas(), text, BOUNDS, BOUNDS);
	}

	/// Counts what this thread asks of the allocator: what a frame of the kit allocates
	/// (Skia's own memory is not Rust's and is not counted).
	struct Counting;

	thread_local! {
		static ASKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
	}

	unsafe impl std::alloc::GlobalAlloc for Counting {
		unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
			let _ = ASKED.try_with(|asked| asked.set(asked.get() + 1));
			unsafe { std::alloc::System.alloc(layout) }
		}

		unsafe fn dealloc(&self, pointer: *mut u8, layout: std::alloc::Layout) {
			unsafe { std::alloc::System.dealloc(pointer, layout) }
		}
	}

	#[global_allocator]
	static COUNTING: Counting = Counting;

	/// What a frame of each page asks of the allocator once the page has been drawn (its
	/// texts measured and kept): run by hand before and after a change
	/// (`cargo test -p arbiter-x-kit-demo frame_allocations -- --ignored --nocapture`).
	#[test]
	#[ignore = "a measurement, run by hand"]
	fn frame_allocations() {
		let text = Text::new();
		let mut surface = surfaces::raster_n32_premul((1200, 900)).expect("a surface");
		for (page, name) in PAGES.iter().enumerate() {
			let mut gallery = Gallery::default();
			gallery.input.motion = false;
			gallery.show(page, false);
			gallery.moved(Point::new(300.0, 300.0));
			for _ in 0..3 {
				gallery.draw(surface.canvas(), &text, BOUNDS, BOUNDS);
			}
			let before = ASKED.with(std::cell::Cell::get);
			const FRAMES: usize = 50;
			let started = std::time::Instant::now();
			for _ in 0..FRAMES {
				gallery.draw(surface.canvas(), &text, BOUNDS, BOUNDS);
			}
			let each = started.elapsed().as_secs_f64() * 1e6 / FRAMES as f64;
			let asked = (ASKED.with(std::cell::Cell::get) - before) / FRAMES;
			println!("{name:<9} {asked:>5} allocations a frame, {each:>8.0} µs");
		}
		// What a page is made of, each alone: where a frame's time goes.
		let timed = |name: &str, draw: &mut dyn FnMut()| {
			const TIMES: usize = 50;
			draw();
			let started = std::time::Instant::now();
			for _ in 0..TIMES {
				draw();
			}
			let each = started.elapsed().as_secs_f64() * 1e6 / TIMES as f64;
			println!("{name:<24} {each:>8.0} µs");
		};
		let input = arbiter_x_kit::input::Input::<Pick>::default();
		let half = Rect::from_xywh(40.0, 140.0, 540.0, 560.0);
		timed("the table", &mut || {
			ui::background(&text, surface.canvas(), BOUNDS)
		});
		timed("a panel", &mut || {
			let ui = Ui::new(surface.canvas(), &text, &input, BOUNDS);
			ui.panel(half, "");
		});
		timed("twelve buttons", &mut || {
			input.begin();
			let ui = Ui::new(surface.canvas(), &text, &input, BOUNDS);
			for (at, row) in split_column(half, 12, theme::GAP_S).enumerate() {
				ui.button(row, "A button", Style::Primary, Pick::Tab(at));
			}
		});
	}

	fn center(gallery: &Gallery, hit: Pick) -> Point {
		gallery
			.input
			.rect_of(&hit)
			.unwrap_or_else(|| panic!("{hit:?} is not drawn"))
			.center()
	}

	pub(super) fn click(gallery: &mut Gallery, text: &Text, hit: Pick) {
		let at = center(gallery, hit);
		click_at(gallery, text, at);
	}

	fn click_at(gallery: &mut Gallery, text: &Text, at: Point) {
		gallery.moved(at);
		gallery.press(at);
		gallery.release(at);
		drawn(gallery, text);
	}

	#[test]
	fn every_page_is_drawn_wide_and_narrow() {
		let text = Text::new();
		let narrow = Rect::from_wh(420.0, 900.0);
		let mut surface = surfaces::raster_n32_premul((420, 900)).expect("a surface");
		for page in 0..PAGES.len() {
			let mut gallery = Gallery::default();
			gallery.input.motion = false;
			gallery.show(page, false);
			drawn(&gallery, &text);
			if gallery.pose() {
				drawn(&gallery, &text);
			}
			gallery.draw(surface.canvas(), &text, narrow, narrow);
		}
		// What is laid over a page, on each size too.
		for layer in [Layer::Sheet, Layer::Note, Layer::Form] {
			let mut gallery = Gallery::default();
			gallery.input.motion = false;
			gallery.show(4, false);
			gallery.lay(layer);
			drawn(&gallery, &text);
			assert!(gallery.input.modal());
			gallery.draw(surface.canvas(), &text, narrow, narrow);
		}
	}

	#[test]
	fn a_top_bar_leaves_room_and_a_plate_takes_the_click() {
		let text = Text::new();
		let mut gallery = Gallery::default();
		gallery.input.motion = false;
		gallery.show(4, false);
		drawn(&gallery, &text);
		// The page's own things stand in what the bar leaves: at the right of Back, on its row.
		let rect = |gallery: &Gallery, hit: Pick| gallery.input.rect_of(&hit).unwrap();
		let back = rect(&gallery, Pick::Back);
		let (rename, shut) = (rect(&gallery, Pick::Rename), rect(&gallery, Pick::Dismiss));
		assert!(back.right < rename.left && rename.right < shut.left);
		assert_eq!((rename.top, rename.bottom), (back.top, back.bottom));
		// A stacked setting's choices are segments under its help.
		click(&mut gallery, &text, Pick::Stacked(1, 2));
		assert_eq!(gallery.stacked, [1, 2]);
		// Under the plate the button takes no click; its left part does.
		let under = rect(&gallery, Pick::Under);
		click_at(
			&mut gallery,
			&text,
			Point::new(under.right - 12.0, under.center_y()),
		);
		assert_eq!(gallery.presses, 0);
		click_at(
			&mut gallery,
			&text,
			Point::new(under.left + 12.0, under.center_y()),
		);
		assert_eq!(gallery.presses, 1);
		// A place the gallery draws itself is clicked as a widget is.
		click(&mut gallery, &text, Pick::Tile);
		assert!(gallery.tile);
	}

	#[test]
	fn a_sheet_a_note_and_a_form_close_their_own_way() {
		let text = Text::new();
		let mut gallery = Gallery::default();
		gallery.input.motion = false;
		gallery.show(4, false);
		drawn(&gallery, &text);
		// A sheet covers the page; Return and Escape press what it said they do.
		click(&mut gallery, &text, Pick::Lay(Layer::Sheet));
		assert!(gallery.layer == Some(Layer::Sheet) && gallery.input.modal());
		gallery.moved(center(&gallery, Pick::Back));
		assert_ne!(gallery.input.hover(), Some(&Pick::Back));
		assert!(gallery.key(Key::Confirm));
		assert_eq!(gallery.layer, None);
		drawn(&gallery, &text);
		click(&mut gallery, &text, Pick::Lay(Layer::Sheet));
		assert!(gallery.key(Key::Escape));
		assert_eq!(gallery.layer, None);
		drawn(&gallery, &text);
		// A note is closed by a click on it.
		click(&mut gallery, &text, Pick::Lay(Layer::Note));
		assert_eq!(gallery.layer, Some(Layer::Note));
		click_at(&mut gallery, &text, BOUNDS.center());
		assert_eq!(gallery.layer, None);
		// A form: Clear stands at the left, apart from the others; Keep waits for a name.
		click(&mut gallery, &text, Pick::Lay(Layer::Form));
		assert_eq!(gallery.input.focus(), Some(&Pick::FormName));
		let rect = |gallery: &Gallery, hit: Pick| gallery.input.rect_of(&hit).unwrap();
		let (field, clear) = (
			rect(&gallery, Pick::FormName),
			rect(&gallery, Pick::FormClear),
		);
		let keep = rect(&gallery, Pick::FormKeep);
		assert!((clear.left - field.left).abs() < 1.0 && (keep.right - field.right).abs() < 1.0);
		assert!(clear.right < keep.left);
		click(&mut gallery, &text, Pick::FormKeep);
		assert_eq!(gallery.layer, Some(Layer::Form), "nothing to keep yet");
		gallery.input.set_focus(Pick::FormName, Kind::Field);
		gallery.typed("Ada");
		drawn(&gallery, &text);
		click(&mut gallery, &text, Pick::FormClear);
		assert!(gallery.form_name.is_empty() && gallery.layer == Some(Layer::Form));
		gallery.input.set_focus(Pick::FormName, Kind::Field);
		gallery.typed("Ada");
		drawn(&gallery, &text);
		click(&mut gallery, &text, Pick::FormKeep);
		assert_eq!(gallery.layer, None);
		assert_eq!(gallery.form_name, "Ada");
	}

	#[test]
	fn widgets_are_clicked_held_and_disabled() {
		let text = Text::new();
		let mut gallery = Gallery::default();
		gallery.input.motion = false;
		drawn(&gallery, &text);
		// A chip, a segment, a checkbox and a switch change what they show.
		click(&mut gallery, &text, Pick::Chip(1));
		click(&mut gallery, &text, Pick::Segment(2));
		click(&mut gallery, &text, Pick::Check(1));
		click(&mut gallery, &text, Pick::Switch);
		assert!(gallery.chips[1] && gallery.segment == 2 && gallery.checks[1] && !gallery.switch);
		// The pointer shows a hand over a button, and its tooltip once it rests.
		let button = center(&gallery, Pick::Button(0));
		gallery.moved(button);
		assert_eq!(gallery.cursor(), Cursor::Hand);
		gallery.input.rest();
		assert!(gallery.input.animating() || gallery.input.hover() == Some(&Pick::Button(0)));
		// A slider is held: the pointer's x along its track is its value, off the widget too.
		let slider = gallery.input.rect_of(&Pick::Volume).unwrap();
		gallery.moved(slider.center());
		gallery.press(slider.center());
		gallery.moved(Point::new(slider.right + 400.0, slider.top - 90.0));
		assert_eq!(gallery.volume, 1.0);
		gallery.moved(Point::new(slider.left - 50.0, slider.top));
		assert_eq!(gallery.volume, 0.0);
		gallery.release(Point::new(slider.left - 50.0, slider.top));
		drawn(&gallery, &text);
		// It has the keyboard since: the arrows step it.
		assert!(gallery.key(Key::Right));
		assert!((gallery.volume - 0.05).abs() < 1e-5);
		// Disabled, a button takes no click and shows no hand.
		click(&mut gallery, &text, Pick::Off);
		assert!(gallery.off);
		click(&mut gallery, &text, Pick::Button(1));
		gallery.moved(center(&gallery, Pick::Button(1)));
		assert_eq!(gallery.cursor(), Cursor::Arrow);
		click(&mut gallery, &text, Pick::Chip(1));
		assert!(gallery.chips[1], "a disabled chip keeps its state");
	}

	#[test]
	fn fields_type_tab_and_undo() {
		let text = Text::new();
		let mut gallery = Gallery::default();
		gallery.input.motion = false;
		gallery.show(1, false);
		drawn(&gallery, &text);
		// A press in a field gives it the keyboard; typing goes in at the caret.
		let name = gallery.input.rect_of(&Pick::Name).unwrap();
		let end = Point::new(name.right - 6.0, name.center_y());
		gallery.moved(end);
		assert_eq!(gallery.cursor(), Cursor::Text);
		gallery.press(end);
		gallery.release(end);
		drawn(&gallery, &text);
		assert!(gallery.wants_text());
		gallery.typed("!");
		assert_eq!(gallery.name, "Bitsy!");
		gallery.edit_key(EditKey::Undo, false);
		assert_eq!(gallery.name, "Bitsy");
		// Tab goes to the next widget, its text selected: typing replaces it.
		assert!(gallery.key(Key::Tab { back: false }));
		assert_eq!(gallery.input.focus(), Some(&Pick::Secret));
		drawn(&gallery, &text);
		gallery.typed("x");
		assert_eq!(gallery.secret, "x");
		assert_eq!(gallery.copy(false), None, "a password is not copied");
		// The dropdown opens under its control; a choice is clicked, a click away closes it.
		assert!(gallery.key(Key::Tab { back: false }));
		assert_eq!(gallery.input.focus(), Some(&Pick::Best));
		click(&mut gallery, &text, Pick::Best);
		assert!(gallery.input.menu_open());
		assert!(gallery.input.rect_of(&Pick::Name).is_some());
		let name = center(&gallery, Pick::Name);
		gallery.moved(name);
		assert_eq!(gallery.input.hover(), None, "the open list covers the page");
		click(&mut gallery, &text, Pick::BestOf(2));
		assert_eq!(gallery.best, 2);
		assert!(!gallery.input.menu_open());
		// By the keys too: Return opens it, the arrows go through its choices and around,
		// Return takes the one they are on.
		gallery.input.set_focus(Pick::Best, Kind::Opener);
		assert!(gallery.key(Key::Confirm) && gallery.input.menu_open());
		drawn(&gallery, &text);
		assert!(gallery.key(Key::Up) && gallery.key(Key::Down) && gallery.key(Key::Down));
		assert!(gallery.key(Key::Confirm));
		assert_eq!(gallery.best, 1);
		assert!(!gallery.input.menu_open());
		drawn(&gallery, &text);
		// Text that is read is selected and copied, never typed in.
		let read = gallery.input.rect_of(&Pick::Read).unwrap();
		let at = Point::new(read.left + 4.0, read.top + 6.0);
		gallery.moved(at);
		gallery.press(at);
		gallery.release(at);
		gallery.press(at);
		gallery.release(at);
		drawn(&gallery, &text);
		assert_eq!(gallery.copy(false).as_deref(), Some("This"));
		gallery.typed("no");
		assert!(!gallery.wants_text());
	}

	#[test]
	fn a_list_scrolls_and_a_dialog_covers_the_page() {
		let text = Text::new();
		let mut gallery = Gallery::default();
		gallery.input.motion = false;
		gallery.show(2, false);
		drawn(&gallery, &text);
		// A row is picked by a click; the arrows go on from it, and the list follows.
		click(&mut gallery, &text, Pick::Row(4));
		assert_eq!(gallery.row, 4);
		for _ in 0..9 {
			assert!(gallery.key(Key::Down));
		}
		assert_eq!(gallery.row, 13);
		drawn(&gallery, &text);
		assert!(
			gallery.input.rect_of(&Pick::Row(13)).is_some(),
			"the list shows its row"
		);
		// The list is at its end: Page Down and End are not its own there. Home takes it
		// back, once, and Page Down moves it from there.
		assert!(!gallery.key(Key::PageDown) && !gallery.key(Key::End));
		assert!(gallery.key(Key::Home) && !gallery.key(Key::Home));
		assert!(gallery.key(Key::PageDown));
		// A menu opens where it is asked, and its item is clicked.
		gallery.right_click(Point::new(600.0, 500.0));
		drawn(&gallery, &text);
		click(&mut gallery, &text, Pick::MenuItem(1));
		assert!(!gallery.input.menu_open());
		// A dialog: Tab stays on it, the page's buttons are covered, Escape closes it.
		click(&mut gallery, &text, Pick::OpenDialog);
		assert!(gallery.dialog && gallery.input.modal());
		assert_eq!(gallery.input.focus(), Some(&Pick::DialogName));
		gallery.typed("Ahri");
		let mut stops = Vec::new();
		for _ in 0..3 {
			gallery.key(Key::Tab { back: false });
			stops.push(gallery.input.focus().cloned());
		}
		assert_eq!(
			stops,
			[Some(Pick::Keep), Some(Pick::Close), Some(Pick::DialogName)]
		);
		let toast = gallery.input.rect_of(&Pick::Toast);
		if let Some(toast) = toast {
			gallery.moved(toast.center());
			assert_ne!(gallery.input.hover(), Some(&Pick::Toast));
		}
		assert!(!gallery.input.wheel(Point::new(300.0, 400.0), -1.0));
		// Space on the focused button presses it.
		gallery.key(Key::Tab { back: false });
		assert!(gallery.key(Key::Confirm));
		assert!(!gallery.dialog);
		drawn(&gallery, &text);
		click(&mut gallery, &text, Pick::OpenDialog);
		assert!(gallery.key(Key::Escape));
		assert!(!gallery.dialog);
	}
}
