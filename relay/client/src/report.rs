//! A bug report sent to the common server, once: one connection that says which files it
//! will send, sends them one after the other when the server is ready, and ends with its answer. The server keeps
//! it as text and knows nothing of what it says (`relay/server/src/reports.rs`).

use std::time::Duration;

use crate::clock::Instant;
use crate::steady::{Event, Pipe};
use crate::{Greeting, greeting};

/// The most a report holds, in bytes (the server's `Limits::report_bytes`).
pub const REPORT_MAX: usize = 2 << 20;
/// A frame of it, in bytes: under the server's `Limits::frame_bytes`.
const PART: usize = 48 << 10;
/// How long it may take in all: a little more than the server allows.
const GIVE_UP: Duration = Duration::from_secs(90);

/// A file of a report: its name (small letters, digits and dashes, then `.txt`, `.json` or
/// `.axgame`: the server takes no other) and its text.
pub type ReportFile = (&'static str, String);

/// A report on its way.
pub(crate) struct Sending<P: Pipe> {
	pipe: Option<P>,
	/// What is to be sent, the files one after the other, until the server is ready for it.
	text: Option<String>,
	started: Instant,
}

impl<P: Pipe> Sending<P> {
	pub fn open(address: &str, files: &[ReportFile]) -> Result<Sending<P>, String> {
		let text: String = files.iter().map(|(_, text)| text.as_str()).collect();
		if text.is_empty() || text.len() > REPORT_MAX {
			return Err("the report is too large".into());
		}
		let said: Vec<_> = files
			.iter()
			.map(|(name, text)| serde_json::json!({ "name": name, "bytes": text.len() }))
			.collect();
		let ask = serde_json::json!({ "v": crate::PROTOCOL, "report": said }).to_string();
		Ok(Sending {
			pipe: Some(P::open(address, ask)?),
			text: Some(text),
			started: Instant::now(),
		})
	}

	/// Whether the server kept it, or nothing yet; nothing more once it answered.
	pub fn poll(&mut self) -> Option<Result<(), String>> {
		let pipe = self.pipe.as_ref()?;
		let answer = match pipe.poll() {
			Some(Event::Text(said)) if says(&said, "ready") => {
				for part in parts(&self.text.take()?) {
					pipe.send(part.to_string());
				}
				return None;
			}
			Some(Event::Text(said)) if self.text.is_none() && says(&said, "reported") => Ok(()),
			Some(Event::Text(said)) => Err(match greeting(&said) {
				// A server from before there were reports cannot read the request.
				Some(Greeting::Error(_)) if said.contains("unreadable request") => {
					"this server takes no bug reports".into()
				}
				Some(Greeting::Error(why)) => why,
				_ => "this address did not answer as a game server".into(),
			}),
			Some(Event::Closed(why)) if why.is_empty() => Err("the server did not answer".into()),
			Some(Event::Closed(why)) => Err(why),
			None if self.started.elapsed() > GIVE_UP => Err("the server did not answer".into()),
			None => return None,
		};
		self.pipe = None;
		Some(answer)
	}
}

/// Whether the server's frame is `{"WORD":true}`.
fn says(text: &str, word: &str) -> bool {
	serde_json::from_str::<serde_json::Value>(text)
		.is_ok_and(|said| said.get(word).and_then(serde_json::Value::as_bool) == Some(true))
}

/// `text` in parts of `PART` bytes at most, none cut inside a letter.
fn parts(text: &str) -> impl Iterator<Item = &str> {
	let mut rest = text;
	std::iter::from_fn(move || {
		let (part, after) = rest.split_at(rest.floor_char_boundary(PART));
		rest = after;
		(!part.is_empty()).then_some(part)
	})
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
	use super::*;

	fn sent(address: &str, text: &str) -> Result<(), String> {
		let mut report = crate::Report::send(address, &[("message.txt", text.to_string())])?;
		let started = Instant::now();
		loop {
			if let Some(answer) = report.poll() {
				assert!(report.poll().is_none(), "one answer");
				return answer;
			}
			assert!(started.elapsed() < Duration::from_secs(10), "no answer");
			std::thread::sleep(Duration::from_millis(5));
		}
	}

	#[test]
	fn a_report_is_cut_between_letters() {
		let text = "é日a".repeat(20_000);
		assert!(parts(&text).all(|part| !part.is_empty() && part.len() <= PART));
		assert_eq!(parts(&text).collect::<String>(), text);
		assert_eq!(parts("").count(), 0);
	}

	#[test]
	fn a_report_reaches_the_servers_folder() {
		let folder =
			std::env::temp_dir().join(format!("ax-relay-client-{}-reports", std::process::id()));
		let _ = std::fs::remove_dir_all(&folder);
		let address = crate::test_server_with(arbiter_x_relay_server::Limits {
			reports: Some(folder.clone()),
			reports_each: 2,
			..Default::default()
		});
		assert_eq!(sent(&address, "short"), Ok(()));
		// The largest there is.
		assert_eq!(sent(&address, &"é".repeat(REPORT_MAX / 2)), Ok(()));
		assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2);
		assert_eq!(
			sent(&address, "a third"),
			Err("too many reports: try again later".into())
		);
		assert!(sent(&address, &"a".repeat(REPORT_MAX + 1)).is_err());
		assert!(sent(&address, "").is_err());
		std::fs::remove_dir_all(&folder).unwrap();
	}

	#[test]
	fn a_server_without_a_folder_says_so() {
		assert_eq!(
			sent(&crate::test_server(), "text"),
			Err("this server takes no bug reports".into())
		);
	}
}
