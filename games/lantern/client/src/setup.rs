//! The page that starts a game: whom it is against, and the bot's level or where the other
//! player is found.

use arbiter_x_kit::layout::{Area, Cut};
use arbiter_x_kit::para::Set;
use arbiter_x_kit::widgets::Ui;
use arbiter_x_kit::{theme, ui};
use arbiter_x_play_lantern::Session;
use arbiter_x_play_lantern::record::level_name;
use skia_safe::Rect;

use crate::online::With;
use crate::table::{Button, Table};

const ROW_H: f32 = 88.0;

pub fn draw(table: &Table, kit: &Ui<Button>) {
	let inside = table.draw_column(kit);
	let bar = Rect::from_ltrb(inside.left - 24.0, 0.0, inside.right + 24.0, 80.0);
	let title = match table.lobby() {
		Some(lobby) if !lobby.room.is_empty() => lobby.room.as_str(),
		Some(_) => "Room",
		None => "New game",
	};
	kit.top_bar(bar, title, Button::Back);
	let mut column = Cut::column(inside.trim(0.0, 96.0, 0.0, 0.0), 0.0);
	let mut row = |label: &str| {
		let row = column.take(ROW_H);
		let (y, ink) = (row.top + 10.0, theme::ink_label());
		(kit.text).label(kit.canvas, label, row.left, y, theme::TEXT_S, ink);
		row.trim(0.0, 20.0, 0.0, 0.0).top_strip(46.0)
	};
	let with = table.online.with;
	if table.lobby().is_none() {
		let mut ways = With::ALL.to_vec();
		ways.retain(|(to, _)| !(table.online.hosted && *to == With::Network));
		let ways = (ways.into_iter()).map(|(to, label)| (label, to == with, Button::With(to)));
		kit.segments(row("Against"), ways);
	}
	if with != With::Bot {
		table.draw_meeting(kit, &mut column);
		return;
	}
	let levels = Session::levels().iter().enumerate();
	kit.segments(
		row("The bot"),
		levels.map(|(place, level)| {
			let used = table.start.level == place;
			(level_name(level.name), used, Button::Level(place))
		}),
	);
	let play = column.take(76.0).trim(0.0, 6.0, 0.0, 12.0);
	kit.button(play, "Play", ui::Style::Primary, Button::Play);
	let words = "Each of you is dealt 20 cards of the Low End and 20 of the High End, at random. \
		You choose the pile each time you draw.";
	let set = Set::new(theme::TEXT_BODY, theme::ink_muted());
	kit.wrap(column.skip(10.0).take(80.0), words, &set);
}
