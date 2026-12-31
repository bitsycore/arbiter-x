//! What two players say to each other, in a room and in a game: the lines, which of them came
//! unread, and when the last one did. What the other player wrote is a stranger's text: its
//! plain letters, a line's length, and only so many lines.

use std::time::Duration;

use crate::time::Instant;
use crate::words::plain;

/// The longest line, in letters, and the lines kept.
pub const LINE_MAX: usize = 200;
pub const LINES: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
	/// Who said it: this player (true), the other (false), or nobody (a note: who came, who
	/// left).
	pub mine: Option<bool>,
	pub text: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Chat {
	/// The oldest first.
	pub lines: Vec<Line>,
	/// The other player's lines that came since the last [`Chat::read`].
	pub unread: usize,
	/// When their last line came.
	pub heard: Option<Instant>,
}

impl Chat {
	fn add(&mut self, mine: Option<bool>, text: &str) -> bool {
		let text = plain(text, LINE_MAX).trim().to_string();
		if text.is_empty() {
			return false;
		}
		self.lines.push(Line { mine, text });
		let extra = self.lines.len().saturating_sub(LINES);
		self.lines.drain(..extra);
		true
	}

	/// Keeps a line of this player: what to send, none for an empty one.
	pub fn say(&mut self, text: &str) -> Option<String> {
		(self.add(Some(true), text)).then(|| self.lines[self.lines.len() - 1].text.clone())
	}

	/// Keeps a line of the other player. False for one with nothing to read.
	pub fn hear(&mut self, text: &str) -> bool {
		let heard = self.add(Some(false), text);
		if heard {
			self.unread = (self.unread + 1).min(LINES);
			self.heard = Some(Instant::now());
		}
		heard
	}

	/// A line nobody said.
	pub fn note(&mut self, text: &str) {
		self.add(None, text);
	}

	pub fn read(&mut self) {
		self.unread = 0;
	}

	/// The other player's last line, when it came less than `within` ago, and the time it has
	/// left.
	pub fn fresh(&self, within: Duration) -> Option<(&Line, Duration)> {
		let left = within.checked_sub(self.heard?.elapsed())?;
		let line = self
			.lines
			.iter()
			.rev()
			.find(|line| line.mine == Some(false))?;
		Some((line, left))
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// What the other player wrote cannot turn or hide the text around it, nor fill the memory.
	#[test]
	fn a_line_is_plain_short_and_counted() {
		let mut chat = Chat::default();
		assert!(chat.fresh(Duration::from_secs(5)).is_none());
		assert!(!chat.hear("\u{2060} ") && !chat.hear(""));
		assert!(chat.hear("a\u{202E}b\u{200B}c\nd"));
		assert!(chat.hear(&"x".repeat(LINE_MAX * 3)));
		assert_eq!(chat.lines[0].text, "abcd");
		assert_eq!(chat.lines[1].text.len(), LINE_MAX);
		assert_eq!(chat.say("  hello "), Some("hello".into()));
		assert_eq!(chat.say("  "), None);
		assert_eq!((chat.unread, chat.lines.len()), (2, 3));
		let (line, left) = chat.fresh(Duration::from_secs(60)).expect("just said");
		assert!(line.text.starts_with('x') && left > Duration::from_secs(50));
		for _ in 0..LINES * 2 {
			chat.hear("more");
		}
		assert_eq!((chat.unread, chat.lines.len()), (LINES, LINES));
		chat.read();
		assert_eq!(chat.unread, 0);
	}
}
