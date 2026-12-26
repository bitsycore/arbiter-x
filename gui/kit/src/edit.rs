//! Editing a text: a caret that moves freely, a selection, and the usual keys. The text
//! stays where its owner keeps it (a `String`); an `Edit` is only where the caret and the
//! selection's other end are in it, as byte offsets on character boundaries. One field has
//! the keyboard at a time, so a screen keeps one `Edit`, for its focused field. Drawing and
//! finding the character under the pointer are in `ui` (`text_field`, `text_area`).
//!
//! What a field was before its changes is its owner's too, in a `History` (Ctrl+Z, Ctrl+Y).
//! The caret blinks from the last time an `Edit` moved or typed (`caret_shown`); a screen
//! draws again when `caret_phase` changes.

use std::cell::Cell;
use std::ops::Range;
use std::time::Duration;

use skia_safe::Point;

use crate::time::Instant;

/// How long the caret shows, then hides.
pub const BLINK: Duration = Duration::from_millis(530);

thread_local! {
	/// When a caret last moved or typed: it shows from then, and blinks after.
	static WOKEN: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// The caret moved or typed: it shows now.
fn wake() {
	WOKEN.with(|woken| woken.set(Some(Instant::now())));
}

/// Which half of its blink the caret is in, counted from when it last moved (even: shown).
/// A screen with a focused field draws again when this changes.
pub fn caret_phase() -> u64 {
	WOKEN.with(|woken| {
		woken.get().map_or(0, |since| {
			(since.elapsed().as_millis() / BLINK.as_millis()) as u64
		})
	})
}

/// Whether the caret shows now.
pub fn caret_shown() -> bool {
	caret_phase().is_multiple_of(2)
}

/// What the pointer or a key asks of the field that has the keyboard, answered where the
/// field is drawn: its place and its letters are known there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CaretAsk {
	/// The caret under the pointer; `extend`: the selection reaches there (a drag, Shift).
	Place { point: Point, extend: bool },
	/// The word under the pointer, selected (a double click).
	Word(Point),
	/// A line up or down (a text of several lines).
	Step { down: bool, extend: bool },
}

/// A key that edits or moves in a text. Shift held extends the selection (`Edit::key`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditKey {
	Left,
	Right,
	/// Ctrl+Left and Ctrl+Right (Alt on a Mac): to the start of a word.
	WordLeft,
	WordRight,
	/// The start and the end of the line.
	Home,
	End,
	/// The start and the end of the whole text (Ctrl+Home, Ctrl+End).
	Top,
	Bottom,
	Backspace,
	Delete,
	/// Ctrl+Backspace and Ctrl+Delete: the word before, the word after.
	WordBackspace,
	WordDelete,
	SelectAll,
	/// Ctrl+Z, and Ctrl+Y or Ctrl+Shift+Z: the text's owner answers them with its
	/// `History` (`Edit::key` does nothing with them).
	Undo,
	Redo,
}

/// The caret and the selection's other end in a text (the same place: nothing selected).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Edit {
	caret: usize,
	anchor: usize,
}

impl Edit {
	/// The caret after the last character, nothing selected (a field that takes the focus).
	pub fn end(text: &str) -> Edit {
		Edit {
			caret: text.len(),
			anchor: text.len(),
		}
	}

	/// The caret at `at`, nothing selected.
	pub fn at(text: &str, at: usize) -> Edit {
		let at = boundary(text, at);
		Edit {
			caret: at,
			anchor: at,
		}
	}

	pub fn caret(&self) -> usize {
		self.caret
	}

	/// What is selected (empty: nothing).
	pub fn range(&self) -> Range<usize> {
		self.caret.min(self.anchor)..self.caret.max(self.anchor)
	}

	pub fn selected<'a>(&self, text: &'a str) -> &'a str {
		text.get(self.range()).unwrap_or_default()
	}

	/// Keeps the caret and the selection inside `text` (its owner changed it: a filter, a
	/// limit, another text).
	pub fn fit(&mut self, text: &str) {
		self.caret = boundary(text, self.caret);
		self.anchor = boundary(text, self.anchor);
	}

	/// Moves the caret to `at`; with `extend` (Shift, a drag) the selection's other end
	/// stays where it was.
	pub fn set(&mut self, text: &str, at: usize, extend: bool) {
		wake();
		self.caret = boundary(text, at);
		if !extend {
			self.anchor = self.caret;
		}
	}

	pub fn select_all(&mut self, text: &str) {
		wake();
		self.anchor = 0;
		self.caret = text.len();
	}

	/// Selects the word at `at` (a double click).
	pub fn select_word(&mut self, text: &str, at: usize) {
		let at = boundary(text, at);
		wake();
		self.anchor = word_start(text, at);
		self.caret = word_end(text, at);
	}

	/// Types `typed` at the caret, in place of what is selected.
	pub fn insert(&mut self, text: &mut String, typed: &str) {
		wake();
		self.fit(text);
		let range = self.range();
		text.replace_range(range.clone(), typed);
		self.caret = range.start + typed.len();
		self.anchor = self.caret;
	}

	/// Takes what is selected out of `text` and returns it (Ctrl+X).
	pub fn cut(&mut self, text: &mut String) -> String {
		self.fit(text);
		let taken = self.selected(text).to_string();
		self.insert(text, "");
		taken
	}

	/// A key; true when it changed the text (not only the caret).
	pub fn key(&mut self, text: &mut String, key: EditKey, shift: bool) -> bool {
		self.fit(text);
		let selection = self.range();
		let chosen = !selection.is_empty();
		let to = match key {
			// A move without Shift over a selection goes to its end on that side.
			EditKey::Left if chosen && !shift => selection.start,
			EditKey::Right if chosen && !shift => selection.end,
			EditKey::Left => before(text, self.caret),
			EditKey::Right => after(text, self.caret),
			EditKey::WordLeft => word_start(text, before(text, self.caret)),
			EditKey::WordRight => word_end(text, after(text, self.caret)),
			EditKey::Home => text[..self.caret].rfind('\n').map_or(0, |at| at + 1),
			EditKey::End => text[self.caret..]
				.find('\n')
				.map_or(text.len(), |at| self.caret + at),
			EditKey::Top => 0,
			EditKey::Bottom => text.len(),
			EditKey::SelectAll => {
				self.select_all(text);
				return false;
			}
			EditKey::Undo | EditKey::Redo => return false,
			EditKey::Backspace | EditKey::Delete | EditKey::WordBackspace | EditKey::WordDelete => {
				if !chosen {
					self.anchor = match key {
						EditKey::Backspace => before(text, self.caret),
						EditKey::Delete => after(text, self.caret),
						EditKey::WordBackspace => word_start(text, before(text, self.caret)),
						_ => word_end(text, after(text, self.caret)),
					};
				}
				let changed = !self.range().is_empty();
				self.insert(text, "");
				return changed;
			}
		};
		self.set(text, to, shift);
		false
	}

	/// The same caret and selection in `text` shown as one `mark` per character (a
	/// password): the text to draw and where they are in it.
	pub fn masked(&self, text: &str, mark: char) -> (String, Edit) {
		let count = |to: usize| text[..boundary(text, to)].chars().count() * mark.len_utf8();
		(
			text.chars().map(|_| mark).collect(),
			Edit {
				caret: count(self.caret),
				anchor: count(self.anchor),
			},
		)
	}

	/// The place in `text` of the place `at` in its masked form (`masked`).
	pub fn unmasked(text: &str, mark: char, at: usize) -> usize {
		text.char_indices()
			.map(|(index, _)| index)
			.nth(at / mark.len_utf8())
			.unwrap_or(text.len())
	}
}

/// A text as it was, with its caret and selection.
#[derive(Debug, Clone)]
struct Step {
	text: String,
	edit: Edit,
}

/// What a text was before its changes, to go back to (Ctrl+Z) and forth again (Ctrl+Y).
/// Its owner tells it of each change (`changed`); letters typed one after another without
/// a pause are one step. A screen keeps one, for its focused field, and clears it when
/// another field takes the keyboard.
#[derive(Debug, Default)]
pub struct History {
	back: Vec<Step>,
	forth: Vec<Step>,
	/// When the last change was told.
	last: Option<Instant>,
}

impl History {
	/// The steps kept, and the bytes of text they may hold together.
	const STEPS: usize = 100;
	const BYTES: usize = 1 << 20;
	/// Changes closer than this are one step.
	const RUN: Duration = Duration::from_millis(700);

	pub fn clear(&mut self) {
		*self = History::default();
	}

	/// The text just changed: `before` is what it was, `edit` its caret and selection then.
	pub fn changed(&mut self, before: &str, edit: Edit) {
		let now = Instant::now();
		let run = !self.back.is_empty()
			&& self
				.last
				.is_some_and(|last| now.duration_since(last) < History::RUN);
		self.last = Some(now);
		self.forth.clear();
		if run {
			return;
		}
		self.back.push(Step {
			text: before.to_string(),
			edit,
		});
		// The oldest steps go first.
		let mut bytes: usize = self.back.iter().map(|step| step.text.len()).sum();
		while self.back.len() > 1 && (self.back.len() > History::STEPS || bytes > History::BYTES) {
			bytes -= self.back.remove(0).text.len();
		}
	}

	/// Back one step; false when there is none.
	pub fn undo(&mut self, text: &mut String, edit: &mut Edit) -> bool {
		History::step(&mut self.back, &mut self.forth, text, edit, &mut self.last)
	}

	/// Forth again one step undone; false when there is none.
	pub fn redo(&mut self, text: &mut String, edit: &mut Edit) -> bool {
		History::step(&mut self.forth, &mut self.back, text, edit, &mut self.last)
	}

	fn step(
		from: &mut Vec<Step>,
		to: &mut Vec<Step>,
		text: &mut String,
		edit: &mut Edit,
		last: &mut Option<Instant>,
	) -> bool {
		let Some(step) = from.pop() else {
			return false;
		};
		to.push(Step {
			text: std::mem::replace(text, step.text),
			edit: *edit,
		});
		*edit = step.edit;
		edit.fit(text);
		// The next change starts a step of its own.
		*last = None;
		wake();
		true
	}
}

/// `at` brought into `text`, on a character's start.
pub fn boundary(text: &str, at: usize) -> usize {
	let mut at = at.min(text.len());
	while !text.is_char_boundary(at) {
		at -= 1;
	}
	at
}

/// Whether `letter` is drawn as a part of the one before it (an accent, a variation, a skin
/// tone, a tag, a joiner): the caret does not stop before it. The common ranges, by hand:
/// the kit carries no table of every script.
fn joins(letter: char) -> bool {
	matches!(
		letter as u32,
		0x0300..=0x036F
			| 0x0483..=0x0489
			| 0x0591..=0x05BD
			| 0x0610..=0x061A
			| 0x064B..=0x065F
			| 0x0E31
			| 0x0E34..=0x0E3A
			| 0x0E47..=0x0E4E
			| 0x1AB0..=0x1AFF
			| 0x1DC0..=0x1DFF
			| 0x200C
			| 0x200D
			| 0x20D0..=0x20FF
			| 0x3099
			| 0x309A
			| 0xFE00..=0xFE0F
			| 0xFE20..=0xFE2F
			| 0x1F3FB..=0x1F3FF
			| 0xE0020..=0xE007F
			| 0xE0100..=0xE01EF
	)
}

/// What glues the letter after it to the one before (a family, a flag of colors).
const JOINER: char = '\u{200D}';

/// One of the two letters a country's flag is written with.
fn flag_half(letter: char) -> bool {
	(0x1F1E6..=0x1F1FF).contains(&(letter as u32))
}

/// Where the character before `at` starts, with what joins it: found from the line's
/// start, as a character's end depends on what comes before it.
fn before(text: &str, at: usize) -> usize {
	let mut from = text[..at].rfind('\n').unwrap_or(0);
	loop {
		let next = after(text, from);
		if next >= at {
			return from;
		}
		from = next;
	}
}

/// Where the character at `at` ends, with what joins it: its accents, a second half of a
/// flag, the letters glued to it.
fn after(text: &str, at: usize) -> usize {
	let mut letters = text[at..].char_indices();
	let Some((_, first)) = letters.next() else {
		return text.len();
	};
	let mut end = at + first.len_utf8();
	let (mut glued, mut flag) = (false, flag_half(first));
	for (index, letter) in letters {
		if !(glued || joins(letter) || flag && flag_half(letter)) {
			break;
		}
		flag = false;
		glued = letter == JOINER;
		end = at + index + letter.len_utf8();
	}
	end
}

fn in_word(letter: char) -> bool {
	letter.is_alphanumeric() || letter == '_' || letter == '\''
}

/// The start of the word `at` is in or just after (spaces before it are passed).
fn word_start(text: &str, at: usize) -> usize {
	let mut start = at;
	let mut seen = false;
	for (index, letter) in text[..at].char_indices().rev() {
		if in_word(letter) {
			seen = true;
		} else if seen || letter == '\n' {
			break;
		}
		start = index;
	}
	// A caret inside a word: its start, whatever comes after.
	if !seen
		&& let Some(letter) = text[at..].chars().next()
		&& in_word(letter)
	{
		return at;
	}
	start
}

/// The end of the word `at` is in or just before.
fn word_end(text: &str, at: usize) -> usize {
	let mut seen = text[..at].chars().next_back().is_some_and(in_word);
	for (index, letter) in text[at..].char_indices() {
		if in_word(letter) {
			seen = true;
		} else if seen || letter == '\n' {
			return at + index;
		}
	}
	text.len()
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The caret moves by characters of any width, and typing goes where it is.
	#[test]
	fn the_caret_moves_and_types_anywhere() {
		let mut text = String::from("héllo");
		let mut edit = Edit::end(&text);
		assert!(!edit.key(&mut text, EditKey::Left, false));
		assert!(!edit.key(&mut text, EditKey::Left, false));
		edit.insert(&mut text, "–");
		assert_eq!(text, "hél–lo");
		assert!(!edit.key(&mut text, EditKey::Home, false));
		assert_eq!(edit.caret(), 0);
		assert!(
			!edit.key(&mut text, EditKey::Backspace, false),
			"nothing before"
		);
		assert!(edit.key(&mut text, EditKey::Delete, false));
		assert_eq!(text, "él–lo");
		edit.key(&mut text, EditKey::End, false);
		assert!(edit.key(&mut text, EditKey::Backspace, false));
		assert_eq!(text, "él–l");
		// A place inside a character is brought to its start.
		assert_eq!(Edit::at(&text, 1).caret(), 0);
	}

	/// Shift extends a selection; typing, Backspace and Cut replace it; a plain arrow
	/// leaves it at its end on that side.
	#[test]
	fn a_selection_is_replaced_cut_and_left() {
		let mut text = String::from("one two three");
		let mut edit = Edit::at(&text, 4);
		edit.key(&mut text, EditKey::WordRight, true);
		assert_eq!(edit.selected(&text), "two");
		edit.insert(&mut text, "2");
		assert_eq!(text, "one 2 three");
		edit.key(&mut text, EditKey::SelectAll, false);
		assert_eq!(edit.selected(&text), text);
		edit.key(&mut text, EditKey::Left, false);
		assert_eq!((edit.caret(), edit.range().len()), (0, 0));
		edit.key(&mut text, EditKey::Right, true);
		edit.key(&mut text, EditKey::Right, true);
		edit.key(&mut text, EditKey::Right, true);
		assert_eq!(edit.cut(&mut text), "one");
		assert_eq!(text, " 2 three");
		edit.key(&mut text, EditKey::Bottom, false);
		assert!(edit.key(&mut text, EditKey::WordBackspace, false));
		assert_eq!(text, " 2 ");
		edit.select_word(&text, 1);
		assert_eq!(edit.selected(&text), "2");
		// The owner cut the text short: the caret follows.
		text.truncate(1);
		edit.fit(&text);
		assert_eq!(edit.range(), 1..1);
	}

	/// Ctrl+Z goes back a step and Ctrl+Y forth; letters typed in a row are one step, and a
	/// change after going back forgets what was undone.
	#[test]
	fn changes_are_undone_and_redone() {
		let mut text = String::from("one");
		let mut edit = Edit::end(&text);
		let mut history = History::default();
		let change = |text: &mut String, edit: &mut Edit, history: &mut History, typed| {
			let (before, was) = (text.clone(), *edit);
			edit.insert(text, typed);
			history.changed(&before, was);
		};
		// Typed in a row: one step.
		change(&mut text, &mut edit, &mut history, " t");
		change(&mut text, &mut edit, &mut history, "wo");
		assert_eq!(text, "one two");
		assert!(history.undo(&mut text, &mut edit));
		assert_eq!((text.as_str(), edit.caret()), ("one", 3));
		assert!(!history.undo(&mut text, &mut edit), "nothing before");
		assert!(history.redo(&mut text, &mut edit));
		assert_eq!((text.as_str(), edit.caret()), ("one two", 7));
		// After going back, a change is a step of its own and nothing is left to redo.
		assert!(history.undo(&mut text, &mut edit));
		change(&mut text, &mut edit, &mut history, "!");
		assert_eq!(text, "one!");
		assert!(!history.redo(&mut text, &mut edit));
		assert!(history.undo(&mut text, &mut edit));
		assert_eq!(text, "one");
		// The keys themselves change nothing: the owner answers them.
		assert!(!edit.key(&mut text, EditKey::Undo, false));
		assert_eq!(text, "one");
	}

	/// Home and End stay on the caret's line; a masked text keeps the caret's place.
	#[test]
	fn the_caret_steps_over_what_is_joined() {
		// An e with its accent apart, a flag of two letters, a family of three glued, a thumb
		// with its tone.
		let text = "e\u{301}a\u{1F1EB}\u{1F1F7}\u{1F1EB}\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{1F44D}\u{1F3FD}!";
		let mut stops = vec![0];
		while let Some(&at) = stops.last()
			&& at < text.len()
		{
			stops.push(after(text, at));
		}
		let parts: Vec<&str> = stops
			.windows(2)
			.map(|ends| &text[ends[0]..ends[1]])
			.collect();
		assert_eq!(
			parts,
			[
				"e\u{301}",
				"a",
				"\u{1F1EB}\u{1F1F7}",
				"\u{1F1EB}",
				"\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}",
				"\u{1F44D}\u{1F3FD}",
				"!"
			]
		);
		// Back lands on the same stops, and Backspace takes a whole one.
		for ends in stops.windows(2) {
			assert_eq!(before(text, ends[1]), ends[0]);
		}
		let mut typed = String::from("ok\u{1F44D}\u{1F3FD}");
		let mut edit = Edit::end(&typed);
		assert!(edit.key(&mut typed, EditKey::Backspace, false));
		assert_eq!(typed, "ok");
		// A line's start is a stop of its own.
		assert_eq!(before("a\nb", 2), 1);
		assert_eq!(before("a\nb", 3), 2);
	}

	#[test]
	fn lines_and_masks() {
		let mut text = String::from("ab\ncd\nef");
		let mut edit = Edit::at(&text, 4);
		edit.key(&mut text, EditKey::Home, false);
		assert_eq!(edit.caret(), 3);
		edit.key(&mut text, EditKey::End, true);
		assert_eq!(edit.selected(&text), "cd");
		let secret = "pé$";
		let edit = Edit::at(secret, 3);
		let (shown, masked) = edit.masked(secret, '•');
		assert_eq!(shown, "•••");
		assert_eq!(masked.caret(), 2 * '•'.len_utf8());
		assert_eq!(Edit::unmasked(secret, '•', masked.caret()), 3);
	}
}
