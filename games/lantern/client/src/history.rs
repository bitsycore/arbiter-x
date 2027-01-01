//! The pages about the games kept: the list of them, one in numbers, all of them together.

use std::rc::Rc;

use arbiter_x_kernel_lantern::cards::Kind;
use arbiter_x_kit::layout::{Area, Cut, FILL};
use arbiter_x_kit::theme::look;
use arbiter_x_kit::ui::{self, Style};
use arbiter_x_kit::widgets::{Dialog, Ui};
use arbiter_x_kit::{cols, rows, theme};
use arbiter_x_kit_card::records::{self, Act, Row};
use arbiter_x_kit_card::stats::{self, HEAD_H, LEAD_H, Overview, ROW_H, SideRow, Turn};
use arbiter_x_play::store;
use arbiter_x_play::tally;
use arbiter_x_play::words::plural;
use arbiter_x_play_lantern::stats::{CardCount, CardUse, GameStats, Numbers, PEOPLE, Scope, Side};
use arbiter_x_play_lantern::{GameRecord, Session};
use arbiter_x_table::platform;
use skia_safe::Rect;

use crate::card::Shown;
use crate::kept::{Keep, List};
use crate::pages::Page;
use crate::table::{Button, Table};
use crate::theme::tall;

/// The tabs of the Statistics page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
	#[default]
	Overview,
	Cards,
}

impl Tab {
	const ALL: [(Tab, &'static str); 2] = [(Tab::Overview, "Overview"), (Tab::Cards, "Cards")];
}

/// What the Statistics page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StatsPage {
	pub tab: Tab,
	pub scope: Scope,
}

/// The least the curve's scale spans on each side, in life: a close game looks close.
const LEAST_LEAD: f32 = 6.0;
/// The cards the page of them lists.
const CARDS_SHOWN: usize = 60;

/// The end date and time, on the player's clock.
pub(crate) fn when(at: u64) -> String {
	store::dated(at, platform::utc_offset(at))
}

/// "The bot", or who the other player was.
fn rival(record: &GameRecord) -> &str {
	record.person.as_deref().unwrap_or("The bot")
}

/// What happened in a turn, under the curve.
fn turn_line(stats: &GameStats, place: usize, rival: &str) -> String {
	let turn = &stats.turns[place];
	let whose = match (turn.mine, rival) {
		(true, _) => "yours".to_string(),
		(false, "The bot") => "the bot's".to_string(),
		(false, name) => format!("{name}'s"),
	};
	let mut parts = vec![format!("Turn {}, {whose}", turn.number)];
	for (side, name) in ["You", rival].iter().enumerate() {
		if turn.damage[side] > 0 {
			parts.push(format!("{name} dealt {} damage", turn.damage[side]));
		}
	}
	for (side, name) in ["You", rival].iter().enumerate() {
		if turn.lost[side] > 0 {
			parts.push(format!("{name} lost {}", plural(turn.lost[side], "unit")));
		}
	}
	if parts.len() == 1 {
		parts.push(plural(turn.played, "card") + " played");
	}
	parts.join(" · ")
}

fn side_rows(stats: &GameStats, life: [i32; 2]) -> Vec<SideRow> {
	let [mine, theirs] = &stats.sides;
	let count = |of: fn(&Side) -> u32, label| (of(mine).to_string(), label, of(theirs).to_string());
	let kinds = |side: &Side| format!("{} · {} · {}", side.units, side.spells, side.gear);
	let life = life.map(|life| life.max(0).to_string());
	let [mine_left, theirs_left] = life;
	vec![
		(mine_left, "Life", theirs_left),
		count(|side| side.damage, "Damage dealt"),
		count(|side| side.broke, "Shields broken"),
		count(|side| side.healed, "Life gained"),
		count(|side| side.energy, "Energy spent"),
		count(|side| side.drawn, "Cards drawn"),
		count(Side::played, "Cards played"),
		(kinds(mine), "Units · Spells · Gear", kinds(theirs)),
		count(|side| side.lanterns, "Lanterns lit"),
		count(|side| side.attacks, "Attacks"),
		count(|side| side.lost, "Units lost"),
	]
}

/// The cards of a side that did most, the best first.
fn standouts(side: &Side, most: usize) -> Vec<&CardCount> {
	let worth = |card: &CardCount| card.damage + card.killed * 3;
	tally::standouts(&side.cards, most, worth)
}

fn deeds(card: &CardCount) -> String {
	let dealt = (card.damage > 0).then(|| format!("{} damage", card.damage));
	let beat = (card.killed > 0).then(|| format!("{} killed", plural(card.killed, "unit")));
	let said: Vec<String> = [dealt, beat].into_iter().flatten().collect();
	said.join(" · ")
}

impl Table {
	/// The panel of a page of games: all the room under its bar.
	fn games_panel(&self) -> Rect {
		let side = if self.compact() { 10.0 } else { 40.0 };
		let room = Rect::from_wh(self.width, self.height).trim(side, 86.0, side, 24.0);
		room.middle_strip(room.width().min(1160.0))
	}

	// ==================
	// MARK: The list
	// ==================

	pub(crate) fn draw_games(&self, kit: &Ui<Button>) {
		let page = Rect::from_wh(self.width, self.height);
		let bar = kit.top_bar(page, "History", Button::Back);
		let import = bar.right_strip(if self.compact() { 86.0 } else { 130.0 });
		kit.button(import, "Import", Style::Normal, Button::Kept(Keep::Import));
		let panel = self.games_panel();
		ui::panel(kit.canvas, panel, false);
		let saves = self.games.saves.iter().enumerate();
		let saves = saves.map(|(place, saved)| save_row(place, &saved.record));
		let finished = self.games.finished.iter().enumerate();
		let finished = finished.map(|(place, saved)| game_row(place, &saved.record));
		let rows: Vec<Row<Button>> = saves.chain(finished).collect();
		if rows.is_empty() {
			kit.empty(
				panel,
				"No game yet",
				"A game you finish, save or leave is kept here.",
				Some(("Play a game", Button::Page(Page::Play))),
			);
		} else {
			records::draw(kit, Button::Rows, panel, self.compact(), &rows);
		}
		if let Some((list, place)) = self.games.removing {
			let title = match list {
				List::Saves => self.games.saves.get(place),
				List::Finished => self.games.finished.get(place),
			};
			let title = title.map_or_else(String::new, |saved| saved.record.title());
			let dialog = Dialog::new("Remove this game?")
				.text(&title)
				.button("Remove", Style::Danger, Button::Kept(Keep::Removed))
				.button("Keep", Style::Normal, Button::Kept(Keep::Stay))
				.outside(Button::Kept(Keep::Stay));
			kit.dialog(dialog);
		}
	}

	// ==================
	// MARK: One game
	// ==================

	pub(crate) fn draw_game(&self, kit: &Ui<Button>) {
		let page = Rect::from_wh(self.width, self.height);
		let bar = kit.top_bar(page, "The game", Button::Back);
		let panel = self.games_panel();
		ui::panel(kit.canvas, panel, false);
		let Some(shown) = &self.games.shown else {
			return;
		};
		let Ok(stats) = &shown.stats else {
			kit.empty(
				panel,
				"No numbers for this game",
				"It was played with other rules or cards, and no longer plays again.",
				None,
			);
			return;
		};
		let watch = bar.right_strip(if self.compact() { 86.0 } else { 130.0 });
		let from_start = Button::Kept(Keep::WatchAt(0));
		kit.button(watch, "Watch", Style::Normal, from_start);
		let record = &shown.record;
		let compact = self.compact();
		let mut view = panel.pad_xy(if compact { 14.0 } else { 24.0 }, 16.0);
		view.right += theme::BAR_STRIP;
		let sides = side_rows(stats, record.life);
		let sides_h = stats::sides_height(sides.len());
		let best = [standouts(&stats.sides[0], 5), standouts(&stats.sides[1], 3)];
		let cards_h = stats::standouts_height(&best);
		let title_h = 74.0;
		let high = title_h
			+ if compact {
				LEAD_H + sides_h + cards_h
			} else {
				(LEAD_H + cards_h).max(sides_h)
			};
		kit.scroll(Button::Rows, view, high, |inner| {
			let area = inner.trim(0.0, 0.0, theme::BAR_STRIP, 0.0);
			draw_title(kit, area.top_strip(title_h), record);
			let area = area.trim(0.0, title_h, 0.0, 0.0);
			let (left, right) = if compact {
				(area, area.trim(0.0, LEAD_H + cards_h, 0.0, 0.0))
			} else {
				let [left, right] = cols!(area, 40.0; FILL, 380.0);
				(left, right)
			};
			let mut column = Cut::column(left, 0.0);
			let turns: Vec<Turn<Button>> = (stats.turns.iter())
				.map(|turn| Turn {
					number: turn.number,
					lead: turn.lead as f32,
					hit: Button::Kept(Keep::WatchAt(turn.at)),
				})
				.collect();
			let marked = stats.turning_points(3);
			let told = |place| turn_line(stats, place, rival(record));
			stats::lead(kit, column.take(LEAD_H), &turns, LEAST_LEAD, &marked, told);
			let whose = ["You", rival(record)];
			let room = column.take(cards_h);
			stats::standouts(
				kit,
				room,
				&best,
				whose,
				(26.0, 60.0),
				|_, picture, count| {
					self.small_card(kit, picture, count.kind);
					((&self.library.card(count.kind).name).into(), deeds(count))
				},
			);
			stats::sides(kit, right.top_strip(sides_h), &sides);
		});
	}

	/// A card in a row of a list, as tall as the row lets it.
	fn small_card(&self, kit: &Ui<Button>, room: Rect, card: Kind) {
		let width = room
			.width()
			.min(room.height() * room.width() / tall(room.width()));
		let rect = Rect::from_xywh(room.left, room.top, width, tall(width));
		(self.faces).draw(kit.text, kit.canvas, rect, card, Shown::default());
	}

	// ==================
	// MARK: Every game
	// ==================

	pub(crate) fn draw_stats(&self, kit: &Ui<Button>) {
		let page = Rect::from_wh(self.width, self.height);
		kit.top_bar(page, "Statistics", Button::Back);
		let area = self.games_panel();
		let StatsPage { tab, scope } = self.games.stats;
		if self.games.sums.is_empty() {
			ui::panel(kit.canvas, area, false);
			kit.empty(
				area,
				"No game yet",
				"The games you finish are counted here, on this device only.",
				Some(("Play a game", Button::Page(Page::Play))),
			);
			return;
		}
		let mut column = Cut::column(area, 10.0);
		self.draw_scope(kit, column.take(36.0), scope);
		let tabs = Tab::ALL.map(|(to, label)| {
			let hit = Button::Stats(StatsPage { tab: to, scope });
			(label, tab == to, hit)
		});
		kit.tabs(column.take(40.0), 140.0, tabs);
		let panel = column.rest();
		ui::panel(kit.canvas, panel, false);
		let numbers = self.numbers(scope);
		if numbers.won.is_empty() {
			kit.empty(panel, "No game like this", "Show other games above.", None);
			return;
		}
		let compact = self.compact();
		let mut view = panel.pad_xy(if compact { 12.0 } else { 22.0 }, 16.0);
		view.right += theme::BAR_STRIP;
		match tab {
			Tab::Overview => overview(kit, view, &numbers, compact),
			Tab::Cards => self.draw_cards_used(kit, view, &numbers.cards),
		}
	}

	/// The numbers of the games of `scope`, worked out once until the games or the page change.
	pub(crate) fn numbers(&self, scope: Scope) -> Rc<Numbers> {
		let mut kept = self.games.numbers.borrow_mut();
		match &*kept {
			Some((of, numbers)) if *of == scope => numbers.clone(),
			_ => {
				let now = arbiter_x_play::host::unix_seconds();
				let numbers = Numbers::of(&self.games.sums, scope, now);
				let numbers = Rc::new(numbers);
				*kept = Some((scope, numbers.clone()));
				numbers
			}
		}
	}

	/// Which games count: against whom, how long ago.
	fn draw_scope(&self, kit: &Ui<Button>, row: Rect, scope: Scope) {
		let tab = self.games.stats.tab;
		let to = |scope: Scope| Button::Stats(StatsPage { tab, scope });
		let levels = Session::levels().iter().map(|level| level.name);
		let levels: Vec<&'static str> = levels.chain([PEOPLE]).collect();
		let label = |level: &&'static str| if *level == PEOPLE { "People" } else { level };
		let labels: Vec<&str> = std::iter::once("Everyone")
			.chain(levels.iter().map(label))
			.collect();
		let chosen = levels.iter().position(|level| scope.level == Some(level));
		let [left, _, right] = cols!(row, 12.0; 170.0, FILL, 200.0);
		let hit = |place: usize| {
			let level = place.checked_sub(1).map(|place| levels[place]);
			to(Scope { level, ..scope })
		};
		let chosen = chosen.map_or(0, |place| place + 1);
		kit.dropdown(left, &labels, chosen, Button::StatsLevels, hit);
		let periods = [("All time", false), ("30 days", true)];
		kit.segments(
			right,
			periods.map(|(label, recent)| {
				(label, scope.recent == recent, to(Scope { recent, ..scope }))
			}),
		);
	}

	fn draw_cards_used(&self, kit: &Ui<Button>, view: Rect, used: &[CardUse]) {
		let used = &used[..used.len().min(CARDS_SHOWN)];
		if used.is_empty() {
			let why = "These games no longer play again with this version.";
			kit.empty(view, "No card counted", why, None);
			return;
		}
		let high = HEAD_H + used.len() as f32 * ROW_H;
		kit.scroll(Button::Rows, view, high, |inner| {
			let mut rows = Cut::column(inner.trim(0.0, 0.0, theme::BAR_STRIP, 0.0), 0.0);
			let head = rows.take(HEAD_H);
			kit.section(head, "Most played");
			let quiet = look::small().color(theme::ink_muted()).right();
			kit.text(head.top_strip(20.0), "won when played", quiet);
			for count in used {
				let row = rows.take(ROW_H);
				if !kit.visible(row) {
					continue;
				}
				let line = format!("Played {}", plural(count.played, "time"));
				let kind = self.library.named(&count.card);
				let title = kind.map_or("A card of another version", |kind| {
					self.library.card(kind).name.as_str()
				});
				let picture = stats::score_row(kit, row, title, &line, count.score);
				if let Some(kind) = kind {
					self.small_card(kit, picture, kind);
				}
			}
		});
	}
}

/// The life both players had left: "7 · 0".
fn score(record: &GameRecord) -> String {
	let [mine, theirs] = record.life.map(|life| life.max(0));
	format!("{mine} · {theirs}")
}

/// A finished game: its result, Watch (the whole row), Statistics, Export and Remove.
fn game_row(place: usize, record: &GameRecord) -> Row<Button> {
	let turns = plural(record.turns, "turn");
	Row {
		title: record.title(),
		detail: format!("{turns} · {}", when(record.finished)),
		mark: (record.result().to_string(), score(record)),
		color: if record.won == Some(true) {
			theme::good()
		} else {
			theme::damage()
		},
		hit: Button::Kept(Keep::Watch(place)),
		main: "Watch",
		acts: vec![
			Act::new("Statistics", Some("#"), Button::Kept(Keep::Open(place))).wide(100.0),
			Act::new(
				"Export",
				Some("↑"),
				Button::Kept(Keep::Export(List::Finished, place)),
			),
			Act::new(
				"Remove",
				Some("✕"),
				Button::Kept(Keep::Remove(List::Finished, place)),
			),
		],
	}
}

/// A saved game: where it stands, Resume (the whole row), Invite, Export and Remove.
fn save_row(place: usize, record: &GameRecord) -> Row<Button> {
	Row {
		title: record.title(),
		detail: format!("Saved {}", when(record.finished)),
		mark: (
			record.result().to_string(),
			format!("Turn {} · {}", record.turns, score(record)),
		),
		color: theme::accent(),
		hit: Button::Kept(Keep::Take(place)),
		main: "Resume",
		acts: vec![
			Act::new("Invite", Some("+"), Button::Kept(Keep::Invite(place))),
			Act::new(
				"Export",
				Some("↑"),
				Button::Kept(Keep::Export(List::Saves, place)),
			),
			Act::new(
				"Remove",
				Some("✕"),
				Button::Kept(Keep::Remove(List::Saves, place)),
			),
		],
	}
}

fn draw_title(kit: &Ui<Button>, area: Rect, record: &GameRecord) {
	let [head, line] = rows!(area.top_strip(62.0), 2.0; 36.0, 20.0);
	let title = format!("{} · {}", record.result(), record.title());
	kit.text(head, &title, look::title());
	let (turns, when) = (plural(record.turns, "turn"), when(record.finished));
	let said = format!("{} life · {turns} · {when}", score(record));
	kit.text(line, &said, look::note());
}

/// The numbers that sum up the games, then what a game of them holds.
fn overview(kit: &Ui<Button>, view: Rect, numbers: &Numbers, compact: bool) {
	let totals = &numbers.totals;
	let last: Vec<Option<bool>> = numbers.won.iter().copied().map(Some).collect();
	let sums = &totals.sums;
	let lines = [
		("Damage dealt", sums.damage),
		("Damage taken", sums.taken),
		("Shields broken", sums.broke),
		("Life gained", sums.healed),
		("Energy spent", sums.energy),
		("Cards played", sums.played()),
		("Attacks", sums.attacks),
	]
	.map(|(label, sum)| (label, totals.each(sum)));
	let kinds = [
		("Units", sums.units),
		("Spells", sums.spells),
		("Gear", sums.gear),
		("Lanterns", sums.lanterns),
	];
	let shown = Overview {
		totals,
		last: &last,
		lines: &lines,
		wholes: &[("Cards played", &kinds)],
	};
	stats::overview(kit, Button::Rows, view, compact, &shown);
}
