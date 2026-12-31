//! The table a computer's program opens: its packs and its command line.

use std::path::{Path, PathBuf};

use arbiter_x_play_lantern::{Library, Session, Start};
use arbiter_x_table::shot::Shot;
use arbiter_x_table::user_dir;

use super::{LEVEL, noted, shipped};
use crate::pages::Page;
use crate::table::Table;

/// The command line:
/// `[SEED] [--pack PATH] [--level N] [--page menu|play|cards|history|statistics|settings|about|report]
/// [--after N]`.
/// Levels are counted from 0. A screenshot (`arbiter_x_table::shot`) shows a page, or with
/// `--after` the table after that many answers.
pub(super) struct Line {
	pub table: Table,
	pub after: Option<usize>,
}

/// Reads the line, without its screenshot's options (`shot`).
pub(super) fn read(args: Vec<String>, shot: Option<&Shot>) -> Result<Line, String> {
	// A screenshot is the same for everyone: it reads none of the player's files.
	let user_dir = shot.is_none().then(user_dir).flatten();
	read_for(args, user_dir.as_deref())
}

/// Reads the line for the player whose files are in `user_dir`: what it says comes before what
/// they chose last.
fn read_for(args: Vec<String>, user_dir: Option<&Path>) -> Result<Line, String> {
	let (mut pack, mut after, mut level) = (None, None, None);
	let (mut page, mut seed) = (Page::default(), arbiter_x_table::platform::entropy());
	let mut rest = args.into_iter();
	while let Some(arg) = rest.next() {
		if let Ok(asked) = arg.parse() {
			seed = asked;
			continue;
		}
		let value = rest.next().ok_or_else(|| format!("{arg}: a value"))?;
		let wrong = || format!("{arg} {value}: not understood");
		match arg.as_str() {
			"--pack" => pack = Some(PathBuf::from(&value)),
			"--level" => {
				let asked = value.parse().ok();
				let known = asked.filter(|level| *level < Session::levels().len());
				level = Some(known.ok_or_else(wrong)?);
			}
			"--page" => page = Page::named(&value).ok_or_else(wrong)?,
			"--after" => after = Some(value.parse().map_err(|_| wrong())?),
			_ => return Err(format!("unknown argument `{arg}`")),
		}
	}
	// The pack asked for alone, or the ones shipped with those the player installed.
	let library = match pack {
		Some(path) => Library::read(&path)?,
		None => Library::open(&shipped(), user_dir)?,
	};
	let start = Start {
		level: level.unwrap_or(LEVEL),
		seed,
	};
	let mut table = Table::new(noted(library), start);
	if let Some(dir) = user_dir {
		table.keeps(dir);
		table.start.level = level.unwrap_or(table.start.level);
	}
	table.page = page;
	Ok(Line { table, after })
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::table::Button;

	fn line(words: &str, folder: Option<&Path>) -> Result<Line, String> {
		let pack = concat!(env!("CARGO_MANIFEST_DIR"), "/../data/packs");
		let words = words.split_whitespace().chain(["--pack", pack]);
		read_for(words.map(String::from).collect(), folder)
	}

	/// What the player chose last is there again, unless the line says otherwise.
	#[test]
	fn the_line_comes_before_what_was_chosen_last() {
		let name = format!("ax-lantern-line-{}", std::process::id());
		let folder = std::env::temp_dir().join(name);
		let open = |words: &str| line(words, Some(&folder)).expect("a line").table;
		let mut table = open("");
		assert_eq!(table.start.level, LEVEL);
		table.act(Button::Level(1));
		drop(table);
		assert_eq!(open("").start.level, 1);
		assert_eq!(open("--level 0").start.level, 0);
		std::fs::remove_dir_all(&folder).expect("the test's own folder");
	}

	#[test]
	fn the_line_names_the_level_the_page_and_the_seed() {
		let read = line("21 --level 1 --page about --after 8", None).expect("a line");
		let start = read.table.start;
		assert_eq!((start.seed, start.level), (21, 1));
		assert_eq!((read.after, read.table.page), (Some(8), Page::About));
		for wrong in ["--decks 0,1", "--level", "--level 99", "--page x"] {
			assert!(line(wrong, None).is_err(), "{wrong}");
		}
	}
}
