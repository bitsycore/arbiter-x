//! Lantern Duel in AxTable: its pages (`pages`), then its table (`table`). The game itself,
//! its bot and the words are in `arbiter-x-play-lantern`: what is here only draws and reads
//! the pointer. The example of a game's client, on the parts every game shares.

#![forbid(unsafe_code)]

mod card;
mod client;
mod emblem;
mod entry;
mod fields;
mod hearth;
mod history;
mod kept;
mod layout;
mod look;
mod moments;
mod online;
mod pages;
mod paint;
mod panels;
mod pointer;
mod report;
mod setup;
mod table;
#[cfg(test)]
mod tests;
mod theme;

pub use entry::ENTRY;

// The tests link no program: they hold this game.
#[cfg(test)]
arbiter_x_table::games!(ENTRY);

/// This library's name and version, for a page or a report that lists what a program is
/// built from.
pub const fn version_info() -> (&'static str, &'static str) {
	(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
}
