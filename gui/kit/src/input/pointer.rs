//! The pointer on a screen's input: what it is on, a press and its release, a held slider,
//! the wheel, the cursor.

use super::*;

impl<H: Clone + PartialEq> Input<H> {
	pub fn pointer(&self) -> Point {
		self.pointer
	}

	/// What the pointer is on; nothing while a dialog covers it.
	pub fn hover(&self) -> Option<&H> {
		self.hover.as_ref().filter(|_| !self.covered.get())
	}

	pub(super) fn seen(&self, hit: &H) -> Option<(Kind, bool)> {
		self.drawn
			.borrow()
			.seen
			.iter()
			.rev()
			.find(|seen| self.is_at(seen.at, hit))
			.map(|seen| (seen.kind, seen.enabled))
	}

	/// Hit `at` of the drawing order is `hit`.
	pub(super) fn is_at(&self, at: usize, hit: &H) -> bool {
		self.hits
			.with(at, |drawn| drawn.as_ref() == Some(hit))
			.unwrap_or(false)
	}

	/// What was drawn at `point`, topmost.
	pub fn at(&self, point: Point) -> Option<H> {
		self.hits.at(point).flatten()
	}

	/// Where `hit` was drawn last.
	pub fn rect_of(&self, hit: &H) -> Option<Rect> {
		self.hits.rect_where(|drawn| drawn.as_ref() == Some(hit))
	}

	/// The pointer moved; true when it changed what is drawn.
	pub fn moved(&mut self, point: Point) -> bool {
		self.pointer = point;
		if self.selecting {
			// A press not answered yet keeps its place: the selection starts there.
			if !matches!(
				self.caret_ask.get(),
				Some(CaretAsk::Place { extend: false, .. })
			) {
				self.caret_ask.set(Some(CaretAsk::Place {
					point,
					extend: true,
				}));
			}
			return true;
		}
		if self.held.is_some() {
			return true;
		}
		// A drag on a scroll area moves it: nothing is under the pointer meanwhile.
		let mut dragged = false;
		for (_, scroll) in self.scrolls.get_mut() {
			if let Some(scroll) = Rc::get_mut(scroll) {
				dragged |= scroll.drag_to(point);
			}
		}
		if dragged {
			self.hover = None;
			return true;
		}
		let mut hover = self.hits.at(point).flatten();
		if self.touch && self.down && hover != self.pressed {
			hover = None;
		}
		let changed = hover != self.hover;
		if changed {
			self.hover_since = hover.is_some().then(Instant::now);
			self.covered.set(false);
		}
		self.hover = hover;
		changed
	}

	/// The pointer left the window.
	pub fn gone(&mut self) {
		self.hover = None;
		self.hover_since = None;
		self.pointer = Point::new(-1.0, -1.0);
	}

	pub fn press(&mut self, point: Point) {
		self.down = true;
		self.by_key = false;
		self.long = None;
		self.long_done = false;
		self.pressed = self.hits.at(point).flatten();
		self.press_at = Some((point, Instant::now()));
		let seen = self.pressed.as_ref().and_then(|hit| self.seen(hit));
		let mut selecting = false;
		match (self.pressed.clone(), seen) {
			// In a text: the caret goes under the pointer (a second press at once takes the
			// word), and it has the keyboard from now, not from the release.
			(Some(hit), Some((kind, true))) if kind.text() => {
				let again = self.focus_is(&hit)
					&& self.field_press.is_some_and(|(at, when)| {
						when.elapsed() < DOUBLE
							&& (at.x - point.x).abs() + (at.y - point.y).abs() < 6.0
					});
				self.focus_on(hit, kind, Fresh::End);
				self.caret_ask.set(Some(if again {
					CaretAsk::Word(point)
				} else {
					CaretAsk::Place {
						point,
						extend: false,
					}
				}));
				self.field_press = Some((point, Instant::now()));
				selecting = !again;
			}
			(Some(hit), Some((Kind::Slider, true))) => {
				self.focus_on(hit.clone(), Kind::Slider, Fresh::No);
				self.held = Some(hit);
			}
			_ => {}
		}
		self.moved(point);
		self.selecting = selecting;
		// What is pressed keeps its tooltip away until the pointer comes on it again.
		self.hover_since = None;
		if selecting || self.held.is_some() || self.menu_open() {
			return;
		}
		// The topmost scroll area under the pointer, not under a dialog.
		let drawn = self.drawn.borrow();
		for (hit, at) in drawn.scrolls.iter().rev() {
			if *at < drawn.floor {
				continue;
			}
			let scrolls = self.scrolls.get_mut();
			if let Some((_, scroll)) = scrolls.iter_mut().find(|(named, _)| named == hit)
				&& let Some(scroll) = Rc::get_mut(scroll)
				&& scroll.press(point)
			{
				break;
			}
		}
	}

	/// The pointer went up: the hit it clicked, if it clicked one that acts.
	pub fn release(&mut self, point: Point) -> Option<H> {
		self.down = false;
		let clicked = self.released(point);
		if self.touch {
			self.hover = None;
			self.hover_since = None;
		}
		clicked
	}

	pub(super) fn released(&mut self, point: Point) -> Option<H> {
		// Whatever the press was, no scroll area follows the pointer after it.
		let mut dragged = false;
		for (_, scroll) in self.scrolls.get_mut() {
			if let Some(scroll) = Rc::get_mut(scroll) {
				dragged |= scroll.release();
			}
		}
		if std::mem::take(&mut self.long_done) {
			// A long press was its own answer.
			self.pressed = None;
			self.long = None;
			self.moved(point);
			return None;
		}
		if std::mem::take(&mut self.selecting) || self.held.take().is_some() {
			// A selection or a slider dragged off its widget is not a click elsewhere.
			self.pressed = None;
			self.moved(point);
			return None;
		}
		if dragged {
			self.pressed = None;
			self.moved(point);
			return None;
		}
		self.moved(point);
		// Any click closes the open list: on a choice, or away from it.
		let was_open = self.close_menu();
		let (Some(hit), Some(pressed)) = (self.hits.at(point).flatten(), self.pressed.take())
		else {
			if was_open.is_none() {
				self.blur();
			}
			return None;
		};
		if hit != pressed {
			return None;
		}
		let (kind, enabled) = self.seen(&hit)?;
		if !enabled {
			return None;
		}
		match kind {
			Kind::Field | Kind::Area | Kind::Read | Kind::Slider | Kind::Block => None,
			Kind::Opener => {
				if was_open.is_none_or(|(open, _)| open != hit) {
					self.open_menu(hit, point);
				}
				self.blur();
				None
			}
			Kind::Row => {
				self.focus_on(hit.clone(), Kind::Row, Fresh::No);
				Some(hit)
			}
			Kind::Button => {
				self.blur();
				Some(hit)
			}
		}
	}

	/// Forgets a press that gets no release.
	pub fn cancel_press(&mut self) {
		self.pressed = None;
		self.press_at = None;
		self.held = None;
		self.selecting = false;
		self.down = false;
		for (_, scroll) in self.scrolls.get_mut() {
			if let Some(scroll) = Rc::get_mut(scroll) {
				scroll.release();
			}
		}
	}

	/// The held slider and where the pointer is along its track, 0 to 1: asked after a press
	/// and after a move, the screen sets its value from it.
	pub fn sliding(&self) -> Option<(H, f32)> {
		let hit = self.held.clone()?;
		let drawn = self.drawn.borrow();
		let (_, track) = drawn.tracks.iter().rev().find(|(named, _)| *named == hit)?;
		let t = (self.pointer.x - track.left) / track.width().max(1.0);
		Some((hit, t.clamp(0.0, 1.0)))
	}

	/// Wheel notches at `point` (a part of one from a touchpad): the topmost scroll area there
	/// that can still go that way takes them, so a list inside a page hands the wheel to the
	/// page at its end. True when one did.
	pub fn wheel(&mut self, point: Point, notches: f32) -> bool {
		self.wheel_by(point, notches, |_| theme::LIST_ROW_H * 2.0)
	}

	/// `wheel`, each area moved by its own `step` a notch (a grid of cards goes further than
	/// a list's rows).
	pub fn wheel_by(&mut self, point: Point, notches: f32, step: impl Fn(&H) -> f32) -> bool {
		// An open list takes the wheel, two rows a notch (`choices` keeps it in its rows).
		if self.menu_open() {
			self.menu_at
				.set((self.menu_at.get() - notches * 2.0).max(0.0));
			return true;
		}
		let drawn = self.drawn.borrow();
		for (hit, at) in drawn.scrolls.iter().rev() {
			if *at < drawn.floor {
				continue;
			}
			let scrolls = self.scrolls.get_mut();
			if let Some((_, scroll)) = scrolls.iter_mut().find(|(named, _)| named == hit)
				&& scroll.viewport().contains(point)
				&& let Some(scroll) = Rc::get_mut(scroll)
				&& scroll.wheel(notches, step(hit))
			{
				return true;
			}
		}
		false
	}

	/// What the pointer looks like where it is.
	pub fn cursor(&self) -> Cursor {
		if self.selecting {
			return Cursor::Text;
		}
		if self.held.is_some() {
			return Cursor::Hand;
		}
		if self.scrolling() {
			return Cursor::Arrow;
		}
		match self.hover().and_then(|hit| self.seen(hit)) {
			Some((kind, true)) if kind.text() => Cursor::Text,
			Some((Kind::Block, _) | (_, false)) | None => Cursor::Arrow,
			Some(_) => Cursor::Hand,
		}
	}

	/// Makes the pointer rest long enough for its tooltip (tests, pictures).
	pub fn rest(&mut self) {
		if self.hover.is_some() {
			let mut since = Instant::now();
			since -= ui::TIP_REST + Duration::from_millis(1);
			self.hover_since = Some(since);
		}
	}
}
