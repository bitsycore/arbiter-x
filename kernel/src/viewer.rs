//! Who is looking at the game.

use serde::{Deserialize, Serialize};

use crate::ids::PlayerId;

/// A viewer. Rulesets produce views and redact events for a viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Viewer {
	Player(PlayerId),
	/// Public information only.
	Spectator,
	/// Everything (tests, judges, post-game replays). Never send to a client during a game.
	Omniscient,
}

/// Who may look at something (a zone, a card).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Privacy {
	/// Everyone may look.
	Public,
	/// Only this player may look.
	Private(PlayerId),
	/// Nobody may look.
	Secret,
}

impl Viewer {
	/// Whether this viewer sees what has `privacy`. `known_to` has a bit for each player it
	/// was shown to besides (bit 0 for the first player; 0: nobody).
	pub fn sees(self, privacy: Privacy, known_to: u8) -> bool {
		match (self, privacy) {
			(Viewer::Omniscient, _) | (_, Privacy::Public) => true,
			(Viewer::Spectator, _) => false,
			(Viewer::Player(player), Privacy::Private(owner)) if player == owner => true,
			(Viewer::Player(player), _) => known_to & (1 << player.0) != 0,
		}
	}
}
