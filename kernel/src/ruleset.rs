//! The trait a game implements to run on the engine kernel.

use core::fmt::Debug;
use core::hash::Hash;

use serde::Serialize;

use crate::error::RuleError;
use crate::ids::PlayerId;
use crate::pending::Pending;
use crate::rng::GameRng;
use crate::rules::RuleKey;
use crate::table::TableOp;
use crate::viewer::Viewer;

/// A broken invariant found by [`Ruleset::validate`]. Blocks the return to strict mode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Issue {
	pub rule: RuleKey,
	pub message: String,
}

/// A game's rules. Implementations are pure functions of `(state, rng, input)`:
/// no I/O, no clocks, no global state, all randomness from `rng`.
///
/// Contract:
/// - `advance` runs automatic steps until a decision or the end of the game. At a decision
///   point it must not change anything (calling it twice returns the same `Pending`).
/// - `legal_choices` is complete, finite and deterministically ordered, and every listed
///   choice is accepted by `apply_choice`.
/// - `apply_choice` is only called with a choice from `legal_choices` (already normalized).
/// - `view` and `redact` never expose information the viewer may not see.
pub trait Ruleset: 'static {
	/// Game creation input (decks, mode, test overrides...).
	type Setup;
	/// The full, omniscient state. Must hash identically on every platform
	/// (use fixed-width integers and ordered collections).
	type State: Clone + Hash + Debug;
	/// What a player is asked.
	type Decision: Clone + PartialEq + Debug + Serialize;
	/// An answer to a decision.
	type Choice: Clone + PartialEq + Debug + Serialize;
	/// Something that happened.
	type Event: Clone + Debug + Serialize;
	/// A redacted view of the state for one viewer.
	type View: Serialize;
	type SetupError: std::error::Error;

	/// Game name, e.g. `"lantern"`.
	fn game_name(&self) -> &'static str;

	/// Rules version this instance implements, e.g. `"core-2026-10-09"`.
	fn ruleset_id(&self) -> &str;

	/// Builds the initial state (shuffles etc. use `rng`).
	fn setup(
		&self,
		setup: Self::Setup,
		rng: &mut GameRng,
		events: &mut Vec<Self::Event>,
	) -> Result<Self::State, Self::SetupError>;

	/// Runs automatic steps until a player must decide or the game ends.
	fn advance(
		&self,
		state: &mut Self::State,
		rng: &mut GameRng,
		events: &mut Vec<Self::Event>,
	) -> Pending<Self::Decision>;

	/// Every legal answer to `decision` for `player`.
	fn legal_choices(
		&self,
		state: &Self::State,
		player: PlayerId,
		decision: &Self::Decision,
	) -> Vec<Self::Choice>;

	/// Canonical form of a choice (e.g. sorts unordered sets) so equal intents compare equal.
	fn normalize(&self, choice: Self::Choice) -> Self::Choice {
		choice
	}

	/// Rule cited when an answer to `decision` is illegal.
	fn rule_for(&self, decision: &Self::Decision) -> RuleKey;

	/// Applies a legal choice.
	fn apply_choice(
		&self,
		state: &mut Self::State,
		rng: &mut GameRng,
		player: PlayerId,
		choice: Self::Choice,
		events: &mut Vec<Self::Event>,
	);

	/// A player concedes (what follows, such as the next turn, may use `rng`).
	fn concede(
		&self,
		state: &mut Self::State,
		rng: &mut GameRng,
		player: PlayerId,
		events: &mut Vec<Self::Event>,
	) -> Result<(), RuleError>;

	/// Players still in the game, in turn order.
	fn active_players(&self, state: &Self::State) -> Vec<PlayerId>;

	/// Redacted view for a viewer.
	fn view(
		&self,
		state: &Self::State,
		pending: &Pending<Self::Decision>,
		viewer: Viewer,
	) -> Self::View;

	/// Redacts an event for a viewer.
	fn redact(&self, event: &Self::Event, viewer: Viewer) -> Self::Event;

	/// A state `viewer` cannot tell from `state`: what it may not see (the other hands, the
	/// decks' order) is drawn again with `seed`; what it sees stays. A search plays on such
	/// states, never on the game's own. Contract: the viewer's view of the result is its view
	/// of `state`, and the draw depends on the seed and on what the viewer may know, not on
	/// where the hidden cards really are. None: the game gives no such state, and no bot
	/// searches it.
	fn imagine(&self, _state: &Self::State, _viewer: PlayerId, _seed: u64) -> Option<Self::State> {
		None
	}

	/// Applies a manual edit (tabletop mode). May leave the state rule-breaking; must keep it
	/// structurally sound (no dangling ids).
	fn apply_table_op(
		&self,
		state: &mut Self::State,
		rng: &mut GameRng,
		player: PlayerId,
		op: &TableOp,
		events: &mut Vec<Self::Event>,
	) -> Result<(), RuleError>;

	/// Rule violations in a state (after manual edits). Empty = safe to return to strict mode.
	fn validate(&self, state: &Self::State) -> Vec<Issue>;

	/// Re-derives what the game waits for after returning to strict mode (run state-based
	/// checks, then `advance`).
	fn resync(
		&self,
		state: &mut Self::State,
		rng: &mut GameRng,
		events: &mut Vec<Self::Event>,
	) -> Pending<Self::Decision> {
		self.advance(state, rng, events)
	}
}
