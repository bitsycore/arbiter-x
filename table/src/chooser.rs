//! The first screen of a build that holds several games: one panel a game, and the one
//! chosen takes the window (`Client::next`). A game may go back to it (`games::choice`). A game
//! whose base pack is not here is not on it: a pack is installed here, for whichever game it
//! is for, and the packs of each are listed and removed on a page. Under the games is the version
//! of every game's rules in the program, also of those not offered. Its About says what the
//! program is built from.

use crate::text::Look;
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

use arbiter_x_kit::cols;
use arbiter_x_kit::draw::rounded;
use arbiter_x_kit::input::Input;
use arbiter_x_kit::layout::{Cut, FILL};
use arbiter_x_kit::memo::{Memo, Scene};
use arbiter_x_kit::para::Set;
use arbiter_x_kit::theme::look;
use arbiter_x_kit::ui::Style;
use arbiter_x_kit::widgets::{Dialog, Ui};
use skia_safe::{Canvas, Point, Rect};

use crate::client::{Client, Key};
use crate::design::{self, HEIGHT, is_compact};
use crate::games::Choices;
use crate::packs::{self, Group, Row};
use crate::text::Text;
use crate::{theme, ui};

const PANEL_W: f32 = 400.0;
const PANEL_H: f32 = 170.0;
const GAP: f32 = 24.0;
const MARGIN: f32 = 24.0;
/// The words over the panels, and the line under them.
const HEAD_H: f32 = 150.0;
const FOOT_H: f32 = 60.0;
/// A line of the games' versions, at the window's bottom.
const VERSION_H: f32 = 20.0;
const ABOUT_W: f32 = 560.0;
const PACKS_W: f32 = 760.0;
/// The packs' list: a game's name, a pack, and around them.
const TITLE_H: f32 = 44.0;
const PACK_H: f32 = 62.0;
const PACKS_PAD: f32 = 20.0;
const REMOVE_W: f32 = 96.0;
const INSTALL_W: f32 = 150.0;

/// What is shown.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Page {
	Games,
	/// What the program is built from.
	About,
	/// The packs of every game.
	Packs,
}

/// What can be clicked here.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Hit {
	Game(usize),
	/// Another page.
	Page(Page),
	/// Asks for a pack's file.
	Install,
	/// Asks before the pack at this place of the list is removed; the answers.
	Remove(usize),
	Removed,
	Keep,
	/// Puts that on the clipboard.
	Copy,
	/// The panels, scrolled where the window is too low for them all.
	List,
	/// The rows of another page, scrolled the same.
	Rows,
}

/// What the layout and the words over it depend on: the canvas's size, the theme and how many
/// games there are.
type Shape = (u32, u32, &'static str, usize);

pub struct Chooser {
	text: Text,
	games: Choices,
	width: f32,
	height: f32,
	frame: Rect,
	/// What only a new size changes: the panels' boxes, and the words above them (their
	/// code runs once, not at every frame).
	boxes: Memo<Shape, Rc<Vec<Rect>>>,
	heading: Scene<Shape>,
	/// The pointer on the panels (the kit's input), and the panel the arrows went to.
	input: Input<Hit>,
	keyed: Option<usize>,
	/// The versions under the games, line by line.
	versions: Vec<String>,
	page: Page,
	/// The packs of every game, as they were when their page was opened or last changed.
	packs: Vec<Group>,
	/// The pack asked about: remove it?
	removing: Option<usize>,
	/// What the last pack installed or removed said, and whether it went wrong.
	told: Option<(String, bool)>,
	/// What the last Copy said.
	copied: Option<&'static str>,
	/// The game being opened, once a frame has said so (opening one may take a moment).
	picked: Option<usize>,
	said: Cell<bool>,
	error: Option<String>,
	quit: bool,
	fullscreen: bool,
	/// The player switched full screen here: the game opens as the window is.
	switched: bool,
}

impl Chooser {
	pub fn new(games: Choices) -> Chooser {
		let mut chooser = Chooser {
			text: Text::new(),
			games,
			width: 1600.0,
			height: HEIGHT,
			frame: Rect::from_wh(1600.0, HEIGHT),
			boxes: Memo::new(),
			heading: Scene::new(),
			input: Input::default(),
			keyed: None,
			versions: Vec::new(),
			page: Page::Games,
			packs: Vec::new(),
			removing: None,
			told: None,
			copied: None,
			picked: None,
			said: Cell::new(false),
			error: None,
			quit: false,
			fullscreen: false,
			switched: false,
		};
		chooser.versions = chooser.versions();
		chooser
	}

	/// In a window already full screen, or not.
	pub fn filling(mut self, fullscreen: bool) -> Chooser {
		self.fullscreen = fullscreen;
		self
	}

	/// Open on the packs.
	pub fn on_packs(mut self) -> Chooser {
		self.go(Page::Packs);
		self
	}

	fn go(&mut self, page: Page) {
		self.page = page;
		self.copied = None;
		self.removing = None;
		self.told = None;
		self.error = None;
		self.packs = match page {
			Page::Packs => packs::listed(),
			Page::Games | Page::About => Vec::new(),
		};
	}

	fn pick(&mut self, index: usize) {
		if self.picked.is_none() && self.page == Page::Games {
			self.picked = Some(index);
			self.said.set(false);
			self.error = None;
			self.told = None;
		}
	}

	fn act(&mut self, hit: Hit) {
		match hit {
			Hit::Game(index) => self.pick(index),
			Hit::Page(page) => self.go(page),
			Hit::Install => self.ask_for_a_file(),
			Hit::Remove(place) => self.removing = Some(place),
			Hit::Keep => self.removing = None,
			Hit::Removed => self.remove(),
			Hit::Copy => {
				let text = crate::about::report(&crate::about::sections());
				self.copied = Some(match crate::platform::clipboard::set(&text) {
					Ok(()) => "Copied",
					Err(_) => "The clipboard refused the text",
				});
			}
			Hit::List | Hit::Rows => {}
		}
	}

	// ==================
	// MARK: Packs
	// ==================

	fn ask_for_a_file(&mut self) {
		#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
		if let Err(error) = packs::picked::ask() {
			self.told = Some((format!("No file dialog: {error}"), true));
		}
	}

	/// Installs these files, each for its game, and offers what they bring.
	fn install(&mut self, files: Vec<PathBuf>) {
		let Some(folder) = packs::folder() else {
			self.told = Some(("There is no folder to install a pack in".into(), true));
			return;
		};
		let (mut done, mut refused) = (Vec::new(), Vec::new());
		for file in files {
			match packs::install(&folder, &file) {
				Ok(what) => done.push(what),
				Err(error) => {
					crate::note(&format!("not installed: {}: {error}", file.display()));
					refused.push(error);
				}
			}
		}
		if !done.is_empty() {
			self.changed();
		}
		let said = if refused.is_empty() {
			format!("Installed: {}", done.join("; "))
		} else {
			format!("Not installed: {}", refused.join("; "))
		};
		self.told = Some((said, !refused.is_empty()));
	}

	/// The rows of the list, in its order.
	fn rows(&self) -> impl Iterator<Item = &Row> {
		self.packs.iter().flat_map(|group| &group.rows)
	}

	/// Removes the pack asked about.
	fn remove(&mut self) {
		let asked = self.removing.take();
		let row = asked.and_then(|place| self.rows().nth(place));
		let Some((name, (item, _))) = row.and_then(|row| Some((&row.name, row.remove.as_ref()?)))
		else {
			return;
		};
		let folder = packs::folder().ok_or_else(|| "no folder of packs".to_string());
		self.told = Some(
			match folder.and_then(|folder| packs::remove(&folder, item)) {
				Ok(()) => (format!("Removed: {name}"), false),
				Err(error) => (error, true),
			},
		);
		self.changed();
	}

	/// Reads again which games can be played and which packs are here. A question about one of
	/// them ends: it names a row of the list that was.
	fn changed(&mut self) {
		self.removing = None;
		if let Some(games) = crate::games::again() {
			self.games = games;
			self.keyed = None;
		}
		self.versions = self.versions();
		if self.page == Page::Packs {
			self.packs = packs::listed();
		}
	}

	/// The packs of every game in a panel, installing one and Close under it.
	fn draw_packs(&self, kit: &Ui<Hit>) {
		let width = (self.width - 2.0 * MARGIN).min(PACKS_W);
		let count = self.rows().count();
		let list = self.packs.len() as f32 * TITLE_H + count as f32 * PACK_H;
		let foot = GAP + theme::BUTTON_H + 34.0;
		let room = self.height - 2.0 * MARGIN - foot;
		let deep = (list + 2.0 * PACKS_PAD).min(room);
		let top = (self.height - deep - foot) / 2.0;
		let panel = Rect::from_xywh((self.width - width) / 2.0, top, width, deep);
		ui::panel(kit.canvas, panel, false);
		let mut view = panel.with_inset((PACKS_PAD, PACKS_PAD));
		let inside = view.width();
		view.right += theme::BAR_STRIP;
		kit.scroll(Hit::Rows, view, list, |content| {
			let line = Rect::from_xywh(content.left, content.top, inside, list);
			let mut column = Cut::column(line, 0.0);
			let mut place = 0;
			for group in &self.packs {
				let title = column.take(TITLE_H);
				kit.section(title, group.title);
				for row in &group.rows {
					self.draw_pack(kit, column.take(PACK_H), row, place);
					place += 1;
				}
			}
		});
		let row = Rect::from_xywh(panel.left, panel.bottom + GAP, width, theme::BUTTON_H);
		if packs::INSTALLS {
			let [install, close] = cols!(row, GAP; FILL, FILL);
			kit.button(install, "Install a pack", Style::Primary, Hit::Install);
			kit.button(close, "Close", Style::Normal, Hit::Page(Page::Games));
		} else {
			kit.button(row, "Close", Style::Normal, Hit::Page(Page::Games));
		}
		self.draw_told(
			kit,
			Rect::from_xywh(MARGIN, row.bottom + 10.0, self.width - 2.0 * MARGIN, 24.0),
		);
		let asked = self.removing.and_then(|place| self.rows().nth(place));
		if let Some((_, warning)) = asked.and_then(|row| row.remove.as_ref()) {
			let dialog = Dialog::new("Remove this pack?")
				.text(warning)
				.button("Remove", Style::Danger, Hit::Removed)
				.button("Keep", Style::Normal, Hit::Keep)
				.outside(Hit::Keep);
			kit.dialog(dialog);
		}
	}

	fn draw_pack(&self, kit: &Ui<Hit>, rect: Rect, row: &Row, place: usize) {
		if !kit.visible(rect) {
			return;
		}
		let button = if row.remove.is_some() { REMOVE_W } else { 0.0 };
		let [words, end] = cols!(rect, 12.0; FILL, button);
		let mut lines = Cut::column(words, 0.0);
		lines.skip(4.0);
		kit.text(lines.take(24.0), &row.name, look::strong());
		let ink = if row.trouble {
			theme::danger_ink()
		} else {
			theme::ink_muted()
		};
		kit.text(lines.take(20.0), &row.about, look::note().color(ink));
		if row.remove.is_some() {
			let button = Rect::from_xywh(end.left, rect.top + 10.0, end.width(), 32.0);
			kit.button(button, "Remove", Style::Danger, Hit::Remove(place));
		}
	}

	/// What the last pack installed or removed said.
	fn draw_told(&self, kit: &Ui<Hit>, line: Rect) {
		if let Some((said, wrong)) = &self.told {
			let ink = if *wrong {
				theme::danger_ink()
			} else {
				theme::ink()
			};
			kit.text(line, said, look::body().color(ink).center());
		}
	}

	// ==================
	// MARK: The games
	// ==================

	/// The arrows go to the game at `place`, which is brought into view.
	fn key_to(&mut self, place: usize) {
		self.keyed = Some(place);
		if let Some(panel) = self.panels().get(place) {
			let (top, bottom) = (panel.top - GAP, panel.bottom + GAP);
			self.input.reveal(&Hit::List, top, bottom);
		}
	}

	/// The About page: what the program is built from in a panel, Copy and Close under it.
	fn draw_about(&self, kit: &Ui<Hit>) {
		let sections = crate::about::sections();
		let width = (self.width - 2.0 * MARGIN).min(ABOUT_W);
		let foot = GAP + theme::BUTTON_H;
		let deep = crate::about::page_height(&sections, 0, "");
		let deep = deep.min(self.height - 2.0 * MARGIN - foot);
		let top = (self.height - deep - foot) / 2.0;
		let panel = Rect::from_xywh((self.width - width) / 2.0, top, width, deep);
		crate::about::page(kit, panel, &sections, Hit::Rows, &[], "");
		let row = Rect::from_xywh(panel.left, panel.bottom + GAP, width, theme::BUTTON_H);
		let [copy, close] = cols!(row, GAP; FILL, FILL);
		let label = self.copied.unwrap_or("Copy");
		kit.button(copy, label, Style::Normal, Hit::Copy);
		kit.button(close, "Close", Style::Normal, Hit::Page(Page::Games));
	}

	fn shape(&self) -> Shape {
		let look = theme::current().name;
		let size = (self.width.to_bits(), self.height.to_bits());
		(size.0, size.1, look, self.games.len())
	}

	/// Each game's panel, kept until the canvas's size changes or a game comes.
	fn panels(&self) -> Rc<Vec<Rect>> {
		self.boxes
			.get(self.shape(), || Rc::new(self.place_panels()))
	}

	/// Each game's panel: rows as even as they can be, or a column where the window is
	/// narrow. In the middle of the window, or from its top where they are taller (they
	/// scroll).
	fn place_panels(&self) -> Vec<Rect> {
		let count = self.games.len();
		let (width, most) = if is_compact(self.width) {
			((self.width - 2.0 * MARGIN).min(PANEL_W), 1)
		} else {
			let room = self.width - 2.0 * 16.0 + GAP;
			(PANEL_W, (room / (PANEL_W + GAP)) as usize)
		};
		let rows = count.div_ceil(most.max(1)).max(1);
		let across = count.div_ceil(rows).max(1);
		let deep = rows as f32 * (PANEL_H + GAP) - GAP;
		let top = ((self.height - HEAD_H - deep - FOOT_H) / 2.0).max(0.0) + HEAD_H;
		(0..count)
			.map(|index| {
				let (row, column) = (index / across, index % across);
				let here = across.min(count - row * across) as f32;
				let left = (self.width - here * (PANEL_W.min(width) + GAP) + GAP) / 2.0;
				Rect::from_xywh(
					left + column as f32 * (width + GAP),
					top + row as f32 * (PANEL_H + GAP),
					width,
					PANEL_H,
				)
			})
			.collect()
	}

	/// The name, the games and what is said under them.
	fn draw_games(&self, kit: &Ui<Hit>, canvas: &Canvas, panels: &[Rect]) {
		let top = panels.first().map_or(self.height / 2.0, |panel| panel.top);
		let words = Rect::from_xywh(0.0, top - HEAD_H, self.width, 90.0);
		self.heading.draw(canvas, words, self.shape(), |canvas| {
			self.text.draw(
				canvas,
				"AxTable",
				Rect::from_xywh(0.0, top - HEAD_H, self.width, 56.0),
				Look::new(theme::TEXT_HERO, theme::ink()).display().center(),
			);
			self.text.draw(
				canvas,
				if panels.is_empty() {
					"No game is here yet: each needs its base pack"
				} else {
					"Choose a game"
				},
				Rect::from_xywh(0.0, top - 84.0, self.width, 24.0),
				Look::new(theme::TEXT_LEAD, theme::ink_muted()).center(),
			);
		});
		for (index, ((game, _), rect)) in self.games.iter().zip(panels).enumerate() {
			let rect = *rect;
			if !kit.visible(rect) {
				// Not drawn, still where the keyboard finds it.
				kit.spot(rect, Hit::Game(index));
				continue;
			}
			ui::panel(canvas, rect, true);
			if self.picked.is_none() {
				let shape = rounded(rect, theme::RADIUS_PANEL);
				let lit = kit.spot(rect, Hit::Game(index)).hover || self.keyed == Some(index);
				ui::act_ring(canvas, shape, lit);
			}
			let inner = rect.with_inset((22.0, 0.0));
			self.text.draw(
				canvas,
				game.name,
				Rect::from_xywh(inner.left, rect.top + 28.0, inner.width(), 40.0),
				Look::new(theme::TEXT_DISPLAY, theme::ink()).display(),
			);
			let line = Rect::from_xywh(inner.left, rect.top + 84.0, inner.width(), 48.0);
			let set = Set::new(theme::TEXT_BODY, theme::ink_muted());
			self.text.wrap(canvas, game.line, line, &set.lines(2));
		}
		let bottom = panels
			.last()
			.map_or(self.height / 2.0, |panel| panel.bottom);
		let note = Rect::from_xywh(MARGIN, bottom + 30.0, self.width - 2.0 * MARGIN, 24.0);
		if let Some(index) = self.picked {
			self.text.draw(
				canvas,
				&format!("Opening {}…", self.games[index].0.name),
				note,
				Look::new(theme::TEXT_LEAD, theme::ink()).center(),
			);
			self.said.set(true);
		} else if let Some(error) = &self.error {
			self.text.draw(
				canvas,
				error,
				note,
				Look::new(theme::TEXT_BODY, theme::danger_ink()).center(),
			);
		} else {
			self.draw_told(kit, note);
		}
	}

	/// The version of each game's rules in this program, and of the kernel under them all: as many
	/// on a line as the window holds.
	fn versions(&self) -> Vec<String> {
		let mut each: Vec<String> = (crate::games::entries().iter())
			.map(|entry| {
				let without = if packs::offered(*entry) {
					""
				} else {
					" (no pack)"
				};
				format!("{} v{}{without}", entry.game().name, entry.kernel().1)
			})
			.collect();
		each.push(format!("AxKernel v{}", arbiter_x_kernel::version_info().1));
		let most = if is_compact(self.width) { 1 } else { 4 };
		each.chunks(most).map(|line| line.join("  ·  ")).collect()
	}

	/// Where these lines start: at the window's bottom, or under panels that reach it.
	fn versions_top(&self, panels: &[Rect]) -> f32 {
		let under = panels.last().map_or(0.0, |panel| panel.bottom) + FOOT_H;
		let deep = self.versions.len() as f32 * VERSION_H + 16.0;
		under.max(self.height - deep)
	}

	/// The ways to the other pages, at the top right.
	fn draw_ways(&self, kit: &Ui<Hit>) {
		let needy = (crate::games::entries().iter()).any(|entry| entry.needs().is_some());
		let mut ways = vec![("About", 84.0, Hit::Page(Page::About))];
		if needy && !cfg!(target_arch = "wasm32") {
			ways.push(("Packs", 84.0, Hit::Page(Page::Packs)));
		}
		if needy && packs::INSTALLS {
			ways.push(("Install a pack", INSTALL_W, Hit::Install));
		}
		let mut right = self.width - MARGIN;
		for (label, width, hit) in ways {
			let chip = Rect::from_xywh(right - width, MARGIN, width, 30.0);
			kit.chip(chip, label, false, None, hit);
			right = chip.left - 10.0;
		}
	}
}

impl Client for Chooser {
	fn quit(&self) -> bool {
		self.quit
	}

	fn close(&mut self) {
		self.quit = true;
	}

	fn fullscreen(&self) -> bool {
		self.fullscreen
	}

	fn toggle_fullscreen(&mut self) {
		self.fullscreen = !self.fullscreen;
		self.switched = true;
	}

	fn canvas(&self) -> design::Canvas {
		design::pages(1.0)
	}

	fn set_size(&mut self, width: f32, height: f32) {
		if (width, height) != (self.width, self.height) {
			self.width = width;
			self.height = height;
			self.versions = self.versions();
			self.frame = Rect::from_wh(width, height);
			self.text.forget_layers();
		}
	}

	fn set_frame(&mut self, frame: Rect, _safe: (f32, f32)) {
		self.frame = frame;
	}

	fn next(&mut self) -> Option<Box<dyn Client>> {
		let index = self.picked.filter(|_| self.said.get())?;
		self.picked = None;
		match (self.games[index].1)() {
			Ok(mut client) => {
				crate::games::hand_over(client.as_mut());
				// The window stays full screen, or as the player just switched it.
				if (self.fullscreen || self.switched) && client.fullscreen() != self.fullscreen {
					client.toggle_fullscreen();
				}
				Some(client)
			}
			Err(error) => {
				crate::note(&format!("{}: {error}", self.games[index].0.name));
				self.error = Some(format!("{}: {error}", self.games[index].0.name));
				None
			}
		}
	}

	fn tick(&mut self) -> bool {
		#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
		{
			let files = packs::picked::take();
			if !files.is_empty() {
				self.install(files);
				return true;
			}
		}
		self.input.tick() | self.picked.is_some()
	}

	fn files_opened(&mut self, paths: Vec<PathBuf>) {
		self.install(paths);
	}

	fn draw(&self, canvas: &Canvas) {
		self.input.begin();
		let kit = Ui::new(canvas, &self.text, &self.input, self.frame);
		ui::background(&self.text, canvas, self.frame);
		match self.page {
			Page::Games => {}
			Page::About => {
				self.draw_about(&kit);
				kit.finish();
				return;
			}
			Page::Packs => {
				self.draw_packs(&kit);
				kit.finish();
				return;
			}
		}
		let panels = self.panels();
		let foot = self.versions_top(&panels);
		let deep = foot + self.versions.len() as f32 * VERSION_H + 16.0;
		let view = Rect::from_wh(self.width, self.height);
		kit.scroll(Hit::List, view, deep, |_| {
			self.draw_games(&kit, canvas, &panels);
			let area = Rect::from_xywh(MARGIN, foot, self.width - 2.0 * MARGIN, deep - foot);
			let mut lines = Cut::column(area, 0.0);
			for line in &self.versions {
				let look = look::note().color(theme::ink_muted()).center();
				kit.text(lines.take(VERSION_H), line, look);
			}
		});
		if self.picked.is_none() {
			self.draw_ways(&kit);
		}
	}

	fn animating(&self) -> bool {
		self.picked.is_some() || self.input.animating()
	}

	fn ambient_only(&self) -> bool {
		false
	}

	fn at_home(&self) -> bool {
		self.page == Page::Games
	}

	fn release_memory(&mut self) {
		self.text.forget_layers();
	}

	fn set_resizing(&mut self, on: bool) {
		self.text.set_passing(on);
	}

	fn mouse_moved(&mut self) {
		self.input.touch = false;
	}

	fn pointer_moved(&mut self, x: f32, y: f32) -> bool {
		let changed = self.input.moved(Point::new(x, y));
		if changed {
			self.keyed = None;
		}
		changed
	}

	fn pointer_gone(&mut self) {
		self.input.gone();
	}

	fn pointer_canceled(&mut self) {
		self.input.cancel_press();
		self.input.gone();
	}

	fn touched(&mut self, x: f32, y: f32) {
		self.input.touch = true;
		self.input.press(Point::new(x, y));
	}

	fn pressed(&mut self, x: f32, y: f32) {
		self.input.press(Point::new(x, y));
	}

	fn released(&mut self, x: f32, y: f32) {
		if let Some(hit) = self.input.release(Point::new(x, y)) {
			self.act(hit);
		}
	}

	fn wheel(&mut self, x: f32, y: f32, delta: f32) {
		self.input.wheel(Point::new(x, y), delta);
	}

	fn escape(&mut self) {
		if self.removing.take().is_none() && self.page != Page::Games {
			self.go(Page::Games);
		}
	}

	fn key(&mut self, key: Key) -> bool {
		let count = self.games.len();
		if self.page != Page::Games || count == 0 {
			return false;
		}
		let hover = match self.input.hover() {
			Some(Hit::Game(index)) => Some(*index),
			_ => None,
		};
		let lit = self.keyed.or(hover);
		let at = lit.unwrap_or(0);
		match key {
			Key::Confirm => self.pick(at),
			Key::Left => self.key_to((at + count - 1) % count),
			Key::Right => self.key_to(if lit.is_some() { (at + 1) % count } else { 0 }),
			_ => return false,
		}
		true
	}

	/// Kept for the game chosen (`games::told`).
	fn add_art(&mut self, _bytes: Vec<u8>) -> Result<usize, String> {
		Ok(0)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn what_only_a_size_changes_is_made_once_a_size() {
		let mut chooser = Chooser::new(Vec::new());
		// A page follows the window: a larger one gives it more canvas, not a larger picture.
		let small = crate::shot_png(&mut chooser, 1280, 720, (0.0, 0.0));
		assert_eq!((chooser.width, chooser.height), (1280.0, 720.0));
		crate::shot_drawn(&mut chooser, 1280, 720, (0.0, 0.0));
		assert_eq!((chooser.boxes.made(), chooser.heading.drawn()), (1, 1));
		let large = crate::shot_png(&mut chooser, 1920, 1080, (0.0, 0.0));
		assert_eq!((chooser.width, chooser.height), (1920.0, 1080.0));
		assert_eq!((chooser.boxes.made(), chooser.heading.drawn()), (2, 2));
		assert!(small.len() > 1000 && large.len() > 1000);
	}

	fn choices(count: usize) -> Choices {
		static GAME: crate::games::Game = crate::games::Game {
			id: "game",
			name: "Game",
			line: "A line that says what it is, long enough to need a second one here.",
		};
		let closed = || Err("closed".to_string());
		(0..count)
			.map(|_| (&GAME, Box::new(closed) as crate::games::Open))
			.collect()
	}

	/// Every game is in the window or a scroll away, never past its sides, and no two of them
	/// share a place.
	#[test]
	fn any_number_of_games_fits_every_window() {
		for count in 1..=7 {
			for (width, height) in [(1280, 900), (1280, 560), (2400, 900), (400, 800)] {
				let mut chooser = Chooser::new(choices(count));
				crate::shot_drawn(&mut chooser, width, height, (0.0, 0.0));
				let panels = chooser.panels();
				assert_eq!(panels.len(), count);
				for (place, panel) in panels.iter().enumerate() {
					assert!(panel.left >= 16.0 && panel.right <= chooser.width - 16.0);
					let others = &panels[place + 1..];
					assert!(!others.iter().any(|other| panel.intersects(other)));
				}
				for _ in 0..count {
					chooser.key(Key::Right);
				}
				while chooser.input.animating() {
					chooser.tick();
				}
				crate::shot_drawn(&mut chooser, width, height, (0.0, 0.0));
				let last = chooser
					.input
					.rect_of(&Hit::Game(count - 1))
					.expect("in view");
				assert!(
					last.height() >= PANEL_H - 1.0,
					"{count} at {width}: {last:?}"
				);
			}
		}
	}

	#[test]
	fn the_words_are_drawn_again_in_another_look() {
		static OTHER: theme::Theme = theme::Theme {
			name: "Other",
			..theme::MIDNIGHT_GOLD
		};
		let mut chooser = Chooser::new(choices(2));
		crate::shot_drawn(&mut chooser, 1280, 720, (0.0, 0.0));
		theme::set(&OTHER);
		crate::shot_drawn(&mut chooser, 1280, 720, (0.0, 0.0));
		theme::set(&theme::MIDNIGHT_GOLD);
		assert_eq!(chooser.heading.drawn(), 2);
	}

	#[test]
	fn a_browsers_back_closes_the_about_page_before_it_leaves() {
		let mut chooser = Chooser::new(choices(2));
		assert!(chooser.at_home());
		chooser.act(Hit::Page(Page::About));
		assert!(!chooser.at_home());
		// Its buttons are in reach whatever its height.
		for (width, height) in [(1280, 900), (1280, 560), (400, 700)] {
			crate::shot_drawn(&mut chooser, width, height, (0.0, 0.0));
			for hit in [Hit::Copy, Hit::Page(Page::Games)] {
				let rect = chooser.input.rect_of(&hit).expect("in the window");
				assert!(rect.bottom <= chooser.height, "{hit:?} at {rect:?}");
			}
		}
		chooser.escape();
		assert!(chooser.at_home());
	}
	/// A player's folder of a test's own, empty.
	fn player(name: &str) -> PathBuf {
		let name = format!("ax-chooser-{name}-{}", std::process::id());
		let folder = std::env::temp_dir().join(name);
		let _ = std::fs::remove_dir_all(&folder);
		std::fs::create_dir_all(&folder).expect("a folder");
		packs::FOLDER.set(Some(folder.clone()));
		folder
	}

	/// A pack's folder, to install.
	fn pack(at: &std::path::Path, (id, kind, game): (&str, &str, &str)) -> PathBuf {
		let folder = at.join(format!("from/{id}"));
		std::fs::create_dir_all(folder.join("cards")).expect("a folder");
		let text = format!(
			"format: 3\nkind: {kind}\nid: {id}\nname: Pack {id}\nversion: 1\nruleset: {game}\n"
		);
		std::fs::write(folder.join("manifest.yaml"), text).expect("written");
		folder
	}

	fn names(chooser: &Chooser) -> Vec<&'static str> {
		chooser.games.iter().map(|(game, _)| game.name).collect()
	}

	/// What the program's first screen offers, as the desktop lists it.
	fn first_screen() -> Chooser {
		let _ = crate::games::desktop(vec!["--game".into(), "packed".into()]);
		Chooser::new(crate::games::again().expect("a list"))
	}

	fn click(chooser: &mut Chooser, hit: Hit) {
		crate::shot_drawn(chooser, 1280, 900, (0.0, 0.0));
		let point = chooser.input.rect_of(&hit).expect("in the window").center();
		chooser.pressed(point.x, point.y);
		chooser.released(point.x, point.y);
	}

	fn said(chooser: &Chooser) -> &str {
		chooser.told.as_ref().map_or("", |(said, _)| said)
	}

	#[test]
	fn a_game_comes_with_its_base_pack_and_goes_with_it() {
		let _alone = crate::sound::tests::alone();
		let folder = player("base");
		let mut chooser = first_screen();
		assert_eq!(names(&chooser), ["Fine", "Broken"], "it lacks its pack");
		// What the program plays each game with is said, also of the one not offered.
		let kernel = arbiter_x_kernel::version_info().1;
		let versions = |packed: &str| {
			format!(
				"Fine v1.2.3  ·  Broken v0.1.0  ·  Packed v2.0.0{packed}  ·  AxKernel v{kernel}"
			)
		};
		assert_eq!(chooser.versions, [versions(" (no pack)")]);

		// An extra without its base: kept and listed, the game still absent.
		let extra = pack(&folder, ("extra", "decks", "packed"));
		chooser.files_opened(vec![extra]);
		assert_eq!(said(&chooser), "Installed: Pack extra 1");
		assert_eq!(names(&chooser), ["Fine", "Broken"]);
		click(&mut chooser, Hit::Page(Page::Packs));
		let row = chooser.rows().next().expect("the extra");
		assert!(row.trouble && row.about.contains("needs the base pack of Packed"));

		// The base pack: the game is there at once, and the extra is of use.
		let base = pack(&folder, ("base", "cards", "packed"));
		chooser.files_opened(vec![base]);
		assert_eq!(names(&chooser), ["Fine", "Broken", "Packed"]);
		assert_eq!(chooser.versions, [versions("")]);
		let rows: Vec<&Row> = chooser.rows().collect();
		assert_eq!(rows.len(), 2);
		assert!(rows[0].about.contains("Required") && !rows[0].trouble);
		assert!(!rows[1].about.contains("Required") && !rows[1].trouble);

		// Removing it is asked first, and says what goes with it.
		click(&mut chooser, Hit::Remove(0));
		let row = chooser.rows().next().expect("the base");
		let (_, warning) = row.remove.as_ref().expect("installed");
		assert!(
			warning.contains("Packed is not offered any more"),
			"{warning}"
		);
		click(&mut chooser, Hit::Keep);
		assert_eq!(chooser.rows().count(), 2, "kept");
		click(&mut chooser, Hit::Remove(0));
		chooser.escape();
		assert!(chooser.removing.is_none() && chooser.page == Page::Packs);
		click(&mut chooser, Hit::Remove(0));
		click(&mut chooser, Hit::Removed);
		assert_eq!(names(&chooser), ["Fine", "Broken"]);
		assert_eq!(chooser.rows().count(), 1);
		chooser.escape();
		assert!(chooser.page == Page::Games);
		std::fs::remove_dir_all(&folder).expect("the test's own folder");
	}

	#[test]
	fn a_pack_beside_the_program_stays_and_an_installed_one_covers_it() {
		let _alone = crate::sound::tests::alone();
		let folder = player("beside");
		let base = pack(&folder, ("base", "cards", "packed"));
		crate::games::tests::BESIDE.set(vec![base.clone()]);
		let mut chooser = first_screen().on_packs();
		assert_eq!(names(&chooser), ["Fine", "Broken", "Packed"]);
		let row = chooser.rows().next().expect("the base");
		assert!(row.remove.is_none() && row.about.contains("Comes with AxTable"));
		chooser.files_opened(vec![base]);
		assert_eq!(chooser.rows().count(), 1, "in the place of the other");
		let row = chooser.rows().next().expect("the base");
		let (_, warning) = row.remove.as_ref().expect("installed");
		assert!(warning.contains("is used again"), "{warning}");
		std::fs::remove_dir_all(&folder).expect("the test's own folder");
	}

	#[test]
	fn a_pack_nobody_here_can_read_is_refused() {
		let _alone = crate::sound::tests::alone();
		let folder = player("refused");
		let mut chooser = first_screen().on_packs();
		let other = pack(&folder, ("other", "cards", "elsewhere"));
		let bad = pack(&folder, ("bad", "cards", "packed"));
		std::fs::write(bad.join("cards/bad.json"), "{}").expect("written");
		for (file, why) in [
			(other, "a game this program does not have"),
			(bad, "cards that do not read"),
			(folder.join("nothing.axpak"), "nothing.axpak"),
		] {
			chooser.files_opened(vec![file]);
			assert!(said(&chooser).starts_with("Not installed"));
			assert!(said(&chooser).contains(why), "{}", said(&chooser));
			assert_eq!(chooser.rows().count(), 0);
		}
		// One that was there for a program with more games: listed, to be removed.
		let theirs = packs::user_packs(&folder).join("theirs");
		std::fs::create_dir_all(theirs.parent().expect("a parent")).expect("a folder");
		std::fs::rename(folder.join("from/other"), theirs).expect("moved");
		chooser.go(Page::Packs);
		assert!(
			chooser
				.rows()
				.all(|row| row.trouble && row.remove.is_some())
		);
		assert_eq!(chooser.rows().count(), 1);
		std::fs::remove_dir_all(&folder).expect("the test's own folder");
	}

	/// A pack that comes while a removal is asked about: the question goes, for its row may be
	/// another pack's now.
	#[test]
	fn a_pack_that_comes_ends_the_question_of_a_removal() {
		let _alone = crate::sound::tests::alone();
		let folder = player("asked");
		let mut chooser = first_screen().on_packs();
		chooser.files_opened(vec![pack(&folder, ("extra", "decks", "packed"))]);
		click(&mut chooser, Hit::Remove(0));
		chooser.files_opened(vec![pack(&folder, ("base", "cards", "packed"))]);
		let first = chooser.rows().next().expect("the base");
		assert!(first.name.contains("base"), "{}", first.name);
		chooser.act(Hit::Removed);
		assert_eq!(chooser.rows().count(), 2, "nothing was removed");
		std::fs::remove_dir_all(&folder).expect("the test's own folder");
	}

	/// With no game at all, the way to install one is on the screen, in any window.
	#[test]
	fn a_screen_without_games_still_installs_a_pack() {
		for (width, height) in [(1280, 900), (400, 700)] {
			let mut chooser = Chooser::new(Vec::new());
			crate::shot_drawn(&mut chooser, width, height, (0.0, 0.0));
			for hit in [Hit::Install, Hit::Page(Page::Packs), Hit::Page(Page::About)] {
				let rect = chooser.input.rect_of(&hit).expect("in the window");
				assert!(rect.left >= 0.0 && rect.right <= chooser.width);
			}
			assert!(!chooser.key(Key::Confirm));
		}
	}
}
