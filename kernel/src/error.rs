//! Errors. Every engine operation is transactional: on error, nothing changed.

use serde::Serialize;

use crate::ids::PlayerId;
use crate::rules::RuleKey;
use crate::ruleset::Issue;

/// An error raised by a ruleset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RuleError {
	#[error("it is {expected}'s decision")]
	NotYourDecision { expected: PlayerId },
	#[error("illegal ({rule}): {reason}")]
	Illegal { rule: RuleKey, reason: String },
	#[error("the game is over")]
	GameOver,
}

/// An error raised by the engine kernel (includes ruleset errors, flattened).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EngineError {
	#[error("it is {expected}'s decision")]
	NotYourDecision { expected: PlayerId },
	#[error("illegal ({rule}): {reason}")]
	Illegal { rule: RuleKey, reason: String },
	#[error("the game is over")]
	GameOver,
	#[error("table edits are only allowed in tabletop mode")]
	NotTabletop,
	#[error("{what} is disabled by the table policy")]
	PermissionDenied { what: String },
	#[error("{player} is not an active player")]
	NotAPlayer { player: PlayerId },
	#[error("no proposal #{id}")]
	NoSuchProposal { id: u32 },
	#[error("{player} cannot answer proposal #{id}")]
	CannotAnswer { id: u32, player: PlayerId },
	#[error("the state breaks {} rule(s); fix it in tabletop mode first", issues.len())]
	InvalidState { issues: Vec<Issue> },
	#[error("cannot undo to entry {to_entry}: available range is {floor}..{len}")]
	UndoOutOfRange {
		to_entry: usize,
		floor: usize,
		len: usize,
	},
	#[error("already in {mode:?} mode")]
	AlreadyInMode { mode: crate::engine::Enforcement },
}

impl From<RuleError> for EngineError {
	fn from(error: RuleError) -> Self {
		match error {
			RuleError::NotYourDecision { expected } => EngineError::NotYourDecision { expected },
			RuleError::Illegal { rule, reason } => EngineError::Illegal { rule, reason },
			RuleError::GameOver => EngineError::GameOver,
		}
	}
}
