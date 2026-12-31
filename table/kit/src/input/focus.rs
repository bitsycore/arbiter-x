//! The keyboard on a screen's input: which widget has it, what a key does, and the focused
//! text's caret, edits and undo.

use super::*;

impl<H: Clone + PartialEq> Input<H> {
	// ============
	//  The keyboard

	/// What has the keyboard.
	pub fn focus(&self) -> Option<&H> {
		self.focus.as_ref().map(|(hit, _)| hit)
	}

	pub(super) fn focus_kind(&self) -> Option<Kind> {
		self.focus.as_ref().map(|(_, kind)| *kind)
	}

	pub(super) fn focus_is(&self, hit: &H) -> bool {
		self.focus() == Some(hit)
	}

	/// True while a text that is typed in has the keyboard: not one under a dialog, whose keys
	/// are its own.
	pub fn wants_text(&self) -> bool {
		(self.focus.as_ref()).is_some_and(|(hit, kind)| {
			matches!(kind, Kind::Field | Kind::Area) && !self.covered(hit)
		})
	}

	/// Whether `hit` is drawn under a dialog and nowhere else.
	fn covered(&self, hit: &H) -> bool {
		let drawn = self.drawn.borrow();
		let mut places = (drawn.seen.iter()).filter(|seen| self.is_at(seen.at, hit));
		drawn.floor > 0
			&& (places.next()).is_some_and(|first| first.at < drawn.floor)
			&& places.all(|seen| seen.at < drawn.floor)
	}

	pub(super) fn focus_on(&mut self, hit: H, kind: Kind, fresh: Fresh) {
		if !self.focus_is(&hit) {
			self.history.clear();
			self.left = None;
			self.fresh.set(fresh);
			self.caret_ask.set(None);
		}
		self.focus = Some((hit, kind));
	}

	/// Gives the keyboard to `hit`, a widget of `kind` (a row the arrows came to, a dialog's
	/// first field).
	pub fn set_focus(&mut self, hit: H, kind: Kind) {
		self.focus_on(hit, kind, Fresh::End);
	}

	/// Nothing has the keyboard.
	pub fn blur(&mut self) {
		self.focus = None;
		self.by_key = false;
		self.caret_ask.set(None);
	}

	/// What Tab goes through: what can take the keyboard, in drawing order, on the topmost
	/// dialog only when there is one.
	pub(super) fn order(&self) -> Vec<(H, Kind)> {
		let drawn = self.drawn.borrow();
		let mut order: Vec<(H, Kind)> = Vec::new();
		for seen in &drawn.seen {
			if seen.at >= drawn.floor
				&& seen.enabled
				&& !matches!(seen.kind, Kind::Block | Kind::Read)
				&& let Some(Some(hit)) = self.hits.with(seen.at, Clone::clone)
				&& !order.iter().any(|(other, _)| *other == hit)
			{
				order.push((hit, seen.kind));
			}
		}
		// Rows are one stop: the arrows go among them. It is the row that has the keyboard
		// when that one is among them, their first one otherwise.
		let focused = order
			.iter()
			.any(|(hit, kind)| *kind == Kind::Row && self.focus_is(hit));
		let mut row_seen = false;
		order.retain(|(hit, kind)| {
			if *kind != Kind::Row {
				return true;
			}
			let keep = if focused {
				self.focus_is(hit)
			} else {
				!row_seen
			};
			row_seen = true;
			keep
		});
		order
	}

	pub fn key(&mut self, key: Key) -> Act<H> {
		// What is no longer drawn, or is under a dialog, takes no Return and no Escape: they
		// are the dialog's.
		let focus = match key {
			Key::Confirm | Key::Escape => self.focus.clone().filter(|(hit, _)| self.live(hit)),
			_ => self.focus.clone(),
		};
		let open = self.menu_open();
		match (key, focus) {
			(Key::Escape, _) if self.close_menu().is_some() => Act::Used,
			(Key::Escape, Some(_)) => {
				self.blur();
				Act::Used
			}
			(Key::Escape, None) => match self.drawn.borrow().cancel.clone() {
				Some(hit) => Act::Click(hit),
				None => Act::None,
			},
			(Key::Confirm, None) if !open => match self.drawn.borrow().confirm.clone() {
				Some(hit) => Act::Click(hit),
				None => Act::None,
			},
			(Key::Up | Key::Down, _) if open => {
				let rows = self.drawn.borrow().choices.map_or(0, |(_, rows, _)| rows);
				if rows > 0 {
					self.chosen = Some(match (self.chosen, key == Key::Down) {
						(Some(at), true) => (at + 1) % rows,
						(Some(at), false) => (at + rows - 1) % rows,
						(None, true) => 0,
						(None, false) => rows - 1,
					});
				}
				Act::Used
			}
			(Key::Confirm, _) if open && self.chosen.is_some() => {
				// The row the keys are on is drawn (`choices` keeps it in view): its hit is
				// that many after the first one drawn.
				let drawn = self.drawn.borrow().choices;
				let at = self.chosen.unwrap_or_default();
				self.close_menu();
				drawn
					.filter(|(_, _, first)| at >= *first)
					.and_then(|(hit, _, first)| self.hits.with(hit + at - first, Clone::clone))
					.flatten()
					.map_or(Act::Used, Act::Click)
			}
			// An open list keeps the other keys from what is under it; Tab closes it.
			(
				Key::Confirm
				| Key::Left
				| Key::Right
				| Key::PageUp
				| Key::PageDown
				| Key::Home
				| Key::End
				| Key::Letter(_),
				_,
			) if open => Act::Used,
			(Key::PageUp | Key::PageDown | Key::Home | Key::End, _) => {
				if self.page_key(key) {
					Act::Used
				} else {
					Act::None
				}
			}
			(Key::Tab { back }, focus) => {
				self.close_menu();
				let order = self.order();
				if order.is_empty() {
					return Act::None;
				}
				let at =
					focus.and_then(|(focus, _)| order.iter().position(|(hit, _)| *hit == focus));
				let next = match (at, back) {
					(Some(at), false) => (at + 1) % order.len(),
					(Some(at), true) => (at + order.len() - 1) % order.len(),
					(None, false) => 0,
					(None, true) => order.len() - 1,
				};
				let (hit, kind) = order[next].clone();
				self.focus = None;
				self.show(&hit);
				self.focus_on(hit, kind, Fresh::All);
				self.by_key = true;
				Act::Used
			}
			(Key::Confirm, Some((hit, Kind::Button | Kind::Row))) => Act::Click(hit),
			(Key::Confirm, Some((hit, Kind::Opener))) => {
				let at = self
					.rect_of(&hit)
					.map_or(self.pointer, |rect| rect.center());
				self.open_menu(hit, at);
				Act::Used
			}
			(Key::Left, Some((hit, Kind::Slider))) => {
				self.by_key = true;
				Act::Step(hit, -1)
			}
			(Key::Right, Some((hit, Kind::Slider))) => {
				self.by_key = true;
				Act::Step(hit, 1)
			}
			(Key::Up, Some((hit, Kind::Row))) => Act::Step(hit, -1),
			(Key::Down, Some((hit, Kind::Row))) => Act::Step(hit, 1),
			(Key::Up | Key::Down, Some((_, Kind::Area | Kind::Read))) => {
				self.caret_ask.set(Some(CaretAsk::Step {
					down: key == Key::Down,
					extend: false,
				}));
				Act::Used
			}
			_ => Act::None,
		}
	}

	// ============
	//  The focused text

	/// The caret of the focused text (`text`), as it is now.
	pub(super) fn edit_now(&self, text: &str) -> Edit {
		let mut edit = match self.fresh.replace(Fresh::No) {
			Fresh::No => self.edit.get(),
			Fresh::End => Edit::end(text),
			Fresh::All => {
				let mut edit = Edit::end(text);
				edit.select_all(text);
				edit
			}
		};
		edit.fit(text);
		self.edit.set(edit);
		edit
	}

	/// As `typed`, within a field's rule: letters it does not keep are left out, and no
	/// more come in than it holds (what is selected makes room).
	pub fn typed_within(&mut self, text: &mut String, typed: &str, rule: Rule) -> bool {
		if !self.wants_text() {
			return false;
		}
		let held = text.chars().count() - self.edit_now(text).selected(text).chars().count();
		let kept: String = typed
			.chars()
			.filter(|letter| (rule.keep)(*letter))
			.take(rule.max.saturating_sub(held))
			.collect();
		!kept.is_empty() && self.typed(text, &kept)
	}

	/// Text typed or pasted into `text`, the focused field's: in at the caret, in place of
	/// what is selected. True when it changed.
	pub fn typed(&mut self, text: &mut String, typed: &str) -> bool {
		if !self.wants_text() {
			return false;
		}
		let typed: String = if self.focus_kind() == Some(Kind::Area) {
			typed.chars().filter(|letter| *letter != '\r').collect()
		} else {
			typed
				.chars()
				.filter(|letter| !letter.is_control())
				.collect()
		};
		self.change(text, |edit, text| edit.insert(text, &typed))
	}

	/// A key that moves in the focused text or edits it (Ctrl+Z and Ctrl+Y too). True when
	/// the text changed. In a text that is only read, pass a copy.
	pub fn edit_key(&mut self, text: &mut String, key: EditKey, shift: bool) -> bool {
		if !self.focus_kind().is_some_and(Kind::text) {
			return false;
		}
		match key {
			EditKey::Undo | EditKey::Redo => {
				self.own(text);
				let mut edit = self.edit_now(text);
				let moved = if key == EditKey::Undo {
					self.history.undo(text, &mut edit)
				} else {
					self.history.redo(text, &mut edit)
				};
				self.edit.set(edit);
				self.left = Some(mark(text));
				moved
			}
			_ => self.change(text, |edit, text| {
				edit.key(text, key, shift);
			}),
		}
	}

	/// Before an edit of the focused `text`: when it is not what the last edit left (the
	/// screen set it: a line sent, a field emptied), its undo steps are of another text.
	pub(super) fn own(&mut self, text: &str) {
		if self.left.is_some_and(|left| left != mark(text)) {
			self.history.clear();
		}
	}

	pub(super) fn change(
		&mut self,
		text: &mut String,
		change: impl FnOnce(&mut Edit, &mut String),
	) -> bool {
		self.own(text);
		let mut edit = self.edit_now(text);
		let (before, was) = (text.clone(), edit);
		change(&mut edit, text);
		edit.fit(text);
		self.edit.set(edit);
		let changed = *text != before;
		if changed {
			self.history.changed(&before, was);
		}
		self.left = Some(mark(text));
		changed
	}

	/// Shift+Up or Shift+Down in a text of several lines (`key` takes the plain ones).
	pub fn step(&mut self, down: bool, extend: bool) {
		if matches!(self.focus_kind(), Some(Kind::Area | Kind::Read)) {
			self.caret_ask.set(Some(CaretAsk::Step { down, extend }));
		}
	}

	/// What is selected in the focused text, for the clipboard; with `cut` it leaves the text.
	pub fn copy(&mut self, text: &mut String, cut: bool) -> Option<String> {
		self.focus_kind().filter(|kind| kind.text())?;
		let edit = self.edit_now(text);
		let taken = edit.selected(text).to_string();
		if taken.is_empty() {
			return None;
		}
		if cut && self.wants_text() {
			self.change(text, |edit, text| {
				edit.cut(text);
			});
		}
		Some(taken)
	}
}
