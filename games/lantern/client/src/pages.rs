//! The pages before the table: the start menu, the page that starts a game ([`setup`]), the
//! cards, the settings and what the program is. They follow the window's size, and the player's.

use arbiter_x_kernel_lantern::cards::{Kind, Tier, Type};
use arbiter_x_kit::draw::{fill, with_alpha};
use arbiter_x_kit::layout::{Anchor, Area, FILL, Grid};
use arbiter_x_kit::para::Set;
use arbiter_x_kit::text::Look;
use arbiter_x_kit::widgets::{Pick, Setting, Ui};
use arbiter_x_kit::{cols, sound, theme, ui};
use arbiter_x_play_lantern::Session;
use arbiter_x_play_lantern::settings::{Settings, UiSize};
use arbiter_x_table::about::{self, Section};
use arbiter_x_table::{design, games, platform};
use skia_safe::{Canvas, Rect};

use crate::card::Shown;
use crate::table::{Button, Open, Table};
use crate::theme::tall;
use crate::{hearth, setup};

/// A page before the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
	#[default]
	Menu,
	/// Whom the game is against, and the bot's level.
	Play,
	/// Every card of the two pools.
	Cards,
	/// The games kept, one of them in numbers, all of them together.
	History,
	Game,
	Statistics,
	Settings,
	About,
	/// A bug to tell the makers about.
	Report,
}

impl Page {
	#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
	pub(crate) const ALL: [(Page, &'static str); 8] = [
		(Page::Menu, "menu"),
		(Page::Play, "play"),
		(Page::Cards, "cards"),
		(Page::History, "history"),
		(Page::Statistics, "statistics"),
		(Page::Settings, "settings"),
		(Page::About, "about"),
		(Page::Report, "report"),
	];

	/// The page a command line names.
	#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
	pub fn named(name: &str) -> Option<Page> {
		let page = Page::ALL.into_iter().find(|(_, known)| *known == name);
		page.map(|(page, _)| page)
	}
}

/// The column of the menu and of the choices, at the left of a wide window.
const COLUMN_W: f32 = 480.0;
const COLUMN_PAD: f32 = 44.0;
/// The panels of the settings and of the facts.
const PANEL_W: f32 = 900.0;
/// The cards of the Cards page, and those of the menu.
const GRID_W: f32 = 176.0;
const GRID_NARROW_W: f32 = 116.0;
const FAN_W: f32 = 178.0;
/// The volume goes by steps of 5.
const VOLUME_STEPS: f32 = 20.0;

const WHAT: &str = "The example game of Arbiter X. Its rules, cards and drawings are its own.";

impl Table {
	/// Whether the pages are laid out for a narrow window: one column, no fire.
	pub(crate) fn compact(&self) -> bool {
		design::is_compact(self.width)
	}

	// ==================
	// MARK: From page to page
	// ==================

	/// Shows a page. Opened from the table, it goes back there.
	pub(crate) fn show(&mut self, page: Page) {
		self.from_table = !self.at_setup;
		self.at_setup = true;
		self.page = page;
		self.copied = false;
		self.look = None;
		// The pause menu waits for a page opened from it.
		self.open.take_if(|open| *open != Open::Pause);
		// The last thirty days are those before now.
		self.games.numbers.take();
		if page == Page::Report {
			self.opens_report();
		}
	}

	/// Back from a page: to the table it was opened from, else to the page before it.
	pub(crate) fn back(&mut self) {
		if self.closes() {
			return;
		}
		let table = std::mem::take(&mut self.from_table) && self.session.is_some();
		self.at_setup = !table;
		self.page = match self.page {
			Page::Game if !table => Page::History,
			_ => Page::Menu,
		};
	}

	// ==================
	// MARK: What the player chose
	// ==================

	pub(crate) fn settings(&self) -> Settings {
		Settings {
			confirm: self.confirms,
			fullscreen: self.fullscreen,
			volume: self.volume,
			away_only: self.away_only,
			size: self.size,
			name: self.online.name.clone(),
			server: self.online.server.clone(),
			level: Session::levels()[self.start.level].name.into(),
		}
	}

	/// Takes the settings kept from the last start, but the next game's.
	pub(crate) fn take_settings(&mut self, settings: Settings) {
		self.confirms = settings.confirm;
		self.fullscreen = settings.fullscreen;
		self.volume = settings.volume;
		self.away_only = settings.away_only;
		self.size = settings.size;
		self.online.name = settings.name;
		self.online.server = settings.server;
		sound::set_level(self.volume);
		arbiter_x_table::sound::set_away_only(self.away_only);
	}

	/// Writes the settings where they are kept, if anywhere.
	pub(crate) fn keep_settings(&self) {
		if let Some(path) = &self.kept
			&& let Err(error) = self.settings().save(path)
		{
			arbiter_x_table::note(&format!("settings: {error}"));
		}
	}

	/// The volume follows its slider while it is held.
	pub(crate) fn slide(&mut self) {
		if let Some((Button::Volume, t)) = self.input.sliding() {
			self.volume = ((t.clamp(0.0, 1.0) * VOLUME_STEPS).round() * 100.0 / VOLUME_STEPS) as u8;
		}
	}

	// ==================
	// MARK: Drawing
	// ==================

	/// Draws the page shown; a game may wait behind it, to go back to.
	pub(crate) fn draw_page(&self, canvas: &Canvas) {
		let kit = Ui::new(canvas, &self.text, &self.input, self.frame);
		ui::background(&self.text, canvas, self.frame);
		match self.page {
			Page::Menu => self.draw_menu(&kit),
			Page::Play => setup::draw(self, &kit),
			Page::Cards => self.draw_cards_page(&kit),
			Page::History => self.draw_games(&kit),
			Page::Game => self.draw_game(&kit),
			Page::Statistics => self.draw_stats(&kit),
			Page::Settings => self.draw_settings(&kit),
			Page::About => self.draw_about(&kit),
			Page::Report => self.draw_report(&kit),
		}
		self.draw_dialogs(&kit);
		self.draw_looked(&kit);
		kit.finish();
	}

	/// The fire with a card of each type before it, and the column, whose inside is returned:
	/// the whole of a narrow window, which shows no fire.
	pub(crate) fn draw_column(&self, kit: &Ui<Button>) -> Rect {
		let page = Rect::from_wh(self.width, self.height);
		if self.compact() {
			return page.middle_strip((self.width - 40.0).min(COLUMN_W));
		}
		self.draw_fireside(kit.canvas, page.trim(COLUMN_W, 0.0, 0.0, 0.0));
		let column = page.left_strip(COLUMN_W);
		// The window can be taller than the page.
		let ground = Rect::from_ltrb(
			self.frame.left,
			self.frame.top,
			column.right,
			self.frame.bottom,
		);
		(kit.canvas).draw_rect(ground, &fill(with_alpha(theme::rail(), 0.86)));
		let ends = [ground.top, ground.bottom].map(|y| (column.right, y));
		ui::hairline(kit.canvas, ends[0], ends[1]);
		column.pad_xy(COLUMN_PAD, 0.0)
	}

	fn draw_menu(&self, kit: &Ui<Button>) {
		let inside = self.draw_column(kit);
		let short = self.height < design::HEIGHT;
		let top = if short { 34.0 } else { 78.0 };
		let title = Rect::from_xywh(inside.left, top, inside.width(), 56.0);
		let look = Look::new(theme::TEXT_HERO, theme::accent()).display();
		kit.text(title, "Lantern Duel", look);
		let under = Rect::from_xywh(inside.left, top + 52.0, inside.width(), 30.0);
		let look = Look::new(theme::TEXT_LEAD, theme::ink_muted()).display();
		kit.text(under, "A small card game by the fire", look);
		ui::rule(kit.canvas, inside.left, top + 98.0, inside.width());

		let mut top = top + if short { 124.0 } else { 150.0 };
		let mut row = |height: f32| {
			let row = Rect::from_xywh(inside.left, top, inside.width(), height);
			top = row.bottom + 14.0;
			row
		};
		let page = |page: Page| Button::Page(page);
		if self.game_waits() {
			let resume = row(58.0);
			kit.button(
				resume,
				"Back to the game",
				ui::Style::Primary,
				Button::Resume,
			);
			kit.button(row(48.0), "New game", ui::Style::Normal, page(Page::Play));
		} else {
			kit.button(row(58.0), "Play", ui::Style::Primary, page(Page::Play));
		}
		let normal = ui::Style::Normal;
		kit.button(row(48.0), "Cards", normal, page(Page::Cards));
		let [history, numbers] = cols!(row(48.0), 14.0; FILL, FILL);
		kit.button(history, "History", normal, page(Page::History));
		kit.button(numbers, "Statistics", normal, page(Page::Statistics));
		let [settings, about, report] = cols!(row(48.0), 14.0; FILL, FILL, 140.0);
		kit.button(
			settings,
			"Settings",
			ui::Style::Normal,
			page(Page::Settings),
		);
		kit.button(about, "About", ui::Style::Normal, page(Page::About));
		kit.button(report, "Report a bug", normal, page(Page::Report));
		let foot = row(theme::BUTTON_H);
		if cfg!(target_arch = "wasm32") {
			// A page has the packs it was given, and is closed by its browser.
			if games::several() {
				kit.button(foot, "Games", ui::Style::Ghost, Button::Games);
			}
		} else if games::several() {
			let [packs, games, quit] = cols!(foot, 14.0; FILL, FILL, FILL);
			kit.button(packs, "Packs", ui::Style::Ghost, Button::Packs);
			kit.button(games, "Games", ui::Style::Ghost, Button::Games);
			kit.button(quit, "Quit", ui::Style::Ghost, Button::Quit);
		} else {
			let [packs, quit] = cols!(foot, 14.0; FILL, FILL);
			kit.button(packs, "Packs", ui::Style::Ghost, Button::Packs);
			kit.button(quit, "Quit", ui::Style::Ghost, Button::Quit);
		}
		let note = Rect::from_xywh(inside.left, self.height - 60.0, inside.width(), 40.0);
		let set = Set::new(theme::TEXT_HELP, theme::ink_muted());
		kit.wrap(note, WHAT, &set);
	}

	/// The fireplace in the middle of `area`, and a card of each type fanned before it.
	fn draw_fireside(&self, canvas: &Canvas, area: Rect) {
		let scale = (area.height() / design::HEIGHT).min(area.width() / 800.0);
		let (wide, high) = (620.0 * scale, 560.0 * scale);
		let top = area.top + (area.height() - high) * 0.36;
		let room = Rect::from_xywh(area.center_x() - wide / 2.0, top, wide, high);
		let seconds = if self.still {
			hearth::AT_REST
		} else {
			self.born.elapsed().as_secs_f32()
		};
		hearth::draw(canvas, room, seconds, 18);
		// The first card of each type: a face of each kind.
		let list = self.library.rules.list();
		let first = |is: Type| list.kinds().find(|kind| list.card(*kind).is == is);
		let types = [Type::Unit, Type::Spell, Type::Gear, Type::Lantern];
		let cards: Vec<Kind> = types.into_iter().filter_map(first).collect();
		let width = FAN_W * scale;
		for (place, kind) in cards.iter().enumerate() {
			let from_middle = place as f32 - (cards.len() as f32 - 1.0) / 2.0;
			let rect = Rect::from_xywh(
				area.center_x() + from_middle * width * 1.02 - width / 2.0,
				room.bottom - tall(width) * 0.5 + from_middle.abs() * width * 0.09,
				width,
				tall(width),
			);
			canvas.save();
			canvas.rotate(from_middle * 5.0, Some(rect.center()));
			(self.faces).draw(&self.text, canvas, rect, *kind, Shown::default());
			canvas.restore();
		}
	}

	// ==================
	// MARK: The cards
	// ==================

	/// Every card, those of one pile or of both, by type: a click shows one whole.
	fn draw_cards_page(&self, kit: &Ui<Button>) {
		let page = Rect::from_wh(self.width, self.height);
		kit.top_bar(page, "Cards", Button::Back);
		let side = if self.compact() { 10.0 } else { 40.0 };
		let room = page.trim(side, 86.0, side, 0.0);
		let track = room.top_strip(44.0).middle_strip(room.width().min(520.0));
		let piles = [
			("Both piles", None),
			(Tier::Low.name(), Some(Tier::Low)),
			(Tier::High.name(), Some(Tier::High)),
		];
		let piles = piles.map(|(label, tier)| (label, self.of == tier, Button::Of(tier)));
		kit.segments(track, piles);
		let list = self.library.rules.list();
		let mut cards: Vec<Kind> = (list.kinds())
			.filter(|kind| self.of.is_none_or(|tier| list.card(*kind).tier == tier))
			.collect();
		let order = |is: Type| match is {
			Type::Unit => 0,
			Type::Spell => 1,
			Type::Gear => 2,
			Type::Lantern => 3,
		};
		cards.sort_by_key(|kind| {
			let card = list.card(*kind);
			(order(card.is), card.cost, card.tier.index())
		});
		let width = if self.compact() {
			GRID_NARROW_W
		} else {
			GRID_W
		};
		let cell = (width, tall(width) + 24.0);
		let view = room.trim(0.0, 60.0, 0.0, 0.0);
		let gap = if self.compact() { 8.0 } else { 22.0 };
		let grid = |area: Rect| Grid::new(area.trim(8.0, 10.0, 18.0, 0.0), cell, (gap, 14.0));
		let high = grid(view).height(cards.len()) + 30.0;
		kit.scroll(Button::Rows, view, high, |inner| {
			let grid = grid(inner);
			for (place, kind) in cards.iter().enumerate() {
				let rect = grid.cell(place).top_strip(tall(width));
				let Some(seen) = kit.on_screen(rect) else {
					continue;
				};
				let look = Shown {
					hover: kit.spot(rect, Button::Look(*kind)).hover,
					..Shown::default()
				};
				(self.faces).draw(kit.text, kit.canvas, rect, *kind, look);
				self.readable(seen, *kind);
				let card = list.card(*kind);
				let line = format!("{} · {} in the pile", card.is.name(), card.copies);
				let line = if self.compact() {
					card.is.name().to_string()
				} else {
					line
				};
				let under =
					Rect::from_xywh(rect.left - 10.0, rect.bottom + 5.0, width + 20.0, 16.0);
				let look = Look::new(theme::TEXT_HELP, theme::ink_muted()).center();
				kit.text(under, &line, look);
			}
		});
	}

	/// The panel of a page under its top bar, as tall as `height` or the window lets it.
	fn panel(&self, height: f32) -> Rect {
		let side = if self.compact() { 10.0 } else { 40.0 };
		let room = Rect::from_wh(self.width, self.height).trim(side, 86.0, side, 24.0);
		let size = (PANEL_W.min(room.width()), height.min(room.height()));
		room.place(size, Anchor::Middle, Anchor::Start)
	}

	fn draw_settings(&self, kit: &Ui<Button>) {
		let page = Rect::from_wh(self.width, self.height);
		kit.top_bar(page, "Settings", Button::Back);
		let mut rows = Vec::new();
		rows.push(Setting::switch(
			"Confirm attacks",
			"An attack waits for a second press, and so does a turn ended early.",
			self.confirms,
			[true, false].map(Button::Confirms),
		));
		let value = if self.volume == 0 {
			"Off".into()
		} else {
			format!("{}%", self.volume).into()
		};
		rows.push(Setting::new(
			"Sound",
			"A soft sound when the other player has played and the game waits for you.",
			Pick::Slider {
				t: f32::from(self.volume) / 100.0,
				value,
				hit: Button::Volume,
			},
		));
		let when = [("Always", false), ("Away", true)];
		rows.push(Setting::new(
			"Sound when",
			"Always, or only while the window is not in front.",
			Pick::Choices(
				when.map(|(label, away)| {
					(label.into(), self.away_only == away, Button::AwayOnly(away))
				})
				.into(),
			),
		));
		let own = self.online.server.is_empty();
		let server = self.server_help();
		rows.push(Setting::new(
			"Online server",
			&server,
			Pick::Choices(vec![
				("Default".into(), own, Button::UsualServer),
				("Another…".into(), !own, Button::OtherServer),
			]),
		));
		let sizes =
			UiSize::ALL.map(|size| (size.label().into(), size == self.size, Button::Size(size)));
		rows.push(Setting::new(
			"UI size",
			"How large the menus are.",
			Pick::Choices(sizes.into()),
		));
		// A phone is always full screen.
		if !cfg!(any(
			target_arch = "wasm32",
			target_os = "android",
			target_os = "ios"
		)) {
			rows.push(Setting::switch(
				"Full screen",
				"The window fills the screen (F11 switches too).",
				self.fullscreen,
				[true, false].map(Button::FullScreen),
			));
		}
		if self.installable {
			rows.push(Setting::new(
				"Install AxTable",
				"On this device, as an app of its own: no browser bars, its icon with your apps.",
				Pick::Choices(vec![("Install".into(), false, Button::Install)]),
			));
		}
		let pad = if self.compact() { 18.0 } else { 32.0 };
		let width = self.panel(0.0).width() - 2.0 * pad;
		let stacked = !kit.settings_beside(&rows, width);
		let row_h = if stacked { 90.0 } else { 66.0 };
		let panel = self.panel(rows.len() as f32 * row_h + 2.0 * 24.0);
		ui::panel(kit.canvas, panel, false);
		let view = panel.pad_xy(pad, 24.0);
		kit.settings(view, Button::Rows, rows, stacked, (0.0, &|_| {}));
	}

	/// What the program and the game are, for a report too.
	pub(crate) fn facts(&self) -> Vec<Section> {
		let library = &self.library;
		let game = Section::new("Lantern Duel")
			.fact("Cards", library.rules.list().kinds().count().to_string())
			.fact("Card pack", library.version.as_str())
			.fact("Rules", arbiter_x_kernel_lantern::LanternDuel::RULES);
		let project = Section::new("Project").fact("Code", "MIT license");
		let mut all = vec![game, project];
		all.extend(about::sections());
		all
	}

	fn draw_about(&self, kit: &Ui<Button>) {
		let page = Rect::from_wh(self.width, self.height);
		let bar = kit.top_bar(page, "About", Button::Back);
		let copy = if self.copied { "Copied" } else { "Copy" };
		kit.button(
			bar.right_strip(110.0),
			copy,
			ui::Style::Normal,
			Button::Copy,
		);
		let facts = self.facts();
		let links = [("Source code", Button::Source)];
		let panel = self.panel(about::page_height(&facts, links.len(), WHAT));
		about::page(kit, panel, &facts, Button::Rows, &links, WHAT);
	}

	/// The facts go to the clipboard.
	pub(crate) fn copy_facts(&mut self) {
		match platform::clipboard::set(&about::report(&self.facts())) {
			Ok(()) => self.copied = true,
			Err(error) => arbiter_x_table::note(&format!("clipboard: {error}")),
		}
	}
}
