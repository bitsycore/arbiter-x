//! What any game's client needs and no window does: the part of a client below its screen.
//! Another one (another toolkit, a terminal, a server's side) builds on it as AxTable does.
//!
//! - [`host`], [`time`]: randomness, the date and a clock, on a computer, a phone or in a
//!   browser.
//! - [`files`], [`autosave`]: the player's files, and files written in the background.
//! - [`store`]: games kept on disk, the finished ones and those to take up again.
//! - [`series`]: a match of several games.
//! - `fetch` (feature `fetch`): images from the one host a game allows, kept once fetched.
//! - [`exported`]: a game as a file to send, and one read back as a stranger's.
//! - [`tally`]: games won of games played, over some games.
//! - [`summaries`]: what is kept of every game for the statistics of all of them.
//! - [`timeline`]: what a watched game's timeline marks.
//! - [`words`]: card names in a text.
//! - [`thinker`]: a bot that thinks beside the program.
//! - [`journal`]: a game's inputs played again.
//! - [`undo`]: a game's choices taken back, and kept to be played again.
//! - [`replay`]: a finished game watched again, both ways and by itself.
//!
//! The last four and [`series`] speak of a game of the kernel (feature `kernel`, on unless
//! turned off).
//!
//! No game is named here, and nothing is drawn.

pub mod autosave;
pub mod decks;
pub mod exported;
#[cfg(all(feature = "fetch", not(target_arch = "wasm32")))]
pub mod fetch;
pub mod files;
pub mod host;
#[cfg(feature = "kernel")]
pub mod journal;
#[cfg(feature = "kernel")]
pub mod replay;
#[cfg(feature = "kernel")]
pub mod series;
pub mod store;
pub mod summaries;
pub mod tally;
#[cfg(feature = "kernel")]
pub mod thinker;
pub mod time;
pub mod timeline;
#[cfg(feature = "kernel")]
pub mod undo;
pub mod words;

/// This library's name and version, for a page or a report that lists what a program is
/// built from.
pub const fn version_info() -> (&'static str, &'static str) {
	(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
}
