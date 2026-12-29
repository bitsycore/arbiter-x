//! A bug report as text: what the player says, and what helps to find the bug again (who
//! they are, what the program is built from, the screen, the settings, the last lines of the
//! log, the game it is about). One JSON object, made for a person to read. A game's client
//! fills it and sends it; whoever carries it reads none of it.

use serde_json::{Value, json};

/// The form's version.
const FORM: u32 = 1;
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
	/// The game it is about, as the client keeps one (JSON).
	pub record: Option<&'a str>,
}

impl Report<'_> {
	/// The report, ready to send.
	pub fn text(&self) -> String {
		let now = crate::platform::unix_seconds();
		let about: Value = self
			.about
			.iter()
			.map(|section| {
				let facts: Value = section
					.facts
					.iter()
					.map(|(name, value)| (name.clone(), json!(value)))
					.collect::<serde_json::Map<_, _>>()
					.into();
				(section.title.clone(), facts)
			})
			.collect::<serde_json::Map<_, _>>()
			.into();
		let place: Value = self
			.place
			.iter()
			.map(|(name, value)| ((*name).to_string(), json!(value)))
			.collect::<serde_json::Map<_, _>>()
			.into();
		// A record that is no JSON is still worth reading.
		let record = self
			.record
			.map(|text| serde_json::from_str(text).unwrap_or_else(|_| json!(text)));
		let report = json!({
			"axreport": FORM,
			"date": date(now),
			"utc_offset_minutes": crate::platform::utc_offset(now) / 60,
			"game": self.game,
			"message": self.message.trim(),
			"player": { "id": self.player.0, "name": self.player.1 },
			"about": about,
			"machine": machine(),
			"place": place,
			"settings": lines(self.settings),
			"log": lines(&log()),
			"record": record,
		});
		serde_json::to_string_pretty(&report).unwrap_or_default()
	}
}

fn lines(text: &str) -> Vec<&str> {
	text.lines().collect()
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
	use crate::about::Section;

	#[test]
	fn a_report_holds_what_it_was_given() {
		let about = [Section::new("AxTable").fact("Build", "1.2.3")];
		let text = Report {
			game: "chess",
			message: " It \"stopped\".\nThen nothing. ",
			player: ("00ff", "Ann"),
			about: &about,
			place: &[("screen", "1600x900".to_string())],
			settings: "# settings\nvolume = 50\n",
			record: Some(r#"{"seed":18446744073709551615}"#),
		}
		.text();
		let said: Value = serde_json::from_str(&text).unwrap();
		assert_eq!(said["axreport"], FORM);
		assert_eq!(said["game"], "chess");
		assert_eq!(said["message"], "It \"stopped\".\nThen nothing.");
		assert_eq!(said["player"], json!({ "id": "00ff", "name": "Ann" }));
		assert_eq!(said["about"]["AxTable"]["Build"], "1.2.3");
		assert_eq!(said["place"]["screen"], "1600x900");
		assert_eq!(said["settings"][1], "volume = 50");
		// A seed keeps every digit.
		assert_eq!(said["record"]["seed"], u64::MAX);
		assert_eq!(said["date"].as_str().unwrap().len(), 19);
	}

	#[test]
	fn a_report_without_a_game_or_with_an_unreadable_one_is_still_one() {
		let none: Value = serde_json::from_str(&Report::default().text()).unwrap();
		assert!(none["record"].is_null());
		let odd = Report {
			record: Some("{half"),
			..Report::default()
		};
		let odd: Value = serde_json::from_str(&odd.text()).unwrap();
		assert_eq!(odd["record"], "{half");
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
