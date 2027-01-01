//! What a game's settings file is made of: lines `name = value`, switches, the size of the pages,
//! the server online games meet on. Which names there are is the game's.

/// The names and values of a settings file, in its order, without the spaces around them; a line
/// with no `=` is passed over.
pub fn lines(text: &str) -> impl Iterator<Item = (&str, &str)> {
	let pairs = text.lines().filter_map(|line| line.split_once('='));
	pairs.map(|(name, value)| (name.trim(), value.trim()))
}

/// A switch as the file has it.
pub const fn on_off(on: bool) -> &'static str {
	if on { "on" } else { "off" }
}

/// A switch read back; none for another word.
pub fn switch(value: &str) -> Option<bool> {
	match value {
		"on" => Some(true),
		"off" => Some(false),
		_ => None,
	}
}

/// The server online games meet on: the player's `own`, else the `usual` one; none when both are
/// empty.
pub fn server<'a>(own: &'a str, usual: &'a str) -> Option<&'a str> {
	[own, usual].into_iter().find(|address| !address.is_empty())
}

/// How large the pages are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UiSize {
	Small,
	#[default]
	Normal,
	Large,
	Larger,
}

impl UiSize {
	pub const ALL: [UiSize; 4] = [UiSize::Small, UiSize::Normal, UiSize::Large, UiSize::Larger];

	pub const fn label(self) -> &'static str {
		match self {
			UiSize::Small => "Small",
			UiSize::Normal => "Normal",
			UiSize::Large => "Large",
			UiSize::Larger => "Larger",
		}
	}

	/// What the pages' units are multiplied by.
	pub const fn scale(self) -> f32 {
		match self {
			UiSize::Small => 0.85,
			UiSize::Normal => 1.0,
			UiSize::Large => 1.15,
			UiSize::Larger => 1.3,
		}
	}

	/// The size a file names, in any case.
	pub fn named(name: &str) -> Option<UiSize> {
		(UiSize::ALL.into_iter()).find(|size| size.label().eq_ignore_ascii_case(name))
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn lines_are_read_around_what_is_none() {
		let text = "# a title\n a = 1 \nnothing\nname = A = B\n\nempty =\r\n";
		let read: Vec<(&str, &str)> = lines(text).collect();
		assert_eq!(read, [("a", "1"), ("name", "A = B"), ("empty", "")]);
	}

	#[test]
	fn a_size_and_a_switch_are_read_as_written() {
		for size in UiSize::ALL {
			assert_eq!(UiSize::named(&size.label().to_lowercase()), Some(size));
		}
		assert_eq!(UiSize::named("huge"), None);
		for on in [true, false] {
			assert_eq!(switch(on_off(on)), Some(on));
		}
		assert_eq!(switch("maybe"), None);
	}

	#[test]
	fn the_players_server_comes_first() {
		assert_eq!(server("wss://own", "wss://usual"), Some("wss://own"));
		assert_eq!(server("", "wss://usual"), Some("wss://usual"));
		assert_eq!(server("", ""), None);
	}
}
