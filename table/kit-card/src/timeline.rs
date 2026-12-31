//! The timeline of a watched game, over the top of the table: play or pause, a track with what
//! happened marked on it, the speed, and the way out. Laid out first, then drawn through a `Ui`;
//! what is marked and what a button does are the game's.

use arbiter_x_kit::draw::{fill, rounded, shape, stroke, with_alpha};
use arbiter_x_kit::text::Look;
use arbiter_x_kit::widgets::Ui;
use arbiter_x_kit::{theme, ui};
use arbiter_x_play::timeline::{Mark, MarkKind, turn_at, turns};
use skia_safe::{Color, PathBuilder, Point, Rect};

use crate::marks;

const WIDTH: f32 = 1100.0;
const HEIGHT: f32 = 80.0;
const CAPTION: f32 = 11.5;
/// How near the pointer must be to a mark to read it.
const NEAR: f32 = 7.0;
/// The least room between two turns for each to have its number.
const NUMBER_W: f32 = 26.0;

/// Where its parts are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timeline {
	pub panel: Rect,
	pub play: Rect,
	pub track: Rect,
	pub speed: Rect,
	pub leave: Rect,
}

/// What a press on each part means to the game. The track is held and dragged.
pub struct Hits<H> {
	pub play: H,
	pub track: H,
	pub speed: H,
	pub leave: H,
}

/// The game watched, as it is now.
pub struct Now<'a> {
	/// Steps played, of how many.
	pub at: usize,
	pub total: usize,
	pub playing: bool,
	pub speed: u32,
	pub marks: &'a [Mark],
	/// The game's name, after where it stands ("Mine against Theirs").
	pub title: &'a str,
	/// Where the pointer reads the marks: nowhere while it holds the track.
	pub pointer: Option<Point>,
}

/// The timeline at the top of `area`.
pub fn lay(area: Rect) -> Timeline {
	let width = (area.width() - 24.0).min(WIDTH);
	let panel = Rect::from_xywh(area.center_x() - width / 2.0, area.top + 8.0, width, HEIGHT);
	let play = Rect::from_xywh(panel.left + 12.0, panel.top + 18.0, 44.0, 44.0);
	let leave = Rect::from_xywh(panel.right - 12.0 - 86.0, panel.top + 22.0, 86.0, 36.0);
	let speed = Rect::from_xywh(leave.left - 8.0 - 56.0, panel.top + 22.0, 56.0, 36.0);
	let track = Rect::from_ltrb(
		play.right + 18.0,
		panel.top + 8.0,
		speed.left - 18.0,
		panel.bottom - 20.0,
	);
	Timeline {
		panel,
		play,
		track,
		speed,
		leave,
	}
}

/// The step at `t` of the track's way along (0 to 1).
pub fn step_at(t: f32, total: usize) -> usize {
	(t.clamp(0.0, 1.0) * total as f32).round() as usize
}

fn whose(mine: Option<bool>) -> Color {
	match mine {
		Some(true) => theme::ink(),
		Some(false) => theme::damage(),
		None => theme::ink_muted(),
	}
}

impl Timeline {
	pub fn draw<H: Clone + PartialEq>(&self, kit: &Ui<H>, now: &Now, hits: Hits<H>) {
		let canvas = kit.canvas;
		let round = rounded(self.panel, theme::RADIUS_PANEL);
		ui::shadow(canvas, round, 16.0, 8.0, 0.6);
		ui::panel(canvas, self.panel, true);
		self.draw_play(kit, now.playing, hits.play);
		let speed = format!("{}×", now.speed);
		kit.button(self.speed, &speed, ui::Style::Normal, hits.speed);
		kit.button(self.leave, "Leave", ui::Style::Ghost, hits.leave);

		// ============
		//  The track: what was played in the accent, the rest a hairline
		let track = self.track;
		let x_of = |at: usize| track.left + track.width() * at as f32 / now.total.max(1) as f32;
		let line_y = track.bottom - 14.0;
		let head = x_of(now.at);
		let ground = with_alpha(theme::ink(), 0.16);
		for (right, color) in [(track.right, ground), (head, theme::accent())] {
			let line = Rect::from_ltrb(track.left, line_y - 1.5, right, line_y + 1.5);
			shape(canvas, rounded(line, 1.5), &fill(color));
		}
		// A tick a turn, with its number where there is room.
		let spacing = track.width() / turns(now.marks).count().max(1) as f32;
		for (place, mark) in turns(now.marks).enumerate() {
			let x = x_of(mark.at);
			let ink = with_alpha(whose(mark.mine), 0.35);
			canvas.draw_line((x, line_y - 16.0), (x, line_y + 4.0), &stroke(ink, 1.0));
			let number = place + 1;
			if spacing > NUMBER_W || number.is_multiple_of(5) {
				let look = Look::new(theme::TEXT_XS, theme::ink_muted());
				let number = number.to_string();
				kit.text
					.draw_at(canvas, &number, x + 2.0, line_y + 13.0, look);
			}
		}
		for mark in now.marks {
			draw_mark(kit, mark, x_of(mark.at), line_y);
		}
		canvas.draw_line(
			(head, line_y - 32.0),
			(head, line_y + 6.0),
			&stroke(theme::accent(), 2.0),
		);
		canvas.draw_circle((head, line_y), 6.0, &fill(theme::accent()));

		// ============
		//  Under it: the mark under the pointer, or where the game stands
		let reach = track.with_outset((8.0, 10.0));
		let over = kit.track(reach, track, hits.track).hover;
		let near = now.pointer.filter(|_| over).and_then(|Point { x, .. }| {
			let told = now.marks.iter().filter(|mark| mark.kind != MarkKind::Turn);
			told.map(|mark| ((x_of(mark.at) - x).abs(), mark))
				.filter(|(far, _)| *far < NEAR)
				.min_by(|a, b| a.0.total_cmp(&b.0))
				.map(|(_, mark)| mark)
		});
		let caption = near.map_or_else(
			|| {
				let turn = turn_at(now.marks, now.at);
				let (at, total, title) = (now.at, now.total, now.title);
				format!("Turn {turn} · step {at} of {total} · {title}")
			},
			|mark| mark.label.clone(),
		);
		let ink = if near.is_some() {
			theme::ink()
		} else {
			theme::ink_muted()
		};
		let row = Rect::from_xywh(track.left, self.panel.bottom - 19.0, track.width(), 14.0);
		let look = Look::new(CAPTION, ink).weight(near.is_some());
		kit.text.draw(canvas, &caption, row, look);
	}

	/// Play or pause: a round button in the accent, the only one of the screen.
	fn draw_play<H: Clone + PartialEq>(&self, kit: &Ui<H>, playing: bool, hit: H) {
		let round = rounded(self.play, self.play.width() / 2.0);
		let ground = if kit.spot(self.play, hit.clone()).hover {
			ui::lighter(theme::accent(), 0.07)
		} else {
			theme::accent()
		};
		shape(kit.canvas, round, &fill(ground));
		let (center, ink) = (self.play.center(), fill(theme::on_accent()));
		if playing {
			for x in [center.x - 5.0, center.x + 2.0] {
				let bar = Rect::from_xywh(x, center.y - 8.0, 4.0, 16.0);
				kit.canvas.draw_rect(bar, &ink);
			}
		} else {
			let mut path = PathBuilder::new();
			path.move_to((center.x - 5.0, center.y - 9.0));
			path.line_to((center.x + 9.0, center.y));
			path.line_to((center.x - 5.0, center.y + 9.0));
			path.close();
			kit.canvas.draw_path(&path.detach(), &ink);
		}
		kit.pressed(round, &hit);
	}
}

/// A mark in its row: the fights over the scores, those over the line, a kill and the end on it.
fn draw_mark<H: Clone + PartialEq>(kit: &Ui<H>, mark: &Mark, x: f32, line_y: f32) {
	let (canvas, color) = (kit.canvas, whose(mark.mine));
	match mark.kind {
		MarkKind::Turn => {}
		MarkKind::Score => {
			let y = line_y - 13.0;
			let mut path = PathBuilder::new();
			path.move_to((x, y - 5.0));
			path.line_to((x + 4.5, y));
			path.line_to((x, y + 5.0));
			path.line_to((x - 4.5, y));
			path.close();
			canvas.draw_path(&path.detach(), &fill(color));
		}
		MarkKind::Fight => {
			let at = Point::new(x, line_y - 26.0);
			marks::crossed_swords(canvas, at, 11.0, theme::ink_muted(), theme::panel());
		}
		MarkKind::Kill => {
			canvas.draw_circle((x, line_y + 0.5), 2.6, &fill(theme::damage()));
		}
		MarkKind::End => {
			canvas.draw_circle((x, line_y), 5.5, &fill(color));
			canvas.draw_circle((x, line_y), 5.5, &stroke(theme::panel(), 1.5));
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn its_parts_stand_apart_at_every_width() {
		for width in [420.0, 900.0, 1600.0] {
			let area = Rect::from_xywh(300.0, 0.0, width, 900.0);
			let laid = lay(area);
			assert!(laid.panel.left >= area.left && laid.panel.right <= area.right);
			assert!(laid.play.right < laid.track.left);
			assert!(laid.track.right < laid.speed.left && laid.track.width() > 100.0);
			assert!(laid.speed.right < laid.leave.left && laid.leave.right < laid.panel.right);
		}
		assert_eq!([-1.0, 0.0, 0.5, 2.0].map(|t| step_at(t, 9)), [0, 0, 5, 9]);
	}
}
