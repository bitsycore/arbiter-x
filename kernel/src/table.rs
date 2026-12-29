//! Generic manual-override operations for tabletop mode.
//!
//! These cover what players do with physical cards on a table. Zones and phases are named
//! with strings (`"hand:P1"`, `"field:P2"`, `"main"`) so the kernel stays game-agnostic;
//! each ruleset parses them and rejects what makes no sense for its game.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::ids::{ObjectId, PlayerId};

/// Where a moved object goes in an ordered zone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TablePosition {
	Top,
	#[default]
	Bottom,
}

/// A manual edit. Applied only in tabletop mode, attributed to a player, journaled and undoable.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum TableOp {
	/// Move a card to a zone, e.g. `to: "trash:P1"`.
	MoveObject {
		object: ObjectId,
		to: String,
		#[serde(default)]
		position: TablePosition,
	},
	/// Set a player's score.
	SetPoints { player: PlayerId, value: u32 },
	/// Set a numeric property of an object (e.g. `damage`).
	SetCounter {
		object: ObjectId,
		counter: String,
		value: i64,
	},
	/// Set a boolean property of an object (e.g. `exhausted`).
	SetFlag {
		object: ObjectId,
		flag: String,
		value: bool,
	},
	/// Give control of a board object to a player.
	SetController { object: ObjectId, player: PlayerId },
	/// Shuffle a zone, e.g. `"main_deck:P2"`.
	Shuffle { zone: String },
	/// Draw cards without any replacement (no burn out etc.).
	Draw { player: PlayerId, count: u32 },
	/// Jump to a turn player and phase; the engine then runs automatic steps from there.
	SetTurn { player: PlayerId, phase: String },
	/// Reveal a card to every player.
	Reveal { object: ObjectId },
	/// Game-specific edit, e.g. `name: field_owner, args: {index: "0", player: "P2"}`.
	Custom {
		name: String,
		#[serde(default)]
		args: BTreeMap<String, String>,
	},
	/// A free-text note in the log ("we agreed that X happened").
	Note { text: String },
}
