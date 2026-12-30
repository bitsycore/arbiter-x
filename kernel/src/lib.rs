//! # arbiter-x-kernel
//!
//! A generic, deterministic, embeddable engine kernel for turn-based card games, plus the
//! building blocks every TCG needs. A game plugs in by implementing [`Ruleset`]; the
//! example is Lantern Duel, in the `arbiter-x-kernel-lantern` crate (`games/lantern`).
//!
//! The kernel ([`Engine`]) provides, for any ruleset:
//! - **strict play**: a choice is applied only if it is in the ruleset's legal-choice list;
//! - **tabletop mode**: a trusted "manual override" mode where players edit the game directly
//!   with [`TableOp`]s, switchable back to strict once the state is valid again;
//! - **undo / rollback** to any earlier input, within a configurable history window;
//! - **consent**: switches and undos can require the approval of the other players ([`Policy`]);
//! - **determinism**: one seeded RNG, a replayable journal, and a platform-stable state hash;
//! - **hidden information**: views and events are always produced for a specific [`Viewer`].
//!
//! The kernel performs no I/O and never calls out to players.

#![forbid(unsafe_code)]

pub mod bot;
pub mod decks;
mod engine;
mod error;
mod hash;
mod ids;
mod pending;
pub mod prof;
mod revision;
pub mod rng;
mod rules;
mod ruleset;
pub mod search;
mod sim;
mod table;
mod viewer;
pub mod vocab;

pub use bot::{
	Asked, Decider, MatchResult, PairScore, RandomBot, Stop, Waiting, check_imagined, check_replay,
	play, play_checked, play_until, play_watched,
};
pub use engine::{
	Enforcement, Engine, EngineStatus, JournalEntry, MetaEvent, Permission, Policy, Proposal,
	ProposalKind, ProposalOutcome,
};
pub use error::{EngineError, RuleError};
pub use hash::{Hashed, QuickHasher, StableHasher};
pub use ids::{CardId, ObjectId, PlayerId, next_seat};
pub use pending::Pending;
pub use revision::{Kept, KeptAll, Revised, Revision, Tracked};
pub use rng::GameRng;
pub use rules::{RuleKey, TABLETOP as TABLETOP_RULE};
pub use ruleset::{Issue, Ruleset};
pub use sim::Sim;
pub use table::{TableOp, TablePosition};
pub use viewer::{Privacy, Viewer};

/// This library's name and version, for a page or a report that lists what a program is
/// built from.
pub const fn version_info() -> (&'static str, &'static str) {
	(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
}
