//! The choices a game can go back to: a panel over the dimmed table that lists them, newest
//! first, under a line that says where the game is now, with a line where the turn changes.
//! Above it, dimmed, those undo took back, which can be played again. Which choices are
//! listed, their words and what a click does are the game's.

use arbiter_x_kit::draw::{fill, rounded, shape, stroke};
use arbiter_x_kit::text::{Face, Look};
use arbiter_x_kit::widgets::Ui;
use arbiter_x_kit::{theme, ui};
use skia_safe::{Color, Point, Rect};

const WIDTH: f32 = 480.0;
const HEAD: f32 = 84.0;
const FOOT: f32 = 76.0;
const INSET: f32 = 24.0;
const ROW: f32 = 34.0;
const GAP: f32 = 4.0;
/// The height of a line that names a turn.
const TURN: f32 = 28.0;
/// Room right of the list, for its bar.
const BAR: f32 = 15.0;
/// How far the wheel moves the list, a notch: one row.
pub const NOTCH: f32 = ROW + GAP;

/// A choice of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
	pub label: String,
	/// The player's own: an arrow; another's has a ring.
	pub mine: bool,
	/// Undo took it back.
	pub undone: bool,
	/// The turn it was made in.
	pub turn: u32,
	/// A click on it goes there.
	pub live: bool,
	/// Asked for, and waited on.
	pub marked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
	/// Where the game is.
	Now,
	/// The choices under it were made in this turn.
	Turn(u32),
	/// A step, by its place among them.
	Step(usize),
}

/// The panel laid out: its places, and the rows of its list, each with its top in it.
#[derive(Debug, Clone)]
pub struct History {
	pub panel: Rect,
	/// Its list.
	pub list: Rect,
	/// The place of its buttons.
	pub foot: Rect,
	rows: Vec<(Row, f32)>,
	content: f32,
}

/// The rows of `steps` (newest first) when the game is in turn `now`.
fn rows(steps: &[Step], now: u32) -> (Vec<(Row, f32)>, f32) {
	let mut rows = Vec::with_capacity(steps.len() + 4);
	let (mut top, mut turn) = (0.0, now);
	let undone = steps.iter().take_while(|step| step.undone).count();
	for (index, step) in steps.iter().enumerate() {
		if index == undone {
			rows.push((Row::Now, top));
			top += ROW;
		}
		if !step.undone && step.turn != turn {
			turn = step.turn;
			rows.push((Row::Turn(turn), top));
			top += TURN;
		}
		rows.push((Row::Step(index), top));
		top += ROW + GAP;
	}
	if undone == steps.len() {
		rows.push((Row::Now, top));
		top += ROW;
	}
	(rows, top)
}

fn placed(area: Rect, rows: Vec<(Row, f32)>, content: f32, least: f32) -> History {
	let width = WIDTH.min(area.width() - 16.0);
	let height = (HEAD + content.max(least) + FOOT).min(area.height() - 40.0);
	let panel = Rect::from_xywh(
		area.center_x() - width / 2.0,
		area.center_y() - height / 2.0,
		width,
		height,
	);
	let (left, right) = (panel.left + INSET, panel.right - INSET);
	History {
		panel,
		list: Rect::from_ltrb(left, panel.top + HEAD, right, panel.bottom - FOOT),
		foot: Rect::from_ltrb(left, panel.bottom - 60.0, right, panel.bottom - 20.0),
		rows,
		content,
	}
}

/// The panel of `steps`, newest first, in the middle of `area`, for a game in turn `now`.
pub fn lay(area: Rect, steps: &[Step], now: u32) -> History {
	let (rows, content) = rows(steps, now);
	placed(area, rows, content, 2.0 * ROW)
}

/// The same with the steps alone, for a question about them.
pub fn question(area: Rect, steps: &[Step]) -> History {
	let rows = (0..steps.len()).map(|index| (Row::Step(index), index as f32 * NOTCH));
	placed(area, rows.collect(), steps.len() as f32 * NOTCH, NOTCH)
}

/// The words of the list that are no step's.
pub struct Words<'a> {
	/// Where the game is ("Turn 5 · your main phase").
	pub now: &'a str,
	/// The name of an earlier turn.
	pub turn: &'a dyn Fn(u32) -> String,
	/// What an empty list says.
	pub empty: &'a str,
}

impl History {
	/// Dims the screen and draws the panel with its title and a line under it. A click away
	/// from it means `away` (none: nothing).
	pub fn head<H: Clone + PartialEq>(
		&self,
		ui: &Ui<H>,
		title: &str,
		sub: (&str, Color),
		away: Option<H>,
	) {
		let panel = self.panel;
		ui.sheet(panel, away);
		let (left, wide) = (panel.left + 20.0, panel.width() - 40.0);
		let look = Look::new(theme::TEXT_PANEL_TITLE, theme::ink());
		let place = Rect::from_xywh(left, panel.top + 16.0, wide, 34.0);
		ui.text(place, title, look.display().center());
		let (words, ink) = sub;
		let place = Rect::from_xywh(left, panel.top + 50.0, wide, 20.0);
		ui.text(place, words, Look::new(theme::TEXT_BODY, ink).center());
	}

	/// The list, scrolled as `area`. A live step is clicked as `hit` says for its place;
	/// `label` draws a step's words in the room and look it is given.
	pub fn draw<H: Clone + PartialEq>(
		&self,
		ui: &Ui<H>,
		area: H,
		steps: &[Step],
		words: &Words,
		hit: impl Fn(usize) -> H,
		label: impl Fn(&str, Rect, Look),
	) {
		let list = self.list;
		let view = Rect::from_ltrb(list.left, list.top, list.right + BAR, list.bottom);
		ui.scroll(area, view, self.content, |_| {
			for (row, top) in &self.rows {
				let top = list.top + top;
				let place = |height: f32| Rect::from_xywh(list.left, top, list.width(), height);
				match row {
					Row::Now => draw_now(ui, words.now, place(ROW - GAP)),
					Row::Turn(turn) => draw_turn(ui, &(words.turn)(*turn), place(TURN)),
					Row::Step(index) => {
						let (step, place) = (&steps[*index], place(ROW));
						let hit = hit(*index);
						ui.disable(!step.live);
						let hover = ui.spot(place, hit.clone()).hover && step.live;
						ui.disable(false);
						if ui.visible(place) {
							draw_step(ui, step, place, hover, &label);
							if step.live {
								ui.pressed(rounded(place, theme::RADIUS_BUTTON_SMALL), &hit);
							}
						}
					}
				}
			}
		});
		if steps.is_empty() && !words.empty.is_empty() {
			// Under the line of where the game is, when there is one.
			let top = if self.rows.is_empty() { 0.0 } else { ROW };
			let place = Rect::from_xywh(list.left, list.top + top, list.width(), ROW);
			let look = Look::new(theme::TEXT_BODY, theme::ink_muted()).center();
			ui.text(place, words.empty, look);
		}
	}
}

/// The words of where the game is, on a rule across the list.
fn draw_now<H: Clone + PartialEq>(ui: &Ui<H>, words: &str, row: Rect) {
	let words = words.to_uppercase();
	let size = theme::TEXT_HELP;
	ui::rule(ui.canvas, row.left, row.center_y(), row.width());
	let width = ui.text.width(&words, size, Face::Bold) + 20.0;
	let place = Rect::from_xywh(
		row.center_x() - width / 2.0,
		row.center_y() - 10.0,
		width,
		20.0,
	);
	ui.canvas.draw_rect(place, &fill(theme::panel()));
	let look = Look::new(size, theme::accent()).bold().center();
	ui.text(place, &words, look);
}

/// A turn's name, and a rule to the end of the list.
fn draw_turn<H: Clone + PartialEq>(ui: &Ui<H>, words: &str, row: Rect) {
	let words = words.to_uppercase();
	let size = theme::TEXT_HELP;
	let width = ui.text.width(&words, size, Face::Bold);
	let place = Rect::from_xywh(
		row.left + 4.0,
		row.top + 4.0,
		width + 4.0,
		row.height() - 8.0,
	);
	ui.text(place, &words, Look::new(size, theme::ink_muted()).bold());
	let left = row.left + width + 16.0;
	ui::rule(ui.canvas, left, row.center_y(), row.right - left);
}

/// An arrow back, or forward for one taken back, or another player's ring, then its words.
fn draw_step<H: Clone + PartialEq>(
	ui: &Ui<H>,
	step: &Step,
	row: Rect,
	hover: bool,
	label: &impl Fn(&str, Rect, Look),
) {
	let canvas = ui.canvas;
	let frame = rounded(row, theme::RADIUS_BUTTON_SMALL);
	if hover {
		shape(canvas, frame, &fill(theme::hover_fill()));
		ui::act_ring(canvas, frame, false);
	} else if step.marked {
		ui::act_ring(canvas, frame, true);
	}
	let ink = match (step.undone, step.mine) {
		(true, _) => theme::ink_disabled(),
		(false, true) => theme::ink(),
		(false, false) => theme::ink_muted(),
	};
	let mark = Point::new(row.left + 16.0, row.center_y());
	if step.mine {
		let lit = hover || step.marked;
		let color = if lit { theme::accent() } else { ink };
		ui::history_arrow(canvas, mark, 16.0, color, step.undone);
	} else {
		canvas.draw_circle(mark, 3.5, &stroke(ink, 1.5));
	}
	let place = Rect::from_ltrb(row.left + 34.0, row.top, row.right - 8.0, row.bottom);
	let look = Look::new(theme::TEXT_BODY, ink).weight(step.mine && !step.undone);
	label(&step.label, place, look);
}

#[cfg(test)]
mod tests {
	use arbiter_x_kit::input::Input;
	use arbiter_x_kit::text::Text;

	use super::*;

	fn step(turn: u32, mine: bool, undone: bool) -> Step {
		Step {
			label: format!("Turn {turn}"),
			mine,
			undone,
			turn,
			live: mine,
			marked: false,
		}
	}

	#[test]
	fn now_stands_between_what_was_taken_back_and_what_is_left() {
		let order = |steps: &[Step]| {
			let (rows, _) = rows(steps, 3);
			rows.into_iter().map(|(row, _)| row).collect::<Vec<_>>()
		};
		assert_eq!(order(&[]), [Row::Now]);
		assert_eq!(order(&[step(0, true, true)]), [Row::Step(0), Row::Now]);
		let steps = [
			step(0, true, true),
			step(3, true, false),
			step(2, false, false),
			step(2, true, false),
		];
		let all = [
			Row::Step(0),
			Row::Now,
			Row::Step(1),
			Row::Turn(2),
			Row::Step(2),
			Row::Step(3),
		];
		assert_eq!(order(&steps), all);
		// Every row starts where the one before it ends.
		let (rows, content) = rows(&steps, 3);
		assert!(rows.windows(2).all(|pair| pair[0].1 < pair[1].1));
		assert_eq!(content, 4.0 * NOTCH + ROW + TURN);
	}

	#[test]
	fn a_step_of_the_player_is_clicked_where_the_list_scrolled_to() {
		let area = Rect::from_wh(900.0, 500.0);
		let steps: Vec<Step> = (0..30)
			.map(|at| step(30 - at, at % 2 == 0, false))
			.collect();
		let history = lay(area, &steps, 30);
		assert!(history.panel.height() <= 460.0);
		let mut surface = skia_safe::surfaces::raster_n32_premul((900, 500)).unwrap();
		let (text, mut input) = (Text::new(), Input::default());
		let mut frame = |input: &Input<usize>| {
			input.begin();
			let ui = Ui::new(surface.canvas(), &text, input, area);
			let words = Words {
				now: "now",
				turn: &|turn| format!("Turn {turn}"),
				empty: "",
			};
			let label = |words: &str, place, look| ui.text(place, words, look);
			history.head(&ui, "Undo", ("Pick one", theme::ink()), Some(100));
			history.draw(&ui, 200, &steps, &words, |index| index, label);
			ui.finish();
		};
		frame(&input);
		let second = input.rect_of(&2).unwrap().center();
		let theirs = input.rect_of(&1).unwrap().center();
		let click = |input: &mut Input<usize>, at: Point| {
			input.press(at);
			input.release(at)
		};
		assert_eq!(click(&mut input, second), Some(2));
		assert_eq!(click(&mut input, theirs), None);
		assert_eq!(click(&mut input, Point::new(4.0, 4.0)), Some(100));
		assert!(input.wheel_by(second, -1.0, |_| NOTCH));
		for _ in 0..100 {
			input.tick();
			std::thread::sleep(std::time::Duration::from_millis(2));
			frame(&input);
		}
		let moved = input.rect_of(&2).unwrap().center();
		assert!((second.y - moved.y - NOTCH).abs() < 1.0, "{moved:?}");
		assert_eq!(click(&mut input, moved), Some(2));
	}

	#[test]
	fn a_question_lists_its_steps_alone() {
		let steps = [step(3, false, false), step(2, true, false)];
		let asked = question(Rect::from_wh(1000.0, 900.0), &steps);
		assert_eq!(asked.rows, [(Row::Step(0), 0.0), (Row::Step(1), NOTCH)]);
		assert_eq!(asked.list.height(), 2.0 * NOTCH);
	}
}
