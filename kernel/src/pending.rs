//! What the engine is waiting for.

use serde::Serialize;

use crate::ids::PlayerId;

/// The engine is either waiting for one player's decision, or the game is over.
/// Serialized flat: `{"status":"awaiting","player":"P1","kind":"main_action"}`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Pending<D> {
	Awaiting {
		player: PlayerId,
		#[serde(flatten)]
		decision: D,
	},
	GameOver {
		winner: Option<PlayerId>,
	},
}

impl<D> Pending<D> {
	/// The player who must decide, if any.
	pub fn player(&self) -> Option<PlayerId> {
		match self {
			Pending::Awaiting { player, .. } => Some(*player),
			Pending::GameOver { .. } => None,
		}
	}

	pub fn is_game_over(&self) -> bool {
		matches!(self, Pending::GameOver { .. })
	}
}
