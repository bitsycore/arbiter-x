//! What is around the table and over it: the rails (on a phone, the strips), what is asked, an
//! open discard pile, the log, the history, the pause menu, the end.

use arbiter_x_kernel::PlayerId;
use arbiter_x_kernel_lantern::cards::Tier;
use arbiter_x_kernel_lantern::{Choice, Seat, State};
use arbiter_x_kit::draw::{fill, mix, stroke, with_alpha};
use arbiter_x_kit::layout::split_row;
use arbiter_x_kit::para::Set;
use arbiter_x_kit::text::Look;
use arbiter_x_kit::widgets::Ui;
use arbiter_x_kit::{theme, ui};
use arbiter_x_kit_card::log::{self, Kind, Lit, Mark};
use arbiter_x_kit_card::{history, marks, sheet, shown};
use arbiter_x_play_lantern::Session;
use arbiter_x_play_lantern::words::{self, Line, Weight};
use arbiter_x_table::design::HEIGHT;
use arbiter_x_table::platform::CAN_QUIT;
use skia_safe::{Color, Contains, Point, Rect};

use crate::card::Shown;
use crate::kept::Keep;
use crate::layout::TURN_H;
use crate::pages::Page;
use crate::table::{Button, Hit, Table};
use crate::theme::{CARD_H, CARD_W, GOLD, RAIL_W, side, tall};
use crate::{emblem, hearth};

/// The Shields a player starts with, and the most Energy they have.
const SHIELDS: u8 = 3;
/// A card of an open discard pile.
const OPEN_W: f32 = 110.0;

/// How a line of the log is drawn: the dots of the player `me` are filled, the other one's are
/// rings.
fn log_line(line: &Line, me: PlayerId) -> log::Line<'_> {
	let side = |player: PlayerId| side(player == me);
	let (kind, mark, ink) = match line.weight {
		Weight::Turn(player) => {
			let (color, filled) = (side(player), player == me);
			(Kind::Turn { color, filled }, Mark::None, None)
		}
		Weight::Note => (Kind::Detail, Mark::None, None),
		Weight::Act(player) if player == me => (Kind::Plain, Mark::Dot(side(me)), None),
		Weight::Act(player) => (Kind::Plain, Mark::Ring(side(player)), None),
		Weight::Fight(player) => (Kind::Plain, Mark::Blades(side(player)), None),
		Weight::Lost => (
			Kind::Plain,
			Mark::Cross(theme::damage()),
			Some(theme::ink()),
		),
		Weight::Strong(player) => {
			let color = side(player);
			(Kind::Strong, Mark::Diamond(color), Some(theme::ink()))
		}
		Weight::Won(player) => {
			let color = side(player);
			(Kind::Win, Mark::Diamond(color), Some(color))
		}
		Weight::Back => {
			let ink = theme::ink();
			(Kind::Plain, Mark::Back(ink), Some(ink))
		}
	};
	log::Line {
		text: &line.said.text,
		links: &line.said.links,
		kind,
		mark,
		ink,
	}
}

/// What is asked, in words, and its buttons: the main one last.
struct Asked {
	words: String,
	buttons: Vec<(String, ui::Style, Button)>,
}

impl Table {
	// ==================
	// MARK: The rails
	// ==================

	pub(crate) fn draw_rails(&self, kit: &Ui<Button>, session: &Session) {
		if self.compact() {
			self.draw_strips(kit, session);
			return;
		}
		let state = session.state();
		for (left, edge) in [(0.0, RAIL_W), (self.width - RAIL_W, self.width - RAIL_W)] {
			let rail = Rect::from_xywh(left, 0.0, RAIL_W, HEIGHT);
			kit.canvas
				.draw_rect(rail, &fill(with_alpha(theme::rail(), 0.82)));
			ui::hairline(kit.canvas, (edge, 0.0), (edge, HEIGHT));
		}
		// ============
		//  Left: the other player, the log, the player
		let rail = self.rail(false);
		let (top, foot) = (self.plate(self.them()), self.plate(self.me()));
		self.draw_plate(kit, session, self.them(), top);
		self.draw_plate(kit, session, self.me(), foot);
		let y = top.bottom + 24.0;
		let ink = theme::ink_label();
		(kit.text).label(kit.canvas, "Log", rail.left, y, theme::TEXT_XS, ink);
		let view = Rect::from_ltrb(rail.left, y + 8.0, rail.right + 8.0, foot.top - 12.0);
		self.draw_log(kit, session, view);

		// ============
		//  Right: the turn, the fire, what is asked
		let rail = self.rail(true);
		let head = Rect::from_xywh(rail.left, rail.top, rail.width(), theme::BUTTON_SMALL_H);
		let menu = Rect::from_xywh(head.left, head.top, 72.0, head.height());
		kit.button(menu, "Menu", ui::Style::Ghost, Button::Menu);
		let area = Rect::from_ltrb(menu.right + 14.0, head.top, head.right, head.bottom);
		self.draw_history_buttons(kit, session, area);
		let turn = Rect::from_xywh(rail.left, head.bottom + 14.0, rail.width(), TURN_H);
		self.draw_turn(kit, state, turn);
		let foot = self.draw_asked(
			kit,
			session,
			Rect::from_ltrb(rail.left, turn.bottom + 16.0, rail.right, rail.bottom),
		);
		// The fire at rest, in the room the question leaves.
		let room = Rect::from_ltrb(rail.left, turn.bottom, rail.right, foot);
		let wide = room.width();
		let high = (wide * 0.92).min(room.height() - 40.0);
		if high > 120.0 {
			let fire = Rect::from_xywh(room.left, room.center_y() - high / 2.0, wide, high);
			hearth::draw(kit.canvas, fire, hearth::AT_REST, 6);
		}
	}

	/// The eye that brings back the cards the other player showed, when they were put away.
	fn shows_eye(&self) -> bool {
		(self.reveal.as_ref()).is_some_and(|reveal| !reveal.peek.open())
	}

	fn draw_eye(&self, kit: &Ui<Button>, eye: Rect) {
		kit.button(eye, "", ui::Style::Ghost, Button::Reveal);
		ui::eye_icon(kit.canvas, eye.center(), 18.0, theme::ink(), false);
	}

	/// A phone's strips: the plates, what is asked between the fields, the buttons at the foot.
	fn draw_strips(&self, kit: &Ui<Button>, session: &Session) {
		for player in [self.them(), self.me()] {
			self.draw_plate(kit, session, player, self.plate(player));
		}
		if !session.watched() {
			self.draw_band(kit, session, self.band());
		}
		let foot = self.foot();
		let menu = Rect::from_xywh(foot.left, foot.top, 84.0, foot.height());
		kit.button(menu, "Menu", ui::Style::Ghost, Button::Menu);
		let area = Rect::from_xywh(menu.right + 8.0, foot.top, 150.0, foot.height());
		self.draw_history_buttons(kit, session, area);
		let log = Rect::from_xywh(area.right + 8.0, foot.top, 70.0, foot.height());
		kit.button(log, "Log", ui::Style::Ghost, Button::ShowLog);
		if self.shows_eye() {
			let eye = Rect::from_xywh(foot.right - 50.0, foot.top, 50.0, foot.height());
			self.draw_eye(kit, eye);
		}
	}

	/// A player's plate: who it is, its life, its Shields and its Energy.
	fn draw_plate(&self, kit: &Ui<Button>, session: &Session, player: PlayerId, rect: Rect) {
		let state = session.state();
		let (canvas, text) = (kit.canvas, kit.text);
		let seat = state.seat(player);
		let color = self.side(player);
		let hit = Hit::Plate(player);
		self.hits.add(rect, hit);
		ui::panel(canvas, rect, false);
		if self.is_picked(hit) {
			ui::pick_ring(canvas, arbiter_x_kit::draw::rounded(rect, 10.0));
		}
		let on_turn = state.turn == player && state.over.is_none();
		let inset = if self.compact() { 10.0 } else { 24.0 };
		let bar = Rect::from_xywh(
			rect.left,
			rect.top + inset,
			3.0,
			rect.height() - 2.0 * inset,
		);
		let glow = if on_turn { 1.0 } else { 0.35 };
		canvas.draw_rect(bar, &fill(with_alpha(color, glow)));
		let mine = player == self.me();
		let name = if mine { "You" } else { self.rival() };
		let look = Look::new(theme::TEXT_TITLE, theme::ink()).display();
		let level = (!mine && session.person.is_none()).then(|| session.level().name);
		let life = seat.life.max(0).to_string();
		let left = rect.left + 16.0;
		let chip = |at: Point, word: &str, right: bool| {
			ui::glass_chip(text, canvas, word, at, right, theme::ink_muted(), 0.9)
		};
		if self.compact() {
			let disc = Point::new(rect.left + 32.0, rect.center_y());
			marks::medallion(text, canvas, disc, 20.0, &life);
			let left = rect.left + 62.0;
			let row = Rect::from_xywh(left, rect.top + 3.0, rect.right - 90.0 - left, 26.0);
			let look = Look::new(theme::TEXT_LEAD, theme::ink()).display();
			text.draw(canvas, name, row, look);
			let mut at = Point::new(left + text.look_width(name, look) + 8.0, rect.top + 8.0);
			if let Some(level) = level {
				at.x = chip(at, level, false).right + 6.0;
			}
			if session.first() == player {
				chip(at, "1st", false);
			}
			self.draw_shields(kit, seat, Point::new(left, rect.top + 31.0), 18.0);
			let pips = Rect::from_xywh(left + 78.0, rect.top + 32.0, 150.0, 18.0);
			self.draw_energy(kit, seat, pips);
			let hand = format!("{} in hand", seat.hand.len());
			let place = Rect::from_xywh(rect.right - 92.0, rect.top + 30.0, 82.0, 20.0);
			let look = Look::new(theme::TEXT_HELP, theme::ink_muted()).right();
			text.draw(canvas, &hand, place, look);
			return;
		}
		let row = Rect::from_xywh(left, rect.top + 10.0, rect.width() - 84.0, 30.0);
		text.draw(canvas, name, row, look);
		let disc = Point::new(rect.right - 36.0, rect.top + 38.0);
		marks::medallion(text, canvas, disc, 24.0, &life);
		let under = Rect::from_xywh(disc.x - 30.0, disc.y + 26.0, 60.0, 14.0);
		let small = Look::new(theme::TEXT_XS, theme::ink_muted()).center();
		text.draw(canvas, "Life", under, small);
		let mut at = Point::new(left, rect.top + 44.0);
		if let Some(level) = level {
			at.x = chip(at, level, false).right + 6.0;
		}
		if session.first() == player {
			chip(at, "1st", false);
		}
		self.draw_shields(kit, seat, Point::new(left, rect.top + 68.0), 23.0);
		let line = rect.top + 100.0;
		ui::hairline(canvas, (left, line), (rect.right - 14.0, line));
		let pips = Rect::from_xywh(left, line + 8.0, 126.0, 18.0);
		self.draw_energy(kit, seat, pips);
		let energy = format!("Energy {}/{}", seat.energy, seat.energy_max);
		let under = Rect::from_xywh(left, line + 28.0, 120.0, 14.0);
		let look = Look::new(theme::TEXT_XS, theme::ink_muted());
		text.draw(canvas, &energy, under, look);
		let cell = Rect::from_xywh(rect.right - 66.0, line + 3.0, 56.0, 24.0);
		let look = Look::new(theme::TEXT_HEADING, theme::ink()).bold().center();
		text.draw(canvas, &seat.hand.len().to_string(), cell, look);
		let under = Rect::from_xywh(cell.left, line + 28.0, cell.width(), 14.0);
		text.draw(canvas, "Hand", under, small);
	}

	/// The Shields left, those broken as outlines, and whether one holds this turn.
	fn draw_shields(&self, kit: &Ui<Button>, seat: &Seat, at: Point, size: f32) {
		let steel = Color::from_rgb(196, 170, 118);
		for place in 0..SHIELDS {
			let left = at.x + f32::from(place) * (size + 4.0);
			let rect = Rect::from_xywh(left, at.y, size, size * 1.12);
			let whole = place < seat.shields;
			let color = if whole {
				steel
			} else {
				with_alpha(steel, 0.35)
			};
			emblem::draw_shield(kit.canvas, rect, color, whole);
		}
		if seat.shielded && !self.compact() {
			let left = at.x + f32::from(SHIELDS) * (size + 4.0) + 4.0;
			let at = Point::new(left, at.y + 4.0);
			ui::glass_chip(kit.text, kit.canvas, "Safe", at, false, theme::good(), 0.9);
		}
	}

	/// The Energy a player has, a disc each: spent ones are rings.
	fn draw_energy(&self, kit: &Ui<Button>, seat: &Seat, area: Rect) {
		let radius = area.height() * 0.36;
		for place in 0..seat.energy_max {
			let x = area.left + radius + f32::from(place) * (2.0 * radius + 4.5);
			let at = Point::new(x, area.center_y());
			if place < seat.energy {
				kit.canvas.draw_circle(at, radius, &fill(GOLD));
				let edge = mix(GOLD, Color::BLACK, 0.45);
				kit.canvas.draw_circle(at, radius, &stroke(edge, 1.4));
			} else {
				kit.canvas
					.draw_circle(at, radius, &stroke(with_alpha(GOLD, 0.4), 1.4));
			}
		}
	}

	/// Undo, redo and the list of the choices to go back to.
	fn draw_history_buttons(&self, kit: &Ui<Button>, session: &Session, area: Rect) {
		let (undo, redo) = (session.can_undo(), session.can_redo());
		let buttons = [
			(Button::Undo, undo),
			(Button::Redo, redo),
			(Button::History, undo || redo),
		];
		for ((hit, on), rect) in buttons.into_iter().zip(split_row(area, 3, 6.0)) {
			kit.disable(!on);
			kit.button(rect, "", ui::Style::Ghost, hit.clone());
			kit.disable(false);
			let ink = if on {
				theme::ink()
			} else {
				theme::ink_disabled()
			};
			if hit == Button::History {
				ui::clock_icon(kit.canvas, rect.center(), 16.0, ink);
			} else {
				ui::history_arrow(kit.canvas, rect.center(), 16.0, ink, hit == Button::Redo);
			}
		}
	}

	fn draw_log(&self, kit: &Ui<Button>, session: &Session, view: Rect) {
		let wide = view.width() - 16.0;
		let lines: Vec<log::Line> = (session.log())
			.map(|line| log_line(line, session.me()))
			.collect();
		let heights = self.log_heights.of(kit.text, &lines, wide);
		let small = |rect: Rect, card: &str| {
			if let Some(kind) = self.library.named(card) {
				(self.faces).draw(kit.text, kit.canvas, rect, kind, Shown::default());
			}
		};
		let thumb = log::Thumb {
			ratio: CARD_W / CARD_H,
			draw: &small,
		};
		let open = self.open == Some(crate::table::Open::Log);
		let pointer = self.pointer.filter(|_| open || !self.covered());
		kit.scroll_log(Button::Log, view, heights.iter().sum(), |inner| {
			// A short log stands at the top.
			let mut top = inner.top;
			for (index, (line, high)) in lines.iter().zip(heights).enumerate() {
				let rect = Rect::from_xywh(inner.left, top, wide, high);
				top += high;
				let Some(seen) = kit.on_screen(rect) else {
					continue;
				};
				let pointed = !line.links.is_empty() && pointer.is_some_and(|at| seen.contains(at));
				let lit = if pointed {
					Lit::Pointed
				} else if index + 1 == lines.len() {
					Lit::New
				} else {
					Lit::No
				};
				let name = |name: Rect, card: &str| self.log_name(kit, name, card);
				log::draw(kit.text, kit.canvas, line, rect, lit, &thumb, name);
			}
		});
	}

	/// A card's name in the log: the card is shown while it is pointed at.
	fn log_name(&self, kit: &Ui<Button>, name: Rect, card: &str) {
		if let (Some(shown), Some(kind)) = (kit.on_screen(name), self.library.named(card)) {
			self.readable(shown, kind);
		}
	}

	/// The words of whose turn it is.
	fn whose_turn(&self, state: &State) -> String {
		if state.over.is_some() {
			"Game over".to_string()
		} else if state.turn == self.me() {
			"Your turn".to_string()
		} else {
			format!("{}'s turn", self.rival())
		}
	}

	fn draw_turn(&self, kit: &Ui<Button>, state: &State, rect: Rect) {
		let (canvas, text) = (kit.canvas, kit.text);
		ui::panel(canvas, rect, false);
		let inside = rect.with_inset((16.0, 12.0));
		let (label, y) = (format!("Turn {}", state.number), inside.top + 8.0);
		let ink = theme::ink_label();
		text.label(canvas, &label, inside.left, y, theme::TEXT_XS, ink);
		let title = Rect::from_xywh(inside.left, inside.top + 16.0, inside.width(), 34.0);
		let look = Look::new(theme::TEXT_TITLE, self.side(state.turn)).display();
		text.draw(canvas, &self.whose_turn(state), title, look);
		if self.shows_eye() {
			let eye = Rect::from_xywh(rect.right - 50.0, rect.top + 6.0, 44.0, 28.0);
			self.draw_eye(kit, eye);
		}
	}

	// ==================
	// MARK: What is asked
	// ==================

	fn asks(&self, session: &Session) -> Asked {
		let mut asked = Asked {
			words: self.question.clone(),
			buttons: Vec::new(),
		};
		let mut button = |label: &str, style: ui::Style, hit: Button| {
			asked.buttons.push((label.to_string(), style, hit));
		};
		if self.board {
			button("The result", ui::Style::Primary, Button::Board);
			asked.words.clear();
		} else if session.over() || session.watched() {
			asked.words.clear();
		} else if let Some(choice) = self.picked {
			button("Cancel", ui::Style::Normal, Button::Unpick);
			button("Confirm", ui::Style::Primary, Button::Confirm);
			asked.words = self.said_of(session, choice);
		} else if self.draws() {
			for from in Tier::ALL {
				let draw = Choice::Draw { from };
				if self.legal.contains(&draw) {
					button(from.name(), ui::Style::Primary, Button::Answer(draw));
				}
			}
		} else if self.in_turn() {
			let end = Button::Answer(Choice::EndTurn);
			if self.ending {
				button("End turn: press again", ui::Style::Danger, end);
				asked.words = "You can still do something".into();
			} else {
				button("End turn", ui::Style::Primary, end);
				asked.words.clear();
			}
		}
		asked
	}

	/// The rail's foot: what is asked, over its buttons. Returns where it begins.
	fn draw_asked(&self, kit: &Ui<Button>, session: &Session, area: Rect) -> f32 {
		let Asked { words, buttons } = self.asks(session);
		let high = theme::BUTTON_PRIMARY_H;
		let mut foot = area.bottom;
		let answers = !buttons.is_empty();
		for (label, style, hit) in buttons.into_iter().rev() {
			let rect = Rect::from_ltrb(area.left, foot - high, area.right, foot);
			kit.button(rect, &label, style, hit);
			foot = rect.top - 10.0;
		}
		if words.is_empty() {
			return foot;
		}
		let ink = if answers {
			theme::ink()
		} else {
			theme::ink_muted()
		};
		let set = Set::new(theme::TEXT_LEAD, ink).lines(4);
		let tall = kit.text.wrapped(&words, area.width(), &set).height();
		let room = Rect::from_ltrb(area.left, foot - 2.0 - tall, area.right, foot - 2.0);
		kit.wrap(room, &words, &set);
		if answers {
			let mark = Rect::from_xywh(room.left, room.top - 12.0, 34.0, 3.0);
			kit.canvas.draw_rect(mark, &fill(theme::accent()));
		}
		room.top - 14.0
	}

	/// What is asked, on a phone: a row between the fields.
	fn draw_band(&self, kit: &Ui<Button>, session: &Session, band: Rect) {
		let Asked { words, buttons } = self.asks(session);
		let state = session.state();
		let high = 46.0;
		let top = band.center_y() - high / 2.0;
		let mut right = band.right;
		for (label, style, hit) in buttons.into_iter().rev() {
			let label = if self.ending { "Press again" } else { &label };
			let look = Look::new(theme::TEXT_BODY, theme::ink()).bold();
			let wide = (kit.text.look_width(label, look) + 36.0).max(96.0);
			kit.button(
				Rect::from_xywh(right - wide, top, wide, high),
				label,
				style,
				hit,
			);
			right -= wide + 8.0;
		}
		let room = Rect::from_ltrb(band.left + 6.0, band.top, right - 4.0, band.bottom);
		let line = format!("Turn {} · {}", state.number, self.whose_turn(state));
		let look = Look::new(theme::TEXT_HELP, self.side(state.turn));
		if words.is_empty() || words == self.whose_turn(state) {
			kit.text(room, &line, look);
			return;
		}
		let set = Set::new(theme::TEXT_BODY, theme::ink()).lines(2);
		let tall = kit.text.wrapped(&words, room.width(), &set).height();
		let top = room.center_y() - (tall + 18.0) / 2.0;
		kit.text(
			Rect::from_xywh(room.left, top, room.width(), 16.0),
			&line,
			look,
		);
		let under = Rect::from_ltrb(room.left, top + 18.0, room.right, top + 18.0 + tall);
		kit.wrap(under, &words, &set);
	}

	// ==================
	// MARK: Over everything
	// ==================

	/// A discard pile open to be read.
	pub(crate) fn draw_discard(&self, kit: &Ui<Button>, seat: &Seat, player: PlayerId) {
		self.hits.clear();
		self.read.replace(None);
		let wide = (self.width - if self.compact() { 16.0 } else { 560.0 }).min(900.0);
		// As tall as its cards need, at the pile's own size.
		let across = ((wide / (OPEN_W + 8.0)) as usize).max(1);
		let rows = seat.discard.len().div_ceil(across).max(1);
		let high = (110.0 + rows as f32 * (tall(OPEN_W) + 8.0)).min(HEIGHT - 100.0);
		let top = (HEIGHT - high) / 2.0;
		let panel = Rect::from_xywh((self.width - wide) / 2.0, top, wide, high);
		kit.sheet(panel, Some(Button::Close));
		let title = if player == self.me() {
			"Your discard pile".to_string()
		} else {
			format!("{}'s discard pile", self.rival())
		};
		let opened = shown::opened(panel, &[("Cards", seat.discard.len())], CARD_W / CARD_H);
		opened.draw(kit.text, kit.canvas, &title);
		for (_, _, places) in &opened.sections {
			// The last one there is the first one shown.
			for (held, rect) in seat.discard.iter().rev().zip(places) {
				let hover = self.pointer.is_some_and(|point| rect.contains(point));
				let look = Shown {
					hover,
					..Shown::default()
				};
				(self.faces).draw(kit.text, kit.canvas, *rect, held.kind, look);
				self.readable(*rect, held.kind);
			}
		}
		kit.close(opened.close, Button::Close);
	}

	/// The log over the table, on a phone.
	pub(crate) fn draw_log_sheet(&self, kit: &Ui<Button>, session: &Session) {
		self.hits.clear();
		self.read.replace(None);
		let panel = Rect::from_ltrb(8.0, 90.0, self.width - 8.0, HEIGHT - 90.0);
		kit.sheet(panel, Some(Button::Close));
		let title = Rect::from_xywh(panel.left + 20.0, panel.top + 12.0, 200.0, 34.0);
		let look = Look::new(theme::TEXT_TITLE, theme::ink()).display();
		kit.text(title, "Log", look);
		let view = Rect::from_ltrb(
			panel.left + 20.0,
			title.bottom + 10.0,
			panel.right - 12.0,
			panel.bottom - 16.0,
		);
		self.draw_log(kit, session, view);
		let close = Rect::from_xywh(panel.right - 48.0, panel.top + 10.0, 36.0, 36.0);
		kit.close(close, Button::Close);
	}

	/// The choices to go back to, over the table.
	pub(crate) fn draw_history(&self, kit: &Ui<Button>, session: &Session) {
		self.hits.clear();
		self.read.replace(None);
		let made = session.steps();
		let steps = made.iter().map(|step| history::Step {
			label: step.label.clone(),
			mine: step.mine,
			undone: step.undone,
			turn: step.turn,
			live: step.mine,
			marked: false,
		});
		let steps: Vec<history::Step> = steps.collect();
		let state = session.state();
		let laid = history::lay(self.center(), &steps, state.number);
		let asks = format!("Pick a choice of yours: {} must agree.", self.rival());
		let sub = if session.remote() {
			asks.as_str()
		} else {
			"Pick a choice of yours to go back to before it."
		};
		laid.head(kit, "Undo", (sub, theme::ink_muted()), Some(Button::Close));
		// Tab comes to it before the list's rows.
		kit.button(laid.foot, "Close", ui::Style::Ghost, Button::Close);
		let name = |number: u32, whose: PlayerId| {
			if whose == session.me() {
				format!("Turn {number} · yours")
			} else {
				format!("Turn {number} · {}", words::whose(session, whose))
			}
		};
		let turn = |number: u32| {
			let of = made.iter().find(|step| step.turn == number);
			name(number, of.map_or(state.turn, |step| step.whose))
		};
		let words = history::Words {
			now: &format!("Now · {}", name(state.number, state.turn)),
			turn: &turn,
			empty: "Nothing to undo yet.",
		};
		let label = |words: &str, place: Rect, look: Look| kit.text(place, words, look);
		laid.draw(kit, Button::Steps, &steps, &words, Button::Step, label);
	}

	/// The buttons of the pause menu, top to bottom.
	fn pause_buttons(&self, session: &Session) -> Vec<(Button, &'static str, ui::Style)> {
		let concede = if self.conceding {
			"Concede: press again"
		} else {
			"Concede"
		};
		let mut buttons = vec![(Button::Resume, "Resume", ui::Style::Primary)];
		if session.watched() {
			let leave = Button::Kept(Keep::Leave);
			buttons.push((leave, "Leave this game", ui::Style::Normal));
		} else {
			// Of a game whose other player is gone for good, only leaving is left.
			let on = !session.remote() || session.linked();
			if on {
				buttons.push((Button::History, "Undo…", ui::Style::Normal));
			}
			if self.can_save() && !session.linked() {
				let save = Button::Kept(Keep::Save);
				buttons.push((save, "Save game", ui::Style::Normal));
			}
			if on {
				buttons.push((Button::Concede, concede, ui::Style::Danger));
			}
			if !session.linked() {
				buttons.push((Button::Leave, "New game", ui::Style::Normal));
			}
		}
		let page = |page: Page, label| (Button::Page(page), label, ui::Style::Normal);
		buttons.push(page(Page::Cards, "Cards"));
		buttons.push(page(Page::Settings, "Settings"));
		buttons.push(page(Page::Report, "Report a bug"));
		if CAN_QUIT {
			buttons.push((Button::Quit, "Quit", ui::Style::Ghost));
		}
		buttons
	}

	pub(crate) fn draw_pause(&self, kit: &Ui<Button>, session: &Session) {
		self.hits.clear();
		self.read.replace(None);
		let buttons = self.pause_buttons(session);
		let sheet = sheet::pause(Rect::from_wh(self.width, HEIGHT), buttons.len());
		sheet.draw(kit, "Paused", theme::ink(), Some(Button::Resume));
		kit.on_keys(Some(Button::Resume), None);
		for ((hit, label, style), rect) in buttons.into_iter().zip(&sheet.buttons) {
			kit.disable(hit == Button::History && !session.can_undo() && !session.can_redo());
			kit.button(*rect, label, style, hit);
			kit.disable(false);
		}
		sheet.note(kit, "Esc resumes");
	}

	pub(crate) fn draw_over(&self, kit: &Ui<Button>, session: &Session, winner: PlayerId) {
		// Nothing under the dim answers the pointer.
		self.hits.clear();
		self.read.replace(None);
		let mut buttons = if session.person.is_some() {
			vec![(Button::Leave, "New game", ui::Style::Primary)]
		} else {
			vec![
				(Button::Play, "Play again", ui::Style::Primary),
				(Button::Leave, "New game", ui::Style::Normal),
			]
		};
		if self.games.shown.is_some() {
			let numbers = Button::Kept(Keep::Last);
			buttons.push((numbers, "Statistics", ui::Style::Normal));
		}
		buttons.push((Button::Board, "See the table", ui::Style::Normal));
		if CAN_QUIT {
			buttons.push((Button::Quit, "Quit", ui::Style::Ghost));
		}
		let sheet = sheet::end(Rect::from_wh(self.width, HEIGHT), 56.0, buttons.len());
		let won = winner == self.me();
		let title = if won {
			"You win".to_string()
		} else {
			format!("{} wins", self.rival())
		};
		sheet.draw(kit, &title, self.side(winner), Some(Button::Board));
		// The log's last line says why.
		let won = |line: &&Line| matches!(line.weight, Weight::Won(_));
		let line = session.log().filter(won).last();
		let why = line.and_then(|line| line.said.text.split_once(": "));
		let why = why.map_or_else(String::new, |(_, why)| arbiter_x_play::words::sentence(why));
		let look = Look::new(theme::TEXT_LEAD, theme::ink_muted());
		sheet.line(kit, 0, &why, look);
		for ((hit, label, style), rect) in buttons.into_iter().zip(&sheet.buttons) {
			kit.button(*rect, label, style, hit);
		}
	}
}
