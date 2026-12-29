//! A screen's input, kept in one place: the pointer, what is under it and what it pressed,
//! which widget has the keyboard, the focused field's caret and its undo, held sliders, scroll
//! areas, the open menu, toasts and animated values. A screen owns one `Input`, hands it the
//! host's events and draws through a `widgets::Ui`; what a click means comes back from
//! `release` as the hit the screen gave the widget.
//!
//! `Host` is what a `Ui` asks of whoever keeps that state. `Input` is the full answer; a
//! screen with state of its own answers the part it has, and the same widgets draw on it.

use crate::text::Look;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::time::Duration;

use skia_safe::{Canvas, Contains, Point, Rect};

use crate::anim;
use crate::draw as paint;
use crate::edit::{CaretAsk, Edit, EditKey, History};
use crate::hits::{Cursor, Hits};
use crate::scroll::Scroll;
use crate::text::Text;
use crate::theme;
use crate::time::Instant;
use crate::ui::{self, State};

/// What a widget is to the pointer and the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
	/// A click acts.
	Button,
	/// A text of one line.
	Field,
	/// A text of several lines.
	Area,
	/// Held and dragged along its track.
	Slider,
	/// Opens a list of choices under it (a dropdown).
	Opener,
	/// A row of a list: a click picks it, Up and Down go to its neighbors.
	Row,
	/// Text that is read and selected, not typed in.
	Read,
	/// Takes the pointer and does nothing (a dialog's sheet).
	Block,
}

impl Kind {
	fn text(self) -> bool {
		matches!(self, Kind::Field | Kind::Area | Kind::Read)
	}
}

/// What a `Ui` asks of the screen it draws on. An `Input` answers all of it. A screen that
/// stands in front of its `Input` (its own tooltips, its own clock) names it with `inner`
/// and answers only what is its own: the rest goes to the `Input`. With no `inner`, only
/// `add` must be answered, and a widget whose state is not kept draws at rest.
pub trait Host<H> {
	/// The host that answers what this one does not: a screen's `Input`.
	fn inner(&self) -> Option<&dyn Host<H>> {
		None
	}
	/// Something was drawn in `rect`: `hit` under the pointer there (none: nothing, but what
	/// is under it is covered). Not `enabled`: it is seen and takes no click.
	fn add(&self, rect: Rect, hit: Option<H>, kind: Kind, enabled: bool);
	/// Whether the pointer is on `hit`, and pressing it.
	fn state(&self, hit: &H) -> State {
		self.inner().map(|host| host.state(hit)).unwrap_or_default()
	}
	/// Whether `hit` has the keyboard.
	fn focused(&self, hit: &H) -> bool {
		self.inner().is_some_and(|host| host.focused(hit))
	}
	/// Where `hit` was pressed and how many seconds ago, while it is.
	fn ripple(&self, hit: &H) -> Option<(Point, f32)> {
		self.inner()?.ripple(hit)
	}
	/// The caret and selection of `hit` when it has the keyboard, with what the pointer or a
	/// key asked of it since it was last drawn.
	fn edit(&self, hit: &H, text: &str) -> Option<(Edit, Option<CaretAsk>)> {
		self.inner()?.edit(hit, text)
	}
	/// The focused field's caret, once what was asked is answered.
	fn set_edit(&self, edit: Edit) {
		if let Some(host) = self.inner() {
			host.set_edit(edit);
		}
	}
	/// What `hit` does, shown when the pointer rests on it.
	fn tip(&self, hit: &H, text: &str) {
		if let Some(host) = self.inner() {
			host.tip(hit, text);
		}
	}
	/// The tooltip of the hit added last (a widget's own, without a copy of its hit).
	fn tip_last(&self, text: &str) {
		if let Some(host) = self.inner() {
			host.tip_last(text);
		}
	}
	/// The value named `key` on its way to `target`.
	fn animate(&self, key: u64, target: f32) -> f32 {
		self.inner()
			.map_or(target, |host| host.animate(key, target))
	}
	/// Whether the slider `hit` is held.
	fn held(&self, hit: &H) -> bool {
		self.inner().is_some_and(|host| host.held(hit))
	}
	/// The track of the slider `hit` as drawn: the pointer's x on it is its value.
	fn track(&self, hit: &H, track: Rect) {
		if let Some(host) = self.inner() {
			host.track(hit, track);
		}
	}
	/// Where the list of choices of `hit` is open (a menu: where it was asked).
	fn open(&self, hit: &H) -> Option<Point> {
		self.inner()?.open(hit)
	}
	/// The scroll area named `hit`, for `draw`.
	fn scroll(&self, hit: &H, draw: &mut dyn FnMut(&Scroll)) {
		match self.inner() {
			Some(host) => host.scroll(hit, draw),
			None => draw(&Scroll::default()),
		}
	}
	/// Something out of view in the scroll area being drawn, `top` to `bottom` of its
	/// content: it takes no click, but Tab comes to it and the area then shows it.
	fn add_hidden(&self, hit: H, kind: Kind, enabled: bool, top: f32, bottom: f32) {
		if let Some(host) = self.inner() {
			host.add_hidden(hit, kind, enabled, top, bottom);
		}
	}
	/// The open list of choices has `rows`, of which `shown` fit: the first one to draw.
	/// Those drawn come next, one hit each: Up and Down go through all of them, and the
	/// wheel and the keys bring the others in.
	fn choices(&self, rows: usize, shown: usize) -> usize {
		self.inner().map_or(0, |host| host.choices(rows, shown))
	}
	/// Whether the keys are on row `index` of the open list.
	fn chosen(&self, index: usize) -> bool {
		self.inner().is_some_and(|host| host.chosen(index))
	}
	/// What Return and Escape press on this screen while nothing has the keyboard: a
	/// dialog's main button and its way out.
	fn keys(&self, confirm: Option<H>, cancel: Option<H>) {
		if let Some(host) = self.inner() {
			host.keys(confirm, cancel);
		}
	}
	/// A dialog starts here: what was drawn before it takes no key and no wheel.
	fn modal(&self) {
		if let Some(host) = self.inner() {
			host.modal();
		}
	}
	/// Seconds on the screen's clock (a spinner's turn); still without motion.
	fn seconds(&self) -> f32 {
		self.inner().map_or(0.0, Host::seconds)
	}
	/// Drawn last, over everything: tooltips, toasts.
	fn overlay(&self, canvas: &Canvas, text: &Text, bounds: Rect) {
		if let Some(host) = self.inner() {
			host.overlay(canvas, text, bounds);
		}
	}
}

/// What a field takes: how many characters at most, and which ones.
#[derive(Clone, Copy)]
pub struct Rule {
	pub max: usize,
	pub keep: fn(char) -> bool,
}

impl Rule {
	/// Any letter, `max` of them at most (a line of chat).
	pub const fn up_to(max: usize) -> Rule {
		Rule {
			max,
			keep: |_| true,
		}
	}

	/// Digits only.
	pub const fn digits(max: usize) -> Rule {
		Rule {
			max,
			keep: |letter| letter.is_ascii_digit(),
		}
	}

	/// Letters and digits (a code, a name without spaces).
	pub const fn code(max: usize) -> Rule {
		Rule {
			max,
			keep: |letter| letter.is_ascii_alphanumeric(),
		}
	}
}

/// A key a screen hands its `Input`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
	Tab {
		back: bool,
	},
	/// Space or Return.
	Confirm,
	Escape,
	Left,
	Right,
	Up,
	Down,
	/// A page of the scroll area under the pointer (the topmost one that scrolls without).
	PageUp,
	PageDown,
	/// That area's start, and its end.
	Home,
	End,
	/// A letter key, lowercase: the screen's to use (a shortcut).
	Letter(char),
}

/// What a key did.
#[derive(Debug, Clone, PartialEq)]
pub enum Act<H> {
	/// Nothing: the key is the screen's.
	None,
	/// The input used it (the keyboard went elsewhere, a menu closed).
	Used,
	/// The focused button was pressed with the keyboard.
	Click(H),
	/// The focused slider or row asks to go back (-1) or on (1).
	Step(H, i32),
}

/// What a hit drawn is: its place among the hits drawn (where the hit itself is kept, once).
#[derive(Clone, Copy)]
struct Seen {
	kind: Kind,
	enabled: bool,
	at: usize,
}

/// What the last drawing left for the events that follow it.
struct Drawn<H> {
	seen: Vec<Seen>,
	/// The tooltip of what is under the pointer (the others are not kept).
	tip: Option<String>,
	tracks: Vec<(H, Rect)>,
	/// The scroll areas drawn, each with the hits drawn before it.
	scrolls: Vec<(H, usize)>,
	/// The hits drawn before the topmost dialog.
	floor: usize,
	/// What Return and Escape press when nothing has the keyboard (the topmost dialog's).
	confirm: Option<H>,
	cancel: Option<H>,
	/// The topmost dialog named its keys: what names some after it is the page under it.
	keyed: bool,
	/// The open list of choices: its first drawn row among the hits, how many rows it
	/// has, and which one is drawn first.
	choices: Option<(usize, usize, usize)>,
	/// The scroll area being drawn, among `scrolls`.
	inside: Option<usize>,
	/// What is out of view in a scroll area: its hit's place, the area among `scrolls`,
	/// and where it is in the area's content.
	hidden: Vec<(usize, usize, f32, f32)>,
}

impl<H> Default for Drawn<H> {
	fn default() -> Self {
		Drawn {
			seen: Vec::new(),
			tip: None,
			choices: None,
			inside: None,
			hidden: Vec::new(),
			tracks: Vec::new(),
			scrolls: Vec::new(),
			floor: 0,
			confirm: None,
			cancel: None,
			keyed: false,
		}
	}
}

/// What names a text, to know it again: its length and a hash of it.
fn mark(text: &str) -> (usize, u64) {
	let mut hasher = DefaultHasher::new();
	text.hash(&mut hasher);
	(text.len(), hasher.finish())
}

/// How a field that just took the keyboard starts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fresh {
	No,
	/// The caret at its end (a click then places it).
	End,
	/// Its whole text selected (Tab came to it, as a form does).
	All,
}

struct Moving {
	from: f32,
	to: f32,
	since: Instant,
}

/// How long a toast stays, and how long it takes to come and go.
pub const TOAST: Duration = Duration::from_millis(2600);
const TOAST_FADE: f32 = 0.2;
/// Whether a toast said `age` seconds ago is coming or going (it stays still in between).
fn toast_moves(age: f32) -> bool {
	age < TOAST_FADE || age >= TOAST.as_secs_f32() - TOAST_FADE
}
/// How many toasts show at once (older ones wait above).
const TOASTS_SHOWN: usize = 3;
/// The time constant of an animated value's spring, and how long it is counted as moving.
const VALUE_TAU: f32 = 0.055;
const VALUE_TIME: f32 = 0.5;
/// How long a press held still is a long one, and how far it may wander (design units):
/// one feel for the widgets and for what a screen times itself (a card held on a table).
pub const LONG_PRESS: Duration = Duration::from_millis(450);
pub const LONG_REACH: f32 = 12.0;
/// A second press this soon and this near takes the word.
const DOUBLE: Duration = Duration::from_millis(400);

/// A screen's input. See the module.
pub struct Input<H: Clone + PartialEq> {
	hits: Hits<Option<H>>,
	drawn: RefCell<Drawn<H>>,
	pointer: Point,
	hover: Option<H>,
	hover_since: Option<Instant>,
	/// A dialog was drawn over what the pointer rests on: it is not lit and shows no
	/// tooltip until the pointer moves or the dialog goes. `redraw`: that just changed, and
	/// `tick` asks for the frame that shows it.
	covered: Cell<bool>,
	redraw: Cell<bool>,
	pressed: Option<H>,
	press_at: Option<(Point, Instant)>,
	/// The pointer is down.
	down: bool,
	focus: Option<(H, Kind)>,
	edit: Cell<Edit>,
	fresh: Cell<Fresh>,
	caret_ask: Cell<Option<CaretAsk>>,
	history: History,
	/// The focused text as the last edit left it (`mark`): another one was set by the screen.
	left: Option<(usize, u64)>,
	selecting: bool,
	field_press: Option<(Point, Instant)>,
	held: Option<H>,
	/// The keyboard came to what has it by a key (Tab, an arrow): its ring shows. A press
	/// gives the keyboard without a ring.
	by_key: bool,
	/// What was pressed and held still for `LONG_PRESS`, until a screen takes it; and
	/// whether this press already was one (its release is then no click).
	long: Option<H>,
	long_done: bool,
	open: RefCell<Option<(H, Point)>>,
	/// A frame started since the list of choices opened: one that then does not draw it
	/// closes it.
	open_begun: Cell<bool>,
	/// The row of the open list the keys are on.
	chosen: Option<usize>,
	/// How many rows the open list is scrolled by (the wheel turns parts of one).
	menu_at: Cell<f32>,
	/// The toasts that are fading out, and whether the pointer has rested long enough for
	/// a tooltip: `tick` asks for a frame when either changes.
	fading: usize,
	rested: bool,
	scrolls: RefCell<Vec<(H, Rc<Scroll>)>>,
	values: RefCell<HashMap<u64, Moving>>,
	toasts: Vec<(String, Instant)>,
	born: Instant,
	caret_phase: u64,
	/// The last pointer was a finger: no hover, no tooltip, nothing lit where it lifted.
	pub touch: bool,
	/// The screen takes long presses (`take_long`).
	pub long_press: bool,
	/// Things move (false: a setting, or a picture taken): values jump, ripples are whole.
	pub motion: bool,
	/// Every hit's box is outlined, with the size of the one under the pointer.
	pub debug: bool,
}

impl<H: Clone + PartialEq> Default for Input<H> {
	fn default() -> Self {
		Input {
			hits: Hits::default(),
			drawn: RefCell::default(),
			pointer: Point::new(-1.0, -1.0),
			hover: None,
			hover_since: None,
			covered: Cell::new(false),
			redraw: Cell::new(false),
			pressed: None,
			press_at: None,
			down: false,
			focus: None,
			edit: Cell::new(Edit::end("")),
			fresh: Cell::new(Fresh::No),
			caret_ask: Cell::new(None),
			history: History::default(),
			left: None,
			selecting: false,
			field_press: None,
			held: None,
			by_key: false,
			long: None,
			long_done: false,
			open: RefCell::new(None),
			open_begun: Cell::new(false),
			chosen: None,
			menu_at: Cell::new(0.0),
			fading: 0,
			rested: false,
			scrolls: RefCell::default(),
			values: RefCell::default(),
			toasts: Vec::new(),
			born: Instant::now(),
			caret_phase: 0,
			touch: false,
			long_press: false,
			motion: true,
			debug: false,
		}
	}
}

impl<H: Clone + PartialEq> Input<H> {
	// ============
	//  Frames

	/// A frame's drawing starts: what the last one left is forgotten.
	pub fn begin(&self) {
		self.hits.clear();
		// Emptied in place: the lists keep their room from one frame to the next.
		let mut drawn = self.drawn.borrow_mut();
		let listed = drawn.choices.is_some();
		drawn.seen.clear();
		drawn.tip = None;
		drawn.tracks.clear();
		drawn.scrolls.clear();
		drawn.floor = 0;
		drawn.confirm = None;
		drawn.cancel = None;
		drawn.keyed = false;
		drawn.choices = None;
		drawn.inside = None;
		drawn.hidden.clear();
		drop(drawn);
		for (_, scroll) in self.scrolls.borrow().iter() {
			scroll.hide();
		}
		// A list of choices that a whole frame did not draw (its opener scrolled away, the
		// page changed) is closed.
		let mut open = self.open.borrow_mut();
		if open.is_some() && self.open_begun.replace(true) && !listed {
			*open = None;
			self.menu_at.set(0.0);
		}
	}

	/// Moves time on: true when a frame is due for it (the caret's blink, a toast gone).
	pub fn tick(&mut self) -> bool {
		let before = self.toasts.len();
		self.toasts.retain(|(_, since)| since.elapsed() < TOAST);
		let phase = crate::edit::caret_phase();
		let blinked = phase != self.caret_phase && self.focus_kind().is_some_and(Kind::text);
		self.caret_phase = phase;
		// A toast that starts to go and a tooltip that is due each ask for one frame: nothing
		// is drawn while a toast only stays, or while the pointer only rests.
		let fading = self
			.toasts
			.iter()
			.filter(|(_, since)| toast_moves(since.elapsed().as_secs_f32()))
			.count();
		let rested = self
			.hover_since
			.is_some_and(|since| since.elapsed() >= ui::TIP_REST);
		let changed = fading != self.fading || rested != self.rested;
		(self.fading, self.rested) = (fading, rested);
		let long = self.long_due();
		if long {
			self.long = self.pressed.clone();
			self.long_done = true;
		}
		// The dialog that covered what the pointer rests on is gone: it is lit again.
		if self.covered.get() && self.drawn.borrow().floor == 0 {
			self.covered.set(false);
			self.redraw.set(true);
		}
		let covered = self.redraw.take();
		blinked || changed || long || covered || self.toasts.len() != before
	}

	/// Whether a scroll area follows the pointer (a drag past a click's reach, a held bar).
	fn scrolling(&self) -> bool {
		self.scrolls
			.borrow()
			.iter()
			.any(|(_, scroll)| scroll.dragging())
	}

	/// Whether the press that is down just became a long one: on a button or a row, held
	/// still, with no text selected, no slider held and no list dragged.
	fn long_due(&self) -> bool {
		if !self.long_press
			|| !self.down
			|| self.long_done
			|| self.selecting
			|| self.held.is_some()
			|| self.scrolling()
		{
			return false;
		}
		let Some((at, since)) = self.press_at else {
			return false;
		};
		let still = (at.x - self.pointer.x).hypot(at.y - self.pointer.y) <= LONG_REACH;
		let acts = self
			.pressed
			.as_ref()
			.and_then(|hit| self.seen(hit))
			.is_some_and(|(kind, enabled)| enabled && matches!(kind, Kind::Button | Kind::Row));
		still && acts && since.elapsed() >= LONG_PRESS
	}

	/// What was just pressed for long (a finger's right click), once: its release is no
	/// click. Only on a screen that asked for long presses (`long_press`): elsewhere a
	/// press held as long still clicks.
	pub fn take_long(&mut self) -> Option<H> {
		self.long.take()
	}

	/// True while something moves and frames must follow one another.
	pub fn animating(&self) -> bool {
		let ripple = self.pressed.is_some()
			&& self
				.press_at
				.is_some_and(|(_, since)| since.elapsed().as_secs_f32() < anim::RIPPLE_TIME);
		let values = self.motion
			&& self.values.borrow().values().any(|value| {
				value.from != value.to && value.since.elapsed().as_secs_f32() < VALUE_TIME
			});
		let scrolls = self
			.scrolls
			.borrow()
			.iter()
			.any(|(_, scroll)| scroll.animating() || scroll.dragging());
		// A toast moves as it comes and as it goes; between the two it stays still.
		let toasts = self.motion
			&& self
				.toasts
				.iter()
				.any(|(_, since)| toast_moves(since.elapsed().as_secs_f32()));
		ripple || values || scrolls || toasts
	}
}

mod focus;
mod host;
mod menus;
mod pointer;

#[cfg(test)]
mod tests;
