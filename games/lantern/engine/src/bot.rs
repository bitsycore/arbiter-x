//! A bot for Lantern Duel: the kernel's search (`arbiter_x_kernel::search`) with the few lines
//! a game owes it, how good a state is for a player.

use arbiter_x_kernel::PlayerId;
use arbiter_x_kernel::search::{AsListed, Budget, Evaluator, Level, SearchBot, WIN};

use crate::{LanternDuel, State, other};

/// A state's worth: life and Shields, units on the field and the Lantern, cards in hand, Energy.
#[derive(Debug, Clone)]
pub struct Worth(LanternDuel);

impl Worth {
	fn drawing(state: &State, player: PlayerId) -> i32 {
		if state.turn == player {
			i32::from(state.draws)
		} else {
			0
		}
	}

	fn side(&self, state: &State, player: PlayerId) -> [i32; 4] {
		let seat = state.seat(player);
		let board: i32 = seat
			.field
			.iter()
			.map(|unit| {
				let strength = i32::from(self.0.strength(unit, seat.lantern));
				// What it deals, and what it still takes to kill it.
				strength * 6 + (strength - i32::from(unit.damage)) * 4
			})
			.sum();
		[
			// A Shield is a turn without damage: worth about a unit's attack.
			seat.life * 10 + i32::from(seat.shields) * 14,
			board + seat.lantern.map_or(0, |lit| i32::from(lit.left) * 5),
			// A card still to draw is as good as one in hand.
			(seat.hand.len() as i32 + Self::drawing(state, player)) * 5,
			i32::from(seat.energy_max) * 6,
		]
	}
}

impl Evaluator<LanternDuel> for Worth {
	fn score(&self, state: &State, player: PlayerId) -> i32 {
		match state.over {
			Some(winner) if winner == player => WIN / 2,
			Some(_) => -WIN / 2,
			None => self.terms(state, player).iter().map(|term| term.1).sum(),
		}
	}

	fn terms(&self, state: &State, player: PlayerId) -> Vec<(&'static str, i32)> {
		let mine = self.side(state, player);
		let theirs = self.side(state, other(player));
		["life", "board", "cards", "energy"]
			.into_iter()
			.zip(mine.into_iter().zip(theirs))
			.map(|(name, (mine, theirs))| (name, mine - theirs))
			.collect()
	}

	fn turn(&self, state: &State) -> u64 {
		u64::from(state.number)
	}
}

const fn level(name: &'static str, nodes: u32, noise: u32) -> Level {
	Level {
		noise,
		slip: i32::MAX,
		..Level::new(name, Budget::within(nodes, 8, 24))
	}
}

/// Sees little of its turn and often takes the second best answer.
pub const EASY: Level = level("easy", 60, 40);
/// Sees its whole turn.
pub const HARD: Level = level("hard", 2_000, 0);

/// The bot of Lantern Duel.
pub type Bot = SearchBot<LanternDuel, Worth, AsListed>;

/// A bot of that level, for a game with these cards.
pub fn bot(rules: &LanternDuel, level: Level, seed: u64) -> Bot {
	SearchBot::new(Worth(rules.clone()), AsListed, level, seed)
}
