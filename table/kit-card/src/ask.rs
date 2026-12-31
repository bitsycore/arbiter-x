//! A question over the middle of the table: a panel with an icon on its top edge that says what
//! kind of question it is, its title, the card it comes from at its left, and room for the
//! answers, which the game draws. It folds away to look at the table under it.

use arbiter_x_kit::para::Set;
use arbiter_x_kit::text::{Align, Look, Text};
use arbiter_x_kit::{theme, ui};
use skia_safe::{Canvas, Point, Rect};

use crate::marks::{AskIcon, ask_badge};

const PAD: f32 = 22.0;
/// The title's row, under the icon.
const HEAD: f32 = 78.0;
const BADGE: f32 = 22.0;
/// The source card's width, and the room between it and the answers.
const CARD_W: f32 = 150.0;
const CARD_GAP: f32 = 20.0;

/// Where a question's parts are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ask {
	pub panel: Rect,
	pub title: Rect,
	/// The card the question comes from.
	pub card: Option<Rect>,
	/// The answers' room.
	pub body: Rect,
	/// The button that folds it.
	pub fold: Rect,
}

/// Lays a question out in the middle of `area`, for answers of `body` (width, height; less
/// where it does not fit), with a card of `ratio` (width over height) or none.
pub fn lay(area: Rect, body: (f32, f32), card: Option<f32>) -> Ask {
	let aside = if card.is_some() {
		CARD_W + CARD_GAP
	} else {
		0.0
	};
	let tall = card.map_or(0.0, |ratio| CARD_W / ratio);
	let wide = body.0.min(area.width() - 2.0 * PAD - aside).max(0.0);
	let high = body.1.max(tall).min(area.height() - HEAD - PAD - BADGE);
	let size = (wide + aside + 2.0 * PAD, high + HEAD + PAD);
	let panel = Rect::from_xywh(
		area.center_x() - size.0 / 2.0,
		area.center_y() - size.1 / 2.0,
		size.0,
		size.1,
	);
	let top = panel.top + HEAD;
	let left = panel.left + PAD;
	Ask {
		panel,
		title: Rect::from_ltrb(
			left + 30.0,
			panel.top + 28.0,
			panel.right - PAD - 30.0,
			top - 10.0,
		),
		card: card.map(|_| Rect::from_xywh(left, top + (high - tall) / 2.0, CARD_W, tall)),
		body: Rect::from_xywh(left + aside, top, wide, high),
		fold: Rect::from_xywh(panel.right - 42.0, panel.top + 8.0, 34.0, 34.0),
	}
}

impl Ask {
	/// Draws the panel, its icon and its title: smaller where it is long, and a sentence that
	/// fits no line on two, as plain text.
	pub fn draw(&self, text: &Text, canvas: &Canvas, icon: AskIcon, title: &str) {
		ui::panel(canvas, self.panel, true);
		let top = Point::new(self.panel.center_x(), self.panel.top);
		ask_badge(canvas, icon, top, BADGE);
		let look = |size| Look::new(size, theme::ink()).display().center();
		let sizes = [theme::TEXT_HEADING, theme::TEXT_SUBHEAD, theme::TEXT_LEAD];
		let fits = |size: &f32| text.look_width(title, look(*size)) <= self.title.width();
		if let Some(size) = sizes.into_iter().find(fits) {
			text.draw(canvas, title, self.title, look(size));
			return;
		}
		let sizes = [theme::TEXT_LEAD, theme::TEXT_BODY, theme::TEXT_NOTE];
		let lay = |size| {
			let set = Set::new(size, theme::ink()).align(Align::Center).lines(2);
			text.wrapped(title, self.title.width(), &set)
		};
		// Shortened only where the smallest has no room.
		let whole = |size: &f32| {
			let set = Set::new(*size, theme::ink());
			let para = text.wrapped(title, self.title.width(), &set);
			para.lines() <= 2 && para.height() <= self.title.height() + 4.0
		};
		let para = lay(sizes.into_iter().find(whole).unwrap_or(theme::TEXT_NOTE));
		let top = self.title.center_y() - para.height() / 2.0;
		para.draw(canvas, Point::new(self.title.left, top));
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use skia_safe::Contains;

	#[test]
	fn a_question_stays_in_its_area_with_its_card_beside_the_answers() {
		let area = Rect::from_xywh(250.0, 0.0, 1100.0, 900.0);
		let ask = lay(area, (320.0, 100.0), Some(0.7));
		assert!((ask.panel.center_x() - area.center_x()).abs() < 0.01);
		let card = ask.card.unwrap();
		assert!(card.right < ask.body.left && card.bottom <= ask.panel.bottom);
		assert_eq!(ask.body.width(), 320.0);
		let plain = lay(area, (320.0, 100.0), None);
		assert!(plain.card.is_none() && plain.panel.width() < ask.panel.width());
		let crowded = lay(area, (5000.0, 5000.0), Some(0.7));
		assert!(area.contains(crowded.panel));
	}
}
