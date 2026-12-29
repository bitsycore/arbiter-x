//! A bug report as files of text: what the player says (`message.txt`), what helps to find
//! the bug again (`info.txt`: who they are, what the program is built from, the screen, the
//! settings, the last lines of the log), and the game it is about as the client exports one
//! (`game.axgame`), which opens in the game as it is. A game's client fills it and sends it;
//! whoever carries it reads none of it.

use crate::about::Section;

/// How much of the log's end goes with a report, in bytes.
#[cfg(not(target_arch = "wasm32"))]
const LOG_TAIL: usize = 16 << 10;

/// What a game's client knows of a report.
#[derive(Debug, Clone, Default)]
pub struct Report<'a> {
	/// The game's id (`Game::id`).
	pub game: &'a str,
	/// What the player says happened.
	pub message: &'a str,
	/// Who they are: a tag that is always theirs and gives nothing away, and their name.
	pub player: (&'a str, &'a str),
	/// The About page's facts (`about::sections`, then the game's).
	pub about: &'a [crate::about::Section],
	/// Where the player was: a name and its value each.
	pub place: &'a [(&'a str, String)],
	/// The settings, as their file holds them.
	pub settings: &'a str,
	/// The game it is about, as the client exports one.
	pub record: Option<String>,
}

impl Report<'_> {
	/// The report's files, ready to send: their names and texts.
	pub fn files(self) -> Vec<(&'static str, String)> {
		let mut files = vec![
			("message.txt", format!("{}\n", self.message.trim())),
			("info.txt", self.info()),
		];
		if let Some(record) = self.record {
			files.push(("game.axgame", record));
		}
		// A server refuses a file with anything in it that is no text.
		for (_, text) in &mut files {
			text.retain(|letter| matches!(letter, '\n' | '\t') || !letter.is_control());
		}
		files
	}

	/// Everything but the player's words and the game, for a person to read.
	fn info(&self) -> String {
		let now = crate::platform::unix_seconds();
		let report = Section::new("Report")
			.fact("Date", format!("{} UTC", date(now)))
			.fact("Clock", offset(crate::platform::utc_offset(now)))
			.fact("Game", self.game)
			.fact("Player", self.player.1)
			.fact("Player id", self.player.0)
			.fact("Machine", machine());
		let mut place = Section::new("Place");
		for (name, value) in self.place {
			place = place.fact(name, value.as_str());
		}
		let mut sections = vec![report, place];
		sections.extend_from_slice(self.about);
		let mut text = crate::about::report(&sections);
		for (title, lines) in [("Settings", self.settings), ("Log", &log())] {
			text.push_str(&format!("\n{title}\n"));
			for line in lines.lines() {
				text.push_str(&format!("  {line}\n"));
			}
		}
		text
	}
}

/// `2026-12-29 14:15:03` (UTC).
fn date(seconds: u64) -> String {
	let (year, month, day) = crate::platform::civil_from_days((seconds / 86_400) as i64);
	let second = seconds % 86_400;
	format!(
		"{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}",
		second / 3600,
		second / 60 % 60,
		second % 60
	)
}

/// `UTC+05:30`: how far the player's clock is from UTC.
fn offset(seconds: i64) -> String {
	let sign = if seconds < 0 { '-' } else { '+' };
	let minutes = seconds.abs() / 60;
	format!("UTC{sign}{:02}:{:02}", minutes / 60, minutes % 60)
}

/// What the machine says of itself: the browser's name for itself on the web, else its cores.
fn machine() -> String {
	#[cfg(target_arch = "wasm32")]
	{
		web_sys::window()
			.and_then(|window| window.navigator().user_agent().ok())
			.unwrap_or_default()
	}
	#[cfg(not(target_arch = "wasm32"))]
	{
		let cores = std::thread::available_parallelism().map_or(0, std::num::NonZero::get);
		format!("{cores} threads")
	}
}

/// The log's end, without the name of the player's own folder (often their name).
#[cfg(not(target_arch = "wasm32"))]
fn log() -> String {
	let homes: Vec<String> = ["USERPROFILE", "HOME"]
		.into_iter()
		.filter_map(|name| std::env::var(name).ok())
		.collect();
	without_home(crate::logfile::tail(LOG_TAIL), &homes)
}

#[cfg(target_arch = "wasm32")]
fn log() -> String {
	String::new()
}

/// `text` with each of `homes` as `~`, however a path was written in it (as it is, with its
/// `\` doubled, or with `/`).
#[cfg(not(target_arch = "wasm32"))]
fn without_home(mut text: String, homes: &[String]) -> String {
	for home in homes {
		let home = home.trim_end_matches(['/', '\\']);
		if home.is_empty() {
			continue;
		}
		for written in [
			home.to_string(),
			home.replace('\\', "\\\\"),
			home.replace('\\', "/"),
		] {
			text = text.replace(&written, "~");
		}
	}
	text
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
	use super::*;

	#[test]
	fn a_report_is_the_words_the_facts_and_the_game() {
		let about = [Section::new("AxTable").fact("Build", "1.2.3")];
		let report = Report {
			game: "chess",
			message: " It \"stopped\".\r\nThen\0 nothing. ",
			player: ("00ff", "Ann"),
			about: &about,
			place: &[("Window", "1600x900".to_string())],
			settings: "# settings\nvolume = 50\n",
			record: Some(r#"{"seed":1}"#.to_string()),
		};
		let files = report.clone().files();
		let names: Vec<&str> = files.iter().map(|(name, _)| *name).collect();
		assert_eq!(names, ["message.txt", "info.txt", "game.axgame"]);
		assert_eq!(files[0].1, "It \"stopped\".\nThen nothing.\n");
		for line in [
			"\n  Game: chess\n",
			"\n  Player: Ann\n",
			"\n  Player id: 00ff\n",
			"\n  Window: 1600x900\n",
			"\nAxTable\n  Build: 1.2.3\n",
			"\nSettings\n  # settings\n  volume = 50\n",
			"\nLog\n",
		] {
			assert!(files[1].1.contains(line), "{line:?} in {}", files[1].1);
		}
		// The game as it was given: what the game's Import reads.
		assert_eq!(files[2].1, r#"{"seed":1}"#);
		let none = Report {
			record: None,
			..report
		};
		assert_eq!(none.files().len(), 2);
	}

	#[test]
	fn a_clock_is_told_from_utc() {
		assert_eq!(offset(0), "UTC+00:00");
		assert_eq!(offset(19_800), "UTC+05:30");
		assert_eq!(offset(-12_600), "UTC-03:30");
	}

	#[test]
	fn the_players_folder_is_not_named() {
		let homes = [
			r"C:\Users\Ann".to_string(),
			"/home/ann/".to_string(),
			String::new(),
		];
		let text = r#"C:\Users\Ann\a "C:\\Users\\Ann\\b" C:/Users/Ann/c /home/ann/d"#;
		assert_eq!(
			without_home(text.to_string(), &homes),
			r#"~\a "~\\b" ~/c ~/d"#
		);
	}
}
