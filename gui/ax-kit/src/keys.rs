//! What a key means, the same on every host. A host names the key it was given (`Named`:
//! from SDL's key codes, from a browser's `KeyboardEvent.key`) and says what is held with it
//! (`Mods`); `in_text` then says what it asks of a text that has the keyboard, and
//! `on_screen` what it is to a screen with none. One table, so the desktop, a browser and
//! a demo cannot come to disagree.

use crate::edit::EditKey;
use crate::input::Key;

/// A key, by what is written on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named {
	Left,
	Right,
	Up,
	Down,
	Home,
	End,
	PageUp,
	PageDown,
	Backspace,
	Delete,
	/// Return, and the keypad's Enter.
	Return,
	Space,
	Tab,
	Escape,
	/// A letter, lowercase.
	Char(char),
}

impl Named {
	/// A key by a browser's name for it (`KeyboardEvent.key`); none for one that only types
	/// or that no screen uses.
	pub fn of_dom(key: &str) -> Option<Named> {
		Some(match key {
			"ArrowLeft" => Named::Left,
			"ArrowRight" => Named::Right,
			"ArrowUp" => Named::Up,
			"ArrowDown" => Named::Down,
			"Home" => Named::Home,
			"End" => Named::End,
			"PageUp" => Named::PageUp,
			"PageDown" => Named::PageDown,
			"Backspace" => Named::Backspace,
			"Delete" => Named::Delete,
			"Enter" => Named::Return,
			" " => Named::Space,
			"Tab" => Named::Tab,
			"Escape" => Named::Escape,
			_ => return Named::of_letter(key),
		})
	}

	/// A key by the one letter written on it ("A", "z"); none for any other name.
	pub fn of_letter(name: &str) -> Option<Named> {
		let mut letters = name.chars();
		match (letters.next(), letters.next()) {
			(Some(letter), None) if letter.is_ascii_alphabetic() => {
				Some(Named::Char(letter.to_ascii_lowercase()))
			}
			_ => None,
		}
	}

	/// A letter key by its place on the keyboard, as a browser names it
	/// (`KeyboardEvent.code`: "KeyC"); none for any other key. For a shortcut on a layout
	/// whose letters are not Latin (Cyrillic, Greek), where the key's own name is no
	/// letter `of_letter` knows: a host asks the key's name first, and its place only when
	/// that names nothing, so a Latin layout keeps its own letters (Ctrl+Z on AZERTY).
	pub fn of_code(code: &str) -> Option<Named> {
		Named::of_letter(code.strip_prefix("Key")?)
	}
}

/// What is held with a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mods {
	/// Shift: a move selects, Tab goes back.
	pub shift: bool,
	/// Ctrl, or Cmd on a Mac: the shortcuts (copy, paste, undo, the whole text).
	pub command: bool,
	/// Ctrl or Alt: a move or a deletion goes by a word.
	pub word: bool,
}

impl Mods {
	/// From the four keys a keyboard has: Cmd (`meta`) is a Mac's Ctrl for shortcuts, and
	/// its Alt moves by a word.
	pub fn of(shift: bool, ctrl: bool, alt: bool, meta: bool) -> Mods {
		Mods {
			shift,
			command: ctrl || meta,
			word: ctrl || alt,
		}
	}
}

/// What a key asks of the text that has the keyboard. Shift (`Mods::shift`) goes with an
/// `Edit` or a `Step`: the move selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAsk {
	/// A move or an edit (`Input::edit_key`).
	Edit(EditKey),
	/// Up or Down, in a text of several lines (`Input::step`).
	Step { down: bool },
	/// What is selected goes to the clipboard, and leaves the text with `cut`.
	Copy { cut: bool },
	/// The clipboard's text comes in.
	Paste,
	/// Return: the field's own to say (a new line, or it sends what was typed).
	Enter,
}

/// What `key` asks of a text that has the keyboard; none when it only types (the host's
/// text event brings the letter) or is not a text's.
pub fn in_text(key: Named, mods: Mods) -> Option<TextAsk> {
	let Mods {
		shift,
		command,
		word,
	} = mods;
	let edit = match key {
		Named::Left if word => EditKey::WordLeft,
		Named::Right if word => EditKey::WordRight,
		Named::Left => EditKey::Left,
		Named::Right => EditKey::Right,
		Named::Home if command => EditKey::Top,
		Named::End if command => EditKey::Bottom,
		Named::Home => EditKey::Home,
		Named::End => EditKey::End,
		Named::Backspace if word => EditKey::WordBackspace,
		Named::Delete if word => EditKey::WordDelete,
		Named::Backspace => EditKey::Backspace,
		Named::Delete => EditKey::Delete,
		Named::Char('a') if command => EditKey::SelectAll,
		Named::Char('z') if command && shift => EditKey::Redo,
		Named::Char('z') if command => EditKey::Undo,
		Named::Char('y') if command => EditKey::Redo,
		Named::Up => return Some(TextAsk::Step { down: false }),
		Named::Down => return Some(TextAsk::Step { down: true }),
		Named::Char('c') if command => return Some(TextAsk::Copy { cut: false }),
		Named::Char('x') if command => return Some(TextAsk::Copy { cut: true }),
		Named::Char('v') if command => return Some(TextAsk::Paste),
		Named::Return => return Some(TextAsk::Enter),
		_ => return None,
	};
	Some(TextAsk::Edit(edit))
}

/// What `key` is to a screen where no text has the keyboard; none for a key that only
/// edits, and for a letter held with Ctrl, Alt or Cmd (a shortcut of the system's, not the
/// screen's letter).
pub fn on_screen(key: Named, mods: Mods) -> Option<Key> {
	Some(match key {
		Named::Tab => Key::Tab { back: mods.shift },
		Named::Escape => Key::Escape,
		Named::Space | Named::Return => Key::Confirm,
		Named::Left => Key::Left,
		Named::Right => Key::Right,
		Named::Up => Key::Up,
		Named::Down => Key::Down,
		Named::PageUp => Key::PageUp,
		Named::PageDown => Key::PageDown,
		Named::Home => Key::Home,
		Named::End => Key::End,
		Named::Backspace | Named::Delete => return None,
		Named::Char(_) if mods.command || mods.word => return None,
		Named::Char(letter) => Key::Letter(letter),
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_key_means_the_same_whoever_names_it() {
		let plain = Mods::default();
		let ctrl = Mods::of(false, true, false, false);
		let cmd_shift = Mods::of(true, false, false, true);
		let alt = Mods::of(false, false, true, false);
		// A browser's names and a letter's own.
		assert_eq!(Named::of_dom("ArrowLeft"), Some(Named::Left));
		assert_eq!(Named::of_dom("Enter"), Some(Named::Return));
		assert_eq!(Named::of_dom("Z"), Some(Named::Char('z')));
		assert_eq!(Named::of_dom("F5"), None);
		// In a text: moves by a letter or a word, the shortcuts, and letters that only type.
		assert_eq!(
			in_text(Named::Left, plain),
			Some(TextAsk::Edit(EditKey::Left))
		);
		assert_eq!(
			in_text(Named::Left, alt),
			Some(TextAsk::Edit(EditKey::WordLeft))
		);
		assert_eq!(
			in_text(Named::Home, ctrl),
			Some(TextAsk::Edit(EditKey::Top))
		);
		assert_eq!(
			in_text(Named::Char('z'), cmd_shift),
			Some(TextAsk::Edit(EditKey::Redo))
		);
		assert_eq!(
			in_text(Named::Char('x'), ctrl),
			Some(TextAsk::Copy { cut: true })
		);
		assert_eq!(in_text(Named::Char('v'), ctrl), Some(TextAsk::Paste));
		assert_eq!(
			in_text(Named::Down, plain),
			Some(TextAsk::Step { down: true })
		);
		assert_eq!(in_text(Named::Return, plain), Some(TextAsk::Enter));
		assert_eq!(in_text(Named::Char('z'), plain), None);
		assert_eq!(in_text(Named::Space, plain), None);
		// On a screen: Space and Return confirm, Shift+Tab goes back, a letter is itself.
		assert_eq!(on_screen(Named::Space, plain), Some(Key::Confirm));
		assert_eq!(on_screen(Named::Return, plain), Some(Key::Confirm));
		assert_eq!(
			on_screen(Named::Tab, cmd_shift),
			Some(Key::Tab { back: true })
		);
		assert_eq!(on_screen(Named::PageDown, plain), Some(Key::PageDown));
		assert_eq!(on_screen(Named::Char('u'), plain), Some(Key::Letter('u')));
		assert_eq!(on_screen(Named::Delete, plain), None);
		// A letter held with Ctrl, Cmd or Alt is not the screen's letter.
		assert_eq!(on_screen(Named::Char('m'), ctrl), None);
		assert_eq!(on_screen(Named::Char('m'), cmd_shift), None);
		assert_eq!(on_screen(Named::Char('m'), alt), None);
		// A letter no Latin layout names is found by its key's place.
		assert_eq!(Named::of_dom("с"), None);
		assert_eq!(Named::of_code("KeyC"), Some(Named::Char('c')));
		assert_eq!(Named::of_code("Digit1"), None);
		assert_eq!(Named::of_code("KeyCC"), None);
	}
}
