//! A program that only looks (a screenshot from the command line) changes none of the
//! player's files. Alone in its process: the setting holds for all of it.

use arbiter_x_table::platform::files;

// A program that links the shell says which games it holds: none.
arbiter_x_table::games!();

#[test]
fn a_read_only_program_changes_no_file() {
	let dir = std::env::temp_dir().join(format!("axtable-read-only-{}", std::process::id()));
	let (kept, new) = (dir.join("kept.json"), dir.join("new.json"));
	files::write(&kept, "yours").unwrap();
	files::read_only();
	files::write(&kept, "other").unwrap();
	files::write(&new, "new").unwrap();
	files::remove(&kept).unwrap();
	assert_eq!(files::read(&kept).as_deref(), Some("yours"));
	assert!(!new.exists());
	std::fs::remove_dir_all(&dir).unwrap();
}
