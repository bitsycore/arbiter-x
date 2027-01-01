//! What a page of statistics is made of: numbers in tiles, how the last games ended, a whole and
//! its parts, a thing with its share of victories. What is counted is the game's.

use std::borrow::Cow;

use arbiter_x_kit::cols;
use arbiter_x_kit::draw::{clip, fill, rounded, shape, stroke, with_alpha};
use arbiter_x_kit::layout::{Area, Cut, FILL, split_row};
use arbiter_x_kit::text::Look;
use arbiter_x_kit::theme::look;
use arbiter_x_kit::widgets::Ui;
use arbiter_x_kit::{rows, theme, ui};
use arbiter_x_play::tally::{Score, Totals};
use skia_safe::{PathBuilder, Point, Rect};

const TILE_H: f32 = 86.0;
const TILE_GAP: f32 = 10.0;
/// The room a section's title takes over what it names.
pub const HEAD_H: f32 = 40.0;
/// A line of a list of numbers, and a row with a picture.
pub const LINE_H: f32 = 30.0;
pub const ROW_H: f32 = 48.0;
/// The games a row of results has room for.
pub const LAST: usize = 30;
/// The height of the last games, with their title.
pub const LAST_H: f32 = HEAD_H + 40.0;
/// The parts of a whole, the first one the lightest.
const SHADES: [f32; 4] = [0.92, 0.6, 0.32, 0.16];

/// A number, what it is, and a word under it.
pub struct Tile<'a> {
	pub label: &'a str,
	pub value: String,
	pub under: String,
}

/// How tall `count` tiles are, so many side by side.
pub fn tiles_height(count: usize, across: usize) -> f32 {
	count.div_ceil(across) as f32 * (TILE_H + TILE_GAP)
}

/// Tiles from the top of `area`, `across` side by side.
pub fn tiles<H: Clone + PartialEq>(kit: &Ui<H>, area: Rect, across: usize, tiles: &[Tile]) {
	let mut column = Cut::column(area, TILE_GAP);
	for line in tiles.chunks(across) {
		let row = column.take(TILE_H);
		for (tile, rect) in line.iter().zip(split_row(row, across, TILE_GAP)) {
			let round = rounded(rect, theme::RADIUS_BUTTON_SMALL);
			shape(kit.canvas, round, &fill(theme::rail()));
			let mut words = Cut::column(rect.pad_xy(12.0, 10.0), 0.0);
			kit.text(words.take(16.0), tile.label, look::small());
			kit.text(words.take(30.0), &tile.value, look::title());
			kit.text(words.take(18.0), &tile.under, look::small());
		}
	}
}

/// How the last games ended, a mark each, the newest at the right: up for a victory, down for a
/// defeat.
pub fn last_games<H: Clone + PartialEq>(kit: &Ui<H>, area: Rect, last: &[Option<bool>]) {
	let last = &last[last.len().saturating_sub(LAST)..];
	let title = if last.len() == 1 {
		"Last game".to_string()
	} else {
		format!("Last {} games", last.len())
	};
	kit.section(area.top_strip(HEAD_H), &title);
	let row = area.trim(0.0, HEAD_H - 4.0, 0.0, 12.0);
	let middle = row.center_y();
	ui::hairline(kit.canvas, (row.left, middle), (row.right, middle));
	let step = (row.width() / LAST as f32).min(26.0);
	for (index, won) in last.iter().enumerate() {
		let left = row.left + step * index as f32;
		let (top, bottom, color) = match won {
			Some(true) => (row.top, middle - 1.0, theme::good()),
			Some(false) => (middle + 1.0, row.bottom, theme::damage()),
			None => (middle - 2.0, middle + 2.0, theme::ink_muted()),
		};
		let mark = Rect::from_ltrb(left, top, left + step - 3.0, bottom);
		shape(kit.canvas, rounded(mark, 2.0), &fill(color));
	}
}

/// How tall a whole of so many parts is.
pub fn parts_height(parts: usize) -> f32 {
	(parts + 1) as f32 * LINE_H + 4.0
}

/// What a whole is made of, up to four parts: a bar in shades, then each with its share.
pub fn parts<H: Clone + PartialEq>(kit: &Ui<H>, area: Rect, parts: &[(&str, u32)]) {
	let total = parts.iter().map(|(_, count)| count).sum::<u32>().max(1) as f32;
	let shade = |place: usize| {
		fill(with_alpha(
			theme::ink(),
			SHADES[place.min(SHADES.len() - 1)],
		))
	};
	let mut rows = Cut::column(area, 0.0);
	let bar = rows.take(LINE_H - 8.0).top_strip(10.0);
	let canvas = kit.canvas;
	canvas.save();
	clip(canvas, rounded(bar, 5.0));
	let mut left = bar.left;
	for (place, (_, count)) in parts.iter().enumerate() {
		let wide = bar.width() * *count as f32 / total;
		let part = Rect::from_xywh(left, bar.top, (wide - 2.0).max(0.0), bar.height());
		canvas.draw_rect(part, &shade(place));
		left += wide;
	}
	canvas.restore();
	for (place, (label, count)) in parts.iter().enumerate() {
		let row = rows.take(LINE_H);
		canvas.draw_circle((row.left + 5.0, row.center_y()), 5.0, &shade(place));
		kit.text(row.trim(18.0, 0.0, 0.0, 0.0), label, look::body());
		let share = format!("{:.0}%", *count as f32 * 100.0 / total);
		kit.text(row, &share, look::strong().right());
	}
}

/// What sums some games up, for [`overview`].
pub struct Overview<'a, S> {
	pub totals: &'a Totals<S>,
	/// How the last games ended, the newest last.
	pub last: &'a [Option<bool>],
	/// What a game of them holds on average.
	pub lines: &'a [(&'a str, f32)],
	/// Each whole with what it is made of.
	pub wholes: &'a [(&'a str, &'a [(&'a str, u32)])],
}

/// A page that sums some games up, scrolled as `list` in `view`, whose right has room for the bar
/// (`BAR_STRIP`): tiles, the last games, then the averages and the wholes, unless no game was
/// counted. `compact`: on a phone held upright.
pub fn overview<H: Clone + PartialEq, S>(
	kit: &Ui<H>,
	list: H,
	view: Rect,
	compact: bool,
	shown: &Overview<S>,
) {
	let Overview {
		totals,
		lines,
		wholes,
		..
	} = shown;
	let share = |score: Score| {
		if score.games == 0 {
			("–".to_string(), String::new())
		} else if score.share().is_some() {
			(score.text(), score.count())
		} else {
			(score.count(), String::new())
		}
	};
	let tile = |label, (value, under)| Tile {
		label,
		value,
		under,
	};
	let games = totals.score.games;
	let length = format!("{:.1}", totals.turns as f32 / games.max(1) as f32);
	let (best, now) = (totals.streak.best, totals.streak.now);
	let numbers = [
		tile("Games", (games.to_string(), String::new())),
		tile("Victories", share(totals.score)),
		tile("Going first", share(totals.first)),
		tile("Going second", share(totals.second)),
		tile("Average length", (length, "turns".into())),
		tile("Best streak", (best.to_string(), format!("now {now}"))),
	];
	let across = if compact { 2 } else { numbers.len() };
	let tiles_h = tiles_height(numbers.len(), across) + 10.0;
	let lines_h = HEAD_H + lines.len() as f32 * LINE_H + 16.0;
	let whole_h = |(_, parts): &(&str, &[(&str, u32)])| HEAD_H + parts_height(parts.len());
	let wholes_h: f32 = wholes.iter().map(whole_h).sum();
	let counted = totals.counted > 0;
	let counted_h = match (counted, compact) {
		(false, _) => 0.0,
		(true, true) => lines_h + wholes_h,
		(true, false) => lines_h.max(wholes_h),
	};
	kit.scroll(list, view, tiles_h + LAST_H + counted_h, |inner| {
		let mut column = Cut::column(inner.trim(0.0, 0.0, theme::BAR_STRIP, 0.0), 0.0);
		tiles(kit, column.take(tiles_h), across, &numbers);
		last_games(kit, column.take(LAST_H), shown.last);
		if !counted {
			return;
		}
		let area = column.rest();
		let (left, right) = if compact {
			(area, area.trim(0.0, lines_h, 0.0, 0.0))
		} else {
			let [left, right] = cols!(area, 36.0; FILL, FILL);
			(left, right)
		};
		let mut rows = Cut::column(left, 0.0);
		kit.section(rows.take(HEAD_H), "In a game, on average");
		for (label, value) in *lines {
			line(kit, rows.take(LINE_H), label, &format!("{value:.1}"));
		}
		let mut rows = Cut::column(right, 0.0);
		for (title, made_of) in *wholes {
			kit.section(rows.take(HEAD_H), title);
			parts(kit, rows.take(parts_height(made_of.len())), made_of);
		}
	});
}

/// A name and its number.
pub fn line<H: Clone + PartialEq>(kit: &Ui<H>, row: Rect, label: &str, value: &str) {
	kit.text(row, label, look::body());
	kit.text(row, value, look::strong().right());
}

/// A thing and its share of victories: its name and a line about it, the share as a bar where
/// there is room and in words. Returns the place of its picture, at the left.
pub fn score_row<H: Clone + PartialEq>(
	kit: &Ui<H>,
	row: Rect,
	name: &str,
	about: &str,
	score: Score,
) -> Rect {
	let row = row.trim(0.0, 0.0, 0.0, 6.0);
	let [picture, rest] = cols!(row, 12.0; 52.0, FILL);
	let bar_w = if rest.width() > 420.0 { 130.0 } else { 0.0 };
	let [words, bar, told] = cols!(rest, 12.0; FILL, bar_w, 62.0);
	let look = look::strong().size(theme::TEXT_BODY);
	kit.text(words.top_strip(21.0), name, look);
	kit.text(words.trim(0.0, 21.0, 0.0, 0.0), about, look::small());
	if bar_w > 0.0
		&& let Some(share) = score.share()
	{
		let track = Rect::from_xywh(bar.left, bar.center_y() - 3.0, bar.width(), 6.0);
		shape(kit.canvas, rounded(track, 3.0), &fill(theme::line_hair()));
		let part = track.left_strip((track.width() * share).max(6.0));
		shape(kit.canvas, rounded(part, 3.0), &fill(theme::ink_muted()));
	}
	kit.text(told, &score.text(), look::strong().right());
	picture
}

// ==================
// MARK: One game
// ==================

const PLOT_H: f32 = 190.0;
/// The height of the curve of who was ahead, with its title and the line under it.
pub const LEAD_H: f32 = HEAD_H + PLOT_H + 48.0;
const SIDE_ROW_H: f32 = 27.0;

/// A turn of the curve: how far the player was ahead as it ended (under zero, behind), and what
/// a press on it does.
pub struct Turn<H> {
	pub number: u32,
	pub lead: f32,
	pub hit: H,
}

/// Who was ahead as each turn ended: over the middle line the player, under it the other. The
/// scale spans `least` at least, so a close game looks close; the turns `marked` have a ring.
/// `told` says what happened in a turn: under the curve, of the turn pointed at, else of the first
/// one marked, the turning point.
pub fn lead<H: Clone + PartialEq>(
	kit: &Ui<H>,
	area: Rect,
	turns: &[Turn<H>],
	least: f32,
	marked: &[usize],
	told: impl Fn(usize) -> String,
) {
	kit.section(area.top_strip(HEAD_H), "Who was ahead");
	if turns.is_empty() {
		return;
	}
	let canvas = kit.canvas;
	let plot = area.trim(0.0, HEAD_H, 0.0, 0.0).top_strip(PLOT_H);
	let chart = plot.trim(0.0, 6.0, 0.0, 22.0);
	let most = (turns.iter().map(|turn| turn.lead.abs())).fold(least, f32::max);
	let middle = chart.center_y();
	let step = chart.width() / turns.len() as f32;
	let left = |index: usize| chart.left + step * index as f32;
	let point = |index: usize| {
		let up = turns[index].lead / most * (chart.height() / 2.0 - 8.0);
		Point::new(left(index) + step / 2.0, middle - up)
	};
	let pointed = turns.iter().position(|turn| kit.over(&turn.hit));
	if let Some(index) = pointed {
		let cell = Rect::from_xywh(left(index), chart.top, step, chart.height());
		canvas.draw_rect(cell, &fill(theme::hover_fill()));
	}
	// The curve from the middle line at the start, and what lies between the two.
	let mut line = PathBuilder::new();
	line.move_to((chart.left, middle));
	for index in 0..turns.len() {
		line.line_to(point(index));
	}
	let mut under = line.clone();
	under.line_to((point(turns.len() - 1).x, middle));
	under.close();
	let (line, under) = (line.detach(), under.detach());
	let halves = [
		(chart.top, middle, theme::good()),
		(middle, chart.bottom, theme::damage()),
	];
	for (top, bottom, color) in halves {
		canvas.save();
		let half = Rect::from_ltrb(chart.left, top, chart.right, bottom);
		canvas.clip_rect(half, None, true);
		canvas.draw_path(&under, &fill(with_alpha(color, 0.3)));
		canvas.draw_path(&line, &stroke(color, 2.0));
		canvas.restore();
	}
	ui::hairline(canvas, (chart.left, middle), (chart.right, middle));
	let quiet = look::small().color(theme::ink_muted());
	kit.text(chart.top_strip(18.0), "You lead", quiet);
	kit.text(chart.bottom_strip(18.0), "They lead", quiet);
	// Every turn's number where there is room for it.
	let every = (26.0 / step).ceil().max(1.0) as usize;
	for (index, turn) in turns.iter().enumerate() {
		let at = point(index);
		if marked.contains(&index) || pointed == Some(index) {
			canvas.draw_circle(at, 7.0, &fill(theme::panel()));
			canvas.draw_circle(at, 5.5, &stroke(theme::ink(), 2.0));
		}
		if index % every == 0 {
			let under = Rect::from_xywh(at.x - 20.0, plot.bottom - 18.0, 40.0, 16.0);
			kit.text(under, &turn.number.to_string(), quiet.center());
		}
		let cell = Rect::from_xywh(left(index), plot.top, step, plot.height());
		kit.spot(cell, turn.hit.clone());
	}
	let row = Rect::from_xywh(plot.left, plot.bottom + 4.0, plot.width(), 22.0);
	let said = match (pointed, marked.first()) {
		(Some(index), _) => told(index),
		(None, Some(index)) => format!("Turning point: {}", told(*index)),
		(None, None) => "The lead never moved much".into(),
	};
	kit.text(row, &said, look::note());
}

const CARD_H: f32 = 42.0;

/// How tall the cards that did most are, with their title.
pub fn standouts_height<C>(best: &[Vec<C>; 2]) -> f32 {
	let count = best.iter().map(Vec::len).sum::<usize>().max(1);
	HEAD_H + count as f32 * CARD_H + 18.0
}

/// The cards that did most, the player's then the other's: a picture, the card's name over what it
/// did, and whose it is (`whose`). `wide` is the room of the picture and of whose it is. `draw` is
/// given a card's row and the place of its picture: it draws that and gives the name and what it
/// did.
pub fn standouts<'a, H: Clone + PartialEq, C>(
	kit: &Ui<H>,
	area: Rect,
	best: &'a [Vec<C>; 2],
	whose: [&str; 2],
	wide: (f32, f32),
	draw: impl Fn(Rect, Rect, &'a C) -> (Cow<'a, str>, String),
) {
	kit.section(area.top_strip(HEAD_H), "Standout cards");
	let mut column = Cut::column(area.trim(0.0, HEAD_H, 0.0, 0.0), 0.0);
	if best.iter().all(Vec::is_empty) {
		kit.text(column.take(24.0), "None did much.", look::note());
	}
	for (cards, whose) in best.iter().zip(whose) {
		for card in cards {
			let row = column.take(CARD_H);
			let inner = row.trim(0.0, 0.0, 0.0, 6.0);
			let [picture, words, side] = cols!(inner, 10.0; wide.0, FILL, wide.1);
			let (title, did) = draw(row, picture, card);
			let [name, about] = rows!(words, 0.0; 19.0, FILL);
			kit.text(name, &title, look::strong().size(theme::TEXT_BODY));
			kit.text(about, &did, look::small());
			let quiet = look::small().color(theme::ink_muted()).right();
			kit.text(side, whose, quiet);
		}
	}
}

/// The two sides beside each other: the player's number, what it is, the other's.
pub type SideRow = (String, &'static str, String);

/// How tall so many rows of the two sides are, with their title.
pub fn sides_height(rows: usize) -> f32 {
	HEAD_H + (rows + 1) as f32 * SIDE_ROW_H + 13.0
}

pub fn sides<H: Clone + PartialEq>(kit: &Ui<H>, area: Rect, rows: &[SideRow]) {
	kit.section(area.top_strip(HEAD_H), "Side by side");
	let whose = look::small().color(theme::ink_muted());
	let mut column = Cut::column(area.trim(0.0, HEAD_H, 0.0, 0.0), 0.0);
	let names = column.take(SIDE_ROW_H - 5.0).pad_xy(10.0, 0.0);
	kit.text(names, "You", whose);
	kit.text(names, "Opponent", whose.right());
	for (index, (mine, label, theirs)) in rows.iter().enumerate() {
		let row = column.take(SIDE_ROW_H);
		if index % 2 == 0 {
			shape(kit.canvas, rounded(row, 4.0), &fill(theme::line_hair()));
		}
		let row = row.pad_xy(10.0, 0.0);
		let value = look::strong().size(theme::TEXT_BODY);
		kit.text(row, mine, value);
		let name = Look::new(theme::TEXT_NOTE, theme::ink_muted()).center();
		kit.text(row, label, name);
		kit.text(row, theirs, value.right());
	}
}
