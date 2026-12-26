//! A game to search on: a state, its generator and the rules, and nothing an [`Engine`] keeps
//! for people (no journal, no undo, no log, no consent). A search applies a choice, reads what
//! is asked next, and copies the game to try another line.
//!
//! A `Sim` holds a full state. One made from a running game ([`Engine::sim`]) knows every
//! hidden card: it is for tools, tests and measures. A bot searches on a state whose hidden
//! cards were filled in by guess, never on the game's own.

use std::sync::Arc;

use crate::{GameRng, Pending, PlayerId, Ruleset};

pub struct Sim<R: Ruleset> {
	rules: Arc<R>,
	state: R::State,
	rng: GameRng,
	pending: Pending<R::Decision>,
	/// Events are not kept: the rules write them here and they are dropped.
	events: Vec<R::Event>,
}

impl<R: Ruleset> Sim<R> {
	/// A game at `state`, waiting for `pending`.
	pub fn at(rules: Arc<R>, state: R::State, rng: GameRng, pending: Pending<R::Decision>) -> Self {
		Sim {
			rules,
			state,
			rng,
			pending,
			events: Vec::new(),
		}
	}

	/// A game from `state`, run until its first decision (a state built by hand or by guess).
	pub fn from_state(rules: Arc<R>, mut state: R::State, mut rng: GameRng) -> Self {
		let mut events = Vec::new();
		let pending = rules.advance(&mut state, &mut rng, &mut events);
		events.clear();
		Sim {
			rules,
			state,
			rng,
			pending,
			events,
		}
	}

	/// The same game, to try another line on.
	#[must_use]
	pub fn fork(&self) -> Self {
		crate::prof!("sim.fork");
		Sim {
			rules: self.rules.clone(),
			state: self.state.clone(),
			rng: self.rng.clone(),
			pending: self.pending.clone(),
			events: Vec::new(),
		}
	}

	/// The same game with another generator: what is random from here differs.
	#[must_use]
	pub fn fork_reseeded(&self, seed: u64) -> Self {
		let mut sim = self.fork();
		sim.rng = GameRng::from_seed(seed);
		sim
	}

	pub fn rules(&self) -> &R {
		&self.rules
	}

	pub fn state(&self) -> &R::State {
		&self.state
	}

	pub fn pending(&self) -> &Pending<R::Decision> {
		&self.pending
	}

	/// The player who must decide, if the game goes on.
	pub fn player(&self) -> Option<PlayerId> {
		self.pending.player()
	}

	pub fn is_over(&self) -> bool {
		self.pending.is_game_over()
	}

	/// Every legal answer to what is asked (none once the game is over).
	pub fn legal(&self) -> Vec<R::Choice> {
		crate::prof!("sim.legal");
		match &self.pending {
			Pending::Awaiting { player, decision } => {
				self.rules.legal_choices(&self.state, *player, decision)
			}
			Pending::GameOver { .. } => Vec::new(),
		}
	}

	/// Applies an answer taken from [`Sim::legal`] (it is not checked again), then runs the
	/// game to its next decision.
	pub fn apply(&mut self, choice: R::Choice) {
		crate::prof!("sim.apply");
		let Some(player) = self.pending.player() else {
			return;
		};
		self.rules.apply_choice(
			&mut self.state,
			&mut self.rng,
			player,
			choice,
			&mut self.events,
		);
		self.pending = self
			.rules
			.advance(&mut self.state, &mut self.rng, &mut self.events);
		self.events.clear();
	}
}
