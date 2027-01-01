//! # arbiter-x-play-lantern
//!
//! What a client of Lantern Duel needs below its screen, whatever it draws with: the cards of
//! its packs ([`library`]), a game against the bot or a person ([`session`], [`online`]), the
//! words for what is asked and what happened ([`words`]), the games kept ([`record`]) and
//! counted ([`stats`]) and what the player chose ([`settings`]).

#![forbid(unsafe_code)]

pub mod library;
pub mod online;
pub mod record;
pub mod session;
pub mod settings;
pub mod stats;
pub mod words;

pub use library::Library;
pub use record::GameRecord;
pub use session::{Deal, Session, Start, Step};
pub use settings::Settings;

/// This library's name and version, for a page or a report that lists what a program is
/// built from.
pub const fn version_info() -> (&'static str, &'static str) {
	(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
}
