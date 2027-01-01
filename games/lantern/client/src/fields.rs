//! The text fields of the pages and of the chat: what is typed, copied and pasted in the one
//! that has the keyboard.

use arbiter_x_kit::edit::EditKey;
use arbiter_x_kit::input::Rule;
use arbiter_x_kit_card::report;
use arbiter_x_play::rooms::Act;
use arbiter_x_table::platform::clipboard;

use crate::report::Report;
use crate::table::{Button, Table};

impl Table {
	/// Asks for the clipboard's text, for the field that has the keyboard. False when the
	/// system does not give it.
	pub(crate) fn paste_in(&mut self) -> bool {
		self.pasting.ask()
	}

	/// The clipboard's text came, if a field awaits it. True when it did.
	pub(crate) fn poll_paste(&mut self) -> bool {
		let open = self.typed_field().is_some();
		let Some(text) = self.pasting.poll(open) else {
			return false;
		};
		let code = Button::Room(Act::Code);
		if self.input.focus() == Some(&code) {
			// The whole code: it takes the place of what was typed.
			self.online.desk.code = self.online_typed(&code, text);
		} else {
			self.type_in(&text);
		}
		true
	}

	/// The text of the field that has the keyboard, and what it takes.
	fn typed_field(&mut self) -> Option<(&mut String, Rule)> {
		let field = self.input.focus()?.clone();
		if matches!(field, Button::Room(_) | Button::Server(_) | Button::Said(_)) {
			return self.online_field(&field);
		}
		match field {
			Button::Report(Report::Words) => Some((&mut self.report.text, report::WORDS)),
			_ => None,
		}
	}

	/// Text typed or pasted, at the caret.
	pub(crate) fn type_in(&mut self, typed: &str) {
		let Some((mut text, rule)) = self.typed_field().map(|(text, rule)| (text.clone(), rule))
		else {
			return;
		};
		self.input.typed_within(&mut text, typed, rule);
		self.typed(text);
	}

	pub(crate) fn edit(&mut self, key: EditKey, shift: bool) {
		if let Some(mut text) = self.typed_field().map(|(text, _)| text.clone()) {
			self.input.edit_key(&mut text, key, shift);
			self.typed(text);
		}
	}

	pub(crate) fn copy_field(&mut self, cut: bool) {
		if let Some(mut text) = self.typed_field().map(|(text, _)| text.clone()) {
			let copied = self.input.copy(&mut text, cut);
			self.typed(text);
			if let Some(copied) = copied
				&& let Err(error) = clipboard::set(&copied)
			{
				self.input.toast(format!("Not copied: {error}"));
			}
		}
	}

	fn typed(&mut self, text: String) {
		let text = match self.input.focus() {
			Some(field) => self.online_typed(field, text),
			None => text,
		};
		if let Some((field, _)) = self.typed_field()
			&& *field != text
		{
			*field = text;
			if self.input.focus() == Some(&Button::Room(Act::Nickname)) {
				self.keep_settings();
			}
		}
	}
}
