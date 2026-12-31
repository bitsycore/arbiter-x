//! The Cards tab, in a build with the `cards` feature: what the card layer
//! (`arbiter-x-kit-card`) marks a table with, and its effects played on a small table of
//! plain cards, as a game plays them from its events.

use std::cell::Cell;
use std::time::Duration;

use arbiter_x_kit::draw::{fill, rounded, stroke};
use arbiter_x_kit::layout::{Anchor, Area, Cut, Flow, centered_row};
use arbiter_x_kit::para::Set;
use arbiter_x_kit::rows;
use arbiter_x_kit::text::{Look, Text};
use arbiter_x_kit::theme::{self, look};
use arbiter_x_kit::ui::{self, Style};
use arbiter_x_kit::widgets::Ui;
use arbiter_x_kit_card::fx::{Effect, Effects};
use arbiter_x_kit_card::marks::{self, AskIcon};
use arbiter_x_kit_card::{sizes, theme as table};
use skia_safe::{Canvas, Point, Rect};

use super::{Gallery, Pick, named};

/// The tab's place among the pages.
pub(super) const PAGE: usize = 7;

const ASKS: [AskIcon; 10] = [
	AskIcon::Swords,
	AskIcon::Bolt,
	AskIcon::Play,
	AskIcon::Target,
	AskIcon::Place,
	AskIcon::Discard,
	AskIcon::Take,
	AskIcon::Choice,
	AskIcon::Pay,
	AskIcon::Damage,
];
/// The effects, by their buttons.
const PLAYS: [&str; 6] = ["Damage", "Kill", "Fly", "Aim", "Stamp", "Gain"];
/// The table's cards: each one's face is its letter.
const LETTERS: [&str; 4] = ["A", "B", "C", "D"];
const POINTS: u32 = 5;
const TO_WIN: u32 = 8;
/// The small table's rows: the plate, the pile and the place, their names under them (past
/// where an effect's ring reaches), then the tray.
const TOP_H: f32 = 96.0;
const NAMES_H: f32 = 44.0;
const TRAY_H: f32 = sizes::CARD_SMALL_H + 2.0 * sizes::TRAY_PAD;

/// The tab's state: the effects playing, and where the table was drawn last (an effect is
/// added where its card is).
#[derive(Default)]
pub(super) struct Cards {
	effects: Effects<usize>,
	stage: Cell<Rect>,
}

/// Where the small table's things are.
struct Spots {
	/// A player's plate: where a gain lands.
	plate: Rect,
	/// The pile a card flies from.
	pile: Rect,
	/// A place a word is stamped across.
	mat: Rect,
	tray: Rect,
	cards: [Rect; 4],
}

fn spots(stage: Rect) -> Spots {
	let [top, _, tray] = rows!(stage, 0.0; TOP_H, NAMES_H, TRAY_H);
	let pile = (sizes::CARD_SMALL_W * 0.7, sizes::CARD_SMALL_H * 0.7);
	let mut cards = centered_row(
		tray.center_x(),
		tray.top + sizes::TRAY_PAD,
		LETTERS.len(),
		(sizes::CARD_SMALL_W, sizes::CARD_SMALL_H),
		sizes::CARD_GAP,
	);
	Spots {
		plate: top.place((170.0, 52.0), Anchor::Start, Anchor::End),
		pile: top.place(pile, Anchor::Middle, Anchor::End),
		mat: top.place((170.0, pile.1), Anchor::End, Anchor::End),
		tray,
		cards: std::array::from_fn(|_| cards.next().unwrap_or_default()),
	}
}

/// A plain card: a raised body with its letter.
fn face(canvas: &Canvas, text: &Text, rect: Rect, letter: &str) {
	let radius = sizes::RADIUS_CARD_SMALL * rect.width() / sizes::CARD_SMALL_W;
	ui::raised(canvas, rect, radius, theme::card_body());
	canvas.draw_rrect(
		rounded(rect, radius),
		&stroke(theme::line_button(), sizes::CARD_EDGE_W),
	);
	text.draw(
		canvas,
		letter,
		rect,
		Look::new(rect.height() * 0.36, theme::ink_card())
			.display()
			.center(),
	);
}

impl Cards {
	/// Plays effect `index` of `PLAYS` on the table as it was drawn last.
	pub(super) fn play(&mut self, index: usize) {
		let spots = spots(self.stage.get());
		let cards = spots.cards;
		match index {
			0 => self.effects.add(Effect::Damage(3), cards[1]),
			1 => self.effects.add(Effect::Kill(2), cards[2]),
			2 => self.effects.add(Effect::Fly(spots.pile, 3), cards[3]),
			3 => {
				let from = Point::new(spots.plate.center_x(), spots.plate.bottom);
				self.effects.add(Effect::Aim(from), cards[0]);
			}
			4 => self.effects.stamp("Fight", spots.mat),
			_ => self.effects.add(
				Effect::Gain(1, "point", Some(cards[1].center())),
				spots.plate,
			),
		}
	}

	/// Every effect playing at once, each far enough along to show what it is: the slow ones
	/// (the gain's pill, the arrow's ring) start first.
	pub(super) fn pose(&mut self) {
		self.effects.clear();
		self.play(5);
		self.play(3);
		self.effects.age(Duration::from_millis(420));
		for index in [0, 1, 2, 4] {
			self.play(index);
		}
		self.effects.age(Duration::from_millis(240));
	}

	pub(super) fn tick(&mut self) {
		self.effects.prune();
	}

	pub(super) fn playing(&self) -> bool {
		self.effects.playing()
	}

	/// Whether card `index` is dying or still flying to its place: the effect draws it then.
	fn away(&self, index: usize) -> bool {
		self.effects.iter().any(|playing| {
			!playing.span.done()
				&& matches!(&playing.effect, Effect::Kill(card) | Effect::Fly(_, card) if *card == index)
		})
	}
}

impl Gallery {
	/// The marks, each beside its name.
	pub(super) fn marks(&self, ui: &Ui<Pick>, area: Rect) {
		let [dice, medallions, swords, asks, track, chip] = rows!(
			area, theme::GAP_M;
			48.0, 56.0, 44.0, 78.0, 30.0, 30.0
		);
		let canvas = ui.canvas;

		let row = named(ui, dice, "die");
		for face in 1..=6u8 {
			let at = f32::from(face - 1);
			marks::die(
				canvas,
				Point::new(row.left + 22.0 + at * 52.0, row.center_y()),
				36.0,
				face,
				if face % 2 == 0 {
					theme::frame_deep()
				} else {
					theme::damage()
				},
				at * 7.0 - 14.0,
			);
		}

		let row = named(ui, medallions, "medallion");
		for (at, number) in ["0", "7", "12"].into_iter().enumerate() {
			marks::medallion(
				ui.text,
				canvas,
				Point::new(row.left + 26.0 + at as f32 * 66.0, row.center_y()),
				24.0,
				number,
			);
		}

		let row = named(ui, swords, "crossed_swords");
		for (at, ink) in [theme::ink(), theme::accent()].into_iter().enumerate() {
			marks::crossed_swords(
				canvas,
				Point::new(row.left + 22.0 + at as f32 * 56.0, row.center_y()),
				40.0,
				ink,
				theme::panel(),
			);
		}

		// One badge for each kind of ask, in the order of `AskIcon`.
		let row = named(ui, asks.top_strip(36.0), "ask_badge");
		let mut flow = Flow::new(
			Rect::from_ltrb(row.left, asks.top, row.right, asks.bottom),
			36.0,
			(theme::GAP_S, 6.0),
		);
		for icon in ASKS {
			let cell = flow.take(36.0);
			marks::ask_badge(canvas, icon, cell.center(), 16.0);
		}

		let row = named(ui, track, "points_track");
		marks::points_track(canvas, row.left, row.center_y(), POINTS, TO_WIN, 16.0);

		let row = named(ui, chip, "picked_chip");
		// Placed by the middle of its top edge.
		marks::picked_chip(
			ui.text,
			canvas,
			"Kept",
			Point::new(row.left + 36.0, row.center_y() - 9.5),
			1.0,
		);
	}

	/// A small table (a plate, a pile, a place, a tray of three cards) and a button for each
	/// effect.
	pub(super) fn effects(&self, ui: &Ui<Pick>, area: Rect) {
		let mut column = Cut::column(area, theme::GAP_M);
		let mut flow = Flow::new(
			column.rest(),
			theme::BUTTON_SECONDARY_H,
			(theme::GAP_S, theme::GAP_S),
		);
		for (index, name) in PLAYS.iter().enumerate() {
			ui.button(flow.take(84.0), name, Style::Normal, Pick::Play(index));
		}
		column.skip(flow.height() + theme::GAP_M);
		let stage = column.take(TOP_H + NAMES_H + TRAY_H);
		let words = column.take(36.0);
		self.cards.stage.set(stage);
		let spots = spots(stage);
		let (canvas, text) = (ui.canvas, ui.text);
		let name = look::small().center();
		let under = |rect: Rect| Rect::from_xywh(rect.left, rect.bottom + 20.0, rect.width(), 18.0);

		// ============
		//  The plate
		ui::raised(canvas, spots.plate, 10.0, theme::panel());
		let plate = spots.plate;
		marks::medallion(
			text,
			canvas,
			Point::new(plate.left + 28.0, plate.center_y()),
			19.0,
			"5",
		);
		marks::points_track(
			canvas,
			plate.left + 58.0,
			plate.center_y(),
			POINTS,
			TO_WIN,
			9.0,
		);
		ui.text(under(plate), "a plate", name);

		// ============
		//  The pile and the place
		face(canvas, text, spots.pile, "");
		ui::plaque(canvas, spots.pile.pad(5.0), 3.0, 1.0);
		ui.text(under(spots.pile), "a pile", name);
		let mat = rounded(spots.mat, sizes::RADIUS_MAT);
		canvas.draw_rrect(mat, &fill(table::mat()));
		canvas.draw_rrect(mat, &stroke(table::line_mat(), theme::LINE_HAIR_W));
		ui.text(under(spots.mat), "a place", name);

		// ============
		//  The tray and its cards
		marks::tray(canvas, spots.tray);
		for (index, (rect, letter)) in spots.cards.into_iter().zip(LETTERS).enumerate() {
			if !self.cards.away(index) {
				face(canvas, text, rect, letter);
			}
		}
		ui.wrap(
			words,
			"A tray holds the cards. A game adds each effect from its events (fx::Effects) \
			 and draws its own faces; here a button plays one.",
			&Set::new(theme::TEXT_NOTE, theme::ink_muted()),
		);
		self.cards.effects.draw(
			text,
			canvas,
			|_| None,
			|canvas, rect, card| face(canvas, text, rect, LETTERS[*card]),
		);
	}
}

#[cfg(test)]
mod tests {
	use super::super::tests::{click, drawn};
	use super::*;

	#[test]
	fn the_card_layer_shows_its_marks_and_plays_its_effects() {
		let text = Text::new();
		let mut gallery = Gallery::default();
		gallery.input.motion = false;
		gallery.show(PAGE, false);
		drawn(&gallery, &text);
		// Each button adds its effect where the table was drawn.
		for index in 0..PLAYS.len() {
			click(&mut gallery, &text, Pick::Play(index));
		}
		assert_eq!(gallery.cards.effects.iter().count(), PLAYS.len());
		assert!(gallery.animating());
		let spots = spots(gallery.cards.stage.get());
		let on = |name: &str| {
			let mut playing = gallery.cards.effects.iter();
			playing
				.find(|playing| playing.effect.name() == name)
				.map(|playing| playing.rect)
		};
		assert_eq!(on("damage"), Some(spots.cards[1]));
		assert_eq!(on("Fight"), Some(spots.mat));
		assert_eq!(on("gain"), Some(spots.plate));
		// A card that dies or flies in is the effect's to draw meanwhile.
		assert!(!gallery.cards.away(1) && gallery.cards.away(2) && gallery.cards.away(3));
		// Every effect is drawn part of the way, then to its end, and forgotten.
		for _ in 0..8 {
			gallery.cards.effects.age(Duration::from_millis(200));
			drawn(&gallery, &text);
		}
		gallery.tick();
		assert!(!gallery.cards.playing() && gallery.cards.effects.is_empty());
		assert!(!gallery.cards.away(2));
		// The picture's pose: all of them at once.
		assert!(gallery.pose());
		assert_eq!(gallery.cards.effects.iter().count(), PLAYS.len());
		drawn(&gallery, &text);
	}
}
