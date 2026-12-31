//! The player's games: the one running is kept after every change, those left or saved can be
//! taken up, the finished ones are counted and watched again.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use arbiter_x_kit::sound;
use arbiter_x_kit_card::timeline::{self, Hits, Now, Timeline};
use arbiter_x_play::autosave::Autosave;
use arbiter_x_play::{exported, files, store, summaries};
use arbiter_x_play_lantern::record::Saved;
use arbiter_x_play_lantern::stats::{GameStats, Numbers, Scope, Summary};
use arbiter_x_play_lantern::{GameRecord, Session};
use arbiter_x_table::platform;
use skia_safe::Rect;

use arbiter_x_kit::layout::Area;
use arbiter_x_kit::widgets::Ui;

use crate::history::StatsPage;
use crate::layout::PAD;
use crate::pages::Page;
use crate::table::{BOT_PACE, Button, Table};
use crate::theme::RAIL_W;

/// How tall the bar over a watched game is.
const TIMELINE_H: f32 = 80.0;

/// A button about the games kept, or over the one watched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
	/// The running game, to take up later.
	Save,
	/// A game by its place in its list: one saved, taken up.
	Take(usize),
	/// Opened to someone, who takes its other seat.
	Invite(usize),
	/// A finished one, watched, or its page.
	Watch(usize),
	Open(usize),
	Export(List, usize),
	/// Asked again, and then answered.
	Remove(List, usize),
	Removed,
	Stay,
	/// A game from the clipboard.
	Import,
	/// The page of the game that just ended.
	Last,
	/// The game shown, watched from a step.
	WatchAt(usize),
	/// The bar over a watched game: its track is held and dragged.
	Play,
	Track,
	Speed,
	Leave,
}

/// A list of the History page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
	Saves,
	Finished,
}

/// The game a page shows.
pub struct GamePage {
	pub record: GameRecord,
	/// Its numbers, or why it no longer plays again.
	pub stats: Result<GameStats, String>,
}

/// The games kept, and the pages about them.
#[derive(Default)]
pub struct Games {
	/// Where they are: nowhere for a screenshot or a test.
	folder: Option<PathBuf>,
	autosave: Autosave,
	pub saves: Vec<Saved>,
	pub finished: Vec<Saved>,
	pub sums: Vec<Summary>,
	/// The numbers the Statistics page shows, and the games they are of: worked out when it
	/// draws them first.
	pub numbers: RefCell<Option<(Scope, Rc<Numbers>)>>,
	pub shown: Option<GamePage>,
	pub stats: StatsPage,
	/// The running game, while another is watched.
	aside: Option<Session>,
	/// The game watched, whole.
	pub watched: Option<GameRecord>,
	/// To remove, once the player says so again.
	pub removing: Option<(List, usize)>,
	/// The clipboard's text is awaited, to take a game in.
	importing: bool,
}

impl Drop for Games {
	/// The last change is written before the program ends.
	fn drop(&mut self) {
		self.autosave.flush();
	}
}

impl Games {
	/// Waits until the running game is written.
	#[cfg(test)]
	pub(crate) fn flush(&self) {
		self.autosave.flush();
	}

	fn read(&mut self) {
		if let Some(folder) = &self.folder {
			self.numbers.take();
			self.saves = store::saves(folder);
			self.finished = store::list(folder);
			self.sums = summaries::load(folder);
		}
	}

	fn list(&self, list: List) -> &[Saved] {
		match list {
			List::Saves => &self.saves,
			List::Finished => &self.finished,
		}
	}
}

impl Table {
	// ==================
	// MARK: Kept as it is played
	// ==================

	/// Keeps the games in `folder` from now on, and takes up the one left running there: it
	/// waits behind the first page.
	pub(crate) fn keeps_games(&mut self, folder: &Path) {
		self.games.folder = Some(folder.to_path_buf());
		self.games.read();
		let Some(record) = store::load_current::<GameRecord>(folder) else {
			return;
		};
		match Session::take_up(self.library.clone(), &record, || self.player_id()) {
			Ok(session) => {
				if let Some(note) = record.taken_apart(&session) {
					self.input.toast(note);
				}
				self.session = Some(session);
				self.asked();
			}
			Err(error) => {
				self.input
					.toast(format!("The game left running can't go on: {error}"));
				(self.games.autosave).remove(store::current_path(folder));
			}
		}
	}

	/// Says once why the running game could not be written, when it could not.
	pub(crate) fn tells_unkept(&mut self) -> bool {
		let Some(why) = self.games.autosave.failure() else {
			return false;
		};
		self.input.toast(format!("The game is not saved: {why}"));
		true
	}

	/// The game changed: the running one is written, one that ended goes with the finished ones
	/// and is counted.
	pub(crate) fn keep_game(&mut self) {
		let (Some(folder), Some(session)) = (&self.games.folder, &self.session) else {
			return;
		};
		if session.watched() {
			return;
		}
		let current = store::current_path(folder);
		let record = GameRecord::of(session);
		if !session.over() {
			let text = move || serde_json::to_string(&record).ok();
			self.games.autosave.write(current, text);
			return;
		}
		self.games.autosave.remove(current);
		let stats = GameStats::of(&self.library, &record);
		let summary = Summary::of(&self.library, &record, stats.as_ref().ok());
		let kept = store::save(folder, &record)
			.and_then(|_| summaries::add(folder, summary.into_iter().collect()));
		if let Err(error) = kept {
			self.input.toast(format!("This game was not kept: {error}"));
		}
		self.games.shown = Some(GamePage { record, stats });
		self.games.read();
	}

	/// Another game begins: the one under way goes with those to take up, unless it has no
	/// choice of the player's or was saved as it is.
	pub(crate) fn leave_game(&mut self) {
		let Some(session) = self.session.as_ref().filter(|_| self.game_waits()) else {
			return;
		};
		let saved = |save: &Saved| {
			save.record.seed == session.deal.seed && save.record.journal == session.journal()
		};
		if session.steps().is_empty() || self.games.saves.iter().any(saved) {
			return;
		}
		if self.save_game() {
			self.input.toast("The game you left is in History");
		}
	}

	/// Saves the running game to take up later. False when there is none, or nowhere to.
	fn save_game(&mut self) -> bool {
		let (Some(folder), Some(session)) = (&self.games.folder, &self.session) else {
			return false;
		};
		let saved = store::save_as(folder, &GameRecord::of(session));
		if let Err(error) = &saved {
			self.input
				.toast(format!("This game was not saved: {error}"));
		}
		self.games.read();
		saved.is_ok()
	}

	/// Whether the running game can be saved: it is kept somewhere.
	pub(crate) fn can_save(&self) -> bool {
		self.games.folder.is_some() && self.game_waits()
	}

	// ==================
	// MARK: The buttons
	// ==================

	pub(crate) fn act_kept(&mut self, button: Keep) {
		match button {
			Keep::Save => {
				if self.save_game() {
					self.input.toast("Game saved: History lists it");
				}
				self.open = None;
			}
			Keep::Take(place) => self.take_up(place),
			Keep::Invite(place) => {
				if let Some(saved) = self.games.saves.get(place) {
					self.invite(saved.record.clone());
				}
			}
			Keep::Watch(place) => {
				if let Some(saved) = self.games.finished.get(place) {
					self.watch(&saved.record.clone(), 0);
				}
			}
			Keep::WatchAt(at) => {
				if let Some(shown) = &self.games.shown {
					self.watch(&shown.record.clone(), at);
				}
			}
			Keep::Open(place) => {
				if let Some(saved) = self.games.finished.get(place) {
					let record = saved.record.clone();
					let stats = GameStats::of(&self.library, &record);
					self.games.shown = Some(GamePage { record, stats });
					self.show(Page::Game);
				}
			}
			Keep::Last => self.show(Page::Game),
			Keep::Export(list, place) => self.export(list, place),
			Keep::Remove(list, place) => self.games.removing = Some((list, place)),
			Keep::Removed => self.remove(),
			Keep::Stay => self.games.removing = None,
			Keep::Import => {
				self.games.importing = true;
				if !platform::clipboard::request() {
					self.input.toast("Paste the game with Ctrl+V");
				}
			}
			Keep::Play => {
				let replay = self.session.as_mut().and_then(|now| now.replay.as_mut());
				if replay.is_some_and(arbiter_x_play_lantern::session::Replay::toggle) {
					self.go(0);
				}
			}
			Keep::Speed => {
				if let Some(replay) = self.session.as_mut().and_then(|now| now.replay.as_mut()) {
					replay.cycle_speed();
				}
			}
			Keep::Track => {}
			Keep::Leave => self.leave_watched(),
		}
	}

	fn take_up(&mut self, place: usize) {
		let Some(saved) = self.games.saves.get(place) else {
			return;
		};
		let record = saved.record.clone();
		if !self.free() {
			return;
		}
		match Session::take_up(self.library.clone(), &record, || self.player_id()) {
			Ok(session) => {
				self.leave_game();
				if let Some(note) = record.taken_apart(&session) {
					self.input.toast(note);
				}
				if let Some(name) = &record.person {
					self.input.toast(format!("A bot plays for {name} now"));
				}
				self.enter(session);
				self.keep_game();
			}
			Err(error) => (self.input).toast(format!("This game can't go on: {error}")),
		}
	}

	fn export(&mut self, list: List, place: usize) {
		let Some(saved) = self.games.list(list).get(place) else {
			return;
		};
		let folder = self.games.folder.as_ref().map(|dir| dir.join("exports"));
		let name = exported::file_name(&saved.record);
		let said = match saved.record.exported() {
			Ok(text) => platform::hand_over(folder.as_deref(), &name, &text, !cfg!(test)),
			Err(error) => format!("Not exported: {error}"),
		};
		self.input.toast(said);
	}

	fn remove(&mut self) {
		let Some((list, place)) = self.games.removing.take() else {
			return;
		};
		let removed = self.games.list(list).get(place).map(store::remove);
		if let Some(Err(error)) = removed {
			self.input.toast(format!("Not removed: {error}"));
		}
		self.games.read();
	}

	/// Takes in a game exported elsewhere: History lists it.
	pub(crate) fn import(&mut self, text: &str) {
		let Some(folder) = &self.games.folder else {
			return;
		};
		let kept = GameRecord::imported(text).and_then(|record| record.keep_import(folder));
		self.input.toast(match kept {
			Ok(_) => "Game imported".to_string(),
			Err(error) => format!("Not imported: {error}"),
		});
		self.games.read();
	}

	/// The clipboard's text came, if it was awaited. True when it did.
	pub(crate) fn poll_import(&mut self) -> bool {
		self.games.importing &= self.at_setup && self.page == Page::History;
		let text = (self.games.importing)
			.then(platform::clipboard::take)
			.flatten();
		let Some(text) = text else {
			return false;
		};
		self.games.importing = false;
		self.import(&text);
		true
	}

	/// Games dropped on the window; the files of another kind are given back.
	pub(crate) fn games_dropped(&mut self, paths: Vec<PathBuf>) -> Vec<PathBuf> {
		let is_game = |path: &PathBuf| {
			(path.extension()).is_some_and(|ext| ext.eq_ignore_ascii_case(exported::EXTENSION))
		};
		let (games, others): (Vec<_>, Vec<_>) = paths.into_iter().partition(is_game);
		for game in &games {
			match files::read(game) {
				Some(text) => self.import(&text),
				None => self.input.toast("Not imported: this file can't be read"),
			}
		}
		if !games.is_empty() && self.at_setup {
			self.show(Page::History);
		}
		others
	}

	/// Installs a pack dropped on the window, for whichever game it is for. What to say of it.
	pub(crate) fn installs(&self, path: &Path) -> String {
		let Some(user_dir) = &self.online.user_dir else {
			return "Not installed: nothing is kept here".into();
		};
		match arbiter_x_table::packs::install(user_dir, path) {
			Ok(what) => format!("Installed {what}: it is used the next time the game opens"),
			Err(error) => format!("Not installed: {error}"),
		}
	}

	// ==================
	// MARK: Watched
	// ==================

	/// Watches a finished game from its step `at`; the one under way waits aside.
	pub(crate) fn watch(&mut self, record: &GameRecord, at: usize) {
		if !self.free() {
			return;
		}
		let mut session = match Session::watch(self.library.clone(), record) {
			Ok(session) => session,
			Err(error) => {
				(self.input).toast(format!("This game can't be watched: {error}"));
				return;
			}
		};
		if let Err(error) = session.seek(at) {
			self.input.toast(error);
		}
		if let Some(note) = record.made_apart(&self.library) {
			self.input.toast(note);
		}
		if self.game_waits() {
			self.games.aside = self.session.take();
		}
		self.games.watched = Some(record.clone());
		self.from_table = false;
		self.enter(session);
	}

	/// Back to the page it was opened from; the game that waited aside waits there.
	fn leave_watched(&mut self) {
		self.let_go();
		self.stage.clear();
		self.session = self.games.aside.take();
		self.games.watched = None;
		self.open = None;
		self.at_setup = true;
		if self.session.is_some() {
			self.asked();
		}
	}

	pub(crate) fn watching(&self) -> bool {
		self.session.as_ref().is_some_and(Session::watched)
	}

	/// The watched game goes to after `at` of its choices.
	fn go(&mut self, at: usize) {
		self.travel(|session| match session.seek(at) {
			Ok(()) => true,
			Err(error) => {
				arbiter_x_table::note(&error);
				false
			}
		});
		let replay = self.session.as_ref().and_then(|now| now.replay.as_ref());
		if replay.is_some_and(|replay| replay.ended() && replay.ends_apart) {
			self.input
				.toast("This game ends another way than it did when it was played");
		}
	}

	/// It goes on by itself when it is time. True when it did.
	pub(crate) fn watch_on(&mut self) -> bool {
		let hold = self.at_setup || self.open.is_some() || self.look.is_some();
		let replay = self.session.as_mut().and_then(|now| now.replay.as_mut());
		let Some(to) = replay.and_then(|replay| replay.due(BOT_PACE, hold)) else {
			return false;
		};
		self.go(to);
		true
	}

	pub(crate) fn plays_on(&self) -> bool {
		let replay = self.session.as_ref().and_then(|now| now.replay.as_ref());
		!self.at_setup && self.open.is_none() && replay.is_some_and(|replay| replay.playing)
	}

	/// The track follows the pointer that holds it.
	pub(crate) fn scrub(&mut self) {
		let Some((Button::Kept(Keep::Track), t)) = self.input.sliding() else {
			return;
		};
		let Some(replay) = self.session.as_mut().and_then(|now| now.replay.as_mut()) else {
			return;
		};
		replay.playing = false;
		let at = timeline::step_at(t, replay.journal.len());
		if at != replay.at {
			self.go(at);
		}
	}

	/// To the next turn, or the one before.
	pub(crate) fn turn_over(&mut self, forward: bool) {
		let replay = self.session.as_ref().and_then(|now| now.replay.as_ref());
		if let Some(to) = replay.map(|replay| replay.next_turn(forward)) {
			self.go(to);
		}
	}

	pub(crate) fn timeline(&self) -> Option<Timeline> {
		let room =
			Rect::from_wh(self.width, self.height).trim(RAIL_W + PAD, 0.0, RAIL_W + PAD, 0.0);
		// An upright phone has it between the fields, where a question would be.
		let room = if self.compact() {
			let top = self.middle() - TIMELINE_H / 2.0 - 8.0;
			Rect::from_ltrb(0.0, top, self.width, top + TIMELINE_H)
		} else {
			room
		};
		(self.watching() && !self.at_setup).then(|| timeline::lay(room))
	}

	/// The bar over a watched game.
	pub(crate) fn draw_timeline(&self, kit: &Ui<Button>, session: &Session) {
		let (Some(laid), Some(replay)) = (self.timeline(), &session.replay) else {
			return;
		};
		self.hits.add(laid.panel, crate::table::Hit::Cover);
		kit.block(laid.panel);
		let held = matches!(self.input.sliding(), Some((Button::Kept(Keep::Track), _)));
		let now = Now {
			at: replay.at,
			total: replay.journal.len(),
			playing: replay.playing,
			speed: replay.speed,
			marks: &replay.marks,
			title: &self
				.games
				.watched
				.as_ref()
				.map(GameRecord::title)
				.unwrap_or_default(),
			pointer: self.pointer.filter(|_| !held),
		};
		let hits = Hits {
			play: Button::Kept(Keep::Play),
			track: Button::Kept(Keep::Track),
			speed: Button::Kept(Keep::Speed),
			leave: Button::Kept(Keep::Leave),
		};
		laid.draw(kit, &now, hits);
	}

	/// The slider or the track is let go. False when none was held.
	pub(crate) fn slid(&mut self) -> bool {
		match self.input.sliding() {
			Some((Button::Volume, _)) => {
				sound::set_level(self.volume);
				sound::play(arbiter_x_table::sound::TRIED);
				self.keep_settings();
				true
			}
			held => held.is_some(),
		}
	}
}
