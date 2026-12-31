//! A bug report: its page, with the game on the table in it, sent to the server of online
//! games, which keeps it. What is behind it is shared (`arbiter_x_play::report`,
//! `arbiter_x_kit_card::report`, `arbiter_x_table::report`).

use arbiter_x_kernel_lantern::cards::RULESET;
use arbiter_x_kit::input::Kind;
use arbiter_x_kit::layout::Area;
use arbiter_x_kit::widgets::Ui;
use arbiter_x_kit_card::report::{self, Hits, Row};
use arbiter_x_play::meeting::relay::{ReportFile, player_tag};
use arbiter_x_play::report::{Form, From};
use arbiter_x_play_lantern::GameRecord;
use skia_safe::Rect;

use crate::history::when;
use crate::pages::Page;
use crate::table::{Button, Table};

const PANEL_W: f32 = 860.0;

/// What the page's parts do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Report {
	/// The field of the player's words.
	Words,
	/// The game it is about, by its place among the form's.
	About(Option<usize>),
	Send,
}

impl Table {
	/// The game on the table or left there, and whether it is over: one watched is the whole
	/// game, not the part seen.
	fn game_reported(&self) -> Option<(GameRecord, bool)> {
		let session = self.session.as_ref()?;
		if session.watched() {
			return self.games.watched.clone().map(|record| (record, true));
		}
		Some((GameRecord::of(session), session.over()))
	}

	/// The page opens: from a game, with that game chosen.
	pub(crate) fn opens_report(&mut self) {
		// One that is over is listed with the others.
		let game = if self.from_table || self.game_waits() {
			self.game_reported()
		} else {
			None
		};
		let (saves, finished) = (self.games.saves.clone(), self.games.finished.clone());
		self.report.opens(game, self.from_table, saves, finished);
		self.input.scroll_reset(&Button::Rows);
		// A finger's keyboard would cover the games: it comes when the field is touched.
		if !self.input.touch {
			(self.input).set_focus(Button::Report(Report::Words), Kind::Area);
		}
	}

	pub(crate) fn act_report(&mut self, act: Report) {
		match act {
			Report::Words => {}
			Report::About(place) => self.report.about = place,
			Report::Send => {
				let address = self.server();
				let mut form = std::mem::take(&mut self.report);
				if form.send(address, |form| self.report_files(form)) {
					self.input.blur();
				}
				self.report = form;
			}
		}
	}

	/// The report as it is sent: the player's words, the game chosen, and what this program
	/// knows of itself.
	pub(crate) fn report_files(&self, form: &Form<GameRecord>) -> Result<Vec<ReportFile>, String> {
		let game = form.game();
		let record = game.map(|game| game.record.exported()).transpose()?;
		let mut place = vec![
			("Window", format!("{:.0}x{:.0}", self.width, self.height)),
			("Touch", self.input.touch.to_string()),
		];
		if game.is_some_and(|game| game.from == From::Table)
			&& let Some(session) = &self.session
		{
			let answers = session.answers();
			place.push(match &session.replay {
				Some(replay) => (
					"Replay",
					format!("step {answers} of {}", replay.journal.len()),
				),
				None => ("Game", format!("after {answers} answers")),
			});
		}
		// The id itself is a secret of this player's: a tag made from it tells them apart.
		let id = self.player_id().map(|id| player_tag(&id));
		let report = arbiter_x_table::report::Report {
			game: RULESET,
			message: &form.text,
			player: (id.as_deref().unwrap_or_default(), self.online.name.trim()),
			about: &self.facts(),
			place: &place,
			settings: &self.settings().text(),
			record,
		};
		Ok(report.files())
	}

	/// The server's answer to the report sent. True when it came.
	pub(crate) fn report_answered(&mut self) -> bool {
		let Some(took) = self.report.poll() else {
			return false;
		};
		if took {
			self.input.toast("Report sent. Thank you!");
		} else if !self.at_setup || self.page != Page::Report {
			// The page says it by itself.
			self.input.toast(self.report.trouble.clone());
		}
		true
	}

	pub(crate) fn draw_report(&self, kit: &Ui<Button>) {
		let page = Rect::from_wh(self.width, self.height);
		kit.top_bar(page, "Report a bug", Button::Back);
		let side = if self.compact() { 10.0 } else { 40.0 };
		let room = page.trim(side, 86.0, side, 24.0);
		let panel = room.middle_strip(room.width().min(PANEL_W));
		let hits = Hits {
			words: Button::Report(Report::Words),
			send: Button::Report(Report::Send),
			list: Button::Rows,
		};
		let row = |record: &GameRecord| Row {
			title: record.title(),
			detail: format!("Turn {} · {}", record.turns, when(record.finished)),
			result: record.result().into(),
		};
		let choose = |place| Button::Report(Report::About(place));
		report::draw(kit, panel, self.compact(), &self.report, hits, row, choose);
	}
}
