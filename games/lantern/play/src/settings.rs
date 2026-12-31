//! What the player chose and keeps from one start to the next: a line `name = value` each. What
//! is not understood is left out, so a file of another version still opens.

use std::path::{Path, PathBuf};

use arbiter_x_play::files;
use arbiter_x_play::meeting::{NAME_MAX, relay};
use arbiter_x_play::words::plain;

use arbiter_x_kernel_lantern::cards::RULESET;

use crate::online::DEFAULT_SERVER;
use crate::session::LEVELS;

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

	pub const fn scale(self) -> f32 {
		match self {
			UiSize::Small => 0.85,
			UiSize::Normal => 1.0,
			UiSize::Large => 1.15,
			UiSize::Larger => 1.3,
		}
	}

	fn named(name: &str) -> Option<UiSize> {
		(UiSize::ALL.into_iter()).find(|size| size.label().eq_ignore_ascii_case(name))
	}
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
	/// An attack given on the table waits to be confirmed.
	pub confirm: bool,
	pub fullscreen: bool,
	/// 0 (off) to 100.
	pub volume: u8,
	/// The sound is only heard while the window is not in front.
	pub away_only: bool,
	pub size: UiSize,
	/// The name the other player of a game sees; may be empty.
	pub name: String,
	/// The server online games meet on; empty: the usual one.
	pub server: String,
	/// The bot's level in the next game, by its name. Empty: none was chosen.
	pub level: String,
}

impl Default for Settings {
	fn default() -> Settings {
		Settings {
			confirm: true,
			fullscreen: false,
			volume: 100,
			away_only: false,
			size: UiSize::default(),
			name: String::new(),
			server: String::new(),
			level: String::new(),
		}
	}
}

fn on(value: &str) -> Option<bool> {
	match value {
		"on" => Some(true),
		"off" => Some(false),
		_ => None,
	}
}

impl Settings {
	/// The server online games meet on, none when there is none.
	pub fn server_address(&self) -> Option<&str> {
		let address = match self.server.as_str() {
			"" => DEFAULT_SERVER,
			own => own,
		};
		(!address.is_empty()).then_some(address)
	}

	/// The file, in the player's folder: this game's own, beside those of the other games.
	pub fn path(user_dir: &Path) -> PathBuf {
		user_dir.join(RULESET).join("settings.txt")
	}

	/// The bot's level, by its place in `LEVELS`.
	pub fn level(&self) -> Option<usize> {
		LEVELS.iter().position(|level| level.name == self.level)
	}

	/// The settings kept at `path`, or the usual ones.
	pub fn load(path: &Path) -> Settings {
		files::read(path).map_or_else(Settings::default, |text| Settings::parse(&text))
	}

	pub fn save(&self, path: &Path) -> Result<(), String> {
		files::write(path, &self.text())
	}

	fn parse(text: &str) -> Settings {
		let mut settings = Settings::default();
		for line in text.lines() {
			let Some((name, value)) = line.split_once('=') else {
				continue;
			};
			let value = value.trim();
			let set = &mut settings;
			match name.trim() {
				"confirm" => set.confirm = on(value).unwrap_or(set.confirm),
				"fullscreen" => set.fullscreen = on(value).unwrap_or(set.fullscreen),
				"volume" => set.volume = value.parse().unwrap_or(set.volume).min(100),
				"away" => set.away_only = on(value).unwrap_or(set.away_only),
				"size" => set.size = UiSize::named(value).unwrap_or(set.size),
				"name" => set.name = plain(value, NAME_MAX),
				"server" => set.server = relay::server_address(value).unwrap_or_default(),
				"level" => set.level = value.into(),
				_ => {}
			}
		}
		settings
	}

	/// Its file.
	pub fn text(&self) -> String {
		let on = |on: bool| if on { "on" } else { "off" };
		format!(
			"confirm = {}\nfullscreen = {}\nvolume = {}\naway = {}\nsize = {}\nname = {}\nserver = {}\nlevel = {}\n",
			on(self.confirm),
			on(self.fullscreen),
			self.volume,
			on(self.away_only),
			self.size.label().to_ascii_lowercase(),
			self.name.trim(),
			self.server,
			self.level,
		)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_settings_are_read_as_they_were_written() {
		for on in [false, true] {
			let settings = Settings {
				confirm: on,
				fullscreen: on,
				volume: 35,
				away_only: !on,
				size: UiSize::Larger,
				name: "Ann = Lee".into(),
				server: "wss://games.example/x/".into(),
				level: "easy".into(),
			};
			let read = Settings::parse(&settings.text());
			assert_eq!(read, settings);
			assert_eq!(read.level(), Some(0));
		}
		assert_eq!(Settings::default().level(), None);
	}

	#[test]
	fn what_is_not_understood_is_left_out() {
		assert_eq!(Settings::parse(""), Settings::default());
		let text =
			"nothing\nnew = 3\nconfirm = maybe\nvolume = 40\nsize = huge\nserver = http://a b\n";
		let known = Settings {
			volume: 40,
			..Settings::default()
		};
		assert_eq!(Settings::parse(text), known);
	}
}
