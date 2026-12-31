//! The table: a game, what the player answers, and what is shown of it. The pointer is in
//! `pointer`, the window host's side in `client`, the drawing in `paint` and `panels`.
//!
//! Playing: drag a card from the hand to the field, or onto what it is aimed at; drag a unit
//! onto what it attacks; click a pile to draw from it. A tap picks a card up, a second one puts
//! it down. An attack waits to be confirmed: by its button, a second click on its target, or
//! Return. A right click or a held finger shows any card whole. Escape puts back what is held,
//! picked or open, and else opens the pause menu.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use arbiter_x_kernel::{ObjectId, PlayerId};
use arbiter_x_kernel_lantern::cards::{Kind, Tier};
use arbiter_x_kernel_lantern::{Choice, Decision, Event, Target};
use arbiter_x_kit::hits::Hits;
use arbiter_x_kit::input::Input;
use arbiter_x_kit::text::Text;
use arbiter_x_kit::time::Instant;
use arbiter_x_kit_card::hold::Hold;
use arbiter_x_kit_card::log::Heights;
use arbiter_x_kit_card::stage::Stage;
use arbiter_x_play::report::Form;
use arbiter_x_play::rooms::{Act as RoomAct, ServerAct};
use arbiter_x_play_lantern::settings::{Settings, UiSize};
use arbiter_x_play_lantern::{GameRecord, Library, Session, Start, record, words};
use arbiter_x_table::design::HEIGHT;
use skia_safe::{Point, Rect};

use crate::card::{Face, Faces};
use crate::history::StatsPage;
use crate::kept::{Games, Keep};
use crate::look::Looked;
use crate::moments::Reveal;
use crate::online::{Online, Said, With};
use crate::pages::Page;
use crate::report::Report;

/// The time between two of the bot's answers, so each one is seen.
pub(crate) const BOT_PACE: Duration = Duration::from_millis(650);
/// How long a card is pointed at before it is shown to be read.
const READ_AFTER: Duration = Duration::from_millis(160);

/// What moves or carries an effect on the table.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Spot {
	Card(ObjectId),
	Plate(PlayerId),
}

/// Where each piece was drawn before a change, and the card it is.
pub(crate) type Drawn = HashMap<Spot, (Rect, Option<ObjectId>)>;

/// A piece or a place of the table a press lands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hit {
	/// A card: in a hand, on a field, a Lantern, a Gear.
	Piece(ObjectId),
	/// A player: a target.
	Plate(PlayerId),
	Pile(PlayerId, Tier),
	Discard(PlayerId),
	/// A panel over the table: what is under it takes no press.
	Cover,
}

/// A button of the pages or of the table: the kit's widgets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Button {
	/// A page before the table.
	Page(Page),
	/// Back from a page.
	Back,
	Level(usize),
	Play,
	/// Back to the game, from the first page or the pause menu.
	Resume,
	/// The pause menu.
	Menu,
	/// Asked twice: it ends the game.
	Concede,
	Quit,
	/// To the screen that chooses among the program's games.
	Games,
	/// To the packs of every game.
	Packs,
	/// Puts the page on the device as an app.
	Install,
	/// Back to the player's last choice, and forward again.
	Undo,
	Redo,
	/// The list of the choices to go back to, one of them, and the list scrolled.
	History,
	Step(usize),
	Steps,
	/// An answer that has a button.
	Answer(Choice),
	/// Gives the attack picked, or puts it back.
	Confirm,
	Unpick,
	/// The cards the other player showed, again.
	Reveal,
	/// The log, scrolled; and over the table of a phone, which has no room beside it.
	Log,
	ShowLog,
	/// Closes what is open over the table.
	Close,
	/// The table of a finished game, without the panel over it, and that panel again.
	Board,
	/// Whether an attack waits to be confirmed.
	Confirms(bool),
	FullScreen(bool),
	Volume,
	/// Whether the sound is only heard while the window is not in front.
	AwayOnly(bool),
	Size(UiSize),
	/// A page's rows, scrolled.
	Rows,
	/// The cards shown on their page: of one pile, or all; and one of them, whole.
	Of(Option<Tier>),
	Look(Kind),
	/// The About page: its facts to the clipboard, the project's source.
	Copy,
	Source,
	/// To the page that starts another game.
	Leave,
	/// The games kept, or the one watched.
	Kept(Keep),
	/// The Statistics page: its tab and its games; the list of the bot's levels there.
	Stats(StatsPage),
	StatsLevels,
	/// Whom the next game is against.
	With(With),
	/// Where another player is found.
	Room(RoomAct),
	/// The server online games meet on: the usual one, another, and the dialog of that one.
	UsualServer,
	OtherServer,
	Server(ServerAct),
	/// At the table with someone: the chat, the undo they ask for.
	Said(Said),
	/// The page of a bug report.
	Report(Report),
}

/// What is open over the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Open {
	/// The pause menu.
	Pause,
	/// The choices to go back to.
	History,
	/// A discard pile.
	Discard(PlayerId),
	/// The log, where no rail has it.
	Log,
}

pub struct Table {
	pub(crate) text: Text,
	pub(crate) library: Arc<Library>,
	pub(crate) faces: Faces,
	/// Where the settings are kept: nowhere for a screenshot or a test.
	pub(crate) kept: Option<PathBuf>,
	pub(crate) start: Start,
	pub(crate) session: Option<Session>,

	// ============
	//  The pages
	/// A page is shown; a game may wait behind it.
	pub(crate) at_setup: bool,
	pub(crate) page: Page,
	/// The page was opened from the table: Back returns there.
	pub(crate) from_table: bool,
	/// The facts were copied, on the page shown.
	pub(crate) copied: bool,
	pub(crate) of: Option<Tier>,
	pub(crate) games: Games,
	pub(crate) online: Online,
	pub(crate) report: Form<GameRecord>,
	/// A field waits for the clipboard's text.
	pub(crate) pasting: bool,

	// ============
	//  The settings
	pub(crate) volume: u8,
	pub(crate) away_only: bool,
	pub(crate) size: UiSize,
	pub(crate) confirms: bool,
	pub(crate) fullscreen: bool,

	// ============
	//  What is asked
	pub(crate) legal: Vec<Choice>,
	pub(crate) question: String,
	/// The attack picked: it waits to be confirmed.
	pub(crate) picked: Option<Choice>,
	/// End turn was pressed once while something could still be done.
	pub(crate) ending: bool,

	// ============
	//  What is shown
	pub(crate) open: Option<Open>,
	/// Concede was pressed once.
	pub(crate) conceding: bool,
	/// The table of a finished game is looked at, without the panel over it.
	pub(crate) board: bool,
	/// The card shown whole: the bot waits.
	pub(crate) look: Option<Looked>,
	pub(crate) log_heights: Heights,
	/// The card pointed at in the last frame, where, and since when.
	pub(crate) read: RefCell<Option<(Kind, Rect, Instant)>>,
	/// The turn that began, shown a moment, and the cards the other player showed.
	pub(crate) banner: Option<(PlayerId, Instant)>,
	pub(crate) reveal: Option<Reveal>,
	pub(crate) stage: Stage<Spot, Face>,
	pub(crate) width: f32,
	/// The height of a page; the table always has the same.
	pub(crate) height: f32,
	pub(crate) frame: Rect,

	// ============
	//  The pointer
	pub(crate) hits: Hits<Hit>,
	pub(crate) input: Input<Button>,
	pub(crate) hover: Option<Hit>,
	pub(crate) pointer: Option<Point>,
	/// The card or unit held by the pointer, and where it may go.
	pub(crate) held: Option<(ObjectId, Hold<Choice>)>,
	/// The card just let go over the table, and where: it goes on from there.
	pub(crate) dropped: Option<(ObjectId, Rect)>,
	/// What the press began on: it is clicked where the press ends on it too.
	pub(crate) pressed: Option<Hit>,
	/// The press began on the cards shown: it puts them away.
	pub(crate) on_reveal: bool,
	/// A finger held still, where and since when.
	pub(crate) finger: Option<(Point, Instant)>,
	pub(crate) touch: bool,

	// ============
	//  Time
	/// Something moved at the last tick: its last frame is still owed.
	pub(crate) moving: bool,
	pub(crate) last_move: Instant,
	/// When the table was made: the fire burns since.
	pub(crate) born: Instant,
	/// No waiting and no motion (screenshots, tests).
	pub(crate) still: bool,

	// ============
	//  What the host is asked
	pub(crate) quit: bool,
	pub(crate) leaving: bool,
	pub(crate) to_packs: bool,
	/// A page that can be put on the device as an app, and that the player asked for it.
	pub(crate) installable: bool,
	pub(crate) install_asked: bool,
}

impl Drop for Table {
	/// The program closes on a game with someone: they wait for this player to come back to it,
	/// when it is kept.
	fn drop(&mut self) {
		if self.can_save()
			&& let Some(session) = &mut self.session
		{
			session.park();
		}
	}
}

/// The piece an answer is given with.
pub fn subject(choice: Choice) -> Option<ObjectId> {
	match choice {
		Choice::Play { card: id, .. } | Choice::Attack { unit: id, .. } => Some(id),
		Choice::Draw { .. } | Choice::EndTurn => None,
	}
}

/// Where a target is on the table.
pub fn aimed(target: Target) -> Hit {
	match target {
		Target::Player(player) => Hit::Plate(player),
		Target::Unit(id) => Hit::Piece(id),
	}
}

impl Table {
	/// The first page, for a game that starts as `start` says unless it is changed there.
	pub fn new(library: Arc<Library>, start: Start) -> Table {
		let settings = Settings::default();
		Table {
			text: Text::new(),
			faces: Faces::new(library.clone()),
			kept: None,
			library,
			start,
			session: None,
			at_setup: true,
			page: Page::default(),
			from_table: false,
			copied: false,
			of: None,
			games: Games::default(),
			online: Online::default(),
			report: Form::default(),
			pasting: false,
			volume: settings.volume,
			away_only: settings.away_only,
			size: settings.size,
			confirms: settings.confirm,
			fullscreen: settings.fullscreen,
			legal: Vec::new(),
			question: String::new(),
			picked: None,
			ending: false,
			open: None,
			conceding: false,
			board: false,
			look: None,
			log_heights: Heights::default(),
			read: RefCell::new(None),
			banner: None,
			reveal: None,
			stage: Stage::default(),
			width: 1600.0,
			height: HEIGHT,
			frame: Rect::from_wh(1600.0, HEIGHT),
			hits: Hits::default(),
			input: Input::default(),
			hover: None,
			pointer: None,
			held: None,
			dropped: None,
			pressed: None,
			on_reveal: false,
			finger: None,
			touch: false,
			moving: false,
			last_move: Instant::now(),
			born: Instant::now(),
			still: false,
			quit: false,
			leaving: false,
			to_packs: false,
			installable: false,
			install_asked: false,
		}
	}

	/// Reads the player's settings and games from their folder, and keeps them there from now on.
	pub fn keeps(&mut self, user_dir: &Path) {
		let path = Settings::path(user_dir);
		let settings = Settings::load(&path);
		self.start.level = settings.level().unwrap_or(self.start.level);
		self.take_settings(settings);
		self.kept = Some(path);
		self.online.user_dir = Some(user_dir.to_path_buf());
		self.keeps_games(&record::folder(user_dir));
	}

	// ==================
	// MARK: The game
	// ==================

	/// Deals a new game and shows its table.
	pub(crate) fn deal(&mut self) {
		if !self.free() {
			return;
		}
		let session = Session::new(self.library.clone(), self.start);
		self.leave_game();
		self.enter(session);
		self.keep_game();
		// The next game is another one.
		self.start.seed = self.start.seed.wrapping_add(1);
	}

	/// Shows the table of `session`.
	pub(crate) fn enter(&mut self, session: Session) {
		self.let_go();
		(self.banner, self.reveal, self.look) = (None, None, None);
		self.stage.clear();
		self.session = Some(session);
		(self.at_setup, self.board) = (false, false);
		self.last_move = Instant::now();
		self.asked();
	}

	/// The player does something else: what is held, picked or open is let go.
	pub(crate) fn let_go(&mut self) {
		self.puts_back();
		self.open = None;
	}

	/// The other player did something: what the player held or picked was for the game as it
	/// stood. A pile open to be read stays.
	pub(crate) fn puts_back(&mut self) {
		(self.held, self.hover) = (None, None);
		(self.picked, self.ending) = (None, false);
	}

	/// Reads what is asked now.
	pub(crate) fn asked(&mut self) {
		let Some(session) = &self.session else {
			return;
		};
		self.legal = session.legal();
		self.question = words::question(session);
		(self.picked, self.ending) = (None, false);
		// A line being typed to the other player goes on.
		if self.input.focus() != Some(&Button::Said(Said::Line)) {
			self.input.blur();
		}
	}

	/// The same game, held up or going on: what may be answered now, and why nothing may.
	pub(crate) fn reads_again(&mut self) {
		let Some(session) = &self.session else {
			return;
		};
		if session.legal() == self.legal {
			self.question = words::question(session);
		} else {
			self.puts_back();
			self.asked();
		}
	}

	/// The player has to say what their turn does.
	pub(crate) fn in_turn(&self) -> bool {
		self.legal.contains(&Choice::EndTurn)
	}

	/// The player has to say which pile a card is drawn from.
	pub(crate) fn draws(&self) -> bool {
		let asked = self.session.as_ref().and_then(Session::asked);
		matches!(asked, Some((player, Decision::Draw { .. })) if player == self.me())
	}

	/// The player's answer, picked first when it is one that waits: an attack, and the turn's
	/// end while something can still be done.
	pub(crate) fn gives(&mut self, choice: Choice) {
		let waits = self.confirms && matches!(choice, Choice::Attack { .. });
		let goes_on = |other: &Choice| subject(*other).is_some();
		let more = self.confirms && self.legal.iter().any(goes_on);
		if choice == Choice::EndTurn && more && !self.ending {
			(self.picked, self.ending) = (None, true);
		} else if waits && self.picked != Some(choice) {
			self.reveal_away();
			(self.picked, self.ending) = (Some(choice), false);
		} else {
			self.answer(choice);
		}
	}

	/// The player's answer, given.
	pub(crate) fn answer(&mut self, choice: Choice) {
		self.let_go();
		self.reveal_away();
		if self.give(|session, _| session.answer(choice)) {
			self.asked();
		}
	}

	/// An answer given to the session, told whether the bot's may come now: what it shows and
	/// its glides. False when there was none to take.
	fn give(&mut self, answer: impl FnOnce(&mut Session, bool) -> Option<Vec<Event>>) -> bool {
		let mut before = self.drawn_now();
		if let Some((id, rect)) = self.dropped.take().filter(|_| !self.still) {
			before.insert(Spot::Card(id), (rect, Some(id)));
		}
		let now = self.still || self.last_move.elapsed() >= BOT_PACE && !self.stage.animating();
		let events = (self.session.as_mut()).and_then(|session| answer(session, now));
		let Some(events) = events else {
			return false;
		};
		self.shows(&events, &before);
		self.last_move = Instant::now();
		self.keep_game();
		true
	}

	/// Where everything is drawn now: the glides start from there.
	pub(crate) fn drawn_now(&self) -> Drawn {
		if self.still {
			HashMap::new()
		} else {
			self.stage.drawn(self.places())
		}
	}

	/// What of `events` is shown a moment, the glides from `before` and the rest of the motion.
	/// No event: another point of the game, where nothing is shown again.
	pub(crate) fn shows(&mut self, events: &[Event], before: &Drawn) {
		if self.still {
			return;
		}
		for event in events {
			if let Event::TurnStarted { player, .. } = event {
				self.banner = Some((*player, Instant::now()));
			}
		}
		let after = self.places();
		self.stage.change(before, &after, None);
		self.reveals(events);
		self.plays_out(events, before);
	}

	/// The player gives the game up.
	fn concede(&mut self) {
		if self.give(|session, _| session.concede()) {
			self.asked();
		}
	}

	/// Goes to another point of the game: `step` says whether it did. The pieces glide there,
	/// and the bot waits as after an answer. An open list of choices stays.
	pub(crate) fn travel(&mut self, step: impl FnOnce(&mut Session) -> bool) {
		self.puts_back();
		let before = self.drawn_now();
		if !self.session.as_mut().is_some_and(step) {
			return;
		}
		(self.banner, self.reveal) = (None, None);
		self.shows(&[], &before);
		self.last_move = Instant::now();
		self.keep_game();
		self.asked();
	}

	/// To a step of the history: before it, or through it when undo took it back.
	fn go_to(&mut self, place: usize) {
		let steps = self.session.as_ref().map(Session::steps);
		let Some(step) = steps.as_deref().and_then(|steps| steps.get(place)) else {
			return;
		};
		if self.session.as_ref().is_some_and(Session::remote) {
			self.asks_undo(Some(step.at));
		} else if step.undone {
			self.travel(|session| session.go_forward(step.at));
		} else {
			self.travel(|session| session.go_back(step.at));
		}
	}

	pub(crate) fn bot_plays(&mut self) -> bool {
		if !self.bot_to_answer() {
			return false;
		}
		let wait = self.still;
		let answered = self.give(|session, now| session.bot_answers(now, wait));
		if answered {
			self.puts_back();
			self.asked();
			self.calls();
		}
		answered
	}

	/// The sound that calls the player, when something waits for them.
	pub(crate) fn calls(&self) {
		let waits = |session: &Session| {
			!session.over() && (session.my_turn_to_answer() || session.undo_asked().is_some())
		};
		if !self.still && self.session.as_ref().is_some_and(waits) {
			arbiter_x_kit::sound::play(arbiter_x_table::sound::ASKED);
		}
	}

	/// The bot is asked, and nothing holds the game: a page, the pause menu, the history and a
	/// card shown whole do.
	fn bot_to_answer(&self) -> bool {
		let held = matches!(self.open, Some(Open::Pause | Open::History));
		if self.at_setup || held || self.look.is_some() {
			return false;
		}
		let session = self.session.as_ref();
		session.is_some_and(|session| {
			!session.over()
				&& !session.remote()
				&& !session.watched()
				&& !session.my_turn_to_answer()
		})
	}

	/// A game played with nobody there, for that many of the player's answers.
	#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
	pub fn play_alone(&mut self, answers: usize) {
		self.still = true;
		self.deal();
		for _ in 0..answers {
			while self.bot_plays() {}
			let Some(choice) = self.session.as_ref().and_then(Session::habit) else {
				break;
			};
			self.answer(choice);
		}
		while self.bot_plays() {}
	}

	/// Whether a game is under way, on the table or behind the first page.
	pub(crate) fn game_waits(&self) -> bool {
		(self.session.as_ref()).is_some_and(|session| !session.over() && !session.watched())
	}

	/// The panel of a game's end is over the table.
	pub(crate) fn shows_result(&self) -> bool {
		let session = self.session.as_ref().filter(|_| !self.board);
		session.is_some_and(|session| session.over() && !session.watched())
	}

	/// A panel over the dimmed table: nothing behind it takes a press or a key.
	pub(crate) fn covered(&self) -> bool {
		self.open.is_some() || self.undo_asked() || self.look.is_some() || self.shows_result()
	}

	// ==================
	// MARK: A card to read
	// ==================

	/// Whether a card pointed at is about to be shown.
	pub(crate) fn read_soon(&self) -> bool {
		let read = self.read.borrow();
		(read.as_ref()).is_some_and(|(_, _, since)| since.elapsed() < READ_AFTER)
	}

	/// The card to show to be read now, and where it was pointed at.
	pub(crate) fn reading(&self) -> Option<(Kind, Rect)> {
		let read = self.read.borrow();
		let (kind, at, since) = read.as_ref()?;
		(self.still || since.elapsed() >= READ_AFTER).then_some((*kind, *at))
	}

	// ==================
	// MARK: The buttons
	// ==================

	pub(crate) fn act(&mut self, button: Button) {
		match button {
			Button::Page(page) => self.show(page),
			Button::Back => self.back(),
			Button::Level(level) => {
				self.start.level = level;
				self.keep_settings();
			}
			Button::Play => self.deal(),
			Button::Resume => (self.at_setup, self.open) = (false, None),
			Button::Menu => self.pause(),
			Button::Concede if !self.conceding => self.conceding = true,
			Button::Concede => {
				self.open = None;
				self.concede();
			}
			Button::Quit => self.quit = true,
			Button::Games => self.leaving = true,
			Button::Packs => self.to_packs = true,
			Button::Install => self.install_asked = true,
			Button::Undo if self.session.as_ref().is_some_and(Session::remote) => {
				self.asks_undo(None);
			}
			Button::Undo => self.travel(Session::undo),
			Button::Redo => self.travel(Session::redo),
			Button::History => {
				self.let_go();
				self.open = Some(Open::History);
				self.input.scroll_reset(&Button::Steps);
			}
			Button::Step(place) => self.go_to(place),
			Button::Answer(choice) => self.gives(choice),
			Button::Confirm => {
				if let Some(choice) = self.picked {
					self.answer(choice);
				}
			}
			Button::Unpick => self.picked = None,
			Button::Reveal => {
				if let Some(reveal) = &mut self.reveal {
					reveal.peek.back();
				}
			}
			Button::Log | Button::Steps | Button::Rows | Button::StatsLevels | Button::Volume => {}
			Button::ShowLog => {
				self.let_go();
				self.open = Some(Open::Log);
			}
			Button::Close => (self.open, self.look) = (None, None),
			Button::Board => self.board = !self.board,
			Button::Confirms(on) => {
				self.confirms = on;
				(self.picked, self.ending) = (None, false);
				self.keep_settings();
			}
			Button::FullScreen(on) => {
				self.fullscreen = on;
				self.keep_settings();
			}
			Button::AwayOnly(on) => {
				self.away_only = on;
				arbiter_x_table::sound::set_away_only(on);
				self.keep_settings();
			}
			Button::Size(size) => {
				self.size = size;
				self.keep_settings();
			}
			Button::Of(tier) => {
				self.of = tier;
				self.input.scroll_reset(&Button::Rows);
			}
			Button::Look(kind) => self.look = Some(Looked { kind, piece: None }),
			Button::Copy => self.copy_facts(),
			Button::Source => {
				arbiter_x_table::platform::open_link(arbiter_x_table::about::SOURCE);
			}
			Button::Kept(button) => self.act_kept(button),
			Button::Stats(page) => self.games.stats = page,
			Button::With(with) => self.plays_with(with),
			Button::Room(act) => self.act_room(&act),
			Button::UsualServer => self.names_server(String::new()),
			Button::OtherServer => self.online.server_edit = Some(Default::default()),
			Button::Server(act) => self.act_server(act),
			Button::Said(said) => self.act_said(said),
			Button::Report(act) => self.act_report(act),
			Button::Leave => {
				self.let_go();
				// The other player is told once their game is let go.
				let done = |session: &mut Session| session.remote() && session.over();
				self.session.take_if(done);
				self.show(Page::Play);
				self.from_table = false;
			}
		}
	}

	/// Opens the pause menu.
	pub(crate) fn pause(&mut self) {
		self.let_go();
		self.input.blur();
		self.open = Some(Open::Pause);
		self.conceding = false;
	}
}
