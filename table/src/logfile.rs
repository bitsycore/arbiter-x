//! The client's log file, `AxTable.log` in the player's folder (beside `settings.cfg`): every
//! `note` line, errors and panics, each with its time, so a build without a console (Windows'
//! windowed program, the macOS app opened from the Finder, a phone) still leaves a trace. It is
//! capped: past `CAP` bytes it becomes `AxTable.log.1` (the one before is dropped) and a new
//! file starts. A fatal error also shows in a system message box when nobody watches a terminal.

use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The log's file name, in the player's folder.
pub const FILE: &str = "AxTable.log";

/// The most bytes a log file holds before it is rotated.
const CAP: u64 = 512 << 10;

/// The open log: its path, its file and how many bytes it holds.
struct Log {
	path: PathBuf,
	file: std::fs::File,
	size: u64,
}

impl Log {
	/// Opens (appending) the log at `path`, rotated first when it is full.
	fn open(path: PathBuf) -> Option<Log> {
		let size = std::fs::metadata(&path).map_or(0, |meta| meta.len());
		// A full log that cannot be put aside (its `.1` held by another program) is begun
		// again in place.
		let full = size >= CAP && {
			rotate(&path);
			path.exists()
		};
		let file = std::fs::OpenOptions::new()
			.create(true)
			.append(!full)
			.write(true)
			.truncate(full)
			.open(&path)
			.ok()?;
		Some(Log {
			path,
			file,
			size: if size >= CAP { 0 } else { size },
		})
	}
}

/// The log once `open` found the player's folder (none before, nor in tests).
static LOG: Mutex<Option<Log>> = Mutex::new(None);

/// Keeps the full log as `FILE.1`, replacing the one before.
fn rotate(path: &Path) {
	let mut old = path.as_os_str().to_owned();
	old.push(".1");
	let _ = std::fs::rename(path, PathBuf::from(old));
}

/// Starts logging into `dir` (the player's folder), with a first line naming the build.
pub fn open(dir: &Path) {
	let _ = std::fs::create_dir_all(dir);
	if let Ok(mut log) = LOG.lock() {
		*log = Log::open(dir.join(FILE));
	}
	append(&format!(
		"== AxTable {} started",
		option_env!("AX_BUILD").unwrap_or(env!("CARGO_PKG_VERSION"))
	));
}

/// Whether a log file is open.
pub fn is_open() -> bool {
	LOG.lock().is_ok_and(|log| log.is_some())
}

/// The end of the open log, whole lines, `most` bytes at most (none open: nothing).
pub fn tail(most: usize) -> String {
	let Ok(guard) = LOG.lock() else {
		return String::new();
	};
	let Some(log) = guard.as_ref() else {
		return String::new();
	};
	std::fs::read(&log.path).map_or_else(|_| String::new(), |bytes| last_lines(&bytes, most))
}

/// The last whole lines of `bytes` that fit in `most`.
fn last_lines(bytes: &[u8], most: usize) -> String {
	let from = bytes.len().saturating_sub(most);
	let start = match from {
		0 => 0,
		// The line cut there is left out.
		_ => bytes[from - 1..]
			.iter()
			.position(|byte| *byte == b'\n')
			.map_or(bytes.len(), |end| from + end),
	};
	String::from_utf8_lossy(&bytes[start..]).into_owned()
}

/// Adds a line with its time (UTC), rotating the file once it passes `CAP`.
pub fn append(line: &str) {
	let Ok(mut guard) = LOG.lock() else {
		return;
	};
	let Some(log) = guard.as_mut() else {
		return;
	};
	let text = format!("{} {line}\n", stamp(crate::platform::unix_seconds()));
	if log.size + text.len() as u64 > CAP {
		rotate(&log.path);
		match Log::open(log.path.clone()) {
			Some(fresh) => *log = fresh,
			None => {
				*guard = None;
				return;
			}
		}
	}
	if log.file.write_all(text.as_bytes()).is_ok() {
		log.size += text.len() as u64;
	}
}

/// "2026-12-17 09:41:05" for `seconds` since 1970 (UTC).
fn stamp(seconds: u64) -> String {
	let (days, rest) = (seconds / 86_400, seconds % 86_400);
	let (year, month, day) = crate::platform::civil_from_days(days as i64);
	format!(
		"{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}",
		rest / 3600,
		rest % 3600 / 60,
		rest % 60
	)
}

/// Whether a person may be reading stderr (a terminal): else errors also go to a message box.
fn watched() -> bool {
	std::io::stderr().is_terminal()
}

/// A fatal error: logged, on stderr, and in a message box when no terminal shows stderr.
pub fn fatal(error: &str) {
	crate::note(&format!("error: {error}"));
	if !watched() {
		show_box(&format!("AxTable stopped:\n\n{error}"));
	}
}

/// A system message box (the window, if any, may be gone; SDL makes its own).
fn show_box(text: &str) {
	let _ = sdl3::messagebox::show_simple_message_box(
		sdl3::messagebox::MessageBoxFlag::ERROR,
		"AxTable",
		text,
		None,
	);
}

/// Logs panics (and shows a message box for one on the main thread when no terminal shows
/// stderr), then hands them to the usual hook.
pub fn catch_panics() {
	let usual = std::panic::take_hook();
	std::panic::set_hook(Box::new(move |info| {
		append(&format!("panic: {info}"));
		if !watched() && std::thread::current().name() == Some("main") {
			show_box(&format!("AxTable stopped on an error:\n\n{info}"));
		}
		usual(info);
	}));
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn times_read_as_dates() {
		assert_eq!(stamp(0), "1970-01-01 00:00:00");
		assert_eq!(stamp(1_797_241_265), "2026-12-14 09:41:05");
	}

	#[test]
	fn the_logs_end_is_whole_lines() {
		let log = b"one\ntwo\nthree\n";
		assert_eq!(last_lines(log, 100), "one\ntwo\nthree\n");
		assert_eq!(last_lines(log, 14), "one\ntwo\nthree\n");
		assert_eq!(last_lines(log, 10), "two\nthree\n");
		assert_eq!(last_lines(log, 9), "three\n");
		assert_eq!(last_lines(log, 2), "");
		assert_eq!(last_lines(b"", 5), "");
	}

	/// A full log is kept once as `.1` and a new one starts.
	#[test]
	fn a_full_log_rotates() {
		let dir = std::env::temp_dir().join(format!("axtable-log-{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&dir);
		std::fs::create_dir_all(&dir).unwrap();
		let path = dir.join(FILE);
		std::fs::write(&path, vec![b'x'; CAP as usize]).unwrap();
		let log = Log::open(path.clone()).unwrap();
		assert_eq!(log.size, 0, "a full log starts again");
		assert_eq!(
			std::fs::metadata(dir.join(format!("{FILE}.1")))
				.unwrap()
				.len(),
			CAP
		);
		let _ = std::fs::remove_dir_all(&dir);
	}
}
