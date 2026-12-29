//! What players report: some text a client sends, kept zipped in a folder of the server's
//! (`Limits::reports`; without one, every report is refused).
//!
//! The server knows it as "bug report data" and never what is in it: it is not parsed. What
//! is kept is text and nothing else (`clean`), in a zip the server makes, under a name the
//! server makes: no word of a client is ever part of a path. No address is kept with it.

use std::fs::{File, OpenOptions};
use std::io::{Error, ErrorKind, Write};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use futures_util::{SinkExt, StreamExt};
use tokio::sync::Semaphore;
use tokio::time::{Instant, timeout_at};
use tokio_tungstenite::tungstenite::Message;

use crate::{Limits, Shared, Socket, answer_and_close, is_unseen, refuse};

/// The frames one report may come in: far more than a client needs, too few to be a flood.
const FRAMES: usize = 256;

/// The one file of a report's zip.
const INSIDE: &str = "report.txt";

/// What the reports of a server share.
pub(crate) struct Reports {
	/// The reports received at once.
	places: Semaphore,
	/// Held while one is written, so that two never pass the folder's limits together.
	writing: Mutex<()>,
}

impl Reports {
	pub(crate) fn new(limits: &Limits) -> Reports {
		Reports {
			places: Semaphore::new(limits.reports_at_once),
			writing: Mutex::new(()),
		}
	}
}

/// Takes a report of `bytes` bytes from a client that asked to send one, and answers it.
pub(crate) async fn receive(shared: &Arc<Shared>, socket: &mut Socket, bytes: usize) {
	let limits = &shared.limits;
	let Ok(_place) = shared.reports.places.try_acquire() else {
		return refuse(socket, "the server is busy: try again in a minute").await;
	};
	let by = Instant::now() + limits.report_time;
	let ready = Message::text(r#"{"ready":true}"#);
	if !matches!(timeout_at(by, socket.send(ready)).await, Ok(Ok(()))) {
		return;
	}
	let mut text = String::new();
	let mut frames = 0;
	while text.len() < bytes {
		let frame = match timeout_at(by, socket.next()).await {
			Ok(Some(Ok(Message::Text(frame)))) => frame,
			Ok(Some(Ok(Message::Ping(_) | Message::Pong(_)))) => continue,
			Ok(Some(Ok(Message::Binary(_)))) => {
				return refuse(socket, "a report is text only").await;
			}
			Err(_) => return refuse(socket, "the report took too long").await,
			// Closed, cut, or a frame that is no text or too large: nothing is kept.
			_ => return,
		};
		frames += 1;
		if frame.is_empty() || frames > FRAMES || text.len() + frame.len() > bytes {
			return refuse(socket, "unreadable report").await;
		}
		text.push_str(frame.as_str());
	}
	let kept = {
		let shared = shared.clone();
		tokio::task::spawn_blocking(move || {
			let _writing = shared
				.reports
				.writing
				.lock()
				.unwrap_or_else(PoisonError::into_inner);
			keep(&shared.limits, &clean(&text))
		})
		.await
	};
	match kept {
		Ok(Ok(())) => answer_and_close(socket, r#"{"reported":true}"#.to_owned()).await,
		Ok(Err(error)) if error.kind() == ErrorKind::InvalidData => {
			refuse(socket, "unreadable report").await;
		}
		Ok(Err(error)) if error.kind() == ErrorKind::StorageFull => {
			refuse(socket, "the server can keep no more reports").await;
		}
		_ => refuse(socket, "the server could not keep the report").await,
	}
}

/// The text of a report with only what can be read in it: no control character but the end
/// of a line and the tab (none that drives a terminal), no mark that hides or turns text.
fn clean(text: &str) -> String {
	text.chars()
		.filter(|&letter| matches!(letter, '\n' | '\t') || !is_unseen(letter))
		.collect()
}

/// Writes a report in the folder, if the folder has room for it. Written under another name
/// first: whoever reads the folder never finds half a zip.
fn keep(limits: &Limits, text: &str) -> std::io::Result<()> {
	if text.trim().is_empty() {
		return Err(ErrorKind::InvalidData.into());
	}
	let folder = limits.reports.as_deref().ok_or(ErrorKind::NotFound)?;
	let (files, held) = held(folder)?;
	// Counted as it comes: its zip is smaller, or larger by a few bytes.
	if files >= limits.reports_files || held + text.len() as u64 > limits.reports_bytes {
		return Err(ErrorKind::StorageFull.into());
	}
	let name = new_name()?;
	let part = folder.join(format!("{name}.part"));
	let written = write_zip(&part, text)
		.and_then(|()| std::fs::rename(&part, folder.join(format!("{name}.zip"))));
	if written.is_err() {
		let _ = std::fs::remove_file(&part);
	}
	written
}

/// How many files the folder holds, and their bytes.
fn held(folder: &Path) -> std::io::Result<(usize, u64)> {
	let (mut files, mut bytes) = (0, 0);
	for entry in std::fs::read_dir(folder)? {
		files += 1;
		// One taken away meanwhile holds nothing.
		bytes += entry?.metadata().map_or(0, |data| data.len());
	}
	Ok((files, bytes))
}

fn write_zip(path: &Path, text: &str) -> std::io::Result<()> {
	let file: File = OpenOptions::new().write(true).create_new(true).open(path)?;
	let mut zip = zip::ZipWriter::new(file);
	let options = zip::write::SimpleFileOptions::default()
		.compression_method(zip::CompressionMethod::Deflated);
	zip.start_file(INSIDE, options).map_err(Error::other)?;
	zip.write_all(text.as_bytes())?;
	zip.finish().map_err(Error::other)?.sync_all()
}

/// A new report's name: when it came (UTC), then eight random hex digits.
fn new_name() -> std::io::Result<String> {
	let mut drawn = [0u8; 4];
	getrandom::fill(&mut drawn).map_err(|_| ErrorKind::Other)?;
	let seconds = SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map_or(0, |since| since.as_secs());
	Ok(format!(
		"report-{}-{:08x}",
		stamp(seconds),
		u32::from_be_bytes(drawn)
	))
}

/// `20261229-141503`: a moment in seconds since 1970, in UTC.
fn stamp(seconds: u64) -> String {
	let (days, second) = (seconds / 86_400, seconds % 86_400);
	// Days counted from March 1st of year 0, in eras of 400 years: a leap day ends its year.
	let days = days + 719_468;
	let (era, day) = (days / 146_097, days % 146_097);
	let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
	let day = day - (365 * year + year / 4 - year / 100);
	let month = (5 * day + 2) / 153;
	let date = day - (153 * month + 2) / 5 + 1;
	let (month, turned) = if month < 10 {
		(month + 3, 0)
	} else {
		(month - 9, 1)
	};
	let year = year + era * 400 + turned;
	format!(
		"{year:04}{month:02}{date:02}-{:02}{:02}{:02}",
		second / 3_600,
		second / 60 % 60,
		second % 60
	)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_report_is_text_only_once_cleaned() {
		assert_eq!(
			clean("two\nlines\tand é, 日本 🎴"),
			"two\nlines\tand é, 日本 🎴"
		);
		assert_eq!(clean("a\u{0}b\u{1b}[31mc\r\nd\u{9b}e\u{7f}"), "ab[31mc\nde");
		assert_eq!(clean("x\u{202E}y\u{200B}z\u{FEFF}\u{2066}"), "xyz");
	}

	#[test]
	fn a_report_is_named_by_its_time() {
		assert_eq!(stamp(0), "19700101-000000");
		assert_eq!(stamp(951_782_399), "20000228-235959");
		assert_eq!(stamp(951_782_400), "20000229-000000");
		assert_eq!(stamp(1_798_553_703), "20261229-141503");
	}
}
