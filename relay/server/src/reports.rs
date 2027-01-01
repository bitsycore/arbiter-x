//! What players report: a few files of text a client sends, kept zipped in a folder of the server's
//! (`Limits::reports`; without one, every report is refused).
//!
//! The server knows it as "bug report data" and never what is in it: it is not parsed. What
//! is kept is text and nothing else (`clean`), in a zip the server makes, under a name the
//! server makes. The files in it have the names the client gave, only if they are plain ones
//! (`is_file_name`): never a path, never a kind of file that a click would run. No address
//! is kept with it.

use std::fs::{File, OpenOptions};
use std::io::{Error, ErrorKind, Write};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use tokio::sync::Semaphore;
use tokio::time::{Instant, timeout_at};
use tokio_tungstenite::tungstenite::Message;

use crate::{Allowance, Limits, Shared, Socket, answer_and_close, is_unseen, refuse};

/// The frames one report may come in: far more than a client needs, too few to be a flood.
const FRAMES: usize = 256;

/// The files of one report, and the letters of a file's name before its ending.
const FILES: usize = 8;
const NAME: usize = 32;

/// The endings a file's name may have: text, and a game a client exported (text too).
const ENDINGS: [&str; 3] = ["txt", "json", "axgame"];

/// A file of a report, as a client says it before it sends them all.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Announced {
	name: String,
	bytes: usize,
}

/// Whether `files` may be a report's: a few, each with something in it and a plain name of
/// its own.
pub(crate) fn well_said(files: &[Announced]) -> bool {
	(1..=FILES).contains(&files.len())
		&& files.iter().enumerate().all(|(at, file)| {
			file.bytes > 0
				&& is_file_name(&file.name)
				&& files[..at].iter().all(|other| other.name != file.name)
		})
}

/// The bytes of all of `files`.
pub(crate) fn total(files: &[Announced]) -> usize {
	files
		.iter()
		.fold(0, |total, file| total.saturating_add(file.bytes))
}

/// Whether `name` may be a file's in a zip: small letters, digits and dashes, then one of
/// `ENDINGS`. No path can be written with those; the names Windows keeps for its devices are
/// refused too.
fn is_file_name(name: &str) -> bool {
	let Some((stem, ending)) = name.split_once('.') else {
		return false;
	};
	let device = matches!(stem, "con" | "prn" | "aux" | "nul")
		|| ["com", "lpt"].iter().any(|port| {
			stem.strip_prefix(port).is_some_and(|number| {
				number.len() == 1 && number.bytes().all(|byte| byte.is_ascii_digit())
			})
		});
	(1..=NAME).contains(&stem.len())
		&& stem
			.bytes()
			.all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-'))
		&& !device
		&& ENDINGS.contains(&ending)
}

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

/// Takes a report of these files (`well_said`) from a client that asked to send one, and
/// answers it. They come one after the other, as one text.
pub(crate) async fn receive(shared: &Arc<Shared>, socket: &mut Socket, files: Vec<Announced>) {
	let limits = &shared.limits;
	let bytes = total(&files);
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
	let mut pings = Allowance::new(limits);
	while text.len() < bytes {
		let frame = match timeout_at(by, socket.next()).await {
			Ok(Some(Ok(Message::Text(frame)))) => frame,
			Ok(Some(Ok(Message::Ping(_) | Message::Pong(_)))) if pings.take() => continue,
			Ok(Some(Ok(Message::Binary(_)))) => {
				return refuse(socket, "a report is text only").await;
			}
			Err(_) => return refuse(socket, "the report took too long").await,
			// Closed, cut, a flood of pings, or a frame that is no text or too large: nothing
			// is kept.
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
			keep(&shared.limits, &split(&text, files)?)
		})
		.await
	};
	match kept {
		Ok(Ok(())) => answer_and_close(socket, r#"{"reported":true}"#.to_owned()).await,
		Ok(Err(error)) if error.kind() == ErrorKind::InvalidData => {
			refuse(socket, "unreadable report").await;
		}
		Ok(Err(error)) if error.kind() == ErrorKind::InvalidInput => {
			refuse(socket, "a report is text only").await;
		}
		Ok(Err(error)) if error.kind() == ErrorKind::StorageFull => {
			refuse(socket, "the server can keep no more reports").await;
		}
		_ => refuse(socket, "the server could not keep the report").await,
	}
}

/// Each file's name and its cleaned text, cut from the whole. Unreadable (`InvalidData`): a
/// cut inside a letter, a file with nothing left in it. No text (`InvalidInput`): `is_text`.
fn split(text: &str, files: Vec<Announced>) -> std::io::Result<Vec<(String, String)>> {
	let mut rest = text;
	files
		.into_iter()
		.map(|file| {
			let (part, after) = rest
				.split_at_checked(file.bytes)
				.ok_or(ErrorKind::InvalidData)?;
			rest = after;
			if !is_text(part) {
				return Err(ErrorKind::InvalidInput.into());
			}
			let part = clean(part);
			if part.trim().is_empty() {
				return Err(ErrorKind::InvalidData.into());
			}
			Ok((file.name, part))
		})
		.collect()
}

/// Whether a file is text (what came is UTF-8 already): no control character but the end of a
/// line and the tab. A program, an archive or a picture holds others from its first bytes,
/// and so does what drives a terminal.
fn is_text(text: &str) -> bool {
	!text
		.chars()
		.any(|letter| letter.is_control() && !matches!(letter, '\n' | '\r' | '\t'))
}

/// A file's text with only what is read in it: its lines end the one way, and no mark hides
/// or turns what is around it.
fn clean(text: &str) -> String {
	text.chars()
		.filter(|&letter| matches!(letter, '\n' | '\t') || !is_unseen(letter))
		.collect()
}

/// Writes a report in the folder, if the folder has room for it. Written under another name
/// first: whoever reads the folder never finds half a zip.
fn keep(limits: &Limits, inside: &[(String, String)]) -> std::io::Result<()> {
	let folder = limits.reports.as_deref().ok_or(ErrorKind::NotFound)?;
	let (files, held) = held(folder)?;
	// Counted as it comes: its zip is smaller, or larger by a few bytes.
	let bytes: u64 = inside.iter().map(|(_, text)| text.len() as u64).sum();
	if files >= limits.reports_files || held + bytes > limits.reports_bytes {
		return Err(ErrorKind::StorageFull.into());
	}
	let name = new_name()?;
	let part = folder.join(format!("{name}.part"));
	let written = write_zip(&part, inside)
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

fn write_zip(path: &Path, inside: &[(String, String)]) -> std::io::Result<()> {
	let file: File = OpenOptions::new().write(true).create_new(true).open(path)?;
	let mut zip = zip::ZipWriter::new(file);
	let options = zip::write::SimpleFileOptions::default()
		.compression_method(zip::CompressionMethod::Deflated);
	for (name, text) in inside {
		zip.start_file(name.as_str(), options)
			.map_err(Error::other)?;
		zip.write_all(text.as_bytes())?;
	}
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
		assert_eq!(clean("a\r\nb"), "a\nb");
		assert_eq!(clean("x\u{202E}y\u{200B}z\u{FEFF}\u{2066}"), "xyz");
	}

	#[test]
	fn what_is_no_text_is_told() {
		assert!(is_text("two\r\nlines\tand é, 日本 🎴 {\"a\":[1]}"));
		for bad in [
			"a\0",
			"\u{1b}[31m",
			"\u{9b}2J",
			"\u{7f}",
			"\u{8}",
			"PK\u{3}\u{4}",
		] {
			assert!(!is_text(bad), "{bad:?}");
		}
	}

	#[test]
	fn a_file_of_a_report_has_a_plain_name() {
		for good in [
			"message.txt",
			"info.txt",
			"game.axgame",
			"a-1.json",
			"comm.txt",
		] {
			assert!(is_file_name(good), "{good}");
		}
		let long = format!("{}.txt", "a".repeat(33));
		for bad in [
			"",
			"message",
			".txt",
			"message.",
			"../message.txt",
			"a/b.txt",
			"a\\b.txt",
			"c:a.txt",
			"a.b.txt",
			"a.txt.exe",
			"run.bat",
			"run.sh",
			"page.html",
			"Message.txt",
			"a b.txt",
			"é.txt",
			"a\0.txt",
			"nul.txt",
			"com1.txt",
			"lpt9.json",
			&long,
		] {
			assert!(!is_file_name(bad), "{bad}");
		}
	}

	#[test]
	fn a_report_is_named_by_its_time() {
		assert_eq!(stamp(0), "19700101-000000");
		assert_eq!(stamp(951_782_399), "20000228-235959");
		assert_eq!(stamp(951_782_400), "20000229-000000");
		assert_eq!(stamp(1_798_553_703), "20261229-141503");
	}
}
