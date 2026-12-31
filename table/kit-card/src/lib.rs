//! arbiter-x-kit-card: what card games share on a table. It sits above the toolkit
//! (`arbiter-x-kit`: Skia, the theme, text, widgets) and under each game's client, and names
//! no game: a game says what its cards are and draws their faces.
//!
//! - [`hold`]: a card held by the pointer (dragged, aimed with an arrow, or picked up by a
//!   tap), the places it may be dropped and what each drop means to the game, and how all
//!   of it is drawn.
//! - [`moves`]: cards gliding from where they were to where they are after a change, and
//!   new ones fading in.
//! - [`fx`]: short effects with their timing: damage rising from a card, a card that dies, a
//!   card flying between two places, an arrow drawn to a target, a word stamped across a
//!   place, something gained at a plate; flights that leave in turn and what waits for them.
//! - [`stage`]: the three above kept together: a change's glides, a flight with the card
//!   that waits for it, one tick.
//! - [`hand`]: a hand as a fan, the card under the pointer lifted out of it and drawn last,
//!   a held card faint in its place; cards lined up in a centered row.
//! - [`marks`]: what a table marks its places with, drawn in code: a die, crossed swords, the
//!   score as diamonds, a medallion, the tray, the chip on what was picked, a question's icon.
//! - [`menu`]: the answers of one place, when a drop or a press there may mean several.
//! - [`piles`]: a deck as a back with another under it, a pile's empty place, a hand seen
//!   from the other side.
//! - [`banner`]: a word across the table when a turn begins.
//! - [`spent`]: cards on their side: their place in a row, a card drawn as it turns.
//! - [`shown`]: cards shown over the table: a strip of revealed cards that fades, a pile
//!   opened to be read, where the large card goes beside the one pointed at.
//! - [`pictures`]: card pictures decoded off the frame, at the size they are drawn, by threads or a
//!   browser's page, and kept within a budget.
//! - [`art`]: a game's art packs, and the pictures fetched one by one for the cards that have only
//!   an address, over [`pictures`].
//! - [`rules`]: a card's rules text, its keywords as small colored tags, and the line the
//!   wheel brought it to.
//! - [`log`]: what happened, as lines with turns, marks and small cards before the names to
//!   point at.
//! - [`ask`]: a question over the table: its icon, its title, its card, room for answers.
//! - [`history`]: the choices a game can go back to, listed over the dimmed table.
//! - [`sheet`]: the panels over the dimmed table: a game's end, the pause menu.
//! - [`timeline`]: a watched game's bar over the table: play, a track with its marks, the speed.
//! - [`records`]: the rows of the games kept, to take up or to watch.
//! - `report` (feature `online`): the page of a bug report.
//! - [`stats`]: what a page of statistics is made of.
//! - [`decks`]: cards outside a game: a grid of them, a deck as rows, its curve of costs.
//!
//! A table uses it as: on a press, make a [`hold::Hold`] with the drops the rules allow; on a
//! move, `Hold::move_to`; on a release, `Hold::target_at` and send what that drop holds.
//! After every change, `stage::Stage::change` with the cards' places before and after.

pub mod art;
pub mod ask;
pub mod banner;
pub mod chat;
pub mod decks;
pub mod fx;
pub mod hand;
pub mod history;
pub mod hold;
pub mod log;
pub mod marks;
pub mod menu;
pub mod moves;
pub mod pictures;
pub mod piles;
pub mod records;
#[cfg(feature = "online")]
pub mod report;
#[cfg(feature = "online")]
pub mod rooms;
pub mod rules;
pub mod sheet;
pub mod shown;
pub mod sizes;
pub mod spent;
pub mod stage;
pub mod stats;
pub mod theme;
pub mod timeline;

/// The looks of the table's words, in the theme in use (`kit::text::Look`): an effect
/// changes only the size as it pops.
pub mod looks {
	use arbiter_x_kit::text::Look;
	use arbiter_x_kit::theme;

	/// "−3" on its red pill.
	pub fn damage() -> Look {
		Look::new(22.0, theme::on_damage()).bold().center()
	}
	/// "+1 POINT" on its accent pill.
	pub fn gain() -> Look {
		Look::new(20.0, theme::on_accent()).bold().center()
	}
	/// A word stamped across a place.
	pub fn stamp() -> Look {
		Look::new(34.0, theme::accent()).display().center()
	}
	/// What the drop under a held card does.
	pub fn drop() -> Look {
		Look::new(theme::TEXT_BODY, theme::ink()).bold().center()
	}
	/// Why a place refuses a held card.
	pub fn refusal() -> Look {
		drop().color(theme::danger_ink())
	}
}

/// This library's name and version, for a page or a report that lists what a program is
/// built from.
pub const fn version_info() -> (&'static str, &'static str) {
	(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
}
