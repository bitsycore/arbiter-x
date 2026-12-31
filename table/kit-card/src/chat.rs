//! What two players say, drawn: the lines from the last one up, and over a table a speech
//! bubble that opens the panel they are in, with the other player's last line beside it while
//! it is fresh. A game says where the button is and what the parts mean (`Hits`).

use std::time::Duration;

use arbiter_x_kit::draw::{fade, fill, rounded, stroke, with_alpha};
use arbiter_x_kit::layout::{Area, Cut};
use arbiter_x_kit::para::Set;
use arbiter_x_kit::text::{Face, Look, Text};
use arbiter_x_kit::ui::Style;
use arbiter_x_kit::widgets::Ui;
use arbiter_x_kit::{theme, ui};
use arbiter_x_play::chat::Chat;
use skia_safe::{Path, Point, Rect};

/// The button's side, and the panel's size.
pub const BUTTON: f32 = 44.0;
const PANEL: (f32, f32) = (340.0, 360.0);
/// The widest bubble.
const BUBBLE: f32 = 320.0;
/// How long the other player's line shows beside the closed chat.
pub const FRESH: Duration = Duration::from_secs(6);

/// What the chat's parts mean to the game: a press on the button or the bubble, on the field,
/// on Send.
pub struct Hits<H> {
	pub open: H,
	pub field: H,
	pub send: H,
}

/// A chat over a table.
pub struct Talk<'a> {
	pub chat: &'a Chat,
	/// The other player's name.
	pub them: &'a str,
	/// The line being typed.
	pub line: &'a str,
	pub open: bool,
}

/// The parts of the open panel.
pub struct Parts {
	pub panel: Rect,
	pub list: Rect,
	pub field: Rect,
	pub send: Rect,
}

/// The panel under `button`, its right side on the button's; within `frame`.
pub fn parts(button: Rect, frame: Rect) -> Parts {
	let width = PANEL.0.min(frame.width() - 16.0);
	let left = (button.right - width).max(frame.left + 8.0);
	let panel = Rect::from_xywh(left, button.bottom + 8.0, width, PANEL.1);
	let send = Rect::from_xywh(panel.right - 84.0, panel.bottom - 50.0, 70.0, 36.0);
	Parts {
		panel,
		list: Rect::from_ltrb(
			panel.left + 16.0,
			panel.top + 48.0,
			panel.right - 16.0,
			send.top - 10.0,
		),
		field: Rect::from_ltrb(panel.left + 14.0, send.top, send.left - 8.0, send.bottom),
		send,
	}
}

/// The bubble beside `button` with the other player's fresh line: its place, its words and the
/// time it has left.
pub fn bubble(text: &Text, button: Rect, talk: &Talk) -> Option<(Rect, String, Duration)> {
	if talk.open {
		return None;
	}
	let (line, left) = talk.chat.fresh(FRESH)?;
	let words = format!("{}: {}", talk.them, line.text);
	let wide = text.width(&words, theme::TEXT_BODY, Face::Regular) + 28.0;
	let size = (
		wide.clamp(120.0, BUBBLE),
		if wide > BUBBLE { 62.0 } else { 40.0 },
	);
	let rect = Rect::from_xywh(
		button.left - size.0 - 10.0,
		button.top + 2.0,
		size.0,
		size.1,
	);
	Some((rect, words, left))
}

/// The lines in `area`, the last one at its foot, the older ones above as far as they fit.
pub fn lines<H: Clone + PartialEq>(kit: &Ui<H>, area: Rect, chat: &Chat, them: &str) {
	kit.canvas.save();
	kit.canvas.clip_rect(area, None, true);
	let mut bottom = area.bottom;
	for line in chat.lines.iter().rev() {
		let (words, color) = match line.mine {
			Some(true) => (format!("You: {}", line.text), theme::ink()),
			Some(false) => (format!("{them}: {}", line.text), theme::ink()),
			None => (line.text.clone(), theme::ink_muted()),
		};
		let set = Set::new(theme::TEXT_BODY, color);
		let para = kit.text.wrapped(&words, area.width(), &set);
		bottom -= para.height();
		if bottom + para.height() < area.top {
			break;
		}
		para.draw(kit.canvas, Point::new(area.left, bottom));
		bottom -= 6.0;
	}
	kit.canvas.restore();
}

/// The button at `button`, the fresh line beside it, and the panel once open.
pub fn draw<H: Clone + PartialEq>(
	kit: &Ui<H>,
	(button, frame): (Rect, Rect),
	talk: &Talk,
	hits: Hits<H>,
) {
	let canvas = kit.canvas;
	let lit = talk.open || kit.spot(button, hits.open.clone()).hover;
	let shape = rounded(button, button.height() / 2.0);
	canvas.draw_rrect(shape, &fill(theme::card_body()));
	let edge = if lit {
		with_alpha(theme::ink(), 0.7)
	} else {
		theme::line_button()
	};
	canvas.draw_rrect(shape, &stroke(edge, 1.0));
	ui::speech_bubble(canvas, button.center(), 20.0, theme::ink());
	if talk.open {
		kit.spot(button, hits.open.clone());
	} else if talk.chat.unread > 0 {
		let badge = Point::new(button.right - 6.0, button.top + 6.0);
		canvas.draw_circle(badge, 10.0, &fill(theme::accent()));
		let look = Look::new(theme::TEXT_HELP, theme::on_accent());
		let at = Rect::from_xywh(badge.x - 10.0, badge.y - 9.0, 20.0, 18.0);
		let count = talk.chat.unread.min(9).to_string();
		kit.text(at, &count, look.bold().center());
	}
	if let Some((rect, words, left)) = bubble(kit.text, button, talk) {
		kit.spot(rect, hits.open);
		draw_bubble(kit, rect, &words, left);
	}
	if !talk.open {
		return;
	}
	let at = parts(button, frame);
	kit.block(at.panel);
	ui::panel(canvas, at.panel, true);
	let mut column = Cut::column(at.panel.pad_xy(16.0, 12.0), 0.0);
	kit.text(
		column.take(24.0),
		&format!("Chat with {}", talk.them),
		Look::new(theme::TEXT_LEAD, theme::ink()).bold(),
	);
	if talk.chat.lines.is_empty() {
		let look = Look::new(theme::TEXT_BODY, theme::ink_muted());
		let hint = "Say hello. Enter sends, Esc closes.";
		kit.text(at.list.top_strip(22.0), hint, look);
	}
	lines(kit, at.list, talk.chat, talk.them);
	kit.field(at.field, talk.line, "Type a message", hits.field);
	kit.disable(talk.line.trim().is_empty());
	kit.button(at.send, "Send", Style::Normal, hits.send);
	kit.disable(false);
}

/// A line of the other player on its ivory bubble, with a tail toward the button; gone in its
/// last second.
fn draw_bubble<H: Clone + PartialEq>(kit: &Ui<H>, rect: Rect, words: &str, left: Duration) {
	let canvas = kit.canvas;
	// Its shadow and its tail are in the layer too.
	fade(canvas, rect.with_outset((40.0, 40.0)), left.as_secs_f32());
	ui::shadow(canvas, rounded(rect, 12.0), 12.0, 6.0, 0.5);
	canvas.draw_rrect(rounded(rect, 12.0), &fill(theme::ink()));
	let tail = [(-1.0, 12.0), (8.0, 18.0), (-1.0, 24.0)];
	let tail = tail.map(|(x, y)| Point::new(rect.right + x, rect.top + y));
	let tail = Path::polygon(&tail, true, None, None);
	canvas.draw_path(&tail, &fill(theme::ink()));
	let inner = rect.with_inset((14.0, 10.0));
	if rect.height() > 50.0 {
		let set = Set::new(theme::TEXT_BODY, theme::ink_on_ivory()).lines(2);
		kit.wrap(inner, words, &set);
	} else {
		let look = Look::new(theme::TEXT_BODY, theme::ink_on_ivory());
		kit.text(inner, words, look);
	}
	canvas.restore();
}

#[cfg(test)]
mod tests {
	use super::*;
	use arbiter_x_kit::input::Input;

	/// The closed chat shows its button, and the line just come beside it; open, its field and
	/// Send, which waits for words. Everything stays in a narrow window.
	#[test]
	fn the_chat_opens_from_its_button_and_its_bubble() {
		let text = Text::new();
		let mut surface = skia_safe::surfaces::raster_n32_premul((400, 700)).unwrap();
		let frame = Rect::from_wh(400.0, 700.0);
		let button = Rect::from_xywh(340.0, 10.0, BUTTON, BUTTON);
		let mut chat = Chat::default();
		let mut input: Input<u8> = Input::default();
		let mut shows = |input: &Input<u8>, chat: &Chat, line: &str, open: bool| {
			input.begin();
			let kit = Ui::new(surface.canvas(), &text, input, frame);
			let talk = Talk {
				chat,
				them: "Ann",
				line,
				open,
			};
			let hits = Hits {
				open: 1,
				field: 2,
				send: 3,
			};
			draw(&kit, (button, frame), &talk, hits);
			kit.finish();
		};
		let click = |input: &mut Input<u8>, at: Point| {
			input.press(at);
			input.release(at)
		};
		shows(&input, &chat, "", false);
		assert_eq!(click(&mut input, button.center()), Some(1));
		let beside = Point::new(button.left - 30.0, button.center_y());
		assert_eq!(click(&mut input, beside), None, "nothing was said");
		chat.hear("hello there");
		shows(&input, &chat, "", false);
		assert_eq!(click(&mut input, beside), Some(1));
		shows(&input, &chat, " ", true);
		let at = parts(button, frame);
		assert!(at.panel.left >= 0.0 && at.panel.right <= 400.0);
		assert_eq!(click(&mut input, at.send.center()), None, "no words");
		shows(&input, &chat, "hi", true);
		assert_eq!(click(&mut input, at.send.center()), Some(3));
		assert_eq!(click(&mut input, button.center()), Some(1), "it closes");
	}
}
