//! The generic engine kernel: strict play, tabletop mode, consent, undo, replay.

use std::collections::VecDeque;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, OnceLock};

use serde::{Deserialize, Serialize};

use crate::error::EngineError;
use crate::hash::StableHasher;
use crate::ids::PlayerId;
use crate::pending::Pending;
use crate::rng::GameRng;
use crate::ruleset::Ruleset;
use crate::table::TableOp;
use crate::viewer::Viewer;

/// How strictly the rules are enforced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Enforcement {
	/// Only legal choices are accepted.
	Strict,
	/// Players trust each other: legal choices still work (the engine keeps automating),
	/// and players may also edit the game directly with table operations.
	Tabletop,
}

/// Whether an action is allowed, and whether the other players must agree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
	Disabled,
	/// Every other active player must approve.
	Consent,
	/// Anyone may do it alone (solo play, hot seat, testing).
	Free,
}

/// Table policy, chosen by the host (casual lobby, ranked server, puzzle app...).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Policy {
	/// Switching from strict to tabletop mode. Switching back to strict is always allowed,
	/// as long as the state is valid.
	pub tabletop: Permission,
	pub undo: Permission,
	/// Maximum number of inputs that can be undone (memory bound; 0 disables undo).
	pub max_history: usize,
}

impl Policy {
	/// Ranked / tournament play: no tabletop, no undo.
	pub fn competitive() -> Self {
		Policy {
			tabletop: Permission::Disabled,
			undo: Permission::Disabled,
			max_history: 0,
		}
	}

	/// Friendly online play: everything needs the opponents' consent.
	pub fn casual() -> Self {
		Policy {
			tabletop: Permission::Consent,
			undo: Permission::Consent,
			max_history: 256,
		}
	}

	/// Solo, hot seat, scenarios and tests: everything allowed immediately.
	pub fn solo() -> Self {
		Policy {
			tabletop: Permission::Free,
			undo: Permission::Free,
			max_history: 1024,
		}
	}
}

impl Default for Policy {
	fn default() -> Self {
		Policy::casual()
	}
}

/// Something a player asks the table to agree on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProposalKind {
	SwitchEnforcement {
		to: Enforcement,
	},
	/// Return to the state just before journal entry `to_entry` (that entry and every later
	/// one are undone).
	Undo {
		to_entry: usize,
	},
}

/// A pending proposal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Proposal {
	pub id: u32,
	pub by: PlayerId,
	pub kind: ProposalKind,
	pub approvals: Vec<PlayerId>,
}

/// Result of a proposal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum ProposalOutcome {
	Executed,
	AwaitingConsent { id: u32 },
	Rejected { id: u32 },
}

/// Public engine-level events (not game events): proposals, mode switches, undos, edits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "meta", rename_all = "snake_case")]
pub enum MetaEvent {
	Proposed { proposal: Proposal },
	Approved { id: u32, by: PlayerId },
	Rejected { id: u32, by: PlayerId },
	EnforcementChanged { to: Enforcement },
	Undone { to_entry: usize },
	TableEdit { by: PlayerId },
}

/// A replayable input. `setup + seed + journal` reproduces a game exactly.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "input", rename_all = "snake_case")]
pub enum JournalEntry<C> {
	Choice { player: PlayerId, choice: C },
	Concede { player: PlayerId },
	Table { player: PlayerId, op: TableOp },
	Enforcement { to: Enforcement },
}

/// Engine status for UIs and agents (public).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EngineStatus {
	pub game: &'static str,
	pub ruleset: String,
	pub enforcement: Enforcement,
	pub policy: Policy,
	pub proposals: Vec<Proposal>,
	/// Number of inputs so far.
	pub journal_len: usize,
	/// Oldest entry that can still be undone (`journal_len` if none).
	pub undo_floor: usize,
}

/// Everything restored by an undo.
struct Frame<R: Ruleset> {
	state: R::State,
	rng: GameRng,
	pending: Pending<R::Decision>,
	enforcement: Enforcement,
	log_len: usize,
}

impl<R: Ruleset> Clone for Frame<R> {
	fn clone(&self) -> Self {
		Frame {
			state: self.state.clone(),
			rng: self.rng.clone(),
			pending: self.pending.clone(),
			enforcement: self.enforcement,
			log_len: self.log_len,
		}
	}
}

/// A running game of ruleset `R`.
pub struct Engine<R: Ruleset> {
	rules: Arc<R>,
	frame: Frame<R>,
	policy: Policy,
	/// `history[i]` is the frame before journal entry `undo_floor + i`.
	history: VecDeque<Frame<R>>,
	undo_floor: usize,
	journal: Vec<JournalEntry<R::Choice>>,
	log: Vec<R::Event>,
	meta: Vec<MetaEvent>,
	proposals: Vec<Proposal>,
	next_proposal_id: u32,
	/// The legal choices of the pending decision, once they were asked for: a host lists them
	/// and `apply` checks its answer against the same list. Emptied whenever the game moves.
	listed: OnceLock<Vec<R::Choice>>,
}

impl<R: Ruleset> Clone for Engine<R> {
	fn clone(&self) -> Self {
		Engine {
			rules: self.rules.clone(),
			frame: self.frame.clone(),
			policy: self.policy.clone(),
			history: self.history.clone(),
			undo_floor: self.undo_floor,
			journal: self.journal.clone(),
			log: self.log.clone(),
			meta: self.meta.clone(),
			proposals: self.proposals.clone(),
			next_proposal_id: self.next_proposal_id,
			listed: OnceLock::new(),
		}
	}
}

impl<R: Ruleset> Engine<R> {
	/// Creates a game and runs until the first decision.
	pub fn new(
		rules: R,
		setup: R::Setup,
		seed: u64,
		policy: Policy,
	) -> Result<Self, R::SetupError> {
		Self::with_shared_rules(Arc::new(rules), setup, seed, policy)
	}

	/// Same as [`Engine::new`] with rules shared between many games (card pools are big).
	pub fn with_shared_rules(
		rules: Arc<R>,
		setup: R::Setup,
		seed: u64,
		policy: Policy,
	) -> Result<Self, R::SetupError> {
		let mut rng = GameRng::from_seed(seed);
		let mut events = Vec::new();
		let mut state = rules.setup(setup, &mut rng, &mut events)?;
		let pending = rules.advance(&mut state, &mut rng, &mut events);
		let frame = Frame {
			state,
			rng,
			pending,
			enforcement: Enforcement::Strict,
			log_len: 0,
		};
		let mut engine = Engine {
			rules,
			frame,
			policy,
			history: VecDeque::new(),
			undo_floor: 0,
			journal: Vec::new(),
			log: Vec::new(),
			meta: Vec::new(),
			proposals: Vec::new(),
			next_proposal_id: 1,
			listed: OnceLock::new(),
		};
		engine.push_events(events);
		Ok(engine)
	}

	/// Rebuilds a game from its setup, seed and journal (consent is not re-asked).
	pub fn replay(
		rules: R,
		setup: R::Setup,
		seed: u64,
		policy: Policy,
		journal: &[JournalEntry<R::Choice>],
	) -> Result<Self, String> {
		crate::prof!("kernel.replay");
		let mut engine =
			Engine::new(rules, setup, seed, policy).map_err(|error| error.to_string())?;
		for (index, entry) in journal.iter().enumerate() {
			let result = match entry {
				JournalEntry::Choice { player, choice } => {
					engine.apply(*player, choice.clone()).map(|_| ())
				}
				JournalEntry::Concede { player } => engine.concede(*player).map(|_| ()),
				JournalEntry::Table { player, op } => engine.table(*player, op.clone()).map(|_| ()),
				JournalEntry::Enforcement { to } => engine.switch_enforcement(*to),
			};
			result.map_err(|error| format!("journal entry {index}: {error}"))?;
		}
		Ok(engine)
	}

	// ------------------------------------------------------------------ reading

	pub fn pending(&self) -> &Pending<R::Decision> {
		&self.frame.pending
	}

	/// Every legal choice for `player` right now (empty if it is not their decision).
	pub fn legal_choices(&self, player: PlayerId) -> Vec<R::Choice> {
		crate::prof!("kernel.legal_choices");
		match &self.frame.pending {
			Pending::Awaiting {
				player: decider,
				decision,
			} if *decider == player => self.listed(player, decision).clone(),
			_ => Vec::new(),
		}
	}

	/// The legal choices of the pending decision (`player` is its player), listed once.
	fn listed(&self, player: PlayerId, decision: &R::Decision) -> &Vec<R::Choice> {
		self.listed.get_or_init(|| {
			self.rules
				.legal_choices(&self.frame.state, player, decision)
		})
	}

	/// Redacted view for a viewer: the only game state a client may receive.
	pub fn view(&self, viewer: Viewer) -> R::View {
		crate::prof!("kernel.view");
		self.rules
			.view(&self.frame.state, &self.frame.pending, viewer)
	}

	/// Redacts events for a viewer.
	pub fn events_for(&self, events: &[R::Event], viewer: Viewer) -> Vec<R::Event> {
		events
			.iter()
			.map(|event| self.rules.redact(event, viewer))
			.collect()
	}

	/// Public engine status (mode, policy, proposals, undo range).
	pub fn status(&self) -> EngineStatus {
		EngineStatus {
			game: self.rules.game_name(),
			ruleset: self.rules.ruleset_id().to_string(),
			enforcement: self.frame.enforcement,
			policy: self.policy.clone(),
			proposals: self.proposals.clone(),
			journal_len: self.journal.len(),
			undo_floor: self.undo_floor.min(self.journal.len()),
		}
	}

	pub fn enforcement(&self) -> Enforcement {
		self.frame.enforcement
	}

	/// Omniscient state (tests, judges, tools). Never send to a client during a game.
	pub fn state(&self) -> &R::State {
		&self.frame.state
	}

	pub fn rules(&self) -> &R {
		&self.rules
	}

	/// Unredacted game events since the start (undone events are removed).
	pub fn log(&self) -> &[R::Event] {
		&self.log
	}

	/// Engine-level events (proposals, switches, undos), never removed.
	pub fn meta_log(&self) -> &[MetaEvent] {
		&self.meta
	}

	/// Replayable inputs.
	pub fn journal(&self) -> &[JournalEntry<R::Choice>] {
		&self.journal
	}

	/// Platform-independent hash of state + enforcement mode (desync detection, snapshots).
	pub fn state_hash(&self) -> u64 {
		crate::prof!("kernel.state_hash");
		let mut hasher = StableHasher::new();
		self.frame.state.hash(&mut hasher);
		self.frame.enforcement.hash(&mut hasher);
		hasher.finish()
	}

	/// The host may change the policy (e.g. a lobby setting).
	pub fn set_policy(&mut self, policy: Policy) {
		self.policy = policy;
		self.trim_history();
	}

	// ------------------------------------------------------------------ playing

	/// This game as it is now, to search on ([`crate::Sim`]). It knows every hidden card: for
	/// tools, tests and measures, not for a bot playing in this game.
	pub fn sim(&self) -> crate::Sim<R> {
		crate::Sim::at(
			self.rules.clone(),
			self.frame.state.clone(),
			self.frame.rng.clone(),
			self.frame.pending.clone(),
		)
	}

	/// A game `player` cannot tell from this one, to search on: its hidden part drawn with
	/// `seed` ([`Ruleset::imagine`]). None when the rules give no such state or the game is over.
	pub fn imagine(&self, player: PlayerId, seed: u64) -> Option<crate::Sim<R>> {
		if self.frame.pending.is_game_over() {
			return None;
		}
		let state = self.rules.imagine(&self.frame.state, player, seed)?;
		Some(crate::Sim::at(
			self.rules.clone(),
			state,
			crate::GameRng::from_seed(seed),
			self.frame.pending.clone(),
		))
	}

	/// [`Engine::imagine`] for another thread: it keeps a copy of the game as it is now, so a
	/// bot can think while its host goes on.
	pub fn imaginer(&self, player: PlayerId) -> impl Fn(u64) -> Option<crate::Sim<R>> + use<R> {
		let rules = self.rules.clone();
		let state = self.frame.state.clone();
		let pending = self.frame.pending.clone();
		move |seed| {
			if pending.is_game_over() {
				return None;
			}
			let state = rules.imagine(&state, player, seed)?;
			Some(crate::Sim::at(
				rules.clone(),
				state,
				crate::GameRng::from_seed(seed),
				pending.clone(),
			))
		}
	}

	/// Applies a choice. In both modes the choice must be legal: tabletop mode adds manual
	/// edits, it does not make the automation accept nonsense.
	pub fn apply(
		&mut self,
		player: PlayerId,
		choice: R::Choice,
	) -> Result<Vec<R::Event>, EngineError> {
		crate::prof!("kernel.apply");
		let decision = match &self.frame.pending {
			Pending::GameOver { .. } => return Err(EngineError::GameOver),
			Pending::Awaiting {
				player: expected, ..
			} if *expected != player => {
				return Err(EngineError::NotYourDecision {
					expected: *expected,
				});
			}
			Pending::Awaiting { decision, .. } => decision.clone(),
		};
		let choice = self.rules.normalize(choice);
		if !self.listed(player, &decision).contains(&choice) {
			return Err(EngineError::Illegal {
				rule: self.rules.rule_for(&decision),
				reason: format!("{choice:?} is not a legal answer to {decision:?}"),
			});
		}
		self.listed = OnceLock::new();
		// Legal choices cannot fail, so a copy is only needed when undo is possible.
		let saved = (self.policy.max_history > 0).then(|| self.frame.clone());
		let mut events = Vec::new();
		let rules = self.rules.clone();
		rules.apply_choice(
			&mut self.frame.state,
			&mut self.frame.rng,
			player,
			choice.clone(),
			&mut events,
		);
		self.frame.pending = rules.advance(&mut self.frame.state, &mut self.frame.rng, &mut events);
		self.commit(saved, JournalEntry::Choice { player, choice });
		Ok(self.push_events(events))
	}

	/// A player concedes (any time, no priority needed).
	pub fn concede(&mut self, player: PlayerId) -> Result<Vec<R::Event>, EngineError> {
		if self.frame.pending.is_game_over() {
			return Err(EngineError::GameOver);
		}
		self.require_active(player)?;
		self.listed = OnceLock::new();
		let saved = self.frame.clone();
		let mut events = Vec::new();
		let rules = self.rules.clone();
		if let Err(error) = rules.concede(
			&mut self.frame.state,
			&mut self.frame.rng,
			player,
			&mut events,
		) {
			self.frame = saved;
			return Err(error.into());
		}
		self.frame.pending = rules.advance(&mut self.frame.state, &mut self.frame.rng, &mut events);
		self.commit(Some(saved), JournalEntry::Concede { player });
		Ok(self.push_events(events))
	}

	/// Applies a manual edit. Tabletop mode only.
	pub fn table(&mut self, player: PlayerId, op: TableOp) -> Result<Vec<R::Event>, EngineError> {
		if self.frame.enforcement != Enforcement::Tabletop {
			return Err(EngineError::NotTabletop);
		}
		self.require_active(player)?;
		self.listed = OnceLock::new();
		let saved = self.frame.clone();
		let mut events = Vec::new();
		let rules = self.rules.clone();
		if let Err(error) = rules.apply_table_op(
			&mut self.frame.state,
			&mut self.frame.rng,
			player,
			&op,
			&mut events,
		) {
			self.frame = saved;
			return Err(error.into());
		}
		self.frame.pending = rules.advance(&mut self.frame.state, &mut self.frame.rng, &mut events);
		self.meta.push(MetaEvent::TableEdit { by: player });
		self.commit(Some(saved), JournalEntry::Table { player, op });
		Ok(self.push_events(events))
	}

	// ------------------------------------------------------------------ table governance

	/// Proposes a mode switch or an undo. Executes immediately if the policy allows it
	/// (`Free`, or nobody else to ask, or switching back to strict); otherwise waits for
	/// every other active player to [`Engine::respond`].
	pub fn propose(
		&mut self,
		by: PlayerId,
		kind: ProposalKind,
	) -> Result<ProposalOutcome, EngineError> {
		self.require_active(by)?;
		let permission = match &kind {
			ProposalKind::SwitchEnforcement {
				to: Enforcement::Strict,
			} => Permission::Free,
			ProposalKind::SwitchEnforcement {
				to: Enforcement::Tabletop,
			} => self.policy.tabletop,
			ProposalKind::Undo { .. } => {
				if self.policy.max_history == 0 {
					Permission::Disabled
				} else {
					self.policy.undo
				}
			}
		};
		if permission == Permission::Disabled {
			let what = match kind {
				ProposalKind::SwitchEnforcement { .. } => "tabletop mode",
				ProposalKind::Undo { .. } => "undo",
			};
			return Err(EngineError::PermissionDenied {
				what: what.to_string(),
			});
		}
		self.check_executable(&kind)?;
		let others = self.other_players(by);
		if permission == Permission::Free || others.is_empty() {
			self.execute(&kind)?;
			return Ok(ProposalOutcome::Executed);
		}
		let proposal = Proposal {
			id: self.next_proposal_id,
			by,
			kind,
			approvals: Vec::new(),
		};
		self.next_proposal_id += 1;
		self.meta.push(MetaEvent::Proposed {
			proposal: proposal.clone(),
		});
		let id = proposal.id;
		self.proposals.push(proposal);
		Ok(ProposalOutcome::AwaitingConsent { id })
	}

	/// Approves or rejects a proposal. Executes it when the last approval arrives.
	pub fn respond(
		&mut self,
		player: PlayerId,
		id: u32,
		approve: bool,
	) -> Result<ProposalOutcome, EngineError> {
		self.require_active(player)?;
		let index = self
			.proposals
			.iter()
			.position(|proposal| proposal.id == id)
			.ok_or(EngineError::NoSuchProposal { id })?;
		let proposal = &self.proposals[index];
		if proposal.by == player || proposal.approvals.contains(&player) {
			return Err(EngineError::CannotAnswer { id, player });
		}
		if !approve {
			self.proposals.remove(index);
			self.meta.push(MetaEvent::Rejected { id, by: player });
			return Ok(ProposalOutcome::Rejected { id });
		}
		self.proposals[index].approvals.push(player);
		self.meta.push(MetaEvent::Approved { id, by: player });
		let proposal = self.proposals[index].clone();
		let everyone = self
			.other_players(proposal.by)
			.iter()
			.all(|other| proposal.approvals.contains(other));
		if !everyone {
			return Ok(ProposalOutcome::AwaitingConsent { id });
		}
		self.proposals.remove(index);
		self.execute(&proposal.kind)?;
		Ok(ProposalOutcome::Executed)
	}

	/// Pending proposals.
	pub fn proposals(&self) -> &[Proposal] {
		&self.proposals
	}

	/// Journal indexes that can be undone to (`to_entry` values), oldest first.
	pub fn undo_range(&self) -> core::ops::Range<usize> {
		self.undo_floor.min(self.journal.len())..self.journal.len()
	}

	// ------------------------------------------------------------------ internals

	fn check_executable(&self, kind: &ProposalKind) -> Result<(), EngineError> {
		match kind {
			ProposalKind::SwitchEnforcement { to } => {
				if *to == self.frame.enforcement {
					return Err(EngineError::AlreadyInMode { mode: *to });
				}
				if *to == Enforcement::Strict {
					let issues = self.rules.validate(&self.frame.state);
					if !issues.is_empty() {
						return Err(EngineError::InvalidState { issues });
					}
				}
				Ok(())
			}
			ProposalKind::Undo { to_entry } => {
				let range = self.undo_range();
				if range.contains(to_entry) {
					Ok(())
				} else {
					Err(EngineError::UndoOutOfRange {
						to_entry: *to_entry,
						floor: range.start,
						len: range.end,
					})
				}
			}
		}
	}

	fn execute(&mut self, kind: &ProposalKind) -> Result<(), EngineError> {
		self.check_executable(kind)?;
		match kind {
			ProposalKind::SwitchEnforcement { to } => self.switch_enforcement(*to),
			ProposalKind::Undo { to_entry } => {
				let index = to_entry - self.undo_floor;
				let frame = self.history[index].clone();
				self.history.truncate(index);
				self.journal.truncate(*to_entry);
				self.log.truncate(frame.log_len);
				self.frame = frame;
				self.listed = OnceLock::new();
				self.proposals.clear();
				self.meta.push(MetaEvent::Undone {
					to_entry: *to_entry,
				});
				Ok(())
			}
		}
	}

	fn switch_enforcement(&mut self, to: Enforcement) -> Result<(), EngineError> {
		self.check_executable(&ProposalKind::SwitchEnforcement { to })?;
		let saved = self.frame.clone();
		let mut events = Vec::new();
		self.listed = OnceLock::new();
		self.frame.enforcement = to;
		if to == Enforcement::Strict {
			let rules = self.rules.clone();
			self.frame.pending =
				rules.resync(&mut self.frame.state, &mut self.frame.rng, &mut events);
		}
		self.meta.push(MetaEvent::EnforcementChanged { to });
		self.commit(Some(saved), JournalEntry::Enforcement { to });
		self.push_events(events);
		Ok(())
	}

	/// Records an input: the frame before it becomes an undo point (`None` = undo disabled).
	fn commit(&mut self, saved: Option<Frame<R>>, entry: JournalEntry<R::Choice>) {
		crate::prof!("kernel.commit");
		match saved {
			Some(frame) => self.history.push_back(frame),
			None => self.undo_floor += 1,
		}
		self.journal.push(entry);
		self.trim_history();
	}

	fn trim_history(&mut self) {
		while self.history.len() > self.policy.max_history {
			self.history.pop_front();
			self.undo_floor += 1;
		}
	}

	fn push_events(&mut self, events: Vec<R::Event>) -> Vec<R::Event> {
		self.log.extend(events.iter().cloned());
		self.frame.log_len = self.log.len();
		events
	}

	fn other_players(&self, player: PlayerId) -> Vec<PlayerId> {
		self.rules
			.active_players(&self.frame.state)
			.into_iter()
			.filter(|other| *other != player)
			.collect()
	}

	fn require_active(&self, player: PlayerId) -> Result<(), EngineError> {
		if self
			.rules
			.active_players(&self.frame.state)
			.contains(&player)
		{
			Ok(())
		} else {
			Err(EngineError::NotAPlayer { player })
		}
	}
}
