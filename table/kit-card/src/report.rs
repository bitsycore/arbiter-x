//! The page of a bug report (`arbiter_x_play::report` is what is behind): the player's words,
//! what goes with them, and the game they are about. What a game says of itself is the game's.

use arbiter_x_kit::input::Rule;
use arbiter_x_kit::layout::{Anchor, Area, Cut};
use arbiter_x_kit::para::Set;
use arbiter_x_kit::theme::{self, look};
use arbiter_x_kit::ui::{self, Style};
use arbiter_x_kit::widgets::{Entry, Ui};
use arbiter_x_play::report::{Form, From, Game, TEXT_MAX};
use skia_safe::Rect;

const SEND_W: f32 = 170.0;
const ROW_H: f32 = 64.0;
const GAP: f32 = 8.0;
/// Room right of the rows, for the list's bar.
const BAR: f32 = 11.0;
/// Said before it is sent.
const WITH_IT: &str =
	"Sent with it: your name, the version, this device, your settings and the end of the log.";

/// What the field of the words takes.
pub const WORDS: Rule = Rule {
	max: TEXT_MAX,
	keep: |letter| letter == '\n' || !letter.is_control(),
};

/// What the page's parts answer to.
pub struct Hits<H> {
	pub words: H,
	pub send: H,
	/// The list of the games, scrolled.
	pub list: H,
}

/// A game as a row of the list.
pub struct Row {
	/// Its decks.
	pub title: String,
	pub detail: String,
	/// How it ended.
	pub result: String,
}

/// The page in `panel`. `narrow`: the button under what goes with the words, not beside it.
/// `row` says what a game is, `choose` what choosing it does.
pub fn draw<H: Clone + PartialEq, R>(
	kit: &Ui<H>,
	panel: Rect,
	narrow: bool,
	form: &Form<R>,
	hits: Hits<H>,
	row: impl Fn(&R) -> Row,
	choose: impl Fn(Option<usize>) -> H,
) {
	ui::panel(kit.canvas, panel, false);
	let mut column = Cut::column(panel.pad_xy(18.0, 18.0), 10.0);
	kit.area(
		column.take((panel.height() * 0.32).max(110.0)),
		&form.text,
		"What happened, and what should have?",
		hits.words,
	);
	// From the bottom: Send, and what goes with it or why it was not sent.
	let foot = column.take_end(theme::BUTTON_PRIMARY_H);
	let (send, note) = if narrow {
		(foot, column.take_end(38.0))
	} else {
		(
			foot.right_strip(SEND_W),
			foot.trim(0.0, 0.0, SEND_W + 16.0, 0.0),
		)
	};
	let (said, ink) = if form.trouble.is_empty() {
		(WITH_IT, theme::ink_muted())
	} else {
		(form.trouble.as_str(), theme::danger_ink())
	};
	let set = Set::new(theme::TEXT_NOTE, ink);
	let height = kit.text.wrapped(said, note.width(), &set).height();
	let note = note.place((note.width(), height), Anchor::Start, Anchor::Middle);
	kit.wrap(note, said, &set);
	kit.disable(!form.ready());
	let label = if form.sending() { "Sending…" } else { "Send" };
	kit.button(send, label, Style::Primary, hits.send);
	kit.disable(false);
	kit.text(column.take(24.0), "The game it is about", look::heading());
	games(kit, column.rest(), form, hits.list, row, choose);
}

fn games<H: Clone + PartialEq, R>(
	kit: &Ui<H>,
	view: Rect,
	form: &Form<R>,
	list: H,
	row: impl Fn(&R) -> Row,
	choose: impl Fn(Option<usize>) -> H,
) {
	let choices = form.choices();
	let step = ROW_H + GAP;
	let view = view.trim(0.0, 0.0, -BAR, 0.0);
	kit.scroll(list, view, choices.len() as f32 * step - GAP, |inner| {
		for (place, choice) in choices.enumerate() {
			let top = inner.top + place as f32 * step;
			let rect = Rect::from_xywh(inner.left, top, inner.width() - BAR, ROW_H);
			if !kit.visible(rect) {
				continue;
			}
			let game: Option<&Game<R>> = choice.and_then(|at| form.games.get(at));
			let said = game.map(|game| row(&game.record));
			let mark = match (game.map(|game| game.from), &said) {
				(Some(From::Table), _) => "On the table",
				(Some(From::Save), _) => "Unfinished",
				(Some(From::Finished), Some(said)) => said.result.as_str(),
				_ => "No game",
			};
			let (title, detail) = said
				.as_ref()
				.map_or(("", ""), |said| (&said.title, &said.detail));
			let chosen = form.about == choice;
			let state = kit.spot(rect, choose(choice));
			let bar = if chosen {
				theme::accent()
			} else {
				theme::line_soft()
			};
			kit.entry(
				rect,
				Entry::new(title, detail)
					.mark(mark, "")
					.bar(bar)
					.lit(chosen || state.hover),
			);
		}
	});
}
